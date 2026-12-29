//! Связь с Keenetic через его HTTP API (RCI).

use md5::{Digest as _, Md5};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::Sha256;
use std::time::Duration;

/// Версии KeeneticOS, на которых программа проверена (префикс поля release).
const TESTED_RELEASES: [&str; 2] = ["5.02.B.3", "5.02.B.4"];

pub fn is_tested(release: &str) -> bool {
    TESTED_RELEASES.iter().any(|t| release.starts_with(t))
}

/// Обычный запрос.
const QUICK: Duration = Duration::from_secs(15);
/// Полная конфигурация и пачки команд: с тысячами маршрутов роутер собирает ответ десятки секунд.
const SLOW: Duration = Duration::from_secs(120);

pub struct Router {
    base: String,
    agent: ureq::Agent,
}

enum Fail {
    Status(u16, Box<ureq::Response>),
    Transport(String),
}

fn transport_text(e: &ureq::Transport) -> String {
    let text = e.to_string();
    // macOS не пускает программу в домашнюю сеть, пока ей не дали разрешение «Локальная сеть».
    if cfg!(target_os = "macos")
        && (text.contains("os error 65") || text.contains("No route to host"))
    {
        return tr_fmt!(
            "{text}. Похоже, macOS не даёт программе доступ к домашней сети: откройте «Системные настройки → \
             Конфиденциальность и безопасность → Локальная сеть» и включите AKeenetic.",
            "{text}. macOS may be blocking access. Enable AKeenetic in System Settings → Privacy & Security → Local Network."
        );
    }
    text
}

fn net_error(fail: Fail) -> String {
    match fail {
        Fail::Status(code, _) => tr_fmt!(
            "Роутер ответил ошибкой HTTP {code}.",
            "The router returned HTTP {code}."
        ),
        Fail::Transport(t) => tr_fmt!(
            "Связь с роутером прервалась: {t}",
            "Router connection interrupted: {t}"
        ),
    }
}

#[derive(Serialize)]
pub struct Version {
    pub model: String,
    pub title: String,
    pub release: String,
    /// Программа проверялась на этой версии.
    pub tested: bool,
    /// Прошивка понимает конфиги новой версии AmneziaWG (KeeneticOS 5.2 и новее).
    pub awg2: bool,
}

/// «5.02.B.3.0-2» → (5, 2).
pub fn release_number(release: &str) -> Option<(u32, u32)> {
    let mut it = release.split('.');
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

fn origin(host: &str) -> Result<String, String> {
    let invalid = tr!(
        "Укажите адрес роутера без пути и логина, например https://router.example.",
        "Enter a router address without a path or credentials, such as https://router.example."
    );
    let raw = if host.contains("://") {
        host.to_string()
    } else {
        format!("http://{host}")
    };
    let url = tauri::Url::parse(&raw).map_err(|_| invalid)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid.into());
    }
    Ok(url.origin().ascii_serialization())
}

fn command_result(response: &Value, count: usize) -> Result<Vec<String>, String> {
    let errors = collect_errors(response);
    if !errors.is_empty() {
        return Ok(errors);
    }
    let results = response
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_else(|| std::slice::from_ref(response));
    let confirmed = |result: &Value| match &result.get("parse").unwrap_or(result)["status"] {
        Value::String(status) => !status.is_empty(),
        Value::Array(entries) => {
            !entries.is_empty()
                && entries
                    .iter()
                    .all(|entry| entry["status"].as_str().is_some_and(|s| !s.is_empty()))
        }
        _ => false,
    };
    if results.len() != count || !results.iter().all(confirmed) {
        return Err(tr!(
            "Роутер не подтвердил выполнение всех команд. Перечитайте настройки.",
            "The router did not confirm all commands. Refresh the configuration."
        )
        .into());
    }
    Ok(Vec::new())
}

impl Router {
    pub fn new(host: &str) -> Result<Self, String> {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout_connect(Duration::from_secs(5))
            .build();
        Ok(Router {
            base: origin(host)?,
            agent,
        })
    }

