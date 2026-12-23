# GUI and player-list profiling

The release-mode `player_list_bench` example accepts a Fabric mod JAR that supplies a player-list render hook. It loads the installed Minecraft classes and real mod, initializes its entrypoints, then supplies deterministic player snapshots with 1, 80, 300 and 600 profiles. It checks the number of name draws against each snapshot. Rich mode also checks color and inline sprite preservation. This is a CPU callback benchmark, not a GPU or end-to-end frame benchmark.

```bash
export JAVA_HOME=/path/to/jdk25
export PATH="$JAVA_HOME/bin:$PATH"
export HORIZON_MINECRAFT_DIR=/path/to/minecraft
cargo build --release -p hfc-runtime --example player_list_bench
HFC_PROFILE_PLAYER_LIST=1 target/release/examples/player_list_bench /path/to/mod.jar
HFC_PROFILE_PLAYER_LIST=1 HFC_BENCH_REOPEN=1 target/release/examples/player_list_bench /path/to/mod.jar
HFC_BENCH_RICH=1 target/release/examples/player_list_bench /path/to/mod.jar
HFC_BENCH_CONTINUOUS=1 target/release/examples/player_list_bench /path/to/mod.jar
```

`HFC_PROFILE_METHODS=1` additionally reports the twelve methods with the greatest exclusive interpreted execution time. It adds instrumentation overhead and should not be enabled for timing comparisons. The first list in each process includes class initialization. Default mode repeats extraction against the same open list; reopen mode closes the list, advances five client ticks at 50 ms intervals and opens it again. Continuous mode retains the connection across list sizes.

## Measurements

Measured against Minecraft 26.3 and the unchanged Tabbuso 1.3.0-test.31 JAR. Baseline timings were captured before the GUI and VM changes using phase timers, with the same player counts and draw counts. Approximately 99% of the large-list time was spent in the interpreted callback; exclusive method profiling identified code-point append, style getters and formatted character traversal as hot paths.

| Players | Baseline median, ms | Final fresh snapshot, ms | Final repeated open-list extraction, ms (runs 2–3) | Final close/reopen, ms (runs 2–3) | Draws |
|---:|---:|---:|---:|---:|---:|
| 80 | 108.3 | 68.1 | 12.1–13.2 | 40.3–56.4 | 323 |
| 300 | 401.5 | 194.2 | 27.3–89.1 | 101.9–107.5 | 1203 |
| 600 | 837.1 | 455.4 | 81.6–90.3 | 199.6–276.1 | 2403 |

A final run after guarding the VM fast paths against registered Mixins measured fresh extraction at 36.6, 104.7 and 192.1 ms for 80, 300 and 600 players, respectively; repeated extraction at 5.3, 19.5–22.8 and 28.3–35.6 ms; and close/reopen at 25.9–26.6, 88.8–92.4 and 173.3–184.4 ms. The first one-player callback took 850.9 ms in that process.

Earlier post-optimization runs reached 12.5–14.3 ms for warm 300-player callbacks and 31.1–31.7 ms for warm 600-player callbacks, illustrating substantial measurement variation in the shared environment. All final rich, reopen and continuous scenarios retained their expected name counts. The first callback and full rebuilds can still stall a frame, and the cache is owned by the mod rather than forced on unrelated mods.

The rendering changes preserve styled component runs and inline objects, measure using the host font providers, keep fractional text origins and affine text poses, and intersect nested scissors. Rectangle and image transforms still use axis-aligned bounds; arbitrary rotated non-text geometry is not yet equivalent to Minecraft. The hosted overlay still falls back to Horizon for list objectives, and the host's existing skin-slot limit remains. Missing skin textures fall back to the matching default skin. The graphical results and multiplayer presentation require validation in a running Horizon instance.

## Verification

- `cargo test -p hfc-runtime --lib --test jvm_diff --test mixin_inject`: 51 unit tests, one differential suite and eight Mixin tests passed.
- `cargo test -p horizon-client-render --no-default-features --lib clip_since`: two tests passed.
- `cargo test -p horizon-client-render --no-default-features --lib clipping_a_gradient_preserves_interpolation_and_empty_bounds_draw_nothing`: one test passed.
- `cargo check -p horizon-client --no-default-features`: passed.

No mod source or mod JAR was modified.
