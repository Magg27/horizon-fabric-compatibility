use super::*;
const OVERLAY: &str = "net/minecraft/client/gui/components/PlayerTabOverlay";
const METHOD: &str = "extractRenderState";
const DESC: &str = "(Lnet/minecraft/client/gui/GuiGraphicsExtractor;ILnet/minecraft/world/scores/Scoreboard;Lnet/minecraft/world/scores/Objective;)V";
const CONNECTION: &str = "net/minecraft/client/multiplayer/ClientPacketListener";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedPlayer {
    pub uuid: u128,
    pub name: String,
    pub latency: i32,
    pub game_mode: i32,
    pub list_order: i32,
    pub team: Option<String>,
    pub show_hat: bool,
    pub skin: String,
    pub fallback_skin: String,
    pub display: Option<serde_json::Value>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerListFrame {
    pub width: i32,
    pub height: i32,
    pub online: bool,
    pub header: Option<serde_json::Value>,
    pub footer: Option<serde_json::Value>,
    pub players: Vec<ListedPlayer>,
}
#[derive(Default)]
pub(super) struct PlayerListState {
    visible: bool,
    players: HashMap<u128, (ListedPlayer, Value)>,
    connection: Option<(Value, Value)>,
    memberships: HashMap<String, String>,
    header: Option<(serde_json::Value, Value)>,
    footer: Option<(serde_json::Value, Value)>,
    snapshot: Option<PlayerListFrame>,
}

impl FabricBridge {
    pub fn reset_player_list(&mut self) {
        if let Err(error) = self.set_player_list_visible(false) {
            log::warn!("Fabric player list visibility callback failed: {error}");
        }
        self.tab_state = PlayerListState::default();
        self.interp.heap.client_connection = None;
        self.interp.heap.remove_singleton(CONNECTION);
        if let Some(id) = self
            .interp
            .heap
            .get_singleton("net/minecraft/client/Minecraft")
            && let Some(JavaObject::Instance { fields, .. }) = self.interp.heap.get_mut(id)
        {
            fields.insert("level".into(), Value::NULL);
        }
        if let Some(id) = self.interp.heap.get_singleton(OVERLAY)
            && let Some(JavaObject::Instance { fields, .. }) = self.interp.heap.get_mut(id)
        {
            fields.insert("header".into(), Value::NULL);
            fields.insert("footer".into(), Value::NULL);
        }
    }

    pub fn set_player_list_visible(&mut self, visible: bool) -> Result<()> {
        if self.tab_state.visible == visible {
            return Ok(());
        }
        let Some(overlay) = self.interp.heap.get_singleton(OVERLAY) else {
            return Ok(());
        };
        let result = self.interp.dispatch_host_head(
            OVERLAY,
            "setVisible",
            "(Z)V",
            &[Value::Object(Some(overlay)), Value::from_bool(visible)],
            ENTRYPOINT_BUDGET,
        );
        if result?.is_none() {
            self.tab_state.visible = visible;
            if let Some(JavaObject::Instance { fields, .. }) = self.interp.heap.get_mut(overlay) {
                fields.insert("visible".into(), Value::from_bool(visible));
            }
        }
        Ok(())
    }

    fn cached_tab_component(
        &mut self,
        old: Option<(serde_json::Value, Value)>,
        new: Option<&serde_json::Value>,
    ) -> Option<(serde_json::Value, Value)> {
        let new = new?;
        if old.as_ref().is_some_and(|(value, _)| value == new) {
            return old;
        }
        Some((new.clone(), self.tab_component(Some(new))))
    }

    pub fn has_player_list_hook(&self) -> bool {
        self.interp.has_host_head(OVERLAY, METHOD, DESC)
    }
    fn tab_instance(&mut self, class: &str, fields: &[(&str, Value)]) -> Value {
        Value::Object(Some(
            self.interp.heap.alloc(JavaObject::Instance {
                class_name: class.into(),
                fields: fields
                    .iter()
                    .map(|(name, v)| (name.to_string(), v.clone()))
                    .collect(),
            }),
        ))
    }
    fn tab_component(&mut self, value: Option<&serde_json::Value>) -> Value {
        value.map_or(Value::NULL, |node| {
            crate::gui_text::decode(&mut self.interp.heap, node, 0)
        })
    }
    fn tab_profile(&mut self, p: &ListedPlayer) -> Value {
        let uuid = self.tab_instance(
            "java/util/UUID",
            &[
                ("mostSigBits", Value::Long((p.uuid >> 64) as i64)),
                ("leastSigBits", Value::Long(p.uuid as i64)),
            ],
        );
        let name = Value::Object(Some(self.interp.heap.alloc_string(&p.name)));
        self.tab_instance(
            "com/mojang/authlib/GameProfile",
            &[("name", name), ("id", uuid)],
        )
    }

    fn tab_skin(&mut self, p: &ListedPlayer) -> Value {
        let texture = Value::Object(Some(self.interp.heap.alloc_string(&p.skin)));
        let fallback = Value::Object(Some(self.interp.heap.alloc_string(&p.fallback_skin)));
        self.tab_instance(
            "net/minecraft/world/entity/player/PlayerSkin",
            &[("texture", texture), ("hfcFallback", fallback)],
        )
    }

    fn tab_mode(&mut self, mode: i32) -> Value {
        self.interp.resolve_static_field(
            "net/minecraft/world/level/GameType",
            match mode {
                1 => "CREATIVE",
                2 => "ADVENTURE",
                3 => "SPECTATOR",
                _ => "SURVIVAL",
            },
        )
    }

    fn tab_player(&mut self, p: &ListedPlayer) -> Value {
        let profile = self.tab_profile(p);
        let skin = self.tab_skin(p);
        let display = self.tab_component(p.display.as_ref());
        let mode = self.tab_mode(p.game_mode);
        self.tab_instance(
            "net/minecraft/client/multiplayer/PlayerInfo",
            &[
                ("profile", profile),
                ("skin", skin),
                ("latency", Value::Int(p.latency)),
                ("gameMode", mode),
                ("tabListDisplayName", display),
                ("tabListOrder", Value::Int(p.list_order)),
                ("showHat", Value::from_bool(p.show_hat)),
            ],
        )
    }

    fn update_tab_player(&mut self, old: &ListedPlayer, p: &ListedPlayer, value: &Value) {
        if old == p {
            return;
        }
        let profile = (old.name != p.name).then(|| self.tab_profile(p));
        let skin =
            (old.skin != p.skin || old.fallback_skin != p.fallback_skin).then(|| self.tab_skin(p));
        let display = (old.display != p.display).then(|| self.tab_component(p.display.as_ref()));
        let mode = self.tab_mode(p.game_mode);
        if let Some(JavaObject::Instance { fields, .. }) =
            value.as_obj().and_then(|id| self.interp.heap.get_mut(id))
        {
            for (key, update) in [
                ("profile", profile),
                ("skin", skin),
                ("tabListDisplayName", display),
                ("gameMode", Some(mode)),
                ("latency", Some(Value::Int(p.latency))),
                ("tabListOrder", Some(Value::Int(p.list_order))),
                ("showHat", Some(Value::from_bool(p.show_hat))),
            ] {
                if let Some(update) = update {
                    fields.insert(key.into(), update);
                }
            }
        }
    }
    fn sync_tab_teams(
        &mut self,
        state: &mut PlayerListState,
        board: &Value,
        frame: &PlayerListFrame,
    ) -> Result<()> {
        const BOARD: &str = "net/minecraft/world/scores/Scoreboard";
        let memberships: HashMap<_, _> = frame
            .players
            .iter()
            .filter_map(|p| p.team.as_ref().map(|team| (p.name.as_str(), team.as_str())))
            .collect();
        let removed: Vec<_> = state
            .memberships
            .iter()
            .filter(|(name, team)| memberships.get(name.as_str()).copied() != Some(team.as_str()))
            .map(|(name, _)| name.clone())
            .collect();
        for name in removed {
            let value = Value::Object(Some(self.interp.heap.alloc_string(&name)));
            self.interp.execute_method(
                BOARD,
                "removePlayerFromTeam",
                "(Ljava/lang/String;)Z",
                &[board.clone(), value],
            )?;
            state.memberships.remove(&name);
        }
        for (name, team) in memberships {
            if state.memberships.get(name).is_some_and(|old| old == team) {
                continue;
            }
            let team_name = Value::Object(Some(self.interp.heap.alloc_string(team)));
            let mut value = self.interp.execute_method(
                BOARD,
                "getPlayerTeam",
                "(Ljava/lang/String;)Lnet/minecraft/world/scores/PlayerTeam;",
                &[board.clone(), team_name.clone()],
            )?;
            if value.is_null() {
                value = self.interp.execute_method(
                    BOARD,
                    "addPlayerTeam",
                    "(Ljava/lang/String;)Lnet/minecraft/world/scores/PlayerTeam;",
                    &[board.clone(), team_name],
                )?;
            }
            let player_name = Value::Object(Some(self.interp.heap.alloc_string(name)));
            self.interp.execute_method(
                BOARD,
                "addPlayerToTeam",
                "(Ljava/lang/String;Lnet/minecraft/world/scores/PlayerTeam;)Z",
                &[board.clone(), player_name, value],
            )?;
            state.memberships.insert(name.to_owned(), team.to_owned());
        }
        Ok(())
    }

    pub fn sync_client_player_list(&mut self, frame: &PlayerListFrame) -> Result<()> {
        if self.tab_state.snapshot.as_ref().is_some_and(|old| {
            old.online == frame.online
                && old.header == frame.header
                && old.footer == frame.footer
                && old.players == frame.players
        }) {
            return Ok(());
        }
        let mc = self.interp.execute_method(
            "net/minecraft/client/Minecraft",
            "getInstance",
            "()Lnet/minecraft/client/Minecraft;",
            &[],
        )?;
        let overlay = if let Some(id) = self.interp.heap.get_singleton(OVERLAY) {
            id
        } else {
            let id = self.interp.alloc_uninitialized(OVERLAY);
            self.interp.ensure_initialized(OVERLAY)?;
            let hud = self
                .interp
                .heap
                .get_singleton("net/minecraft/client/gui/Hud")
                .map(|id| Value::Object(Some(id)))
                .unwrap_or(Value::NULL);
            self.interp.execute_method(
                OVERLAY,
                "<init>",
                "(Lnet/minecraft/client/Minecraft;Lnet/minecraft/client/gui/Hud;)V",
                &[Value::Object(Some(id)), mc.clone(), hud],
            )?;
            let mut done = std::collections::HashSet::new();
            let hooks = self
                .interp
                .mixin_injectors
                .get(&(OVERLAY.into(), METHOD.into()))
                .cloned()
                .unwrap_or_default();
            for hook in hooks {
                let class = hook.mixin_class;
                if !hook.callback_static
                    && done.insert(class.clone())
                    && self.interp.loader.get_or_load(&class)?.is_some_and(|c| {
                        c.super_class.as_deref() == Some("java/lang/Object")
                            && c.methods.contains_key(&("<init>".into(), "()V".into()))
                    })
                {
                    self.interp.with_budget(ENTRYPOINT_BUDGET, |vm| {
                        vm.execute_method(&class, "<init>", "()V", &[Value::Object(Some(id))])
                    })?;
                }
            }
            self.interp.heap.set_singleton(OVERLAY, id);
            id
        };
        if let Some(hud) = self
            .interp
            .heap
            .get_singleton("net/minecraft/client/gui/Hud")
            && let Some(JavaObject::Instance { fields, .. }) = self.interp.heap.get_mut(hud)
        {
            fields.insert("tabList".into(), Value::Object(Some(overlay)));
        }
        let mut state = std::mem::take(&mut self.tab_state);
        state.header = self.cached_tab_component(state.header.take(), frame.header.as_ref());
        state.footer = self.cached_tab_component(state.footer.take(), frame.footer.as_ref());
        let header = state
            .header
            .as_ref()
            .map_or(Value::NULL, |(_, value)| value.clone());
        let footer = state
            .footer
            .as_ref()
            .map_or(Value::NULL, |(_, value)| value.clone());
        if let Some(JavaObject::Instance { fields, .. }) = self.interp.heap.get_mut(overlay) {
            fields.insert("minecraft".into(), mc.clone());
            fields.insert("header".into(), header);
            fields.insert("footer".into(), footer);
        }
        let mut players = HashMap::with_capacity(frame.players.len());
        let mut rows = Vec::with_capacity(frame.players.len());
        for player in &frame.players {
            let old = state.players.remove(&player.uuid);
            let value = if let Some((old_player, value)) = old {
                self.update_tab_player(&old_player, player, &value);
                value
            } else {
                self.tab_player(player)
            };
            rows.push(value.clone());
            players.insert(player.uuid, (player.clone(), value));
        }
        state.players = players;
        let list = Value::Object(Some(self.interp.heap.alloc_set(rows)));
        let (connection, board) = if let Some((connection, board)) = state.connection.clone() {
            if let Some(JavaObject::Instance { fields, .. }) = connection
                .as_obj()
                .and_then(|id| self.interp.heap.get_mut(id))
            {
                fields.insert("listedPlayers".into(), list);
                fields.insert("onlineMode".into(), Value::from_bool(frame.online));
            }
            (connection, board)
        } else {
            let board = self.tab_instance("net/minecraft/world/scores/Scoreboard", &[]);
            self.interp.execute_method(
                "net/minecraft/world/scores/Scoreboard",
                "<init>",
                "()V",
                &[board.clone()],
            )?;
            let connection =
                Value::Object(Some(match self.interp.heap.get_singleton(CONNECTION) {
                    Some(id) => id,
                    None => {
                        let id = self.interp.alloc_uninitialized(CONNECTION);
                        self.interp.heap.set_singleton(CONNECTION, id);
                        id
                    }
                }));
            let level = self.interp.heap.alloc_level(Level::new(true));
            if let Some(JavaObject::Instance { fields, .. }) =
                self.interp.heap.get_mut(connection.as_obj().unwrap())
            {
                fields.insert("listedPlayers".into(), list);
                fields.insert("scoreboard".into(), board.clone());
                fields.insert("onlineMode".into(), Value::from_bool(frame.online));
                fields.insert("level".into(), Value::Object(Some(level)));
            }
            if let Some(JavaObject::Instance { fields, .. }) =
                self.interp.heap.get_mut(mc.as_obj().unwrap())
            {
                fields.insert("level".into(), Value::Object(Some(level)));
            }
            state.connection = Some((connection.clone(), board.clone()));
            (connection, board)
        };
        let teams = self.sync_tab_teams(&mut state, &board, frame);
        self.tab_state = state;
        teams?;
        self.interp.heap.client_connection = connection.as_obj();
        self.tab_state.snapshot = Some(frame.clone());
        Ok(())
    }

    pub fn render_player_list(&mut self, frame: &PlayerListFrame) -> Result<Option<Vec<GuiDraw>>> {
        if !self.has_player_list_hook() {
            return Ok(None);
        }
        let start = std::time::Instant::now();
        let heap_before = self.interp.heap.object_count();
        self.sync_client_player_list(frame)?;
        let Some((_, board)) = self.tab_state.connection.clone() else {
            return Ok(None);
        };
        let Some(overlay) = self.interp.heap.get_singleton(OVERLAY) else {
            return Ok(None);
        };
        self.set_player_list_visible(true)?;
        let graphics = self
            .interp
            .heap
            .alloc_native(GuiGraphics::new(frame.width, frame.height));
        let prepared = start.elapsed();
        let hook_start = std::time::Instant::now();
        if std::env::var_os("HFC_PROFILE_METHODS").is_some() {
            self.interp.profile_methods = Some(Default::default());
        }
        let result = self.interp.dispatch_host_head(
            OVERLAY,
            METHOD,
            DESC,
            &[
                Value::Object(Some(overlay)),
                Value::Object(Some(graphics)),
                Value::Int(frame.width),
                board,
                Value::NULL,
            ],
            ENTRYPOINT_BUDGET,
        );
        let hook = hook_start.elapsed();
        if let Some(methods) = self.interp.profile_methods.take() {
            let mut rows: Vec<_> = methods.into_iter().collect();
            rows.sort_by_key(|(_, (_, time))| std::cmp::Reverse(*time));
            for ((class, method), (count, time)) in rows.into_iter().take(12) {
                eprintln!("{time:?} {count:6} {class}.{method}");
            }
        }
        let cancelled = result?.is_some();
        let draws = self
            .interp
            .heap
            .get_native_mut::<GuiGraphics>(graphics)
            .map(|g| std::mem::take(&mut g.draws))
            .unwrap_or_default();
        if std::env::var_os("HFC_PROFILE_PLAYER_LIST").is_some() {
            eprintln!(
                "HFC player list profile: prepare={prepared:?} callback={hook:?} total={:?} heap_before={heap_before} heap_after={}",
                start.elapsed(),
                self.interp.heap.object_count()
            );
        }
        Ok((cancelled && !draws.is_empty()).then_some(draws))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_updates_preserve_player_identity_and_allocations() {
        let mut bridge = FabricBridge::new();
        let mut player = ListedPlayer {
            uuid: 1,
            name: "Player".into(),
            latency: 5,
            game_mode: 0,
            list_order: 1,
            team: None,
            show_hat: true,
            skin: "minecraft:entity/player/wide/steve".into(),
            fallback_skin: "minecraft:entity/player/wide/steve".into(),
            display: Some(serde_json::json!({"text":"Player","bold":true})),
        };
        let value = bridge.tab_player(&player);
        let id = value.as_obj().unwrap();
        let fields = match bridge.interp.heap.get(id).unwrap() {
            JavaObject::Instance { fields, .. } => fields.clone(),
            _ => panic!("expected player"),
        };
        let count = bridge.interp.heap.object_count();
        for i in 0..20 {
            let old = player.clone();
            player.latency = i;
            player.list_order = i;
            player.show_hat = i % 2 == 0;
            bridge.update_tab_player(&old, &player, &value);
        }
        assert_eq!(count, bridge.interp.heap.object_count());
        let JavaObject::Instance {
            fields: updated, ..
        } = bridge.interp.heap.get(id).unwrap()
        else {
            panic!("expected player");
        };
        for key in ["profile", "skin", "tabListDisplayName"] {
            assert_eq!(updated[key], fields[key]);
        }
        assert_eq!(updated["latency"], Value::Int(19));
        assert_eq!(updated["tabListOrder"], Value::Int(19));
        assert_eq!(updated["showHat"], Value::from_bool(false));
    }
}
