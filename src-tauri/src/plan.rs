//! Разбор running-config роутера и команды перевода подключения на новый сервер.

use crate::conf::{ASC_KEYS, Section, ipv4_address, is_new_awg};
use indexmap::IndexMap;
use regex::{Captures, Regex};
use serde::Serialize;
use std::net::Ipv4Addr;
use std::sync::LazyLock;

pub type Blocks = IndexMap<String, Vec<String>>;

const SECRET_WORDS: [&str; 2] = ["private-key", "preshared-key"];

pub fn interface_blocks(running_config: &[String]) -> Blocks {
    let mut blocks = Blocks::new();
    let mut name: Option<String> = None;
    let mut body = Vec::new();
    for line in running_config {
        if let Some(rest) = line.strip_prefix("interface ") {
            name = Some(rest.trim().to_string());
            body = Vec::new();
        } else if name.is_some() && line.trim() == "!" && !line.starts_with(' ') {
            blocks.insert(name.take().unwrap(), std::mem::take(&mut body));
        } else if name.is_some() {
            body.push(line.clone());
        }
    }
    blocks
}

pub fn find_peers(body: &[String]) -> Blocks {
    let mut peers = Blocks::new();
    let mut key: Option<String> = None;
    for line in body {
        let s = line.trim();
        if s.starts_with("wireguard peer ") {
            let k = s.split_whitespace().nth(2).unwrap_or("").to_string();
            peers.insert(k.clone(), Vec::new());
            key = Some(k);
        } else if key.is_some() && s == "!" {
            key = None;
        } else if let Some(k) = &key {
            peers[k].push(s.to_string());
        }
    }
    peers
}

pub fn option(lines: &[String], word: &str) -> Option<String> {
    lines.iter().find_map(|line| {
        let mut parts = line.trim().splitn(2, char::is_whitespace);
        (parts.next() == Some(word)).then(|| parts.next().unwrap_or("").trim().to_string())
    })
}

/// Строки интерфейса без вложенных блоков пиров.
fn own_lines(body: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let mut inside = false;
    for line in body {
        let s = line.trim();
        if s.starts_with("wireguard peer ") {
            inside = true;
        } else if inside && s == "!" {
            inside = false;
        } else if !inside {
            result.push(s.to_string());
        }
    }
    result
}

fn after<'a>(lines: &'a [String], prefix: &str) -> Option<&'a str> {
    lines.iter().find_map(|l| l.strip_prefix(prefix))
}

#[derive(Serialize, Clone)]
pub struct Interface {
    pub name: String,
    pub description: String,
    pub address: Option<String>,
    pub mtu: Option<String>,
    pub asc: Option<String>,
    pub peers: usize,
    pub peer_key: Option<String>,
    pub endpoint: Option<String>,
    pub psk: bool,
}

pub fn describe_interface(name: &str, body: &[String]) -> Interface {
    let lines = own_lines(body);
    let peers = find_peers(body);
    let (peer_key, peer_lines) = peers
        .first()
        .map(|(k, v)| (Some(k.clone()), v.clone()))
        .unwrap_or((None, vec![]));
    Interface {
        name: name.to_string(),
        description: option(&lines, "description")
            .unwrap_or_default()
            .trim_matches('"')
            .to_string(),
        address: after(&lines, "ip address ").map(to_prefix),
        mtu: after(&lines, "ip mtu ").map(str::to_string),
        asc: after(&lines, "wireguard asc ").map(str::to_string),
        peers: peers.len(),
        peer_key,
        endpoint: option(&peer_lines, "endpoint"),
        psk: option(&peer_lines, "preshared-key").is_some(),
    }
}

/// «10.8.1.3 255.255.255.255» → «10.8.1.3/32».
fn to_prefix(address: &str) -> String {
    let parts: Vec<&str> = address.split_whitespace().collect();
    if let [ip, mask] = parts[..]
        && let (Ok(ip), Ok(mask)) = (ip.parse::<Ipv4Addr>(), mask.parse::<Ipv4Addr>())
    {
        let m = u32::from(mask);
        if m.leading_ones() == m.count_ones() {
            return format!("{ip}/{}", m.count_ones());
        }
    }
    address.to_string()
}

fn asc_of(body: &[String]) -> Option<String> {
    after(&own_lines(body), "wireguard asc ").map(str::to_string)
}

