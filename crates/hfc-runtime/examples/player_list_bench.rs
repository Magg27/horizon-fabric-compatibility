use hfc_runtime::bridge::{ListedPlayer, PlayerListFrame};
use hfc_runtime::discovery::bridge_with_vanilla;
use hfc_runtime::snapshot::SnapshotJob;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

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
    println!(
        "startup VFS writes/bytes: {:?}",
        bridge.interp.heap.fs.disk_write_totals()
    );
    let bridge = Arc::new(Mutex::new(bridge));
    let asynchronous = std::env::var_os("HFC_BENCH_ASYNC").is_some();
    let rich = std::env::var_os("HFC_BENCH_RICH").is_some();
    let reverse = std::env::var_os("HFC_BENCH_REVERSE").is_some();
    let teams = std::env::var_os("HFC_BENCH_TEAMS").is_some();
    let continuous = std::env::var_os("HFC_BENCH_CONTINUOUS").is_some();
    let reopen = std::env::var_os("HFC_BENCH_REOPEN").is_some();
    for count in [1, 80, 300, 600] {
        if !continuous {
            bridge.lock().unwrap().reset_player_list();
        }
        for _ in 0..5 {
            bridge.lock().unwrap().client_tick();
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let mut frame = PlayerListFrame {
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
                list_order: if teams { 0 } else { i },
                team: teams.then(|| format!("group_{}", i % 4)),
                show_hat: true,
                skin: "minecraft:entity/player/wide/steve".into(),
                fallback_skin: "minecraft:entity/player/wide/steve".into(),
                display: Some(if rich {
                    serde_json::json!({"text":"", "extra":[{"text":format!("Player{i:04}"), "color":"#55ff55", "bold":true},{"object":"atlas","atlas":"minecraft:gui","sprite":"minecraft:icon/link","fallback":"[link]"}]})
                } else { serde_json::json!(format!("Player{i:04}")) }),
            }}).collect(),
        };
        if std::env::var_os("HFC_BENCH_ORDERED").is_some() {
            frame.players.sort_by_key(|p| {
                (
                    p.list_order.wrapping_neg(),
                    p.game_mode == 3,
                    p.team.clone().unwrap_or_default(),
                    p.name.to_ascii_lowercase(),
                )
            });
        }
        let before = bridge.lock().unwrap().interp.heap.fs.disk_write_totals();
        for run in 0..3 {
            if reopen && run != 0 {
                bridge
                    .lock()
                    .unwrap()
                    .set_player_list_visible(false)
                    .unwrap();
                for _ in 0..5 {
                    bridge.lock().unwrap().client_tick();
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
            let start = Instant::now();
            let draws = if asynchronous {
                let mut job = SnapshotJob::default();
                let frame = frame.clone();
                let bridge = Arc::clone(&bridge);
                assert!(
                    job.start(move || bridge
                        .lock()
                        .unwrap()
                        .render_player_list(&frame)
                        .unwrap()
                        .unwrap())
                        .unwrap()
                );
                let submit = start.elapsed();
                let mut max_poll = Duration::ZERO;
                let draws = loop {
                    let poll = Instant::now();
                    let result = job.poll();
                    max_poll = max_poll.max(poll.elapsed());
                    if let Some(result) = result {
                        break result.unwrap();
                    }
                    std::thread::sleep(Duration::from_millis(1));
                };
                println!("  async submit={submit:?} max_poll={max_poll:?}");
                draws
            } else {
                bridge
                    .lock()
                    .unwrap()
                    .render_player_list(&frame)
                    .unwrap()
                    .expect("accepted player list")
            };
            println!(
                "{count} players run {run}: {:?}, {} draws",
                start.elapsed(),
                draws.len()
            );
            let names = draws.iter().filter(|d| matches!(d, hfc_runtime::minecraft::GuiDraw::Text { text, .. } if text.contains("Player"))).count();
            println!("  player-name draws: {names}");
            assert_eq!(names, count as usize, "player list dropped rows");
            if teams {
                let actual: Vec<_> = draws
                    .iter()
                    .filter_map(|draw| match draw {
                        hfc_runtime::minecraft::GuiDraw::Text { text, .. }
                            if text.starts_with("Player") =>
                        {
                            Some(text.as_str())
                        }
                        _ => None,
                    })
                    .collect();
                let mut expected: Vec<_> = (0..count).collect();
                expected.sort_by_key(|n| (n % 4, *n));
                let expected: Vec<_> = expected
                    .into_iter()
                    .map(|n| format!("Player{n:04}"))
                    .collect();
                for (actual, expected) in actual.iter().zip(&expected) {
                    assert!(
                        actual.starts_with(expected),
                        "incorrect team order: {actual} versus {expected}"
                    );
                }
                assert_eq!(actual.len(), expected.len());
            }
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
        if count > 1 && std::env::var_os("HFC_BENCH_LIVE").is_some() {
            live(
                &bridge,
                frame.clone(),
                std::env::var_os("HFC_BENCH_ASYNC_TICKS").is_some(),
            );
        }
        let after = bridge.lock().unwrap().interp.heap.fs.disk_write_totals();
        println!(
            "{count} players extraction VFS writes/bytes: ({}, {})",
            after.0 - before.0,
            after.1 - before.1
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

fn live(
    bridge: &Arc<Mutex<hfc_runtime::bridge::FabricBridge>>,
    mut frame: PlayerListFrame,
    async_ticks: bool,
) {
    use hfc_runtime::minecraft::GuiDraw;
    let mut job = SnapshotJob::<Option<Vec<GuiDraw>>>::default();
    let mut samples = Vec::new();
    let mut intervals = Vec::new();
    let mut previous = Instant::now();
    let mut next_tick = previous;
    let mut next_extract = previous;
    let mut pending = 0usize;
    let mut submitted = 0;
    let mut completed = 0;
    let mut ticks = 0;
    let mut busy = 0;
    let mut cache = Vec::new();
    let mut headers = std::collections::BTreeSet::new();
    let before = bridge.lock().unwrap().interp.heap.object_count();
    let started = previous;
    while completed < 12 || pending > 0 || job.busy() {
        let start = Instant::now();
        intervals.push(start.duration_since(previous));
        previous = start;
        if let Some(result) = job.poll() {
            if let Some(draws) = result.unwrap() {
                let names = draws
                    .iter()
                    .filter(|d| matches!(d, GuiDraw::Text { text, .. } if text.contains("Player")))
                    .count();
                assert_eq!(names, frame.players.len());
                for draw in &draws {
                    if let GuiDraw::Text { text, .. } = draw
                        && text.contains("Live update ")
                    {
                        headers.insert(text.clone());
                    }
                }
                cache = draws;
                completed += 1;
            }
        }
        if submitted < 12 {
            while start >= next_tick {
                pending += 1;
                next_tick += Duration::from_millis(50);
            }
        }
        if pending > 0 && !job.busy() {
            let count = pending.min(4);
            if async_ticks {
                let bridge = Arc::clone(bridge);
                assert!(
                    job.start(move || {
                        let mut bridge = bridge.lock().unwrap();
                        for _ in 0..count {
                            bridge.client_tick();
                        }
                        None
                    })
                    .unwrap()
                );
            } else {
                let mut bridge = bridge.lock().unwrap();
                for _ in 0..count {
                    bridge.client_tick();
                }
            }
            ticks += count;
            pending -= count;
        } else if job.busy() && pending > 0 {
            busy += 1;
        }
        if submitted < 12 && start >= next_extract && !job.busy() && pending == 0 {
            frame.header = Some(serde_json::json!(format!("Live update {submitted}")));
            for p in &mut frame.players {
                p.latency = (p.latency + 1) % 200;
            }
            let bridge = Arc::clone(bridge);
            let snapshot = frame.clone();
            assert!(
                job.start(move || Some(
                    bridge
                        .lock()
                        .unwrap()
                        .render_player_list(&snapshot)
                        .unwrap()
                        .unwrap()
                ))
                .unwrap()
            );
            submitted += 1;
            next_extract = start + Duration::from_millis(250);
        }
        if !async_ticks {
            std::hint::black_box(cache.clone());
        } else {
            std::hint::black_box(&cache);
        }
        samples.push(start.elapsed());
        assert!(started.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_micros(4167).saturating_sub(start.elapsed()));
    }
    samples.sort_unstable();
    intervals.sort_unstable();
    let after = bridge.lock().unwrap().interp.heap.object_count();
    assert!(
        headers.len() >= 2,
        "held list never refreshed changed headers: {headers:?}"
    );
    println!(
        "live players={} observed_headers={} async_ticks={async_ticks} updates={completed} ticks={ticks} busy_frames={busy} frames={} main_p99={:?} main_max={:?} interval_p99={:?} interval_max={:?} heap_delta={} duration={:?}",
        frame.players.len(),
        headers.len(),
        samples.len(),
        samples[samples.len() * 99 / 100],
        samples.last().unwrap(),
        intervals[intervals.len() * 99 / 100],
        intervals.last().unwrap(),
        after.saturating_sub(before),
        started.elapsed()
    );
}
