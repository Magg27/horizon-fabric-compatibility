# Client lifecycle and held overlay verification

The failed client logs contained an ExceptionInInitializerError followed by NoClassDefFoundError for Minecraft. The first failing initializer was ByteBufCodecs, reached through Identifier, with an unavailable RSA KeyFactory. Both the known working 4ab275cf source and the reported failing 3fbb83b source reproduced the failure against the same mixed 26.3/26.4.1 installation and passed command and screen extraction with only 26.3. This isolated the failure to pre-existing classpath discovery selecting the lexically latest installed client JAR, not the intervening GUI optimization commits.

The host now supplies its own Minecraft version and Java major to shared discovery. Libraries are selected from the corresponding version manifest when available; installations without metadata still fall back to the installed library directory with a warning. Initializer failures additionally report the original cause. Launcher installations can contain only `runtime/jdk-25/lib/modules` without a `release` file. When that metadata is absent, discovery reads the class-file major of `java/lang/Object` from the actual module image rather than guessing from the directory name. The unchanged Tabbuso lifecycle passed against this module-only layout.

The held overlay regression initially failed even when a second extraction was requested after 250 ms. Java record equality was producing a lambda instead of a boolean. Generated equality now compares the record components, and the JVM differential case checks equal records, different records, null and a different type. Record hashCode and toString remain known divergences.

The host replays cached draws between extractions and schedules another extraction while the overlay remains visible. The minimum interval after completion is 250 ms, or four times the duration of the last extraction, whichever is greater. This limits repeated expensive work but is not a guarantee of smooth frame times. A full extraction remains synchronous.

With the unchanged Tabbuso 26.3 test fixture, the lifecycle regression checks initialization, server start, title preparation, client tick, command cancellation and chat feedback, menu clicks, settings extraction and updated player names/header/footer without closing the tab. Run it with:

```bash
HORIZON_MINECRAFT_DIR=/path/to/minecraft HFC_LIFECYCLE_MOD_JAR=/path/to/tabbuso.jar cargo test --release -p hfc-runtime --test client_lifecycle -- --nocapture
```

Without the fixture environment variable that test skips. The discovery unit test and JVM differential suite are independent of Tabbuso.

A rich continuous callback benchmark after the equality correction retained all 1, 80, 300 and 600 names and their styled payloads. In a shared build environment the 80-player runs were 166.6, 26.6 and 21.7 ms; the 300-player runs were 557.7, 107.3 and 89.3 ms; the 600-player runs were 1246.7, 777.9 and 140.1 ms. These are not GPU frame timings, and the concurrent compiler load makes comparisons to earlier measurements unreliable. Large lists can still stall on extraction.

The Horizon client and test targets type-checked. The launcher archive/executable validation tests passed in an isolated harness compiled from the corresponding source functions. Building the complete launcher test target was blocked by unavailable Fontconfig development files. The exact cause of the earlier import rejection was not reproduced; the importer now prefers native executable magic to ZIP probing and distinguishes missing API marks from invalid executable headers.

No Tabbuso source or JAR was changed.

## Renderer shutdown

The live 26.3 client reached Tabbuso's title initialization with a complete Java classpath, then panicked in Vulkan swapchain destruction while the render-submit thread still held a surface texture. The renderer's fields were dropped in declaration order, with the surface before the submit queue. Explicit shutdown now stops the frame-generation presenter and closes and joins the submit worker before the surface is dropped. Queue shutdown is idempotent and does not panic a second time if its worker has already failed. `HORIZON_SUBMIT_THREAD=0` is a diagnostic workaround for existing builds, not a compatibility requirement. The worker-join regression ran without a GPU; the exact NVIDIA windowed swapchain crash requires live validation.