pub struct Info {
    pub key: String,
    pub endpoint: Option<String>,
    pub asc: String,
    pub psk: bool,
    pub source: Option<String>,
}

/// Команды перевода подключения `ifname` на новый сервер.
///
/// `source` — (имя, строки) импортированного подключения: из него берутся маскировка и пир.
/// Без `source` всё берётся из конфига, что годится только для AmneziaWG 1.0.
pub fn build_commands(
    ifname: &str,
    body: &[String],
    iface: &Section,
    peer: &Section,
    source: Option<(&str, &[String])>,
) -> Result<(Vec<String>, Info), String> {
    let mut cmds = Vec::new();
    let (new_key, asc, src_lines) = if let Some((src_name, src_body)) = source {
        let src_peers = find_peers(src_body);
        if src_peers.len() != 1 {
            return Err(tr_fmt!(
                "У подключения {src_name} {} пиров, а нужен один.",
                "Connection {src_name} has {} peers. Exactly one is required.",
                src_peers.len()
            ));
        }
        let (new_key, src_lines) = src_peers
            .first()
            .map(|(k, v)| (k.clone(), v.clone()))
            .unwrap();
        if Some(&new_key) != peer.get("PublicKey") {
            return Err(tr!(
                "Конфиг и выбранное импортированное подключение — от разных серверов: \
                        у них не совпадает ключ сервера.",
                "The profile and the imported connection have different server keys."
            )
            .into());
        }
        let asc = asc_of(src_body).ok_or_else(|| {
            tr_fmt!(
                "В подключении {src_name} нет параметров маскировки.",
                "Connection {src_name} has no obfuscation settings."
            )
        })?;
        cmds.push(format!("interface {src_name} down"));
        (new_key, asc, Some(src_lines))
    } else {
        if is_new_awg(iface) {
            return Err(
                tr!("Это конфиг новой версии AmneziaWG (в нём есть S3, S4 или I1…I5). \
                        Сначала импортируйте его в роутер через «Загрузить из файла», \
                        а потом выберите это подключение в поле «Маскировку взять из».", "This profile uses S3, S4 or I1–I5. Import it into the router using Upload from file, then select the imported connection for obfuscation.")
                    .into(),
            );
        }
        let missing: Vec<&str> = ASC_KEYS
            .into_iter()
            .filter(|k| !iface.contains_key(*k))
            .collect();
        if !missing.is_empty() {
            return Err(tr_fmt!(
                "В конфиге не хватает строк: {}.",
                "Missing configuration fields: {}.",
                missing.join(", ")
            ));
        }
        let asc = ASC_KEYS
            .iter()
            .map(|k| iface[*k].as_str())
            .collect::<Vec<_>>()
            .join(" ");
        (peer["PublicKey"].clone(), asc, None)
    };

    // Пир нового сервера мог остаться от прерванной попытки — он не считается старым.
    let peers = find_peers(body);
    let others: Vec<(&String, &Vec<String>)> =
        peers.iter().filter(|(k, _)| **k != new_key).collect();
    if others.len() > 1 {
        return Err(tr_fmt!(
            "У подключения {} пиров, а программа рассчитана на одного.",
            "Found {} peers. Only one peer is supported.",
            others.len()
        ));
    }
    if peers.is_empty() {
        return Err(tr!("У подключения нет пира.", "This connection has no peer.").into());
    }
    let (old_key, old_lines) = match others.first() {
        Some((k, v)) => (Some((*k).clone()), (*v).clone()),
        None => (None, peers.get(&new_key).cloned().unwrap_or_default()),
    };
    let old_allow: Vec<String> = old_lines
        .iter()
        .filter(|l| l.starts_with("allow-ips"))
        .cloned()
        .collect();

    let (peer_lines, endpoint) = if let Some(src_lines) = &src_lines {
        let src_allow: Vec<String> = src_lines
            .iter()
            .filter(|l| l.starts_with("allow-ips"))
            .cloned()
            .collect();
        let mut lines: Vec<String> = src_lines
            .iter()
            .filter(|l| !l.starts_with("allow-ips"))
            .cloned()
            .collect();
        lines.extend(if old_allow.is_empty() {
            src_allow
        } else {
            old_allow
        });
        (lines, option(src_lines, "endpoint"))
    } else {
        let endpoint = peer["Endpoint"].clone();
        let mut lines: Vec<String> = old_lines
            .iter()
            .filter(|l| {
                !matches!(
                    l.split_whitespace().next(),
                    Some("endpoint" | "preshared-key")
                )
            })
            .cloned()
            .collect();
        lines.insert(0, format!("endpoint {endpoint}"));
        if let Some(psk) = peer.get("PresharedKey").filter(|p| !p.is_empty()) {
            lines.insert(1, format!("preshared-key {psk}"));
        }
        if let Some(ka) = peer.get("PersistentKeepalive").filter(|p| !p.is_empty())
            && !lines.iter().any(|l| l.starts_with("keepalive-interval"))
        {
            lines.push(format!("keepalive-interval {ka}"));
        }
        (lines, Some(endpoint))
    };

    // Маскировка — до пира: диапазон в keepalive-interval роутер принимает только после asc.
    if peers
        .get(&new_key)
        .is_some_and(|lines| option(lines, "preshared-key").is_some())
        && option(&peer_lines, "preshared-key").is_none()
    {
        return Err(tr!("На роутере у этого пира задан общий ключ, а в новом профиле нет PresharedKey. Проверьте конфигурацию перед переносом.", "This peer already has a preshared key, but the new profile lacks PresharedKey. Check the profile before switching.").into());
    }
    let (ip, mask) = ipv4_address(&iface["Address"])?;
    cmds.push(format!(
        "interface {ifname} wireguard private-key {}",
        iface["PrivateKey"]
    ));
    cmds.push(format!("interface {ifname} ip address {ip} {mask}"));
    if let Some(mtu) = iface.get("MTU").filter(|m| !m.is_empty()) {
        cmds.push(format!("interface {ifname} ip mtu {mtu}"));
    }
    cmds.push(format!("interface {ifname} wireguard asc {asc}"));
    // KeeneticOS 5.2 не создаёт пира из строки «peer <ключ> endpoint …» — только отдельной командой.
    cmds.push(format!("interface {ifname} wireguard peer {new_key}"));
    cmds.extend(
        peer_lines
            .iter()
            .map(|l| format!("interface {ifname} wireguard peer {new_key} {l}")),
    );
    if let Some(old) = &old_key {
        cmds.push(format!("interface {ifname} no wireguard peer {old}"));
    }
    // Без перезапуска роутер не начинает рукопожатие с новым сервером.
    cmds.push(format!("interface {ifname} down"));
    cmds.push(format!("interface {ifname} up"));
    cmds.push("system configuration save".into());
    let info = Info {
        psk: peer_lines.iter().any(|l| l.starts_with("preshared-key")),
        key: new_key,
        endpoint,
        asc,
        source: source.map(|(n, _)| n.to_string()),
    };
    Ok((cmds, info))
}

