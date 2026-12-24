use hfc_runtime::{
    bridge::{Flow, ListedPlayer, PlayerListFrame},
    discovery::bridge_with_vanilla,
    minecraft::{GuiDraw, MenuKind},
};

#[test]
#[ignore = "requires the unmodified 26.3 Tabbuso fixture and Minecraft classpath"]
fn real_client_commands_menu_and_held_player_list() {
    let jar = std::env::var_os("HFC_LIFECYCLE_MOD_JAR")
        .expect("Set HFC_LIFECYCLE_MOD_JAR to the unmodified Tabbuso 26.3 test fixture");
    let mut bridge = bridge_with_vanilla().expect("matching Minecraft installation");
    bridge.load_mod_jar(std::path::PathBuf::from(jar)).unwrap();
    let dir = std::env::temp_dir().join(format!("hfc-client-lifecycle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    bridge.set_game_dir(Some(dir.clone()));
    bridge.init().unwrap();
    bridge.server_starting();
    let _ = bridge.class_closure();
    bridge.prepare_menu_contributions(MenuKind::Title, 640, 360);
    for _ in 0..5 {
        bridge.client_tick();
    }
    let mut frame = PlayerListFrame {
        width: 960,
        height: 540,
        online: true,
        header: Some(serde_json::json!("Initial header")),
        footer: Some(serde_json::json!("Initial footer")),
        players: (0..80)
            .rev()
            .map(|i| ListedPlayer {
                uuid: i as u128 + 1,
                name: format!("Player{i:04}"),
                latency: match i {
                    0 => -1,
                    1 => 150,
                    2 => 300,
                    3 => 600,
                    4 => 1000,
                    _ => i,
                },
                game_mode: 0,
                list_order: 0,
                team: Some(if i % 2 == 0 { "02_second" } else { "01_first" }.into()),
                show_hat: true,
                skin: format!("skins/test-{i}"),
                fallback_skin: "minecraft:entity/player/wide/steve".into(),
                display: Some(
                    serde_json::json!({"text":format!("Player{i:04}"),"color":"#55ff55"}),
                ),
            })
            .collect(),
    };
    let contains = |draws: &[GuiDraw], name: &str| {
        draws
            .iter()
            .any(|draw| matches!(draw, GuiDraw::Text { text, .. } if text.contains(name)))
    };
    bridge.sync_gui_dimensions(640, 360, 3, 0).unwrap();
    let mc = bridge
        .interp
        .execute_method(
            "net/minecraft/client/Minecraft",
            "getInstance",
            "()Lnet/minecraft/client/Minecraft;",
            &[],
        )
        .unwrap();
    let window = bridge
        .interp
        .execute_method(
            "net/minecraft/client/Minecraft",
            "getWindow",
            "()Lcom/mojang/blaze3d/platform/Window;",
            &[mc],
        )
        .unwrap();
    assert_eq!(
        bridge
            .interp
            .execute_method(
                "com/mojang/blaze3d/platform/Window",
                "getGuiScale",
                "()I",
                &[window]
            )
            .unwrap()
            .as_int(),
        3
    );
    bridge.sync_client_player_list(&frame).unwrap();
    let registered = bridge
        .register_client_command_literals(&["help".into()])
        .unwrap();
    assert!(
        registered
            .iter()
            .any(|literal| literal.path == ["tabbuso"] && literal.executable),
        "{registered:?}"
    );
    assert!(
        registered
            .iter()
            .any(|literal| literal.path == ["tabbuso", "config"] && literal.executable),
        "{registered:?}"
    );
    assert!(!registered.iter().any(|literal| literal.path == ["help"]));
    assert_eq!(
        bridge.intercept_client_command("tabbuso").unwrap(),
        Flow::Cancel
    );
    assert!(
        bridge
            .take_client_chat()
            .iter()
            .any(|(component, _)| component.to_string().contains("Tabbuso"))
    );
    assert_eq!(
        bridge
            .intercept_run_command_click("/tabbuso config", false)
            .unwrap(),
        Flow::Cancel
    );
    bridge.client_tick();
    assert!(bridge.current_screen().is_some());
    let preview = bridge.render_screen(640, 360, 0.).unwrap().unwrap();
    assert!(contains(&preview, "Live preview"));
    assert!(contains(&preview, "Player0000"));
    assert!(!contains(&preview, "Offline preview"));
    assert!(!contains(&preview, "|||"));
    for sprite in [
        "ping_unknown",
        "ping_1",
        "ping_2",
        "ping_3",
        "ping_4",
        "ping_5",
    ] {
        assert!(preview.iter().any(|draw| matches!(draw, GuiDraw::Blit { texture, width, height, .. } if texture.ends_with(sprite) && *width > 0 && *height > 0)), "missing {sprite}");
    }
    bridge.close_screen();
    assert_eq!(
        bridge.intercept_client_command("tabbuso config").unwrap(),
        Flow::Cancel
    );
    bridge.client_tick();
    assert!(bridge.current_screen().is_some());
    assert!(
        !bridge
            .render_screen(640, 360, 0.)
            .unwrap()
            .unwrap()
            .is_empty()
    );
    bridge.close_screen();

    let first = bridge.render_player_list(&frame).unwrap().unwrap();
    assert!(contains(&first, "Player0000"));
    assert!(first.iter().any(|draw| matches!(draw,
        GuiDraw::PlayerFace { skin, fallback, .. }
        if skin == "skins/test-79" && fallback == "minecraft:entity/player/wide/steve"
    )));
    assert_eq!(
        first
            .iter()
            .filter(|draw| matches!(draw, GuiDraw::PlayerFace { .. }))
            .count(),
        80
    );
    let names: Vec<_> = first
        .iter()
        .filter_map(|draw| match draw {
            GuiDraw::Text { text, .. } if text.starts_with("Player") => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        names,
        (0..80)
            .filter(|i| i % 2 == 1)
            .chain((0..80).filter(|i| i % 2 == 0))
            .map(|i| format!("Player{i:04}"))
            .collect::<Vec<_>>()
    );
    assert!(contains(&first, "Initial header"));
    assert!(contains(&first, "Initial footer"));
    frame.players[79].name = "ChangedName".into();
    frame.players[79].display = Some(serde_json::json!({"text":"ChangedName","color":"#ff5555"}));
    frame.players[79].team = Some("01_first".into());
    frame.players[78].team = Some("02_second".into());
    frame.players[77].team = None;
    frame.players[0].list_order = 5;
    frame.players[1].game_mode = 3;
    let mut expected = frame.players.clone();
    expected.sort_by_key(|p| {
        (
            std::cmp::Reverse(p.list_order),
            p.game_mode == 3,
            p.team.clone().unwrap_or_default(),
            p.name.to_ascii_lowercase(),
        )
    });
    let expected: Vec<_> = expected.into_iter().map(|p| p.name).collect();
    frame.header = Some(serde_json::json!("Changed header"));
    frame.footer = Some(serde_json::json!("Changed footer"));
    for _ in 0..5 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        bridge.client_tick();
    }
    let bridge = std::sync::Arc::new(std::sync::Mutex::new(bridge));
    let mut job = hfc_runtime::snapshot::SnapshotJob::default();
    let worker_bridge = bridge.clone();
    assert!(
        job.start(move || worker_bridge
            .lock()
            .unwrap()
            .render_player_list(&frame)
            .unwrap()
            .unwrap())
            .unwrap()
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let updated = loop {
        assert!(std::time::Instant::now() < deadline);
        if let Some(result) = job.poll() {
            break result.unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    };
    let names: Vec<_> = updated
        .iter()
        .filter_map(|draw| match draw {
            GuiDraw::Text { text, .. } if text.starts_with("Player") || text == "ChangedName" => {
                Some(text.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(names, expected);
    assert!(contains(&updated, "ChangedName"));
    assert!(!contains(&updated, "Player0000"));
    assert!(contains(&updated, "Changed header"));
    assert!(contains(&updated, "Changed footer"));
    let mut bridge = bridge.lock().unwrap();
    bridge.set_player_list_visible(false).unwrap();
    assert_eq!(
        bridge.intercept_client_command("tabbuso config").unwrap(),
        Flow::Cancel
    );
    bridge.client_tick();
    assert!(bridge.current_screen().is_some());
    let preview = bridge.render_screen(640, 360, 0.).unwrap().unwrap();
    assert!(
        contains(&preview, "Live preview"),
        "connected screen did not render a live preview"
    );
    assert!(contains(&preview, "ChangedName"));
    assert!(!contains(&preview, "Offline preview"));
    bridge.close_screen();
    bridge.reset_player_list();
    assert_eq!(
        bridge.intercept_client_command("tabbuso config").unwrap(),
        Flow::Cancel
    );
    bridge.client_tick();
    let offline = bridge.render_screen(640, 360, 0.).unwrap().unwrap();
    assert!(contains(&offline, "Offline preview"));
    assert!(!contains(&offline, "ChangedName"));
    std::fs::remove_dir_all(dir).unwrap();
}
