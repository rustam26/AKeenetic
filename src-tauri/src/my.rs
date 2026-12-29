//! «Мои добавления»: адреса, подсети, домены и сети компаний, которые пользователь сам пустил через VPN.
//! Хранятся на компьютере (`my.json`), чтобы «Маршрутизация» их не удаляла.

use crate::routing::{Current, MY_LIST, Net};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum RuleKind {
    #[default]
    Ip,
    Subnet,
    Domain,
    Company,
    Service,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub kind: RuleKind,
    /// Подсети в виде «a.b.c.d/len»; у "domain" — домены.
    pub values: Vec<String>,
    pub interface: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asn: Option<u32>,
    /// Домены готового сервиса ("service").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domains: Vec<String>,
    /// Какой готовый сервис ("service").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
}

/// Готовый сервис: все его подсети и домены одной записью.
#[derive(Serialize, Clone, Debug)]
pub struct Preset {
    pub id: String,
    pub title: String,
    pub description: String,
    pub subnets: Vec<String>,
    pub domains: Vec<String>,
}

pub fn presets() -> Vec<Preset> {
    let v = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    vec![Preset {
        id: "alif".into(),
        title: tr!("Алиф Банк (Таджикистан)", "Alif Bank (Tajikistan)").into(),
        description: tr!("Приложение и сайт банка: сеть банка, облако с картами и счетами (api.mobi.alif.cloud), Alif Shop.", "Bank network, card and account services (api.mobi.alif.cloud), and Alif Shop.").into(),
        subnets: v(&["193.33.130.0/23", "193.33.136.0/24", "193.33.137.0/24"]),
        domains: v(&["alif.tj", "alifbank.tj", "alif.mobi", "alifpay.tj", "alif.cloud", "alifshop.tj"]),
    }, Preset {
        id: "openai".into(),
        title: tr!("ChatGPT и Codex", "ChatGPT and Codex").into(),
        description: tr!("Чат, вход в аккаунт, файлы и API OpenAI. Для маршрутизации по доменам устройство должно использовать DNS роутера.", "Chat, sign-in, files and the OpenAI API. Domain routing requires the router’s DNS.").into(),
        subnets: vec![],
        domains: v(&["chatgpt.com", "openai.com", "oaistatic.com", "oaiusercontent.com",
                     "oaistatsig.com", "cdn.openaimerge.com", "challenges.cloudflare.com"]),
    }]
}

/// Подсети записи (у домена — нет).
fn item_routes(item: &Item) -> Vec<Net> {
    if item.kind == RuleKind::Domain {
        vec![]
    } else {
        item.values.iter().filter_map(|v| Net::parse(v)).collect()
    }
}

/// Домены записи: у "domain" — сами значения, у готового сервиса — его домены.
fn item_domains(item: &Item) -> Vec<String> {
    if item.kind == RuleKind::Domain {
        item.values.clone()
    } else {
        item.domains.clone()
    }
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Store {
    pub items: Vec<Item>,
}

pub fn path() -> PathBuf {
    dirs::data_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default()
        .join("AKeenetic")
        .join("my.json")
}

pub fn load_from(path: &Path) -> Result<Store, String> {
    let data = match std::fs::read(path) {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Store::default()),
        Err(e) => {
            return Err(tr_fmt!(
                "Не удалось прочитать правила: {e}",
                "Could not read rules: {e}"
            ));
        }
    };
    let store: Store = serde_json::from_slice(&data).map_err(|e| {
        tr_fmt!(
            "Повреждён файл правил {}: {e}",
            "Invalid rules file {}: {e}",
            path.display()
        )
    })?;
    for item in &store.items {
        validate_item(item)?;
    }
    Ok(store)
}

pub fn save_to(path: &Path, store: &Store) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        crate::backup::ensure_backup_dir(dir)?;
    }
    let data = serde_json::to_vec_pretty(store).map_err(|e| e.to_string())?;
    crate::backup::write_private(path, &data).map_err(|e| {
        tr_fmt!(
            "Не удалось сохранить правила на Mac: {e}. Проверьте состояние роутера.",
            "Could not save rules on this Mac: {e}. Check the router settings."
        )
    })
}

