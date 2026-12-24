# Live player-list frame profile

Baseline: HFC 8cd2f38 and Horizon 43d6ed2. An unchanged 26.3 test mod and the installed Minecraft/JDK classpath were used. The original extraction worker benchmark with rich names measured first roster extraction of 29.32 ms (80), 106.01 ms (300) and 217.89 ms (600). Repeated unchanged lists were much cheaper. On the host, deferred client ticks could still run synchronously, and each cached draw list was deep-cloned, replayed, formatted, clipped and tessellated every frame. Singleplayer also acquired the interpreter mutex to check for block entities even with no registered entity blocks.

The host now serializes deferred ticks with extraction on the bounded worker lane while the tab is active. The main thread drains host requests when the interpreter is available. Optional tooltip rendering uses native fallbacks when busy; authoritative commands and gameplay hooks retain synchronous semantics. Registered block entity facts are published once after registration; content mods still receive their real block entity ticks. Stable HUD geometry is cached; an atlas/font/scale/size or sprite-rect change invalidates it. Dynamic item models, obfuscated strings, inline player objects and unresolved custom textures are conservatively replayed. Between refreshes, displayed face residency is maintained without rebuilding the entire host player snapshot.

A ping/order/hat update now preserves the original Java PlayerInfo, profile, skin and display component without constructing an unused replacement. The allocation regression test verifies zero new heap slots over 20 such changes. There is no general tracing garbage collector in HFC; the heap still accumulates Java objects retained or allocated during callbacks. No unsafe reclamation is attempted.

## Continuous CPU benchmark

Run from the HFC root with a compatible Minecraft installation and an unchanged test mod jar:

```bash
cargo build --release -p hfc-runtime --example player_list_bench
export HFC_BENCH_CONTINUOUS=1 HFC_BENCH_RICH=1 HFC_BENCH_LIVE=1 HFC_BENCH_ASYNC=1 HFC_PROFILE_PLAYER_LIST=1
target/release/examples/player_list_bench /path/to/mod.jar
HFC_BENCH_ASYNC_TICKS=1 target/release/examples/player_list_bench /path/to/mod.jar
```

240 Hz simulated host loop, 20 Hz ticks, 250 ms refresh submissions, 12 completed updates per population; every player's latency changes per update and the header changes. The synchronous-tick mode deep clones the published draws; asynchronous mode borrows them. Both modes use the new runtime allocation path, so this comparison isolates scheduling and draw ownership, not all changes relative to the previous commits.

| Players | Main p99 before mode | Main p99 async mode | Main max before mode | Main max async mode | Frame interval maximum before / async | Async heap slot growth |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 80 | 1.49 ms | 0.45 ms | 5.43 ms | 3.36 ms | 29.05 / 24.15 ms | 16,453 |
| 300 | 8.27 ms | 0.89 ms | 14.32 ms | 10.36 ms | 14.32 / 10.36 ms | 57,373 |
| 600 | 15.94 ms | 1.59 ms | 93.72 ms | 8.72 ms | 93.72 / 22.08 ms | 113,179 |

All populations retained their rows and observed multiple changed headers. Extraction VFS writes: zero. Real callback spikes still reached approximately 270 ms in the async 600-player run. Worker CPU contention and heap growth remain; the benchmark is not a GPU frame benchmark and does not measure the actual host geometry cache.

For the next live run, enable HFC_PROFILE_FRAME=1 and HFC_PROFILE_PLAYER_LIST=1. Frame summaries every two seconds include main frame, frame interval, game tick, Fabric tick, tab snapshot, submit and replay timing, geometry hits/builds and mutex-busy counts. Worker lines include wait, elapsed and heap slot counts. These diagnostics are off by default.

Verification: release HFC unit suite (55), real client lifecycle, JVM differential and eight mixin tests passed; the additional allocation regression passed separately. Horizon client and its test targets type-checked with no default features. The real GPU/launcher lifecycle and Horizon's linked test binaries were not executed in this environment.
