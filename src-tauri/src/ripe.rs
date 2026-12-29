//! Сети компании по названию — из публичного реестра RIPE (stat.ripe.net).

use crate::routing::{Net, collapse};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Serialize, Debug)]
pub struct Org {
    pub asn: u32,
    pub holder: String,
    pub prefixes: Vec<String>,
}

/// Автономные системы (сети организаций) из ответа searchcomplete.
pub fn parse_search(v: &Value) -> Vec<(u32, String)> {
    v["data"]["categories"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["category"] == "ASNs")
        .flat_map(|c| c["suggestions"].as_array().cloned().unwrap_or_default())
        .filter_map(|s| {
            let asn = s["value"].as_str()?.strip_prefix("AS")?.parse().ok()?;
            Some((asn, s["description"].as_str().unwrap_or("").to_string()))
        })
        .collect()
}

/// IPv4-подсети из ответа announced-prefixes, склеенные.
pub fn parse_prefixes(v: &Value) -> Vec<Net> {
    collapse(
        v["data"]["prefixes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["prefix"].as_str())
            .filter(|p| !p.contains(':'))
            .filter_map(Net::parse)
            .collect(),
    )
}

fn get(url: &str, params: &[(&str, &str)]) -> Result<Value, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .user_agent("AKeenetic")
        .build();
    let mut req = agent.get(url);
    for (k, v) in params {
        req = req.query(k, v);
    }
    req.call()
        .map_err(|e| e.to_string())
        .and_then(|r| r.into_string().map_err(|e| e.to_string()))
        .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
        .map_err(|e| {
            tr_fmt!(
                "Не удалось связаться с реестром RIPE: {e}. Роутер не изменён.",
                "Could not reach RIPE: {e}. No changes were made."
            )
        })
}

/// Организации по названию и их подсети.
pub fn search(name: &str) -> Result<Vec<Org>, String> {
    let name = name.trim();
    if name.len() < 2 {
        return Err(tr!(
            "Введите хотя бы две буквы названия.",
            "Enter at least two letters."
        )
        .into());
    }
    let found = get(
        "https://stat.ripe.net/data/searchcomplete/data.json",
        &[("resource", name)],
    )?;
    let asns: Vec<(u32, String)> = parse_search(&found).into_iter().take(8).collect();
    let results: Vec<Result<Vec<Net>, String>> = std::thread::scope(|s| {
        let handles: Vec<_> = asns
            .iter()
            .map(|(asn, _)| {
                let res = format!("AS{asn}");
                s.spawn(crate::locale::inherit(move || {
                    get(
                        "https://stat.ripe.net/data/announced-prefixes/data.json",
                        &[("resource", &res)],
                    )
                    .map(|v| parse_prefixes(&v))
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
    asns.into_iter()
        .zip(results)
        .map(|((asn, holder), nets)| {
            Ok(Org {
                asn,
                holder,
                prefixes: nets?.iter().map(|n| n.to_string()).collect(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_search_asns() {
        let v = json!({"data": {"categories": [
            {"category": "ASNs", "suggestions": [{"value": "AS49945", "description": "Alif-as OJSC Alif Bank"}, {"value": "bad"}]},
            {"category": "Domains", "suggestions": [{"value": "alif.tj"}]}
        ]}});
        assert_eq!(
            parse_search(&v),
            [(49945, "Alif-as OJSC Alif Bank".to_string())]
        );
    }

    #[test]
    fn parse_prefixes_ipv4_only_collapsed() {
        let v = json!({"data": {"prefixes": [{"prefix": "193.33.130.0/24"}, {"prefix": "193.33.131.0/24"}, {"prefix": "2a00::/32"}]}});
        assert_eq!(
            parse_prefixes(&v)
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>(),
            ["193.33.130.0/23"]
        );
    }

    /// cargo test live_alif -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_alif() {
        let orgs = search("alif").unwrap();
        let alif = orgs.iter().find(|o| o.asn == 49945).unwrap();
        println!("{orgs:?}");
        assert_eq!(alif.prefixes, ["193.33.130.0/23", "193.33.136.0/24"]);
    }
}