fn short(key: &str) -> String {
    if key.chars().count() > 8 {
        key.chars().take(6).collect::<String>() + "…"
    } else {
        key.to_string()
    }
}

static TOKEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9+/]{17,}={0,2}").unwrap());
static HEX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(0x)?([0-9a-fA-F]+)$").unwrap());

fn hide_token(caps: &Captures) -> String {
    let token = &caps[0];
    if let Some(h) = HEX_RE.captures(token) {
        let digits = &h[2];
        return format!(
            "{}{}…[hex {}]",
            h.get(1).map_or("", |m| m.as_str()),
            &digits[..8.min(digits.len())],
            digits.len()
        );
    }
    if token.len() >= 30 {
        tr!("КЛЮЧ", "KEY").into()
    } else {
        token.into()
    }
}

fn hide(s: &str) -> String {
    TOKEN_RE.replace_all(s, hide_token).into_owned()
}

/// Команда для показа: ключи обрезаны.
pub fn mask(cmd: &str) -> String {
    let mut parts: Vec<String> = cmd.split_whitespace().map(str::to_string).collect();
    for i in 0..parts.len().saturating_sub(1) {
        if SECRET_WORDS.contains(&parts[i].as_str()) {
            parts[i + 1] = parts[i + 1].chars().take(4).collect::<String>() + "…";
        }
        if parts[i] == "peer" {
            parts[i + 1] = short(&parts[i + 1]);
        }
    }
    hide(&parts.join(" "))
}

#[derive(Serialize)]
pub struct Row {
    pub label: String,
    pub old: String,
    pub new: String,
    pub changed: bool,
}

