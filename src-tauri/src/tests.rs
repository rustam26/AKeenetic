use super::*;
use std::os::unix::fs::PermissionsExt;

#[test]
fn plans_require_current_id_and_exact_order() {
    let mut session = State::default();
    let id = session.prepare(
        Changes::Server(vec!["first".into(), "last".into()]),
        vec!["snapshot".into()],
    );
    assert!(
        session
            .take_step(&json!({"planId":id,"index":1}), Operation::Server)
            .is_err()
    );
    assert!(
        session
            .take_step(&json!({"planId":id,"index":0}), Operation::Routing)
            .is_err()
    );
    let mut op = session
        .take_step(&json!({"planId":id,"index":0}), Operation::Server)
        .unwrap();
    assert_eq!(op.snapshot, ["snapshot"]);
    op.next += 1;
    session.pending = Some(op);
    assert!(
        session
            .take_step(&json!({"planId":id,"index":0}), Operation::Server)
            .is_err()
    );
    let new_id = session.prepare(Changes::Server(vec!["new".into()]), vec![]);
    assert_ne!(id, new_id);
    assert!(
        session
            .take_step(&json!({"planId":id,"index":0}), Operation::Server)
            .is_err()
    );
    assert!(
        session
            .take_step(&json!({"planId":new_id,"index":0}), Operation::Server)
            .is_ok()
    );
}

#[test]
fn private_export_overwrites_permissive_file() {
    let path = std::env::temp_dir().join(format!("ak-export-{}.conf", std::process::id()));
    std::fs::write(&path, "old").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    api_save_conf(json!({"path":path,"conf":"[Interface]\nPrivateKey=x\nAddress=192.0.2.5\n[Peer]\nPublicKey=y\nEndpoint=router.example:123"})).unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    std::fs::remove_file(path).unwrap();
    assert_eq!(mode, 0o600);
}

#[test]
fn consecutive_backups_keep_both_snapshots() {
    let dir = std::env::temp_dir().join(format!("akeenetic-both-{}", std::process::id()));
    let a = write_backup(&dir, &["first".into()]).unwrap();
    let b = write_backup(&dir, &["second".into()]).unwrap();
    let first = std::fs::read_to_string(&a).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert_ne!(a, b);
    assert_eq!(first, "first\n");
}

#[test]
fn touch_id_requires_success_before_read_or_save() {
    use std::cell::Cell;
    let calls = Cell::new(0);
    let mut body = json!({"touch":true, "password":"ignored"});
    let failed = login_with(
        &body,
        || Err("cancelled".into()),
        |_| panic!(),
        |_| panic!(),
    );
    assert_eq!(failed.unwrap_err(), "cancelled");
    body = json!({"save":true, "password":"test"});
    let denied = login_with(&body, || panic!(), |_| Err("denied".into()), |_| panic!());
    assert_eq!(denied.unwrap_err(), "denied");
    let result = login_with(
        &body,
        || panic!(),
        |p| {
            assert_eq!(p, "test");
            calls.set(1);
            Ok(json!({}))
        },
        |_| {
            assert_eq!(calls.get(), 1);
            Err("not saved".into())
        },
    )
    .unwrap();
    assert_eq!(result["warning"], "not saved");
    assert_eq!(
        login_with(
            &json!({"touch":true}),
            || Ok("secret".into()),
            |p| {
                assert_eq!(p, "secret");
                Ok(json!({}))
            },
            |_| panic!()
        )
        .unwrap(),
        json!({})
    );
}

#[test]
fn overview_shows_the_selected_connection_and_its_routes() {
    let config = [
        "interface Wireguard1",
        "    wireguard peer test",
        "        endpoint vpn.example:1234",
        "    !",
        "!",
        "ip route 192.0.2.1 Wireguard1 auto",
    ]
    .map(String::from);
    let result = routing_state_from(&config);
    let vpn = &result["interfaces"][0];
    assert_eq!(vpn["name"], "Wireguard1");
    assert_eq!(vpn["endpoint"], "vpn.example:1234");
    assert_eq!(vpn["peers"], 1);
    assert_eq!(vpn["routes"], 1);
    assert_eq!(vpn["domains"], 0);
}

#[test]
fn status_rejects_unknown_interfaces_before_contacting_router() {
    assert!(
        api_status(&mut State::default(), json!({"interface":"not-a-vpn"}))
            .unwrap_err()
            .contains("Выберите VPN")
    );
}

