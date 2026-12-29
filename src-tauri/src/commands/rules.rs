use crate::{Router, State, backup_dir, router, text, wireguard_names, write_backup};
use crate::{my, ripe, routing};
use serde_json::{Value, json};

fn labels() -> Vec<my::Preset> {
    // A broken catalogue must never prevent access to already applied rules.
    match crate::catalog::load(&crate::catalog::dir()) {
        Ok(c) => c.bundled.into_iter().chain(c.local).collect(),
        Err(_) => Vec::new(),
    }
}

pub(crate) fn display_label(item: &my::Item, presets: &[my::Preset]) -> String {
    let Some(id) = &item.preset else {
        return item.label.clone();
    };
    presets
        .iter()
        .find(|p| {
            &p.id == id
                && (item.domains.is_empty() && item.values.is_empty()
                    || p.domains.len() == item.domains.len()
                        && p.domains.iter().all(|d| item.domains.contains(d))
                        && p.subnets == item.values)
        })
        .map(|p| p.title.clone())
        .unwrap_or_else(|| item.label.clone())
}

fn rule_list(mut store: my::Store) -> Value {
    if store.items.iter().any(|item| item.preset.is_some()) {
        let presets = labels();
        for item in &mut store.items {
            item.label = display_label(item, &presets);
        }
    }
    json!(store)
}

pub(crate) fn api_my_list(_body: Value) -> Result<Value, String> {
    Ok(rule_list(my::load_from(&my::path())?))
}

/// Копия настроек, команды и сохранение одним запросом. Пустой список — ничего не делать.
fn apply_to_router(router: &Router, config: &[String], cmds: Vec<String>) -> Result<(), String> {
    if cmds.is_empty() {
        return Ok(());
    }
    write_backup(&backup_dir(), config)?;
    let mut all = cmds;
    all.push("system configuration save".into());
    let errors = router.run_batch(&all)?;
    if errors.is_empty() {
        Ok(())
    } else {
        Err(tr_fmt!(
            "Роутер отклонил команду: {}. Список моих добавлений не изменён.",
            "The router rejected a command: {}. Your local rules were not changed.",
            errors.join("; ")
        ))
    }
}

fn add_item(session: &mut State, ifname: &str, item: my::Item) -> Result<Value, String> {
    let router = router(session)?;
    let path = my::path();
    let mut store = my::load_from(&path)?;
    let dup = store.items.iter().find(|i| {
        i.interface == ifname
            && ((i.kind == item.kind && i.values == item.values && i.domains == item.domains)
                || (item.asn.is_some() && i.asn == item.asn)
                || (item.preset.is_some() && i.preset == item.preset))
    });
    if let Some(d) = dup {
        return Err(tr_fmt!(
            "«{}» уже есть в моих добавлениях.",
            "{} is already in My Rules.",
            display_label(d, &labels())
        ));
    }
    let config = router.running_config()?;
    if !wireguard_names(&config).iter().any(|(n, _)| n == ifname) {
        return Err(tr!(
            "Выберите VPN-подключение. Если его нет в списке, войдите в роутер заново.",
            "Choose a VPN connection. If it is missing, sign in to the router again."
        )
        .into());
    }
    let cur = routing::current(&config, ifname);
    apply_to_router(&router, &config, my::commands_add(&cur, ifname, &item)?)?;
    store.items.push(item);
    my::save_to(&path, &store)?;
    Ok(rule_list(store))
}

fn new_id() -> String {
    chrono::Local::now().format("%Y%m%d%H%M%S%3f").to_string()
}

pub(crate) fn api_my_add(session: &mut State, body: Value) -> Result<Value, String> {
    session.pending = None;
    let ifname = text(&body, "interface").to_string();
    let (kind, value) = my::parse_input(text(&body, "text"))?;
    let label = if kind == my::RuleKind::Domain {
        value.clone()
    } else {
        value.trim_end_matches("/32").to_string()
    };
    add_item(
        session,
        &ifname,
        my::Item {
            id: new_id(),
            label,
            kind,
            values: vec![value],
            interface: ifname.clone(),
            ..Default::default()
        },
    )
}

pub(crate) fn api_company_search(body: Value) -> Result<Value, String> {
    Ok(json!(ripe::search(text(&body, "name"))?))
}

