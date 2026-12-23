use hfc_runtime::bridge::{ListedPlayer, PlayerListFrame};
use hfc_runtime::discovery::bridge_with_vanilla;
use std::{path::PathBuf, time::Instant};

fn main() {
    let jar = PathBuf::from(std::env::args_os().nth(1).expect("mod jar"));
    let mut bridge = bridge_with_vanilla().expect("Minecraft installation");
    bridge.load_mod_jar(&jar).unwrap();
    let dir = std::env::temp_dir().join(format!(
        "hfc-tab-bench-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    bridge.set_game_dir(Some(dir.clone()));
    bridge.init().unwrap();
    assert!(bridge.has_player_list_hook());
    let rich = std::env::var_os("HFC_BENCH_RICH").is_some();
    let reverse = std::env::var_os("HFC_BENCH_REVERSE").is_some();
    let continuous = std::env::var_os("HFC_BENCH_CONTINUOUS").is_some();
    let reopen = std::env::var_os("HFC_BENCH_REOPEN").is_some();
    for count in [1, 80, 300, 600] {
        if !continuous {
            bridge.reset_player_list();
        }
        for _ in 0..5 {
            bridge.client_tick();
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let frame = PlayerListFrame {
            width: 960,
            height: 540,
            online: true,
            header: Some(serde_json::json!("Benchmark header")),
            footer: Some(serde_json::json!("Benchmark footer")),
            players: (0..count).map(|n| {
                let i = if reverse { count - 1 - n } else { n };
                ListedPlayer {
                uuid: i as u128 + 1,
                name: format!("Player{i:04}"),
                latency: i % 200,
                game_mode: 0,
                list_order: i,
                show_hat: true,
                skin: "minecraft:entity/player/wide/steve".into(),
                display: Some(if rich {
                    serde_json::json!({"text":"", "extra":[{"text":format!("Player{i:04}"), "color":"#55ff55", "bold":true},{"object":"atlas","atlas":"minecraft:gui","sprite":"minecraft:icon/link","fallback":"[link]"}]})
                } else { serde_json::json!(format!("Player{i:04}")) }),
            }}).collect(),
        };
        for run in 0..3 {
            if reopen && run != 0 {
                bridge.set_player_list_visible(false).unwrap();
                for _ in 0..5 {
                    bridge.client_tick();
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
            let start = Instant::now();
            let draws = bridge
                .render_player_list(&frame)
                .unwrap()
                .expect("accepted player list");
            println!(
                "{count} players run {run}: {:?}, {} draws",
                start.elapsed(),
                draws.len()
            );
            let names = draws.iter().filter(|d| matches!(d, hfc_runtime::minecraft::GuiDraw::Text { text, .. } if text.contains("Player"))).count();
            println!("  player-name draws: {names}");
            assert_eq!(names, count as usize, "player list dropped rows");
            if rich {
                let payloads: Vec<_> = draws
                    .iter()
                    .filter_map(|d| match d {
                        hfc_runtime::minecraft::GuiDraw::Text {
                            component: Some(component),
                            text,
                            ..
                        } if text.contains("Player") => Some(component.to_string()),
                        _ => None,
                    })
                    .collect();
                assert!(
                    payloads.iter().any(|p| p.contains("#55ff55")),
                    "lost name colour"
                );
                assert!(
                    payloads.iter().any(|p| p.contains("minecraft:icon/link")),
                    "lost inline sprite"
                );
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