    fn request(&self, path: &str, data: Option<Value>, timeout: Duration) -> Result<Value, Fail> {
        let url = format!("{}{}", self.base, path);
        let resp = match data {
            None => self.agent.get(&url).timeout(timeout).call(),
            Some(body) => self
                .agent
                .post(&url)
                .timeout(timeout)
                .set("Content-Type", "application/json")
                .send_string(&body.to_string()),
        };
        let resp = resp.map_err(|e| match e {
            ureq::Error::Status(code, r) => Fail::Status(code, Box::new(r)),
            ureq::Error::Transport(t) => Fail::Transport(transport_text(&t)),
        })?;
        if !(200..300).contains(&resp.status()) {
            return Err(Fail::Status(resp.status(), Box::new(resp)));
        }
        let text = resp
            .into_string()
            .map_err(|e| Fail::Transport(e.to_string()))?;
        if text.trim().is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_str(&text).map_err(|_| {
            Fail::Transport(
                tr!(
                    "роутер прислал непонятный ответ",
                    "unexpected router response"
                )
                .into(),
            )
        })
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        self.request(path, None, QUICK).map_err(net_error)
    }

    pub fn login(&self, user: &str, password: &str) -> Result<(), String> {
        let (realm, challenge) = match self.request("/auth", None, QUICK) {
            Ok(_) => return Ok(()),
            Err(Fail::Status(401, r)) => (
                r.header("X-NDM-Realm").map(str::to_string),
                r.header("X-NDM-Challenge").map(str::to_string),
            ),
            Err(Fail::Status(code, _)) => {
                return Err(tr_fmt!(
                    "Роутер ответил ошибкой HTTP {code}.",
                    "The router returned HTTP {code}."
                ));
            }
            Err(Fail::Transport(t)) => {
                return Err(tr_fmt!(
                    "Роутер не отвечает по адресу {}. Проверьте адрес и что компьютер в домашней сети. ({t})",
                    "No response from {}. Check the address and your local network connection. ({t})",
                    self.base
                ));
            }
        };
        let (Some(realm), Some(challenge)) = (realm, challenge) else {
            return Err(tr!(
                "По этому адресу отвечает не Keenetic.",
                "The device at this address is not a Keenetic router."
            )
            .into());
        };
        let md5 = hex(&Md5::digest(format!("{user}:{realm}:{password}")));
        let digest = hex(&Sha256::digest(format!("{challenge}{md5}")));
        match self.request(
            "/auth",
            Some(json!({ "login": user, "password": digest })),
            QUICK,
        ) {
            Ok(_) => Ok(()),
            Err(Fail::Status(..)) => Err(tr!(
                "Неверный логин или пароль роутера.",
                "Incorrect router username or password."
            )
            .into()),
            Err(f) => Err(net_error(f)),
        }
    }

    pub fn version(&self) -> Result<Version, String> {
        let v = self.get("/rci/show/version")?;
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let release = s("release");
        let model = if s("description").is_empty() {
            s("model")
        } else {
            s("description")
        };
        Ok(Version {
            model,
            title: s("title"),
            tested: is_tested(&release),
            awg2: release_number(&release).is_some_and(|n| n >= (5, 2)),
            release,
        })
    }

    pub fn running_config(&self) -> Result<Vec<String>, String> {
        let v = self
            .request("/rci/show/running-config", None, SLOW)
            .map_err(net_error)?;
        serde_json::from_value::<Vec<String>>(v["message"].clone())
            .ok()
            .filter(|lines| !lines.is_empty())
            .ok_or_else(|| {
                tr!(
                    "Не удалось прочитать конфигурацию роутера.",
                    "Could not read the router configuration."
                )
                .into()
            })
    }

    /// Выполняет одну команду; возвращает ошибки, которые прислал роутер.
    pub fn run(&self, cmd: &str) -> Result<Vec<String>, String> {
        let resp = self
            .request("/rci/parse", Some(json!({ "parse": cmd })), SLOW)
            .map_err(net_error)?;
        command_result(&resp, 1)
    }

    /// Выполняет пачку команд одним запросом; возвращает ошибки, которые прислал роутер.
    pub fn run_batch(&self, cmds: &[String]) -> Result<Vec<String>, String> {
        let body = Value::Array(cmds.iter().map(|c| json!({ "parse": c })).collect());
        let resp = self.request("/rci/", Some(body), SLOW).map_err(net_error)?;
        command_result(&resp, cmds.len())
    }