pub fn is_domain(s: &str) -> bool {
    let labels: Vec<&str> = s.split('.').collect();
    s.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.len() <= 63
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        && labels
            .last()
            .is_some_and(|t| t.len() >= 2 && t.chars().all(|c| c.is_ascii_alphabetic()))
}

/// Что ввёл пользователь: ("ip" | "subnet" | "domain", значение).
pub fn parse_input(text: &str) -> Result<(RuleKind, String), String> {
    let t = text.trim();
    let bad = || {
        tr_fmt!(
            "Не понимаю «{t}». Введите IP-адрес (1.2.3.4), подсеть (1.2.3.0/24) или домен (site.com).",
            "Invalid input “{t}”. Enter an IP address (1.2.3.4), subnet (1.2.3.0/24) or domain (site.com)."
        )
    };
    if t.is_empty() {
        return Err(tr!(
            "Введите IP-адрес, подсеть или домен.",
            "Enter an IP address, subnet or domain."
        )
        .into());
    }
    if !t.contains("://")
        && let Some(net) = Net::parse(t)
    {
        return Ok(if t.contains('/') {
            (RuleKind::Subnet, net.to_string())
        } else {
            (RuleKind::Ip, net.to_string())
        });
    }
    // Ссылка или домен: схема, путь и порт отбрасываются.
    let host = t
        .split("://")
        .last()
        .unwrap_or(t)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host = host
        .rsplit('@')
        .next()
        .unwrap_or(host)
        .split(':')
        .next()
        .unwrap_or("")
        .trim_start_matches("*.")
        .to_lowercase();
    if Net::parse(&host).is_some() {
        return Ok((RuleKind::Ip, Net::parse(&host).unwrap().to_string()));
    }
    if is_domain(&host) {
        Ok((RuleKind::Domain, host))
    } else {
        Err(bad())
    }
}

fn mine<'a>(store: &'a Store, ifname: &'a str) -> impl Iterator<Item = &'a Item> {
    store.items.iter().filter(move |i| i.interface == ifname)
}

pub fn routes_of(store: &Store, ifname: &str) -> BTreeSet<Net> {
    mine(store, ifname).flat_map(item_routes).collect()
}

pub fn domains_of(store: &Store, ifname: &str) -> BTreeSet<String> {
    mine(store, ifname).flat_map(item_domains).collect()
}

/// Команды, которые добавят запись на роутер (без сохранения настроек).
pub fn commands_add(cur: &Current, ifname: &str, item: &Item) -> Result<Vec<String>, String> {
    Ok(checked_addition(cur, ifname, item)?.commands)
}

#[derive(Serialize)]
pub struct RepairPlan {
    pub commands: Vec<String>,
    pub bind_domains: usize,
    pub existing_domains: Vec<String>,
    pub missing_domains: Vec<String>,
    pub missing_routes: Vec<String>,
}

fn validate_item(item: &Item) -> Result<(), String> {
    let domains = item_domains(item);
    let routes = item_routes(item);
    if domains.iter().any(|d| !is_domain(d))
        || (domains.is_empty() && routes.is_empty())
        || (item.kind != RuleKind::Domain && routes.len() != item.values.len())
    {
        return Err(tr!(
            "Неверные адреса в сохранённом правиле. Проверьте список на Mac.",
            "Invalid addresses in the saved rule. Check the rules on this Mac."
        )
        .into());
    }
    Ok(())
}

pub fn repair_plan(cur: &Current, item: &Item) -> Result<RepairPlan, String> {
    checked_addition(cur, &item.interface, item)
}

fn checked_addition(cur: &Current, ifname: &str, item: &Item) -> Result<RepairPlan, String> {
    validate_item(item)?;
    let domains = item_domains(item);
    if !domains.is_empty() {
        cur.check_my_binding()?;
    }
    let plan = addition_plan(cur, ifname, item_routes(item), domains);
    if !plan.missing_domains.is_empty()
        && cur
            .lists
            .get(MY_LIST)
            .unwrap_or(&cur.unbound_my_domains)
            .len()
            + plan.missing_domains.len()
            > crate::routing::LIST_LIMIT
    {
        return Err(tr!(
            "Список моих правил превысит лимит в 300 доменов.",
            "My Rules would exceed the limit of 300 domains."
        )
        .into());
    }
    Ok(plan)
}