pub fn comparison(current: &Interface, iface: &Section, info: &Info) -> Result<Vec<Row>, String> {
    let (ip, mask) = ipv4_address(&iface["Address"])?;
    let opt = |s: Option<String>, dflt: &str| {
        s.filter(|v| !v.is_empty())
            .unwrap_or_else(|| dflt.to_string())
    };
    let mut rows = vec![
        (
            tr!("Сервер (адрес и порт)", "Server (address and port)"),
            opt(current.endpoint.clone(), ""),
            opt(info.endpoint.clone(), ""),
        ),
        (
            tr!("Ключ сервера", "Server key"),
            opt(current.peer_key.as_deref().map(short), ""),
            short(&info.key),
        ),
        (
            tr!("Общий ключ", "Preshared key"),
            (if current.psk {
                tr!("задан", "set")
            } else {
                tr!("нет", "none")
            })
            .into(),
            (if info.psk {
                tr!("новый", "new")
            } else {
                tr!("нет", "none")
            })
            .into(),
        ),
        (
            tr!("Частный ключ роутера", "Router private key"),
            tr!("текущий", "current").into(),
            tr!("новый", "new").into(),
        ),
        (
            tr!("IPv4-адрес", "IPv4 address"),
            opt(current.address.clone(), ""),
            to_prefix(&format!("{ip} {mask}")),
        ),
        (
            "MTU",
            opt(current.mtu.clone(), tr!("по умолчанию", "default")),
            opt(iface.get("MTU").cloned(), tr!("не меняется", "unchanged")),
        ),
        (
            tr!("Маскировка", "Obfuscation"),
            opt(
                current.asc.as_deref().map(hide),
                tr!("не задана", "not set"),
            ),
            hide(&info.asc),
        ),
    ];
    let temp;
    if let Some(src) = &info.source {
        temp = tr_fmt!("Временное подключение {src}", "Temporary connection {src}");
        rows.push((
            temp.as_str(),
            tr!("включено", "enabled").into(),
            tr!("будет выключено", "will be disabled").into(),
        ));
    }
    Ok(rows
        .into_iter()
        .map(|(label, old, new)| Row {
            changed: label == tr!("Общий ключ", "Preshared key")
                || label == tr!("Частный ключ роутера", "Router private key")
                || old != new,
            label: label.to_string(),
            old: if old.is_empty() { "—".into() } else { old },
            new: if new.is_empty() { "—".into() } else { new },
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conf::parse_conf;

    const OLD: &str = "XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX=";
    const NEW: &str = "YYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYY=";

    fn running_config() -> Vec<String> {
        format!(
            "system\n!\ninterface Wireguard0\n    description Example VPN\n    ip address 203.0.113.3 255.255.255.255\n    ip mtu 1324\n    wireguard asc 5 10 50 12 12 1 2 3 4 12 12 \"\" \"\" \"\" \"\" \"\" JJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJJ= 0 0 1 1\n    wireguard peer {OLD}\n        endpoint 192.0.2.10:51820\n        keepalive-interval 25\n        preshared-key KKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKKK=\n        allow-ips 0.0.0.0 0.0.0.0\n        connect\n    !\n    down\n!\ninterface Wireguard1\n    description \"example.conf 2\"\n    ip address 203.0.113.5 255.255.255.255\n    wireguard asc 6 10 50 12 12 1 2 3 4 12 12 \"\" \"\" \"\" \"\" \"\" LLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLL= 0 0 1 1\n    wireguard peer {NEW}\n        endpoint 198.51.100.20:51820\n        keepalive-interval 25 through 35\n        preshared-key MMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMM=\n        allow-ips 0.0.0.0 0.0.0.0\n        connect\n    !\n    down\n!\n"
        )
        .lines()
        .map(str::to_string)
        .collect()
    }

    fn conf() -> String {
        format!(
            "[Interface]\nPrivateKey = NNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNNN=\nAddress = 203.0.113.5/32\nMTU = 1324\nS3 = 12\n\n[Peer]\nPublicKey = {NEW}\nEndpoint = 198.51.100.20:51820\n"
        )
    }

    #[test]
    fn same_peer_cannot_silently_keep_an_old_psk() {
        let blocks = interface_blocks(&running_config());
        let mut c = parse_conf(&conf()).unwrap();
        c.iface.shift_remove("S3");
        for k in ASC_KEYS {
            c.iface.insert(k.to_string(), "1".into());
        }
        let err = build_commands("Wireguard1", &blocks["Wireguard1"], &c.iface, &c.peer, None)
            .err()
            .unwrap();
        assert!(err.contains("PresharedKey"));
    }

    #[test]
    fn describes_interfaces() {
        let blocks = interface_blocks(&running_config());
        assert_eq!(
            blocks.keys().collect::<Vec<_>>(),
            ["Wireguard0", "Wireguard1"]
        );
        let w1 = describe_interface("Wireguard1", &blocks["Wireguard1"]);
        assert_eq!(w1.description, "example.conf 2");
        assert_eq!(w1.address.as_deref(), Some("203.0.113.5/32"));
        assert_eq!(w1.endpoint.as_deref(), Some("198.51.100.20:51820"));
        assert!(w1.psk);
    }

    #[test]
    fn builds_commands_from_imported_connection() {
        let blocks = interface_blocks(&running_config());
        let c = parse_conf(&conf()).unwrap();
        let (cmds, info) = build_commands(
            "Wireguard0",
            &blocks["Wireguard0"],
            &c.iface,
            &c.peer,
            Some(("Wireguard1", &blocks["Wireguard1"])),
        )
        .unwrap();
        let masked: Vec<String> = cmds.iter().map(|c| mask(c)).collect();
        assert_eq!(
            masked,
            [
                "interface Wireguard1 down",
                "interface Wireguard0 wireguard private-key NNNN…",
                "interface Wireguard0 ip address 203.0.113.5 255.255.255.255",
                "interface Wireguard0 ip mtu 1324",
                "interface Wireguard0 wireguard asc 6 10 50 12 12 1 2 3 4 12 12 \"\" \"\" \"\" \"\" \"\" КЛЮЧ 0 0 1 1",
                "interface Wireguard0 wireguard peer YYYYYY…",
                "interface Wireguard0 wireguard peer YYYYYY… endpoint 198.51.100.20:51820",
                "interface Wireguard0 wireguard peer YYYYYY… keepalive-interval 25 through 35",
                "interface Wireguard0 wireguard peer YYYYYY… preshared-key MMMM…",
                "interface Wireguard0 wireguard peer YYYYYY… connect",
                "interface Wireguard0 wireguard peer YYYYYY… allow-ips 0.0.0.0 0.0.0.0",
                "interface Wireguard0 no wireguard peer XXXXXX…",
                "interface Wireguard0 down",
                "interface Wireguard0 up",
                "system configuration save",
            ]
        );
        assert_eq!(info.source.as_deref(), Some("Wireguard1"));
        let rows = comparison(
            &describe_interface("Wireguard0", &blocks["Wireguard0"]),
            &c.iface,
            &info,
        )
        .unwrap();
        assert_eq!(rows[0].old, "192.0.2.10:51820");
        assert_eq!(rows[0].new, "198.51.100.20:51820");
        assert!(
            rows.iter()
                .any(|r| r.label == "Временное подключение Wireguard1")
        );
    }

    #[test]
    fn new_awg_without_source_is_refused() {
        let blocks = interface_blocks(&running_config());
        let c = parse_conf(&conf()).unwrap();
        let err = build_commands("Wireguard0", &blocks["Wireguard0"], &c.iface, &c.peer, None)
            .err()
            .unwrap();
        assert!(err.contains("новой версии"), "{err}");
    }

    #[test]
    fn comparison_shows_real_prefix() {
        let blocks = interface_blocks(&running_config());
        let c = parse_conf(&conf().replace("203.0.113.5/32", "203.0.113.5/24")).unwrap();
        let (_, info) = build_commands(
            "Wireguard0",
            &blocks["Wireguard0"],
            &c.iface,
            &c.peer,
            Some(("Wireguard1", &blocks["Wireguard1"])),
        )
        .unwrap();
        let rows = comparison(
            &describe_interface("Wireguard0", &blocks["Wireguard0"]),
            &c.iface,
            &info,
        )
        .unwrap();
        let addr = rows.iter().find(|r| r.label == "IPv4-адрес").unwrap();
        assert_eq!(addr.new, "203.0.113.5/24");
    }

    #[test]
    fn mask_hides_long_hex() {
        assert_eq!(
            mask("asc I1 <b 0x0123456789abcdef0123>"),
            "asc I1 <b 0x01234567…[hex 20]>"
        );
    }
}
