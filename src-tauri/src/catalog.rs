use crate::backup;
use serde_json::{Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::{
    my::{Preset, is_domain},
    routing::{LIST_LIMIT, Net},
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const MAX_BYTES: usize = 512 * 1024;

#[derive(Deserialize)]
#[serde(untagged)]
enum Label {
    Simple(String),
    Localized { en: String, ru: String },
}

impl Label {
    fn localized(self) -> Result<String, String> {
        let value = match self {
            Self::Simple(v) => v,
            Self::Localized { en, ru } if !en.trim().is_empty() && !ru.trim().is_empty() => {
                if crate::locale::english() {
                    en
                } else {
                    ru
                }
            }
            _ => String::new(),
        };
        if value.trim().is_empty() {
            return Err(tr!(
                "Пустое название или описание.",
                "Empty name or description."
            )
            .into());
        }
        Ok(value)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    services: Vec<Service>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Service {
    id: String,
    name: Label,
    description: Option<Label>,
    #[serde(default)]
    domains: Vec<String>,
    #[serde(default)]
    subnets: Vec<String>,
}

fn parse(text: &str) -> Result<Vec<Preset>, String> {
    if text.len() > MAX_BYTES {
        return Err(tr!("Файл больше 512 КБ.", "File exceeds 512 KB.").into());
    }
    let doc: Document = serde_saphyr::from_str(text).map_err(|e| format!("YAML: {e}"))?;
    let mut ids = HashSet::new();
    let mut out = Vec::new();
    for (i, service) in doc.services.into_iter().enumerate() {
        let id = service.id;
        if id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            || !ids.insert(id.clone())
        {
            let pos = i + 1;
            return Err(tr_fmt!(
                "Сервис {pos}: неверный или повторный id.",
                "Service {pos}: invalid or duplicate id."
            ));
        }
        let mut domains = service.domains;
        for d in &mut domains {
            d.make_ascii_lowercase();
            if !is_domain(d) {
                return Err(tr_fmt!(
                    "{id}: некорректный домен {d}.",
                    "{id}: invalid domain {d}."
                ));
            }
        }
        let mut subnets = service.subnets;
        for n in &mut subnets {
            let net = Net::parse(n)
                .filter(|net| net.len > 0 && (net.to_string() == *n || net.ip.to_string() == *n))
                .ok_or_else(|| {
                    tr_fmt!(
                        "{id}: некорректная IPv4-подсеть {n}.",
                        "{id}: invalid IPv4 subnet {n}."
                    )
                })?;
            *n = net.to_string();
        }
        domains.sort();
        domains.dedup();
        subnets.sort();
        subnets.dedup();
        if (domains.is_empty() && subnets.is_empty()) || domains.len() > LIST_LIMIT {
            return Err(tr_fmt!(
                "{id}: нужен хотя бы один адрес и не более 300 доменов.",
                "{id}: provide at least one address and at most 300 domains."
            ));
        }
        out.push(Preset {
            id,
            title: service.name.localized()?,
            description: service
                .description
                .map(Label::localized)
                .transpose()?
                .unwrap_or_default(),
            domains,
            subnets,
        });
    }
    Ok(out)
}

pub fn builtin() -> Result<Vec<Preset>, String> {
    parse(include_str!("../../services.yaml"))
}

#[derive(Serialize)]
pub struct Catalog {
    source: &'static str,
    updated: Option<u64>,
    warning: Option<String>,
    pub shared: Vec<Preset>,
    pub local: Vec<Preset>,
}

fn merge(mut shared: Vec<Preset>, local: Vec<Preset>) -> Catalog {
    let ids: HashSet<_> = local.iter().map(|p| &p.id).collect();
    shared.retain(|p| !ids.contains(&p.id));
    Catalog {
        shared,
        local,
        source: "builtin",
        updated: None,
        warning: None,
    }
}

const CACHE: &str = "services.cache.yaml";
const LOCAL_FILE: &str = "services.local.yaml";
const URL: &str = "https://api.github.com/repos/rustam26/AKeenetic/contents/services.yaml?ref=main";

pub fn dir() -> PathBuf {
    let mut dir = crate::my::path();
    dir.pop();
    dir
}

impl Catalog {
    pub fn reviewed(self, id: &str, expected: &Value) -> Result<Preset, String> {
        self.local
            .into_iter()
            .chain(self.shared)
            .find(|s| s.id == id && json!(s) == *expected)
            .ok_or_else(|| {
                tr!(
                    "Сервис изменился. Перечитайте YAML и проверьте адреса.",
                    "The service changed. Reload YAML and review the addresses."
                )
                .into()
            })
    }
}

fn read_limited(input: impl Read) -> Result<String, String> {
    let mut data = String::new();
    input
        .take(MAX_BYTES as u64 + 1)
        .read_to_string(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > MAX_BYTES {
        return Err(tr!("Файл больше 512 КБ.", "File exceeds 512 KB.").into());
    }
    Ok(data)
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::File::open(path) {
        Ok(file) => read_limited(file).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn shared_entries(text: &str) -> Result<Vec<Preset>, String> {
    let items = parse(text)?;
    if items.is_empty() {
        return Err(tr!("Общий каталог пуст.", "The shared catalogue is empty.").into());
    }
    Ok(items)
}

pub fn load(dir: &Path) -> Result<Catalog, String> {
    let local = read(&dir.join(LOCAL_FILE))?
        .map(|text| parse(&text))
        .transpose()
        .map_err(|e| format!("{LOCAL_FILE}: {e}"))?
        .unwrap_or_default();
    let path = dir.join(CACHE);
    let cache = read(&path).and_then(|s| s.map(|yaml| shared_entries(&yaml)).transpose());
    let catalog = match cache {
        Ok(Some(services)) => {
            let mut c = merge(services, local);
            c.source = "cache";
            c.updated = path
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64);
            c
        }
        other => {
            let mut c = merge(builtin()?, local);
            c.warning = other.err().map(|_| {
                tr!(
                    "Кеш недоступен. Загружен встроенный каталог.",
                    "Cache unavailable. Using bundled services."
                )
                .to_string()
            });
            c
        }
    };
    Ok(catalog)
}

fn save_cache(dir: &Path, text: &str) -> Result<(), String> {
    shared_entries(text)?;
    backup::ensure_backup_dir(dir)?;
    backup::write_private(&dir.join(CACHE), text.as_bytes()).map_err(|e| e.to_string())
}

fn save_local(dir: &Path, previous: Option<&str>, text: &str) -> Result<(), String> {
    parse(text)?;
    let path = dir.join(LOCAL_FILE);
    if read(&path)?.as_deref() != previous {
        return Err(tr!(
            "Файл изменён на диске. Откройте его заново.",
            "The file changed on disk. Reopen it before saving."
        )
        .into());
    }
    backup::ensure_backup_dir(dir)?;
    backup::write_private(&path, text.as_bytes()).map_err(|e| e.to_string())
}

pub fn edit(body: Value) -> Result<Value, String> {
    let dir = dir();
    if let Some(text) = body["yaml"].as_str() {
        save_local(&dir, body["previous"].as_str(), text)?;
    }
    Ok(json!({"yaml":read(&dir.join(LOCAL_FILE))?}))
}

pub fn refresh(_body: Value) -> Result<Value, String> {
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(std::time::Duration::from_secs(25))
        .build();
    let mut req = agent
        .get(URL)
        .set("User-Agent", "AKeenetic")
        .set("Accept", "application/vnd.github.raw+json");
    if crate::touch::exists(crate::touch::CATALOG_ACCOUNT)? {
        let token = crate::touch::read(crate::touch::CATALOG_ACCOUNT)?;
        crate::touch::validate_token(&token)?;
        req = req.set("Authorization", &format!("Bearer {token}"));
    }
    let response = match req.call() {
        Ok(response) if response.status() == 200 => response,
        Err(ureq::Error::Status(401 | 403 | 404, _)) => return Err(tr!(
            "GitHub не дал доступ к services.yaml. Проверьте файл в main и право токена Contents: Read.",
            "Cannot access services.yaml on GitHub. Check the file on main and the token’s Contents: Read permission.").into()),
        _ => return Err(tr!("Не удалось получить каталог с GitHub. Проверьте сеть.","Could not fetch the catalogue from GitHub. Check your connection.").into())
    };
    let text = read_limited(response.into_reader())?;
    let dir = dir();
    save_cache(&dir, &text)?;
    Ok(json!(load(&dir)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    const LOCAL: &str = "services:\n  - id: openai\n    name: {en: Custom, ru: Свой}\n    domains: [EXAMPLE.org]\n  - id: other\n    name: Example\n    subnets: [192.0.2.0/24]\n";

    #[test]
    fn service_labels_use_matching_local_definition() {
        let c = merge(builtin().unwrap(), parse(LOCAL).unwrap());
        let rule = crate::my::Item {
            preset: Some("openai".into()),
            label: "Custom".into(),
            domains: vec!["example.org".into()],
            ..Default::default()
        };
        assert_eq!(
            crate::commands::rules::display_label(&rule, &c.local),
            "Свой"
        );
    }

    #[test]
    fn local_overrides_shared_without_combining_addresses() {
        let c = merge(builtin().unwrap(), parse(LOCAL).unwrap());
        assert!(c.shared.is_empty());
        assert_eq!(c.local.len(), 2);
        assert_eq!(c.local[0].title, "Свой");
        assert_eq!(c.local[0].domains, ["example.org"]);
        assert_eq!(
            crate::locale::with_language("en", || parse(LOCAL)).unwrap()[0].title,
            "Custom"
        );
    }

    #[test]
    fn rejects_invalid_services_and_duplicates() {
        for invalid in [
            "{",
            "services: [{}]",
            "services: [{id: a, name: A}]",
            "services: [{id: a, name: A, domains: ['bad input']}]",
            "services: [{id: a, name: A, subnets: [0.0.0.0/0]}]",
            "services: [{id: a, name: A, subnets: [192.0.2.1/24]}]",
        ] {
            assert!(parse(invalid).is_err(), "{invalid}");
        }
        assert!(parse(&LOCAL.replace("id: other", "id: openai")).is_err());
        assert!(parse("services: []").unwrap().is_empty());
    }

    #[test]
    fn offline_cache_and_local_edits() {
        let dir = std::env::temp_dir().join(format!("ak-catalog-test-{}", std::process::id()));
        let cache = dir.join(CACHE);
        let local = dir.join(LOCAL_FILE);
        assert_eq!(load(&dir).unwrap().source, "builtin");
        save_cache(&dir, LOCAL).unwrap();
        assert!(save_cache(&dir, "services: []").is_err());
        assert!(save_cache(&dir, "invalid yaml").is_err());
        assert_eq!(std::fs::read_to_string(&cache).unwrap(), LOCAL);
        let c = load(&dir).unwrap();
        assert_eq!(c.source, "cache");
        assert_eq!(c.shared.len(), 2);
        let old = serde_json::to_value(&c.shared[0]).unwrap();
        save_local(
            &dir,
            None,
            &LOCAL
                .replace("example.org", "new.example")
                .replace("EXAMPLE.org", "new.example"),
        )
        .unwrap();
        assert!(save_local(&dir, None, LOCAL).is_err());
        assert!(load(&dir).unwrap().reviewed("openai", &old).is_err());
        let previous = std::fs::read_to_string(&local).unwrap();
        assert!(save_local(&dir, Some(&previous), "broken").is_err());
        assert_eq!(std::fs::read_to_string(&local).unwrap(), previous);
        std::fs::write(&local, "broken").unwrap();
        assert!(load(&dir).is_err());
        std::fs::remove_file(local).unwrap();
        std::fs::write(cache, "broken").unwrap();
        assert_eq!(load(&dir).unwrap().source, "builtin");
        assert!(!dir.join("my.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
