# Asynchronous player-list extraction

The baseline used the existing release-mode CPU benchmark with Minecraft 26.3
and the unchanged Tabbuso 1.3.0-test.31 fixture, in rich continuous mode.
The first 80/300/600-player extractions took 25.0/88.7/218.1 ms, with
24.1/83.8/211.2 ms spent inside the interpreted callback. The first one-player
callback took 344.2 ms including initialization. Moving data preparation
alone off-thread would not address these measurements.

The worker processes an owned host player snapshot under the existing
exclusive Fabric bridge mutex. It does not fork the interpreter, copy Java
references into another heap, run multiple callbacks concurrently or move
a live Game or GPU object to the worker. It publishes only completed draws.
There is at most one outstanding job. The native overlay is the fallback
until a result exists; closing invalidates that result, and resizing or
changing font settings prevents replay of an incompatible cached list.
The last valid result remains visible during refresh. Font provider
initialization runs on the worker when metrics change. Taking the completed
draw vector instead of cloning it leaves no duplicate draw payload in the
extractor's native heap object.

The regular client tick uses a nonblocking acquisition and accumulates
deferred ticks. Catch-up dispatches up to four per invocation, and another
extraction waits for catch-up. Mandatory synchronous game calls, including
commands, can still wait for the interpreter. The host still collects player
snapshots and replays draws on the frame thread. This is not a fully
asynchronous Fabric runtime and is not a GPU frame-time benchmark.

## CPU results

Final release-mode runs measured in the shared test environment:

| Players | Synchronous fresh (ms) | Synchronous warm (ms, runs 2–3) | Async fresh completion (ms) | Async warm completion (ms, runs 2–3) | Max async submit (ms) | Max poll (ms) | Draws |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 80 | 37.0 | 4.8–6.0 | 29.4 | 10.0–12.4 | 0.313 | 0.045 | 323 |
| 300 | 292.4 | 18.5–21.5 | 188.9 | 24.2–26.3 | 3.806 | 0.005 | 1203 |
| 600 | 202.1 | 34.2–34.4 | 215.7 | 38.2–38.4 | 2.301 | 0.003 | 2403 |

The sample is three runs per size, including a new player snapshot and two
repeated extractions. Submit includes cloning the benchmark snapshot and
starting a worker; poll measures each nonblocking completion check. Completion
includes callback time and polling at 1 ms intervals. Timing varies between
processes; these numbers do not establish a reduction in interpreter CPU
time. All snapshots retained every player-name draw and the rich colour and
inline sprite assertions. Host font loading, GPU replay, networking and real
game frame times are not measured by this benchmark.

## Disk and logging

The JVM logger builtin formerly answered enabled for all logging levels
and forwarded even debug/trace calls at INFO, including blank messages.
It now respects actual logger levels and no longer emits empty messages.
Desktop request payloads are not printed. Diagnostics for player-list phases
and method timings remain opt-in.

VFS counters record successful disk payload writes, without changing
truncating writes' durable atomic replacement or append behavior. Both
benchmark modes recorded one 160-byte write during the first one-player
scenario and zero payload writes during all 80/300/600-player extractions.
This does not measure all native Horizon or operating-system I/O; syscall
tracing was unavailable in the test environment. Arbitrary mod console
output and legitimate config writes are not suppressed.

Horizon imports copy the compatible base's prepared assets and tools,
using independent filesystem clones where supported and regular copies
otherwise. The launcher removes versions directly, not through Trash.
Existing build targets, imported versions, caches and other application
data can be much larger than logs. Unchanged free space after removal needs
filesystem/mount and open-deleted-file diagnostics on the actual machine.

## Verification

- 55 HFC runtime unit tests passed, including bounded worker submission,
  invalidation and the VFS payload counter.
- Real 26.3 client lifecycle fixture passed: commands and menu extraction,
  held header/footer/player-name update on the worker, then opening and
  rendering the config screen again on the same interpreter.
- JVM differential suite passed with the documented known divergences.
- Eight Mixin test functions passed; one skipped its absent AnimatedDoors
  fixture.
- Horizon client and test targets type-checked with default features
  disabled. The live GPU client was not launched here, and its test binary
  was not executed.

No mod source or JAR was changed. The pinned Minecraft version remains
26.3 (data version 5023), with the existing Java runtime discovery and
renderer shutdown fixes intact.