pub(crate) fn api_company_add(session: &mut State, body: Value) -> Result<Value, String> {
    session.pending = None;
    #[derive(serde::Deserialize)]
    struct Company {
        interface: String,
        asn: u32,
        holder: String,
        prefixes: Vec<String>,
    }
    let Company {
        interface: ifname,
        asn,
        holder,
        prefixes,
    } = serde_json::from_value(body).map_err(|_| {
        tr!(
            "Проверьте данные компании и список подсетей.",
            "Check the company details and subnet list."
        )
    })?;
    let prefixes: Vec<_> = prefixes
        .iter()
        .map(|p| {
            routing::Net::parse(p)
                .filter(|n| n.len > 0)
                .map(|n| n.to_string())
                .ok_or(tr!(
                    "Некорректная подсеть компании.",
                    "Invalid company subnet."
                ))
        })
        .collect::<Result<_, _>>()?;
    if prefixes.is_empty() {
        return Err(tr!(
            "У этой компании нет своих IPv4-подсетей — добавлять нечего.",
            "This company has no IPv4 subnets to add."
        )
        .into());
    }
    let label = format!("{holder} (AS{asn})");
    add_item(
        session,
        &ifname,
        my::Item {
            id: new_id(),
            label,
            kind: my::RuleKind::Company,
            values: prefixes,
            interface: ifname.clone(),
            asn: Some(asn),
            ..Default::default()
        },
    )
}

pub(crate) fn api_my_presets(_body: Value) -> Result<Value, String> {
    Ok(json!(crate::catalog::load(&crate::catalog::dir())?))
}

pub(crate) fn api_preset_add(session: &mut State, body: Value) -> Result<Value, String> {
    session.pending = None;
    let ifname = text(&body, "interface").to_string();
    let p = crate::catalog::load(&crate::catalog::dir())?
        .reviewed(text(&body, "id"), &body["expected"])?;
    add_item(
        session,
        &ifname,
        my::Item {
            id: new_id(),
            label: p.title,
            kind: my::RuleKind::Service,
            values: p.subnets,
            domains: p.domains,
            preset: Some(p.id),
            interface: ifname.clone(),
            ..Default::default()
        },
    )
}

fn saved_rule(body: &Value) -> Result<my::Item, String> {
    my::load_from(&my::path())?
        .items
        .into_iter()
        .find(|i| i.id == text(body, "id") && i.interface == text(body, "interface"))
        .ok_or_else(|| {
            tr!(
                "Правило для выбранного VPN не найдено на Mac. Обновите список.",
                "Rule not found on this Mac for the selected VPN. Refresh the list."
            )
            .into()
        })
}

fn check_rule(config: &[String], item: &my::Item) -> Result<my::RepairPlan, String> {
    if !wireguard_names(config)
        .iter()
        .any(|(name, _)| name == &item.interface)
    {
        return Err(tr!(
            "Подключение отсутствует на роутере. Обновите данные.",
            "This connection is missing from the router. Refresh the router data."
        )
        .into());
    }
    my::repair_plan(&routing::current(config, &item.interface), item)
}

pub(crate) fn api_my_check(session: &mut State, body: Value) -> Result<Value, String> {
    let item = saved_rule(&body)?;
    Ok(json!(check_rule(
        &router(session)?.running_config()?,
        &item
    )?))
}

pub(crate) fn api_my_restore(session: &mut State, body: Value) -> Result<Value, String> {
    session.pending = None;
    let item = saved_rule(&body)?;
    let router = router(session)?;
    let config = router.running_config()?;
    let plan = check_rule(&config, &item)?;
    if plan.commands.is_empty() {
        return Ok(json!(plan));
    }
    if body["expected"] != json!(plan) {
        return Err(tr!(
            "План изменился. Проверьте правило ещё раз перед восстановлением.",
            "The plan has changed. Check the rule again before restoring."
        )
        .into());
    }
    apply_to_router(&router, &config, plan.commands)?;
    let verified = router
        .running_config()
        .and_then(|lines| check_rule(&lines, &item))
        .map_err(|e| {
            tr_fmt!(
                "Команды отправлены, но повторная проверка не удалась. {e}",
                "Commands were sent, but verification failed. {e}"
            )
        })?;
    Ok(json!(verified))
}

pub(crate) fn api_my_remove(session: &mut State, body: Value) -> Result<Value, String> {
    session.pending = None;
    let router = router(session)?;
    let path = my::path();
    let mut store = my::load_from(&path)?;
    let id = text(&body, "id");
    let pos = store
        .items
        .iter()
        .position(|i| i.id == id)
        .ok_or(tr!("Этой записи уже нет.", "This rule no longer exists."))?;
    let item = store.items.remove(pos);
    let config = router.running_config()?;
    if !wireguard_names(&config)
        .iter()
        .any(|(name, _)| name == &item.interface)
    {
        return Err(tr!(
            "Подключение отсутствует на роутере.",
            "This connection is missing from the router."
        )
        .into());
    }
    let cur = routing::current(&config, &item.interface);
    apply_to_router(
        &router,
        &config,
        my::commands_remove(&cur, &store, &item.interface, &item)?,
    )?;
    my::save_to(&path, &store)?;
    Ok(rule_list(store))
}
