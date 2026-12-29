//! Конфиг AmneziaWG: текст в «оригинальном формате» или ключ vpn:// из приложения AmneziaVPN.

use base64::Engine;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use indexmap::IndexMap;
use std::io::Read;
use std::net::Ipv4Addr;

pub const ASC_KEYS: [&str; 9] = ["Jc", "Jmin", "Jmax", "S1", "S2", "H1", "H2", "H3", "H4"];
pub const NEW_AWG_KEYS: [&str; 7] = ["S3", "S4", "I1", "I2", "I3", "I4", "I5"];

pub type Section = IndexMap<String, String>;

pub struct Conf {
    pub iface: Section,
    pub peer: Section,
    /// Конфиг пришёл ключом vpn:// («для приложения AmneziaVPN»), а не в оригинальном формате.
    pub from_app: bool,
    /// Текст в оригинальном формате AmneziaWG (для vpn:// — раскодированный).
    pub native: String,
}

const URL_SAFE_ANY_PAD: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::URL_SAFE,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

pub fn is_app_key(text: &str) -> bool {
    text.trim().starts_with("vpn://")
}

pub fn decode_vpn_key(text: &str) -> Result<String, String> {
    let bad = || {
        tr!(
            "Не получилось раскодировать ключ vpn://. Проверьте, что он скопирован целиком.",
            "Could not decode the vpn:// key. Check that you copied it in full."
        )
        .to_string()
    };
    let s = text.trim().trim_start_matches("vpn://");
    let raw = URL_SAFE_ANY_PAD
        .decode(s.trim_end_matches('='))
        .map_err(|_| bad())?;
    if raw.len() < 4 {
        return Err(bad());
    }
    let mut json = String::new();
    flate2::read::ZlibDecoder::new(&raw[4..])
        .read_to_string(&mut json)
        .map_err(|_| bad())?;
    let data: serde_json::Value = serde_json::from_str(&json).map_err(|_| bad())?;
    for container in data["containers"].as_array().into_iter().flatten() {
        for v in container.as_object().into_iter().flat_map(|o| o.values()) {
            if let Some(last) = v.get("last_config").and_then(|l| l.as_str()) {
                return Ok(serde_json::from_str::<serde_json::Value>(last)
                    .ok()
                    .and_then(|j| j.get("config").and_then(|c| c.as_str()).map(str::to_string))
                    .unwrap_or_else(|| last.to_string()));
            }
        }
    }
    Err(tr!(
        "В ключе vpn:// нет конфигурации AmneziaWG.",
        "No AmneziaWG configuration found in the vpn:// key."
    )
    .into())
}

pub fn parse_conf(text: &str) -> Result<Conf, String> {
    let from_app = is_app_key(text);
    let native = if from_app {
        decode_vpn_key(text)?
    } else {
        text.to_string()
    };
    let mut sections: IndexMap<String, Section> = IndexMap::new();
    let mut current: Option<String> = None;
    for raw in native.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let name = line[1..line.len() - 1].trim().to_lowercase();
            if sections.contains_key(&name) {
                return Err(tr_fmt!(
                    "Повторная секция [{name}]. Нужен один интерфейс и один пир.",
                    "Duplicate section [{name}]. The profile must have one interface and one peer."
                ));
            }
            sections.insert(name.clone(), Section::new());
            current = Some(name);
        } else if let (Some(name), Some((k, v))) = (&current, line.split_once('=')) {
            sections[name].insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    let iface = sections.get("interface").cloned().unwrap_or_default();
    let peer = sections.get("peer").cloned().unwrap_or_default();

    let mut missing: Vec<&str> = ["PrivateKey", "Address"]
        .into_iter()
        .filter(|k| iface.get(*k).is_none_or(String::is_empty))
        .collect();
    missing.extend(
        ["PublicKey", "Endpoint"]
            .into_iter()
            .filter(|k| peer.get(*k).is_none_or(String::is_empty)),
    );
    if !missing.is_empty() {
        return Err(tr_fmt!(
            "В конфиге не хватает строк: {}. Нужен файл в «оригинальном формате AmneziaWG».",
            "Missing fields: {}. Export a profile in the original AmneziaWG format.",
            missing.join(", ")
        ));
    }
    Ok(Conf {
        iface,
        peer,
        from_app,
        native,
    })
}

