use crate::{
    Changes, Operation, State, describe_interface, interface_blocks, router, wireguard_names,
};
use crate::{iplist, my, routing};
use serde_json::{Value, json};
pub(crate) fn api_routing_state(session: &mut State, _body: Value) -> Result<Value, String> {
    let config = router(session)?.running_config()?;
    Ok(routing_state_from(&config))
}

pub(crate) fn routing_state_from(config: &[String]) -> Value {
    let interfaces: Vec<Value> = interface_blocks(config)
        .into_iter()
        .filter(|(name, _)| name.to_lowercase().starts_with("wireguard"))
        .map(|(name, lines)| {
            let vpn = describe_interface(&name, &lines);
            let cur = routing::current(config, &name);
            let pol = routing::policy(config, &name);
            let domains: std::collections::BTreeSet<&String> = cur.lists.values().flatten().collect();
            json!({
                "name": name, "description": vpn.description, "endpoint": vpn.endpoint, "peers": vpn.peers,
                "routes": cur.routes.len(), "lists": cur.lists.len(), "domains": domains.len(),
                "policyOk": pol.ok, "isp": pol.isp.map(|(n, _)| n),
            })
        })
        .collect();
    let dns: Vec<String> = routing::current(config, "")
        .dns
        .iter()
        .map(|ip| ip.to_string())
        .collect();
    json!({ "interfaces": interfaces, "dns": dns })
}

pub(crate) fn api_routing_catalog(_body: Value) -> Result<Value, String> {
    Ok(json!(iplist::catalog()?))
}

pub(crate) fn api_routing_plan(session: &mut State, body: Value) -> Result<Value, String> {
    session.pending = None;
    #[derive(serde::Deserialize)]
    struct Selection {
        interface: String,
        groups: Vec<String>,
    }
    let Selection {
        interface: ifname,
        groups,
    } = serde_json::from_value(body)
        .map_err(|_| tr!("Некорректный список групп.", "Invalid group list."))?;
    if groups.is_empty() || groups.iter().any(|g| g.trim().is_empty()) {
        return Err(tr!(
            "Выберите хотя бы одну группу.",
            "Select at least one group."
        )
        .into());
    }
    let router = router(session)?;
    let feed = iplist::selection(&groups)?;
    let config = router.running_config()?;
    if !wireguard_names(&config).iter().any(|(n, _)| *n == ifname) {
        return Err(tr!(
            "Выберите VPN-подключение. Если его нет в списке, войдите в роутер заново.",
            "Choose a VPN connection. If it is missing, sign in to the router again."
        )
        .into());
    }
    let cur = routing::current(&config, &ifname);
    cur.check_bindings()?;
    let pol = routing::policy(&config, &ifname);
    let keep = my::routes_of(&my::load_from(&my::path())?, &ifname);
    let (batches, summary) = routing::plan_feed(&cur, &ifname, &feed, &keep);
    let mut stages: Vec<(String, usize)> = Vec::new();
    for b in &batches {
        match stages.last_mut() {
            Some((s, n)) if *s == b.stage => *n += b.cmds.len(),
            _ => stages.push((b.stage.clone(), b.cmds.len())),
        }
    }
    let commands: Vec<&String> = batches.iter().flat_map(|b| &b.cmds).collect();
    let mut result = json!({
        "summary": summary, "policyOk": pol.ok, "isp": pol.isp.as_ref().map(|(n, _)| n),
        "stages": stages.iter().map(|(s, n)| json!({ "stage": s, "count": n })).collect::<Vec<_>>(),
        "skippedDomains":feed.skipped,"steps": batches.len(), "commands": commands,
    });
    if !batches.is_empty() {
        result["planId"] = json!(session.prepare(
            Changes::Routing {
                batches,
                partial: !feed.skipped.is_empty()
            },
            config
        ));
    }
    Ok(result)
}

pub(crate) fn api_routing_step(session: &mut State, body: Value) -> Result<Value, String> {
    session.execute(&body, Operation::Routing)
}

pub(crate) fn api_routing_ping(session: &mut State, _body: Value) -> Result<Value, String> {
    Ok(json!({ "ms": router(session)?.ping()? }))
}

/// Остановиться и сохранить уже сделанное.
pub(crate) fn api_routing_save(session: &mut State, body: Value) -> Result<Value, String> {
    session.stop(&body)?;
    let errors = router(session)?.run("system configuration save")?;
    if !errors.is_empty() {
        return Err(tr_fmt!(
            "Роутер не сохранил настройки: {}",
            "The router could not save the settings: {}",
            errors.join("; ")
        ));
    }
    Ok(json!({}))
}

/// Отменить без сохранения: после перезагрузки роутер вернётся к прежним настройкам.
pub(crate) fn api_routing_cancel(session: &mut State, body: Value) -> Result<Value, String> {
    session.stop(&body)?;
    Ok(json!({}))
}
