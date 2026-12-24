# Compatibility audit: connected screen and shared host semantics

Audited HFC baseline `186356e6604b7e6294572be1f91eb5a47197731f`, Horizon
`16714d7c6d99099386370c45536b616128136837`, and original Tabbuso source
`6f51a41a18abf569eab97dbd1c211c4b3ca40ca8` (multiversion, 26.3).
Line references below refer to those baseline revisions, not to the edited files.

## Findings

| Finding | Baseline evidence | Disposition |
| --- | --- | --- |
| Offline preview and its text ping indicator | [Original 26.3 TabConfigScreen.java:147–175, 178–207](https://github.com/Magg27/Tabbuso/blob/6f51a41a18abf569eab97dbd1c211c4b3ca40ca8/multiversion/native/26.3/tabbuso/src/main/java/au/magg/tabbuso/TabConfigScreen.java#L147-L207) | The real mod draws Player_1 etc. and green triple pipes when the live condition is false. HFC did not draw a replacement preview. The live condition depends on non-null level and connection. No mod source changed. |
| Connection scoped to overlay extraction, not world lifetime | [HFC player_list.rs:246–250, 372–399](https://github.com/Magg27/horizon-fabric-compatibility/blob/186356e6604b7e6294572be1f91eb5a47197731f/crates/hfc-runtime/src/bridge/player_list.rs#L246-L399), [builtins.rs:7059–7115](https://github.com/Magg27/horizon-fabric-compatibility/blob/186356e6604b7e6294572be1f91eb5a47197731f/crates/hfc-runtime/src/builtins.rs#L7059-L7115) | Introduced in 4ab275c; persisted through 19066d1 and later caching. Decoupled projection from overlay rendering, use a shared listener, update while Tab is closed, clear on reset. |
| Missing Hud field and synthetic level at singleton creation | [HFC builtins.rs:7121–7175](https://github.com/Magg27/horizon-fabric-compatibility/blob/186356e6604b7e6294572be1f91eb5a47197731f/crates/hfc-runtime/src/builtins.rs#L7121-L7175), [original PlayerListProfileMixin.java:40–51](https://github.com/Magg27/Tabbuso/blob/6f51a41a18abf569eab97dbd1c211c4b3ca40ca8/multiversion/native/26.3/tabbuso/src/main/java/au/magg/tabbuso/mixin/PlayerListProfileMixin.java#L40-L51) | World state no longer initialized as if connected. Host overlay accessible through real Hud.getTabList bytecode. |
| Host only produced snapshot when key/overlay enabled | [Horizon scoreboard.rs:862–974](https://github.com/Magg27/horizon/blob/16714d7c6d99099386370c45536b616128136837/crates/horizon-client/src/game/scoreboard.rs#L862-L974) | Added a bounded idle-worker sync, independent of overlay enablement; uses same roster source and existing worker mutex. Initial extraction remains asynchronous. |
| Comparator-specific mixin static initialization | [HFC player_list.rs:267–297](https://github.com/Magg27/horizon-fabric-compatibility/blob/186356e6604b7e6294572be1f91eb5a47197731f/crates/hfc-runtime/src/bridge/player_list.rs#L267-L297) | Replace manual PLAYER_COMPARATOR copying (4ab275c) with static Shadow owner resolution matching descriptor and staticness. The simple unique-target case is covered, not every Mixin remapping/alias case. |
| Explicit Farmer's Delight class references in runtime | [HFC blocks.rs:228–319, 1288–1394](https://github.com/Magg27/horizon-fabric-compatibility/blob/186356e6604b7e6294572be1f91eb5a47197731f/crates/hfc-runtime/src/bridge/blocks.rs#L1288-L1394) | Introduced in 4a1e82b. Four references in gameplay, four in debug helpers. Host now reads and writes actual menu Slot objects. Fixture test helpers take class names from tests. |
| Fixed OptionInstance.get and default GUI scale | [HFC builtins.rs:7469–7479](https://github.com/Magg27/horizon-fabric-compatibility/blob/186356e6604b7e6294572be1f91eb5a47197731f/crates/hfc-runtime/src/builtins.rs#L7469-L7479) | Introduced in 7504d75. Get reads receiver value, host sends real GUI dimensions and configured scale. Framebuffer dimensions derived from GUI dimensions and scale may round. |
| Opt-in mouse retry | [HFC screen.rs:338–372](https://github.com/Magg27/horizon-fabric-compatibility/blob/186356e6604b7e6294572be1f91eb5a47197731f/crates/hfc-runtime/src/bridge/screen.rs#L338-L372), [Original Tabbuso screen:125–144](https://github.com/Magg27/Tabbuso/blob/6f51a41a18abf569eab97dbd1c211c4b3ca40ca8/multiversion/native/26.3/tabbuso/src/main/java/au/magg/tabbuso/TabConfigScreen.java#L125-L144) | Introduced in 1fbdd83: a false-returning left click could run a second event with legacy number zero. Removed; correct SDL primary number remains one. Original source uses zero for drag checks; those checks may not work with correct SDL events until the mod fixes them. |
| Other known partial state | [HFC builtins.rs:7132–7151, 7190](https://github.com/Magg27/horizon-fabric-compatibility/blob/186356e6604b7e6294572be1f91eb5a47197731f/crates/hfc-runtime/src/builtins.rs#L7132-L7195), [Horizon scoreboard.rs:953–970](https://github.com/Magg27/horizon/blob/16714d7c6d99099386370c45536b616128136837/crates/horizon-client/src/game/scoreboard.rs#L953-L970) | Remaining: local player, render distance, fullscreen, shift state, dimension/world contents, full scoreboard/objectives, unlisted roster, skin representation, and display-name provenance (host computed formatted name used as an explicit display name). These must not be described as complete vanilla semantics. |

## Scope and verification

Searched production source across both forks for Tabbuso, its Java package,
EarthMC, known targeted mod names and explicit class identifiers. No
Tabbuso/EarthMC-specific class or ID in production at baseline or after the
changes; Tabbuso strings are present in fixture tests. Iceberg, Prism and JamLib
event adapters are shared library adapters allowed by CONTRIBUTING.md.
Minecraft and Fabric Loader's own IDs in metadata are legitimate platform IDs.
This source-wide search and targeted semantic audit is not an exhaustive
proof that every interpreter builtin faithfully implements its API. The
installer remains distinct from the experimental runtime.

Checked open preview issues in both forks and upstreams: none returned.
Attempted the required new fork issue, but GitHub declined because issues are
disabled. No upstream PR opened.

Downloaded the genuine Minecraft 26.3 client and libraries and Java 25
runtime into scratch; compiled original 26.3 Java source from the cited
Tabbuso revision with its real loader, Mixin and Mod Menu dependencies.
The fixture is the native 26.3 source jar, not the user-installed universal
distribution; universal bootstrap and live GPU rendering were not retested.

- Baseline real lifecycle failed the new connected preview assertion.
- Fixed lifecycle asserts live preview before the first Tab extraction and
  after release, actual names, all six vanilla ping sprite bands, offline
  after disconnect, commands, chat links and held player-list updates.
- Real vanilla SimpleContainer/Slot test asserts a host slot maps to the
  actual slot's container index, and empty/wrong-index handling.
- Eight mixin integration tests passed on the genuine classpath; 56 runtime
  unit tests passed. The explicit ignored real-classpath tests were run.
- Horizon client `cargo check -p horizon-client --no-default-features` passed.
- Full workspace run stopped at four bridge tests requiring missing local
  Fabric API, Iceberg, JamLib and mod fixtures. No assertions were weakened.

No game, JDK, third-party jars, test worlds or credentials are committed.
