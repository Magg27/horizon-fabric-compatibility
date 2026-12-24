# Player-list invocation and HUD replay

The live frame profile after the team-order patch recorded 19 first accepted lists, with 164–261 ms elapsed (181 ms median), versus the previously reported roughly 800–1000 ms. The user reported correct grouping, 240 FPS capped while not displaying the mod overlay and 210–220 FPS while displaying it. Recurring callback time was typically 130–150 ms; replay averaged about 0.7–0.8 ms in many two-second intervals. The trace reached 2.87 million heap slots. The fallback remains visible until a fresh cancelling extraction supplies draws; the runtime cannot assume any particular mod cancels on a future invocation.

The real-classpath method profile showed considerable repeated invocation work, including formatted-character sink calls. The interpreter now borrows contiguous operand arguments rather than allocating their own vector, takes a direct concrete method lookup before the existing hierarchy traversal, and reuses cleared local and operand vectors by nested frame depth. Capacity above 1024 slots is not retained. Builtins, initialization, exceptions, mixin dispatch and the hierarchy fallback still execute as before. This reduces transient Rust allocations, not Java heap growth.

Five alternating before/after pairs ran pinned to CPU 4, using the same unmodified 26.3 mod fixture and rich names, four teams and ordered snapshots. Each invocation ends and reopens the overlay between runs. The medians of 15 extractions per roster are:

| Players | Before | After |
| --- | ---: | ---: |
| 80 | 39.51 ms | 39.46 ms |
| 300 | 137.14 ms | 120.18 ms |
| 600 | 285.13 ms | 259.65 ms |

Median total process CPU time (including initialization and all four roster sizes) fell from 2.4641 s to 2.0734 s, 15.9%. Unpinned timing runs were noisy and showed mixed results. All runs verified row counts, ordering and rich text. These are extraction benchmarks, not measurements of Horizon's live frame rate or a guarantee of first-open latency.

The host indexes unique downloaded face textures when it extracts a draw list and retains those textures when replaying it, including immediately after submission. Geometry dependencies are gathered with hashed keys instead of repeated linear searches. Existing atlas relocation and dynamic-content checks remain in effect. HFC_PROFILE_FRAME now reports tab_skin_residency, tab_geometry_validate and tab_geometry_copy separately. The live performance impact of those host changes is not measured yet.

Verification: 56 runtime unit tests, the real Minecraft 26.3 client lifecycle with unchanged mod jar, the JVM differential test including nested wide argument invocations, and eight mixin tests passed with a Java 25 toolchain. Horizon client and its test targets type-checked. The downloaded-face deduplication test also ran in isolation against the real HFC GuiDraw type; linked Horizon test binaries and live GPU rendering were not run. The full workspace suite stopped at four bridge tests because the pinned Fabric API, JamLib and Iceberg fixture jars were absent. No fixture requirements or assertions were weakened. The branch format check reports existing formatting differences outside these changes; changed hunks were formatted. The HFC repository has GitHub Issues disabled.
