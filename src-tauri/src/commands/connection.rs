use crate::{Arc, Router, State, backup_dir, describe_interface, interface_blocks, text, touch};
use serde_json::{Value, json};
pub(crate) fn account(body: &Value) -> (&str, &str, std::ffi::CString) {
    let host = Some(text(body, "host").trim())
        .filter(|h| !h.is_empty())
        .unwrap_or("192.168.1.1");
    let user = Some(text(body, "user").trim())
        .filter(|u| !u.is_empty())
        .unwrap_or("admin");
    let key = std::ffi::CString::new(json!([host, user]).to_string()).unwrap();
    (host, user, key)
}

pub(crate) fn login_with(
    body: &Value,
    read: impl FnOnce() -> Result<String, String>,
    login: impl FnOnce(&str) -> Result<Value, String>,
    save: impl FnOnce(&str) -> Result<(), String>,
) -> Result<Value, String> {
    if body["touch"] == true {
        return login(&read()?);
    }
    let password = text(body, "password");
    let mut result = login(password)?;
    if body["save"] == true
        && let Err(e) = save(password)
    {
        result["warning"] = json!(e);
    }
    Ok(result)
}

pub(crate) fn api_connect(session: &mut State, body: Value) -> Result<Value, String> {
    session.pending = None;
    let (host, user, key) = account(&body);
    login_with(
        &body,
        || touch::read(&key),
        |password| {
            let router = Router::new(host)?;
            router.login(user, password)?;
            read_router(session, Arc::new(router))
        },
        |password| touch::save(&key, password),
    )
}

pub(crate) fn read_router(session: &mut State, router: Arc<Router>) -> Result<Value, String> {
    let version = router.version()?;
    let config = router.running_config()?;
    let found: Vec<_> = interface_blocks(&config)
        .iter()
        .filter(|(n, _)| n.to_lowercase().starts_with("wireguard"))
        .map(|(n, b)| describe_interface(n, b))
        .collect();
    if found.is_empty() {
        return Err(tr!("На роутере нет WireGuard-подключений. Включите компонент «WireGuard VPN» в настройках системы.", "No WireGuard connections found. Enable WireGuard VPN in the router settings.").into());
    }
    let result = json!({ "interfaces": found, "version": version, "backupDir": backup_dir() });
    *session = State {
        generation: session.generation,
        router: Some(router),
        version: Some(Arc::new(version)),
        config,
        ..Default::default()
    };
    Ok(result)
}
