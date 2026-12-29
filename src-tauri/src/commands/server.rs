use crate::conf::{is_app_key, is_new_awg, parse_conf};
use crate::plan::{build_commands, comparison, mask};
use crate::{
    Changes, Operation, State, describe_interface, interface_blocks, router, text, wireguard_names,
};
use serde_json::{Value, json};
pub(crate) fn api_plan(session: &mut State, body: Value) -> Result<Value, String> {
    session.pending = None;
    let router = router(session)?;
    let c = parse_conf(text(&body, "conf"))?;
    if let Some(v) = session.version.clone()
        && is_new_awg(&c.iface)
        && !v.awg2
    {
        return Err(tr_fmt!(
            "Это конфиг новой версии AmneziaWG (в нём есть S3, S4 или I1…I5). Его понимает только KeeneticOS 5.2 и новее, \
                 а на роутере {}. Обновите прошивку через «Канал разработчика» или выгрузите конфиг AmneziaWG старой версии.",
            "This AmneziaWG profile uses S3, S4 or I1–I5 and requires KeeneticOS 5.2 or later. Your router runs {}. Update the firmware or export a legacy profile.",
            v.title
        ));
    }
    let ifname = text(&body, "interface");
    let src = Some(text(&body, "source")).filter(|s| !s.is_empty());
    let config = router.running_config()?;
    let blocks = interface_blocks(&config);
    session.config = config.clone();
    let Some(body_lines) = blocks
        .get(ifname)
        .filter(|_| ifname.to_ascii_lowercase().starts_with("wireguard"))
    else {
        return Err(tr!(
            "Выберите подключение на роутере.",
            "Select a connection on the router."
        )
        .into());
    };
    if src == Some(ifname) {
        return Err(tr!(
            "Маскировку нужно брать из другого, импортированного подключения.",
            "Choose a different imported connection for obfuscation."
        )
        .into());
    }
    let source = match src {
        Some(s) => Some((
            s,
            blocks
                .get(s)
                .ok_or_else(|| {
                    tr_fmt!(
                        "Подключения {s} на роутере больше нет. Подключитесь к роутеру заново.",
                        "Connection {s} is no longer on the router. Sign in again."
                    )
                })?
                .as_slice(),
        )),
        None => None,
    };
    let (cmds, info) = build_commands(ifname, body_lines, &c.iface, &c.peer, source)?;
    let rows = comparison(&describe_interface(ifname, body_lines), &c.iface, &info)?;
    let masked: Vec<String> = cmds.iter().map(|c| mask(c)).collect();
    let id = session.prepare(Changes::Server(cmds), config);
    session.ifname = Some(ifname.to_string());
    Ok(json!({ "planId":id, "rows": rows, "commands": masked, "dns": c.iface.get("DNS") }))
}

pub(crate) fn api_detect(body: Value) -> Result<Value, String> {
    let conf = text(&body, "conf");
    Ok(match parse_conf(conf) {
        Ok(c) => json!({ "ok": true, "newAwg": is_new_awg(&c.iface), "fromApp": c.from_app }),
        Err(e) => json!({ "ok": false, "newAwg": false, "fromApp": is_app_key(conf), "error": e }),
    })
}

pub(crate) fn api_step(session: &mut State, body: Value) -> Result<Value, String> {
    session.execute(&body, Operation::Server)
}

pub(crate) fn api_status(session: &mut State, body: Value) -> Result<Value, String> {
    let ifname = match body.get("interface") {
        Some(_) => {
            let name = text(&body, "interface");
            if !wireguard_names(&session.config)
                .iter()
                .any(|(n, _)| n == name)
            {
                return Err(tr!(
                    "Выберите VPN-подключение или обновите данные роутера.",
                    "Select a VPN connection or refresh the router data."
                )
                .into());
            }
            name.to_string()
        }
        None => session.ifname.clone().ok_or(tr!(
            "Нет применённого подключения.",
            "No connection has been applied."
        ))?,
    };
    Ok(json!({ "status": router(session)?.peer_status(&ifname)? }))
}