fn addition_plan(
    cur: &Current,
    ifname: &str,
    routes: Vec<Net>,
    domains: Vec<String>,
) -> RepairPlan {
    let bound = cur.lists.get(MY_LIST);
    let present = bound.unwrap_or(&cur.unbound_my_domains);
    let mut commands = Vec::new();
    let mut missing_routes = Vec::new();
    for net in routes.into_iter().filter(|n| !cur.routes.contains(n)) {
        missing_routes.push(net.to_string());
        commands.push(format!("ip route {} {ifname} auto", net.cli()));
    }
    let mut missing_domains = Vec::new();
    let mut existing_domains = Vec::new();
    let mut bind_domains = 0;
    if !domains.is_empty() {
        if !cur.groups.contains(MY_LIST) {
            commands.push(format!("object-group fqdn {MY_LIST}"));
        }
        for d in domains.into_iter().filter(|d| !present.contains(d)) {
            commands.push(format!("object-group fqdn {MY_LIST} include {d}"));
            missing_domains.push(d);
        }
        if bound.is_none() {
            existing_domains.extend(present.iter().cloned());
            bind_domains = existing_domains.len() + missing_domains.len();
            commands.push(format!(
                "dns-proxy route object-group {MY_LIST} {ifname} auto"
            ));
        }
    }
    RepairPlan {
        commands,
        bind_domains,
        existing_domains,
        missing_domains,
        missing_routes,
    }
}