    /// Сколько миллисекунд роутер отвечает на простой запрос.
    pub fn ping(&self) -> Result<u64, String> {
        let started = std::time::Instant::now();
        self.get("/rci/show/version")?;
        Ok(started.elapsed().as_millis() as u64)
    }

    pub fn peer_status(&self, ifname: &str) -> Result<Value, String> {
        let data = self.get(&format!("/rci/show/interface?name={ifname}"))?;
        let peers = &data["wireguard"]["peer"];
        let p = if peers.is_array() { &peers[0] } else { peers };
        if !p.is_object() {
            return Ok(Value::Null);
        }
        Ok(
            json!({ "handshake": p["last-handshake"], "rx": p["rxbytes"], "tx": p["txbytes"], "online": p["online"] }),
        )
    }
}

/// Ошибки из ответа RCI (status: error на любом уровне вложенности).
fn collect_errors(node: &Value) -> Vec<String> {
    fn walk(node: &Value, errors: &mut Vec<String>) {
        match node {
            Value::Object(o) => {
                if o.get("status").and_then(Value::as_str) == Some("error") {
                    errors.push(
                        o.get("message")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .unwrap_or_else(|| node.to_string()),
                    );
                }
                o.values().for_each(|v| walk(v, errors));
            }
            Value::Array(a) => a.iter().for_each(|v| walk(v, errors)),
            _ => {}
        }
    }
    let mut errors = Vec::new();
    walk(node, &mut errors);
    errors
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn router_origin_preserves_https_and_rejects_paths() {
        assert_eq!(
            origin("router.example:8080").unwrap(),
            "http://router.example:8080"
        );
        assert_eq!(
            origin("https://router.example/").unwrap(),
            "https://router.example"
        );
        for bad in [
            "ftp://example.org",
            "https://a:b@router.example",
            "router.example/auth",
            "http://",
            "https://example.org?x",
        ] {
            assert!(origin(bad).is_err());
        }
    }
    #[test]
    fn empty_or_partial_command_responses_are_not_success() {
        for bad in [
            json!(null),
            json!({}),
            json!([]),
            json!([{}]),
            json!({"status":[]}),
        ] {
            assert!(command_result(&bad, 1).is_err());
        }
        let ok = json!([{"parse":{"status":[{"status":"message","message":"ok"}]}}]);
        assert!(command_result(&ok, 1).unwrap().is_empty());
        assert!(command_result(&ok, 2).is_err());
    }

    #[test]
    fn beta_3_and_4_are_tested() {
        assert!(is_tested("5.02.B.3.0-2"));
        assert!(is_tested("5.02.B.4.0-1"));
        assert!(!is_tested("5.01.C.2.0-0"));
    }

    #[test]
    fn parses_release() {
        assert_eq!(release_number("5.02.B.3.0-2"), Some((5, 2)));
        assert_eq!(release_number("4.03.C.6.3-1"), Some((4, 3)));
        assert_eq!(release_number(""), None);
    }

    /// Медленный «роутер»: отвечает через `delay`.
    fn slow_server(delay: Duration) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(2) {
                let mut stream = stream.unwrap();
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                std::thread::sleep(delay);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                );
            }
        });
        addr
    }

    #[test]
    fn slow_request_waits_for_long_timeout() {
        let r = Router::new(&slow_server(Duration::from_millis(1200))).unwrap();
        assert!(
            r.request("/x", None, Duration::from_millis(400)).is_err(),
            "короткое ожидание должно оборваться"
        );
        assert!(
            r.request("/x", None, Duration::from_secs(5)).is_ok(),
            "долгое ожидание должно дождаться ответа"
        );
    }

    #[test]
    fn collect_errors_from_batch() {
        let resp = json!([
            { "parse": { "status": [{ "status": "message", "message": "ok" }] } },
            { "parse": { "status": [{ "status": "error", "message": "x" }] } }
        ]);
        assert_eq!(collect_errors(&resp), ["x"]);
    }

    #[test]
    fn md5_digest_is_lowercase_hex() {
        // Эталон: `printf 'admin:realm:pw' | md5`
        assert_eq!(
            hex(&Md5::digest("admin:realm:pw")),
            "b5a2757b6fd2055c3503f98c2bbc2690"
        );
    }
}
