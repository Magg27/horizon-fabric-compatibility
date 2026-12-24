# Player-list team ordering and first-open delay

Live feedback after HFC 98d9b18 reported missing server team grouping and a native list briefly visible on first open. The supplied opt-in frame profile showed extraction callbacks around 260–310 ms, with sustained heap-slot growth and recurring snapshot construction before the first accepted draw list. It did not measure the instant the key was pressed.

A real-classpath test using the unchanged 26.3 fixture confirmed that the existing Java comparator already correctly sorts unequal list priorities and alphabetically sorts equal-priority players even with reversed input. A new test supplying interleaved team membership failed with alphabetical-only output before projection. It passed after the runtime began calling Minecraft's real scoreboard membership methods. The test then changes memberships, removes a membership, renames a player, changes list priority and marks a spectator, and asserts the full resulting rendered sequence. No mod-specific production code or ranking policy was added.

The host projects team names from its network scoreboard, and provides the otherwise unordered listed-player collection in the existing vanilla comparator order, without applying the native overlay's 80-player display cap. The mod still runs its own Java sort. Full scoreboard and team styling semantics remain outside this projection.

The first-open worker can process up to four deferred ticks alongside extraction. A first empty result retries after 50 ms, but subsequent empty results retain the 250 ms refresh cadence. The native HUD remains correct while no mod has actually returned a cancelling draw list; no hidden overlay calls or stale display lists are used. HFC_PROFILE_FRAME now records first accepted elapsed time and empty-result counters.

## Measurements

Unchanged 26.3 test jar, rich names, equal list priority and four scoreboard teams, reversed roster input compared with host-equivalent ordered input. Each test renders the complete population and verifies the team/name order. CPU extraction only; not an end-to-end GPU frame measurement.

| Players | Reversed input, first extraction | Ordered input, first extraction |
| --- | ---: | ---: |
| 80 | 69.36 ms | 43.57 ms |
| 300 | 265.52 ms | 134.33 ms |
| 600 | 568.93 ms | 321.12 ms |

The table reports medians of three sequential pairs using the same release binary after compilation finished. Every run rendered every row. At 600 players, reversing the input produced 6,782 calls to the comparator’s team-key extractor in the method profile, contributing substantially to the interpreted callback cost. Actual first-open latency in the live client still needs measurement. There is still no general tracing GC; this change does not resolve the heap growth from the previous live trace.

Reproduce with the same compatible runtime fixture:

```bash
cargo build --release -p hfc-runtime --example player_list_bench
export HFC_BENCH_CONTINUOUS=1 HFC_BENCH_RICH=1 HFC_BENCH_TEAMS=1 HFC_BENCH_REVERSE=1
HFC_PROFILE_PLAYER_LIST=1 target/release/examples/player_list_bench /path/to/mod.jar
HFC_BENCH_ORDERED=1 HFC_PROFILE_PLAYER_LIST=1 target/release/examples/player_list_bench /path/to/mod.jar
```

Verification: 56 runtime unit tests, real client lifecycle with team projection and mutations, JVM differential and eight mixin tests passed. Horizon client and renderer test targets type-checked. GPU rendering and the linked Horizon test binaries were not run. The full workspace test run stopped at four bridge tests because the pinned Fabric API, JamLib and Iceberg fixture jars were absent; no assertions or fixture requirements were weakened. The full workspace format check reports existing formatting differences in unchanged source; modified hunks were formatted. GitHub issues are disabled on the HFC repository, so opening the requested tracking issue was unavailable.