/// Команды, которые уберут запись с роутера; `after` — список уже без неё.
pub fn commands_remove(
    cur: &Current,
    after: &Store,
    ifname: &str,
    item: &Item,
) -> Result<Vec<String>, String> {
    if !item_domains(item).is_empty() {
        cur.check_my_binding()?;
    }
    let mut cmds = Vec::new();
    let left_routes = routes_of(after, ifname);
    for net in item_routes(item)
        .into_iter()
        .filter(|n| !left_routes.contains(n) && cur.routes.contains(n))
    {
        cmds.push(format!("no ip route {} {ifname}", net.cli()));
    }
    let domains = item_domains(item);
    if !domains.is_empty() {
        let left = domains_of(after, ifname);
        if left.is_empty() && cur.groups.contains(MY_LIST) {
            if cur.lists.contains_key(MY_LIST) {
                cmds.push(format!(
                    "dns-proxy no route object-group {MY_LIST} {ifname}"
                ));
            }
            cmds.push(format!("no object-group fqdn {MY_LIST}"));
        } else if let Some(have) = cur.lists.get(MY_LIST) {
            for d in domains
                .iter()
                .filter(|d| !left.contains(*d) && have.contains(*d))
            {
                cmds.push(format!("object-group fqdn {MY_LIST} no include {d}"));
            }
        }
    }
    Ok(cmds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn item(kind: &str, values: &[&str]) -> Item {
        Item {
            id: values.join(","),
            label: values.join(", "),
            kind: serde_json::from_value(serde_json::json!(kind)).unwrap(),
            values: values.iter().map(|v| v.to_string()).collect(),
            interface: "Wireguard0".into(),
            ..Default::default()
        }
    }

    #[test]
    fn persisted_rule_types_are_checked() {
        let mut value = serde_json::to_value(item("ip", &["192.0.2.1/32"])).unwrap();
        assert_eq!(value["kind"], "ip");
        assert!(serde_json::from_value::<Item>(value.clone()).is_ok());
        value["kind"] = serde_json::json!("typo");
        assert!(serde_json::from_value::<Item>(value).is_err());
    }

    #[test]
    fn damaged_store_must_stop_sync() {
        let path = std::env::temp_dir().join(format!("ak-broken-{}.json", std::process::id()));
        std::fs::write(&path, "{").unwrap();
        let result = load_from(&path);
        std::fs::remove_file(path).unwrap();
        assert!(result.is_err());
    }
    #[test]
    fn common_list_cannot_be_added_or_removed() {
        let cur = crate::routing::current(
            &[
                "object-group fqdn akeenetic-my",
                "    include shared.example",
                "!",
                "dns-proxy",
                "    route object-group akeenetic-my Wireguard1 auto",
                "!",
            ]
            .map(String::from),
            "Wireguard0",
        );
        let entry = item("domain", &["test.example"]);
        assert!(commands_add(&cur, "Wireguard0", &entry).is_err());
        assert!(commands_remove(&cur, &Store::default(), "Wireguard0", &entry).is_err());
    }

    #[test]
    fn parse_input_kinds() {
        let p = |t: &str| parse_input(t).map(|(k, v)| format!("{k:?} {v}").to_lowercase());
        assert_eq!(p("1.2.3.4").unwrap(), "ip 1.2.3.4/32");
        assert_eq!(p(" 10.0.0.5/24 ").unwrap(), "subnet 10.0.0.0/24");
        assert_eq!(p("https://Alif.TJ/login?x=1").unwrap(), "domain alif.tj");
        assert_eq!(p("alif.tj/login").unwrap(), "domain alif.tj");
        assert_eq!(p("*.alifbank.tj").unwrap(), "domain alifbank.tj");
        assert!(p("abc").unwrap_err().contains("Не понимаю"));
        assert!(p("999.1.1.1").is_err());
        assert!(p("").is_err());
    }

    #[test]
    fn add_first_domain_creates_list() {
        let cmds = commands_add(
            &Current::default(),
            "Wireguard0",
            &item("domain", &["alif.tj"]),
        )
        .unwrap();
        assert_eq!(
            cmds,
            [
                "object-group fqdn akeenetic-my",
                "object-group fqdn akeenetic-my include alif.tj",
                "dns-proxy route object-group akeenetic-my Wireguard0 auto"
            ]
        );
    }

    #[test]
    fn add_route_skips_existing() {
        let mut cur = Current::default();
        cur.routes.insert(Net::parse("193.33.136.0/24").unwrap());
        let cmds = commands_add(
            &cur,
            "Wireguard0",
            &item("company", &["193.33.130.0/23", "193.33.136.0/24"]),
        )
        .unwrap();
        assert_eq!(
            cmds,
            ["ip route 193.33.130.0 255.255.254.0 Wireguard0 auto"]
        );
    }

    #[test]
    fn remove_last_domain_deletes_list() {
        let mut cur = Current::default();
        cur.groups.insert(MY_LIST.into());
        cur.lists =
            BTreeMap::from([(MY_LIST.to_string(), BTreeSet::from(["alif.tj".to_string()]))]);
        let cmds = commands_remove(
            &cur,
            &Store::default(),
            "Wireguard0",
            &item("domain", &["alif.tj"]),
        )
        .unwrap();
        assert_eq!(
            cmds,
            [
                "dns-proxy no route object-group akeenetic-my Wireguard0",
                "no object-group fqdn akeenetic-my"
            ]
        );
    }

    #[test]
    fn remove_keeps_route_shared_with_other_item() {
        let mut cur = Current::default();
        cur.routes.insert(Net::parse("193.33.130.0/23").unwrap());
        cur.routes.insert(Net::parse("193.33.136.0/24").unwrap());
        let after = Store {
            items: vec![item("subnet", &["193.33.136.0/24"])],
        };
        let cmds = commands_remove(
            &cur,
            &after,
            "Wireguard0",
            &item("company", &["193.33.130.0/23", "193.33.136.0/24"]),
        )
        .unwrap();
        assert_eq!(cmds, ["no ip route 193.33.130.0 255.255.254.0 Wireguard0"]);
    }

    fn alif() -> Item {
        let p = presets().into_iter().find(|p| p.id == "alif").unwrap();
        Item {
            kind: RuleKind::Service,
            label: p.title.clone(),
            values: p.subnets.clone(),
            domains: p.domains.clone(),
            preset: Some(p.id),
            interface: "Wireguard0".into(),
            ..Default::default()
        }
    }

    #[test]
    fn check_detects_missing_parts_conflicts_and_complete_rule() {
        let mut config = [
            "object-group fqdn akeenetic-my",
            "    include chatgpt.com",
            "!",
            "dns-proxy",
        ]
        .map(String::from)
        .to_vec();
        let mut rule = item("service", &["192.0.2.0/24"]);
        rule.domains = vec!["chatgpt.com".into(), "openai.com".into()];
        let check = |lines: &[String]| {
            repair_plan(&crate::routing::current(lines, "Wireguard0"), &rule).unwrap()
        };
        let plan = check(&config);
        assert_eq!(plan.bind_domains, 2);
        assert_eq!(plan.commands.len(), 3);
        config.push("    route object-group akeenetic-my Wireguard1 auto".into());
        assert!(repair_plan(&crate::routing::current(&config, "Wireguard0"), &rule).is_err());
        config.pop();
        config.insert(2, "    include openai.com".into());
        config.extend(
            [
                "    route object-group akeenetic-my Wireguard0 auto",
                "!",
                "ip route 192.0.2.0 255.255.255.0 Wireguard0 auto",
            ]
            .map(String::from),
        );
        assert!(check(&config).commands.is_empty());
        assert!(repair_plan(&Current::default(), &item("domain", &["bad input"])).is_err());
    }

    #[test]
    fn existing_unbound_domains_only_need_binding() {
        let lines = [
            "object-group fqdn akeenetic-my",
            "    include chatgpt.com",
            "    include other.example",
            "!",
        ];
        let rule = item("domain", &["chatgpt.com"]);
        let cur = crate::routing::current(&lines.map(String::from), "Wireguard0");
        assert_eq!(
            commands_add(&cur, "Wireguard0", &rule).unwrap(),
            ["dns-proxy route object-group akeenetic-my Wireguard0 auto"]
        );
    }

    #[test]
    fn openai_uses_domain_routing_only() {
        let p = presets().into_iter().find(|p| p.id == "openai").unwrap();
        let service = Item {
            kind: RuleKind::Service,
            values: p.subnets,
            domains: p.domains,
            ..Default::default()
        };
        let cmds = commands_add(&Current::default(), "Wireguard0", &service).unwrap();
        for domain in [
            "chatgpt.com",
            "openai.com",
            "oaistatic.com",
            "oaiusercontent.com",
        ] {
            assert!(
                cmds.iter()
                    .any(|c| c.ends_with(&format!(" include {domain}"))),
                "{cmds:?}"
            );
        }
        assert!(!cmds.iter().any(|c| c.starts_with("ip route ")));
        assert!(
            cmds.contains(&"dns-proxy route object-group akeenetic-my Wireguard0 auto".to_string())
        );
    }

    #[test]
    fn preset_alif_has_cloud_api() {
        let a = alif();
        assert!(a.values.contains(&"193.33.137.0/24".to_string()));
        assert!(a.domains.contains(&"alif.cloud".to_string()));
    }

    #[test]
    fn service_add_routes_and_domains() {
        let cmds = commands_add(&Current::default(), "Wireguard0", &alif()).unwrap();
        assert_eq!(
            cmds.iter().filter(|c| c.starts_with("ip route ")).count(),
            3
        );
        assert_eq!(cmds.iter().filter(|c| c.contains(" include ")).count(), 6);
        assert!(
            cmds.contains(&"dns-proxy route object-group akeenetic-my Wireguard0 auto".to_string())
        );
        assert_eq!(
            domains_of(
                &Store {
                    items: vec![alif()]
                },
                "Wireguard0"
            )
            .len(),
            6
        );
        assert_eq!(
            routes_of(
                &Store {
                    items: vec![alif()]
                },
                "Wireguard0"
            )
            .len(),
            3
        );
    }

    #[test]
    fn service_remove_keeps_shared_domain() {
        let a = alif();
        let mut cur = Current::default();
        cur.groups.insert(MY_LIST.into());
        cur.lists = BTreeMap::from([(MY_LIST.to_string(), a.domains.iter().cloned().collect())]);
        cur.routes = a.values.iter().filter_map(|v| Net::parse(v)).collect();
        let after = Store {
            items: vec![item("domain", &["alif.tj"])],
        };
        let cmds = commands_remove(&cur, &after, "Wireguard0", &a).unwrap();
        assert!(!cmds.iter().any(|c| c.ends_with(" alif.tj")), "{cmds:?}");
        assert_eq!(
            cmds.iter().filter(|c| c.contains(" no include ")).count(),
            5
        );
        assert_eq!(
            cmds.iter()
                .filter(|c| c.starts_with("no ip route "))
                .count(),
            3
        );
    }

    #[test]
    fn store_roundtrip_private_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("akeenetic-my-{}", std::process::id()));
        let path = dir.join("my.json");
        let store = Store {
            items: vec![item("domain", &["alif.tj"])],
        };
        save_to(&path, &store).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(load_from(&path).unwrap().items, store.items);
        assert!(load_from(&dir.join("нет.json")).unwrap().items.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
