//! Списки доменов и подсетей с iplist.opencck.org.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

const BASE: &str = "https://iplist.opencck.org/";

/// Строки списка: без пробелов по краям, пустых и комментариев, в нижнем регистре, без повторов.
pub fn parse_list(text: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    text.lines()
        .map(|l| l.trim().to_lowercase())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter(|l| seen.insert(l.clone()))
        .collect()
}

/// Строки вида «группа сервис домен» → домены по группам.
pub fn group_domains(text: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if let [group, _site, domain] = parts[..] {
            map.entry(group.to_string())
                .or_default()
                .insert(domain.to_lowercase());
        }
    }
    map
}

#[derive(Serialize)]
pub struct GroupInfo {
    pub name: String,
    pub domains: Vec<String>,
    pub subnets: usize,
}

fn get(params: &[(&str, &str)]) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(60))
        .user_agent("AKeenetic")
        .build();
    let mut req = agent.get(BASE);
    for (k, v) in params {
        req = req.query(k, v);
    }
    req.call()
        .map_err(|e| e.to_string())
        .and_then(|r| r.into_string().map_err(|e| e.to_string()))
        .map_err(|e| {
            tr_fmt!(
                "Не удалось получить списки с iplist.opencck.org: {e}. Роутер не изменён.",
                "Could not get lists from iplist.opencck.org: {e}. No changes were made."
            )
        })
}

fn with_groups<'a>(base: &[(&'a str, &'a str)], groups: &'a [String]) -> Vec<(&'a str, &'a str)> {
    let mut params = base.to_vec();
    params.extend(groups.iter().map(|g| ("group", g.as_str())));
    params
}

/// Все группы iplist: домены и число подсетей каждой.
pub fn catalog() -> Result<Vec<GroupInfo>, String> {
    let text = get(&[
        ("format", "custom"),
        ("data", "domains"),
        ("wildcard", "1"),
        ("template", "{group} {site} {data}"),
    ])?;
    let domains = group_domains(&text);
    let names: Vec<String> = domains.keys().cloned().collect();
    let counts: Vec<Result<usize, String>> = std::thread::scope(|s| {
        let handles: Vec<_> = names
            .iter()
            .map(|g| {
                s.spawn(crate::locale::inherit(move || {
                    get(&[("format", "text"), ("data", "cidr4"), ("group", g)])
                        .map(|t| parse_list(&t).len())
                }))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err(tr!("сбой загрузки", "download failed").into()))
            })
            .collect()
    });
    names
        .into_iter()
        .zip(counts)
        .map(|(name, count)| {
            Ok(GroupInfo {
                domains: domains[&name].iter().cloned().collect(),
                subnets: count?,
                name,
            })
        })
        .collect()
}

pub struct Feed {
    pub domains: Vec<String>,
    pub subnets: Vec<String>,
    pub skipped: Vec<String>,
}

/// Домены и подсети выбранных групп (сервер сам объединяет пересекающиеся подсети).
pub fn selection(groups: &[String]) -> Result<Feed, String> {
    if groups.is_empty() {
        return Err(tr!(
            "Выберите хотя бы одну группу.",
            "Select at least one group."
        )
        .into());
    }
    let domains = get(&with_groups(
        &[("format", "wildcard"), ("data", "domains")],
        groups,
    ))?;
    let subnets = get(&with_groups(
        &[("format", "text"), ("data", "cidr4")],
        groups,
    ))?;
    validated_selection(&domains, &subnets)
}

fn validated_selection(domains: &str, subnets: &str) -> Result<Feed, String> {
    let (domains, skipped): (Vec<_>, Vec<_>) = parse_list(domains)
        .into_iter()
        .partition(|d| crate::my::is_domain(d.strip_prefix("*.").unwrap_or(d)));
    let subnets = parse_list(subnets);
    if domains.is_empty()
        || subnets.is_empty()
        || subnets
            .iter()
            .any(|n| crate::routing::Net::parse(n).is_none_or(|v| v.len == 0))
    {
        return Err(tr!(
            "iplist вернул пустой или некорректный список. Обновление остановлено.",
            "iplist returned an empty or invalid list. Update stopped."
        )
        .into());
    }
    Ok(Feed {
        domains,
        subnets,
        skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_feed_keeps_valid_domains() {
        let feed = validated_selection("a.example\nsnapchat-com", "192.0.2.0/24").unwrap();
        assert_eq!(feed.domains, ["a.example"]);
        assert_eq!(feed.skipped, ["snapchat-com"]);
    }

    #[test]
    fn invalid_feed_cannot_be_used_for_deletions() {
        for (d, n) in [
            ("", "192.0.2.0/24"),
            ("a.example", ""),
            ("a.example", "192.0.2.0/24\nbad"),
            ("bad input", "192.0.2.0/24"),
            ("a.example", "0.0.0.0/0"),
        ] {
            assert!(validated_selection(d, n).is_err());
        }
        assert!(validated_selection("a.example", "192.0.2.0/24").is_ok());
    }

    #[test]
    fn parse_list_trims_dedupes_lowercases() {
        assert_eq!(
            parse_list(" YouTube.com\n\n#x\nyoutube.com\nggpht.com "),
            ["youtube.com", "ggpht.com"]
        );
    }

    #[test]
    fn parse_custom_groups() {
        let g = group_domains(
            "ai chatgpt.com openai.com\nai chatgpt.com ChatGPT.com\nyoutube youtube.com youtube.com\nbroken line\n",
        );
        assert_eq!(
            g["ai"].iter().collect::<Vec<_>>(),
            ["chatgpt.com", "openai.com"]
        );
        assert_eq!(g["youtube"].len(), 1);
        assert_eq!(g.len(), 2);
    }

    /// Настоящий iplist: cargo test live_iplist -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_iplist() {
        let cat = catalog().unwrap();
        println!(
            "groups {} subnets(ai) {}",
            cat.len(),
            cat.iter().find(|g| g.name == "ai").unwrap().subnets
        );
        let Feed {
            domains: d,
            subnets: s,
            ..
        } = selection(&["discord".into(), "torrent".into()]).unwrap();
        println!("discord+torrent: {} domains, {} subnets", d.len(), s.len());
        assert!(cat.len() >= 15 && !d.is_empty() && !s.is_empty());
    }
}