pub fn is_new_awg(iface: &Section) -> bool {
    NEW_AWG_KEYS
        .iter()
        .any(|k| iface.get(*k).is_some_and(|v| !v.is_empty()))
}

/// Первый IPv4 из поля Address: (адрес, маска).
pub fn ipv4_address(field: &str) -> Result<(String, String), String> {
    for part in field.split(',').map(str::trim) {
        if part.contains(':') {
            continue;
        }
        let (ip, prefix) = part.split_once('/').unwrap_or((part, "32"));
        let bad = || {
            tr_fmt!(
                "Не понимаю адрес в строке Address: {part}",
                "Invalid Address entry: {part}"
            )
        };
        let ip: Ipv4Addr = ip.trim().parse().map_err(|_| bad())?;
        let prefix: u32 = prefix
            .trim()
            .parse()
            .ok()
            .filter(|p| *p <= 32)
            .ok_or_else(bad)?;
        let mask = if prefix == 0 {
            0
        } else {
            u32::MAX << (32 - prefix)
        };
        return Ok((ip.to_string(), Ipv4Addr::from(mask).to_string()));
    }
    Err(tr_fmt!(
        "В Address нет IPv4-адреса: {field}",
        "No IPv4 address in Address: {field}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    pub fn make_vpn_key(config: &str) -> String {
        let last = serde_json::json!({ "config": config }).to_string();
        let data = serde_json::json!({ "containers": [{ "container": "amnezia-awg", "awg": { "last_config": last } }] });
        let json = data.to_string();
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(json.as_bytes()).unwrap();
        let mut raw = (json.len() as u32).to_be_bytes().to_vec();
        raw.extend(enc.finish().unwrap());
        format!(
            "vpn://{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw)
        )
    }

    const CONF: &str = "[Interface]\nPrivateKey = AAAA\nAddress = 10.8.1.5/32, fd00::5/128\nS3 = 12 # comment\n\n[Peer]\nPublicKey = BBBB\nEndpoint = 1.2.3.4:5\n";

    #[test]
    fn reject_ambiguous_config() {
        assert!(parse_conf(&format!("{CONF}\n[Peer]\nPublicKey = other")).is_err());
    }
    #[test]
    fn reject_blank_secret() {
        assert!(parse_conf(&CONF.replace("AAAA", "")).is_err());
    }

    #[test]
    fn parses_native() {
        let c = parse_conf(CONF).unwrap();
        assert!(!c.from_app);
        assert_eq!(c.iface["S3"], "12");
        assert!(is_new_awg(&c.iface));
        assert_eq!(
            ipv4_address(&c.iface["Address"]).unwrap(),
            ("10.8.1.5".into(), "255.255.255.255".into())
        );
    }

    #[test]
    fn parses_app_key() {
        let c = parse_conf(&make_vpn_key(CONF)).unwrap();
        assert!(c.from_app);
        assert_eq!(c.native, CONF);
        assert_eq!(c.peer["Endpoint"], "1.2.3.4:5");
    }

    #[test]
    fn reports_missing_private_key() {
        let err =
            parse_conf("[Interface]\nAddress = 10.0.0.2/32\n[Peer]\nPublicKey = B\nEndpoint = x:1")
                .err()
                .unwrap();
        assert!(err.contains("PrivateKey"), "{err}");
    }

    #[test]
    fn rejects_broken_key() {
        assert!(decode_vpn_key("vpn://abc").is_err());
    }

    #[test]
    fn masks_from_prefix() {
        assert_eq!(ipv4_address("10.0.0.7/24").unwrap().1, "255.255.255.0");
        assert!(ipv4_address("fd00::1/64").is_err());
    }
}