#[test]
fn backup_is_private() {
    let dir = std::env::temp_dir()
        .join(format!("akeenetic-test-{}", std::process::id()))
        .join("backups");
    let path = write_backup(&dir, &["system".into(), "!".into()]).unwrap();
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&path), 0o600);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "system\n!\n");
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn ensure_backup_dir_creates_private_dir() {
    let dir = std::env::temp_dir()
        .join(format!("akeenetic-ensure-{}", std::process::id()))
        .join("backups");
    ensure_backup_dir(&dir).unwrap();
    assert_eq!(
        std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn logout_forgets_router() {
    let mut session = State {
        ifname: Some("Wireguard0".into()),
        ..Default::default()
    };
    session.prepare(Changes::Server(vec!["x".into()]), Vec::new());
    api_logout(&mut session, Value::Null).unwrap();
    assert!(session.ifname.is_none() && session.pending.is_none() && session.router.is_none());
    assert_eq!(
        router(&session).err().unwrap(),
        "Сначала подключитесь к роутеру."
    );
}

#[test]
fn routing_step_without_plan_is_refused() {
    let mut session = State::default();

    let err = api_routing_step(&mut session, json!({ "index": 0 }))
        .err()
        .unwrap();
    assert!(err.contains("Проверить изменения"), "{err}");
}

#[test]
fn backup_dir_is_not_synced_by_icloud() {
    let dir = backup_dir();
    assert!(
        dir.ends_with("Library/Application Support/AKeenetic/backups"),
        "{}",
        dir.display()
    );
}
#[test]
fn reject_invalid_route_selection_before_contacting_router() {
    for groups in [json!(["ai", null]), json!([]), json!([""])] {
        let err = api_routing_plan(
            &mut State::default(),
            json!({"interface":"Wireguard0","groups":groups}),
        )
        .unwrap_err();
        assert!(err.contains("групп"), "{err}");
    }
}
#[test]
fn invalid_company_prefix_rejects_whole_selection() {
    let err = api_company_add(
        &mut State::default(),
        json!({"interface":"Wireguard0","asn":64500,"holder":"Example",
        "prefixes":["192.0.2.0/24","invalid"]}),
    )
    .unwrap_err();
    assert!(err.contains("подсет"), "{err}");
}

#[test]
fn partial_plan_requires_explicit_confirmation_before_first_step() {
    let mut state = State::default();
    let id = state.prepare(
        Changes::Routing {
            batches: vec![routing::Batch {
                stage: "test".into(),
                checkpoint: false,
                cmds: vec!["test".into()],
            }],
            partial: true,
        },
        vec![],
    );
    let mut req = json!({"planId":id,"index":0});
    assert!(state.take_step(&req, Operation::Routing).is_err());
    req["acceptSkipped"] = json!(true);
    assert!(state.take_step(&req, Operation::Routing).is_ok());
}

#[test]
fn english_errors_and_presets_are_scoped_to_the_request() {
    crate::locale::with_language("en", || {
        assert!(parse_conf("").err().unwrap().contains("Missing"));
        assert!(catalog::builtin().unwrap()[0].title == "ChatGPT and Codex");
    });
    assert!(parse_conf("").err().unwrap().contains("не хватает"));
}

#[test]
fn existing_service_labels_follow_the_requested_language() {
    let rule = my::Item {
        preset: Some("openai".into()),
        label: "ChatGPT и Codex".into(),
        ..Default::default()
    };
    let en = locale::with_language("en", || {
        commands::rules::display_label(&rule, &catalog::builtin().unwrap())
    });
    assert_eq!(en, "ChatGPT and Codex");
    assert_eq!(rule.label, "ChatGPT и Codex");
}

#[test]
fn english_downloads_report_errors_in_english() {
    locale::with_language("en", || {
        let message = std::thread::spawn(locale::inherit(|| parse_conf("").err().unwrap()))
            .join()
            .unwrap();
        assert!(message.contains("Missing"));
    });
}

#[test]
fn built_in_catalog_contains_openai_and_t3_code_and_keeps_retired_rules() {
    let ids: Vec<_> = catalog::builtin()
        .unwrap()
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(ids, ["openai", "t3-code"]);
    let saved = my::Item {
        preset: Some("alif".into()),
        label: "Saved rule".into(),
        ..Default::default()
    };
    assert_eq!(
        commands::rules::display_label(&saved, &catalog::builtin().unwrap()),
        "Saved rule"
    );
}

#[test]
fn local_override_is_not_renamed_as_bundled_service() {
    let rule = my::Item {
        preset: Some("openai".into()),
        label: "Custom".into(),
        domains: vec!["custom.example".into()],
        ..Default::default()
    };
    assert_eq!(
        commands::rules::display_label(&rule, &catalog::builtin().unwrap()),
        "Custom"
    );
}
