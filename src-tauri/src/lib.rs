#[macro_use]
mod locale;
mod backup;
mod catalog;
mod conf;
mod iplist;
mod my;
mod plan;
mod ripe;
mod router;
mod routing;
mod touch;

mod commands {
    pub mod connection;
    pub mod routes;
    pub mod rules;
    pub mod server;
}
use backup::{backup_dir, ensure_backup_dir, write_backup};
use commands::{connection::*, routes::*, rules::*, server::*};
use conf::parse_conf;
use plan::{describe_interface, interface_blocks};
use router::Router;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

mod session;
use session::{Changes, Operation, State};

type SharedState = Arc<Mutex<State>>;

async fn with_session(
    state: tauri::State<'_, SharedState>,
    body: Value,
    f: fn(&mut State, Value) -> Result<Value, String>,
) -> Result<Value, String> {
    let state = state.inner().clone();
    let lang = locale::request(&body);
    tauri::async_runtime::spawn_blocking(move || {
        locale::with_language(lang, || {
            let mut session = state.lock().map_err(|_| {
                tr!(
                    "Сеанс прерван. Перезапустите приложение.",
                    "Session interrupted. Restart the app."
                )
            })?;
            f(&mut session, body)
        })
    })
    .await
    .map_err(|e| {
        locale::with_language(lang, || tr_fmt!("Ошибка сеанса: {e}", "Session error: {e}"))
    })?
}

fn text<'a>(body: &'a Value, key: &str) -> &'a str {
    body[key].as_str().unwrap_or("")
}

fn router(session: &State) -> Result<Arc<Router>, String> {
    session.router.clone().ok_or_else(|| {
        tr!(
            "Сначала подключитесь к роутеру.",
            "Sign in to the router first."
        )
        .to_string()
    })
}

// ---------- маршрутизация ----------

fn wireguard_names(config: &[String]) -> Vec<(String, String)> {
    interface_blocks(config)
        .iter()
        .filter(|(n, _)| n.to_lowercase().starts_with("wireguard"))
        .map(|(n, b)| (n.clone(), describe_interface(n, b).description))
        .collect()
}

fn api_logout(session: &mut State, _body: Value) -> Result<Value, String> {
    *session = State {
        generation: session.generation,
        ..State::default()
    };
    Ok(json!({}))
}

/// Открывает папку с копиями конфигурации в Finder.
fn api_open_backups(_body: Value) -> Result<Value, String> {
    let dir = backup_dir();
    ensure_backup_dir(&dir)?;
    std::process::Command::new("open")
        .arg(&dir)
        .status()
        .map_err(|e| {
            tr_fmt!(
                "Не удалось открыть папку {}: {e}",
                "Could not open folder {}: {e}",
                dir.display()
            )
        })?;
    Ok(json!({ "path": dir }))
}

/// Сохраняет конфиг в оригинальном формате AmneziaWG — такой файл принимает «Загрузить из файла» в Keenetic.
fn api_save_conf(body: Value) -> Result<Value, String> {
    let c = parse_conf(text(&body, "conf"))?;
    let path = text(&body, "path");
    let mut native = c.native.replace("\r\n", "\n");
    if !native.ends_with('\n') {
        native.push('\n');
    }
    backup::write_private(std::path::Path::new(path), native.as_bytes())
        .map_err(|e| tr_fmt!("Не удалось сохранить файл: {e}", "Could not save file: {e}"))?;
    Ok(json!({ "path": path }))
}

async fn blocking(f: fn(Value) -> Result<Value, String>, body: Value) -> Result<Value, String> {
    let lang = locale::request(&body);
    tauri::async_runtime::spawn_blocking(move || locale::with_language(lang, || f(body)))
        .await
        .map_err(|e| {
            locale::with_language(lang, || {
                tr_fmt!("Непредвиденная ошибка: {e}", "Unexpected error: {e}")
            })
        })?
}

#[tauri::command]
async fn connect(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_connect).await
}
#[tauri::command]
async fn reload(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, |session, _| {
        read_router(session, router(session)?)
    })
    .await
}
#[tauri::command]
async fn touch_info(body: Value) -> Result<Value, String> {
    blocking(
        |b| Ok(json!({"available": touch::available(), "saved": touch::exists(&account(&b).2)?})),
        body,
    )
    .await
}
#[tauri::command]
async fn touch_forget(body: Value) -> Result<Value, String> {
    blocking(
        |b| {
            touch::forget(&account(&b).2)?;
            Ok(json!({}))
        },
        body,
    )
    .await
}
#[tauri::command]
async fn plan(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_plan).await
}
#[tauri::command]
async fn detect(body: Value) -> Result<Value, String> {
    blocking(api_detect, body).await
}
#[tauri::command]
async fn step(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_step).await
}
#[tauri::command]
async fn status(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_status).await
}
#[tauri::command]
async fn logout(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_logout).await
}
#[tauri::command]
async fn open_backups(body: Value) -> Result<Value, String> {
    blocking(api_open_backups, body).await
}
#[tauri::command]
async fn routing_state(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_routing_state).await
}
#[tauri::command]
async fn routing_catalog(body: Value) -> Result<Value, String> {
    blocking(api_routing_catalog, body).await
}
#[tauri::command]
async fn routing_plan(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_routing_plan).await
}
#[tauri::command]
async fn routing_step(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_routing_step).await
}
#[tauri::command]
async fn routing_ping(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_routing_ping).await
}
#[tauri::command]
async fn routing_save(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_routing_save).await
}
#[tauri::command]
async fn routing_cancel(
    state: tauri::State<'_, SharedState>,
    body: Value,
) -> Result<Value, String> {
    with_session(state, body, api_routing_cancel).await
}
#[tauri::command]
async fn my_list(body: Value) -> Result<Value, String> {
    blocking(api_my_list, body).await
}
#[tauri::command]
async fn my_add(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_my_add).await
}
#[tauri::command]
async fn my_remove(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_my_remove).await
}
#[tauri::command]
async fn my_check(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_my_check).await
}
#[tauri::command]
async fn my_restore(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_my_restore).await
}
#[tauri::command]
async fn company_search(body: Value) -> Result<Value, String> {
    blocking(api_company_search, body).await
}
#[tauri::command]
async fn services_refresh(body: Value) -> Result<Value, String> {
    blocking(catalog::refresh, body).await
}
#[tauri::command]
async fn services_edit(body: Value) -> Result<Value, String> {
    blocking(catalog::edit, body).await
}
#[tauri::command]
async fn services_token(body: Value) -> Result<Value, String> {
    blocking(touch::catalog_token, body).await
}
#[tauri::command]
async fn my_presets(body: Value) -> Result<Value, String> {
    blocking(api_my_presets, body).await
}
#[tauri::command]
async fn preset_add(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_preset_add).await
}
#[tauri::command]
async fn company_add(state: tauri::State<'_, SharedState>, body: Value) -> Result<Value, String> {
    with_session(state, body, api_company_add).await
}
#[tauri::command]
async fn save_conf(body: Value) -> Result<Value, String> {
    blocking(api_save_conf, body).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(SharedState::default())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            connect,
            reload,
            touch_info,
            touch_forget,
            plan,
            detect,
            step,
            status,
            save_conf,
            logout,
            open_backups,
            routing_state,
            routing_catalog,
            routing_plan,
            routing_step,
            routing_ping,
            routing_save,
            routing_cancel,
            my_list,
            my_add,
            my_remove,
            my_check,
            my_restore,
            company_search,
            company_add,
            services_refresh,
            services_edit,
            services_token,
            my_presets,
            preset_add
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests;
