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
    pub show_hat: bool,
    pub skin: String,
    pub display: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerListFrame {
    pub width: i32,
    pub height: i32,
    pub online: bool,
    pub header: Option<String>,
    pub footer: Option<String>,
    pub players: Vec<ListedPlayer>,
}
impl FabricBridge {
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
    fn tab_component(&mut self, s: Option<&str>) -> Value {
        let Some(s) = s else {
            return Value::NULL;
        };
        let text = Value::Object(Some(self.interp.heap.alloc_string(s)));
        let list = Value::Object(Some(self.interp.heap.alloc_list(Vec::new())));
        self.tab_instance(
            "net/minecraft/network/chat/MutableComponent",
            &[("text", text), ("siblings", list)],
        )
    }
    fn tab_player(&mut self, p: &ListedPlayer) -> Value {
        let uuid = self.tab_instance(
            "java/util/UUID",
            &[
                ("mostSigBits", Value::Long((p.uuid >> 64) as i64)),
                ("leastSigBits", Value::Long(p.uuid as i64)),
            ],
        );
        let name = Value::Object(Some(self.interp.heap.alloc_string(&p.name)));
        let profile = self.tab_instance(
            "com/mojang/authlib/GameProfile",
            &[("name", name), ("id", uuid)],
        );
        let texture = Value::Object(Some(self.interp.heap.alloc_string(&p.skin)));
        let skin = self.tab_instance(
            "net/minecraft/world/entity/player/PlayerSkin",
            &[("texture", texture)],
        );
        let display = self.tab_component(p.display.as_deref());
        let mode = self.interp.resolve_static_field(
            "net/minecraft/world/level/GameType",
            match p.game_mode {
                1 => "CREATIVE",
                2 => "ADVENTURE",
                3 => "SPECTATOR",
                _ => "SURVIVAL",
            },
        );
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
    pub fn render_player_list(&mut self, frame: &PlayerListFrame) -> Result<Option<Vec<GuiDraw>>> {
        if !self.has_player_list_hook() {
            return Ok(None);
        }
        if self.interp.heap.tab_connection.is_some() {
            return Ok(None);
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
            let comparator = self
                .interp
                .resolve_static_field(OVERLAY, "PLAYER_COMPARATOR");
            let mut done = std::collections::HashSet::new();
            for hook in self.interp.mixin_injectors[&(OVERLAY.into(), METHOD.into())].clone() {
                let class = hook.mixin_class;
                if self
                    .interp
                    .loader
                    .get_or_load(&class)?
                    .and_then(|c| c.fields.get("PLAYER_COMPARATOR"))
                    .is_some_and(|f| {
                        f.is_static
                            && f.descriptor == "Ljava/util/Comparator;"
                            && f.annotations
                                .iter()
                                .any(|a| a.type_name == "org/spongepowered/asm/mixin/Shadow")
                    })
                {
                    self.interp.static_singletons.insert(
                        (class.clone(), "PLAYER_COMPARATOR".into()),
                        comparator.clone(),
                    );
                }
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
        let header = self.tab_component(frame.header.as_deref());
        let footer = self.tab_component(frame.footer.as_deref());
        if let Some(JavaObject::Instance { fields, .. }) = self.interp.heap.get_mut(overlay) {
            fields.insert("minecraft".into(), mc);
            fields.insert("header".into(), header);
            fields.insert("footer".into(), footer);
        }
        let rows = frame.players.iter().map(|p| self.tab_player(p)).collect();
        let list = Value::Object(Some(self.interp.heap.alloc_list(rows)));
        let board = self.tab_instance("net/minecraft/world/scores/Scoreboard", &[]);
        self.interp.execute_method(
            "net/minecraft/world/scores/Scoreboard",
            "<init>",
            "()V",
            &[board.clone()],
        )?;
        let connection = self.tab_instance(
            CONNECTION,
            &[
                ("listedPlayers", list),
                ("scoreboard", board.clone()),
                ("onlineMode", Value::from_bool(frame.online)),
            ],
        );
        let graphics = self
            .interp
            .heap
            .alloc_native(GuiGraphics::new(frame.width, frame.height));
        self.interp.heap.tab_connection = connection.as_obj();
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
        self.interp.heap.tab_connection = None;
        let cancelled = result?.is_some();
        let draws = self
            .interp
            .heap
            .get_native::<GuiGraphics>(graphics)
            .map(|g| g.draws.clone())
            .unwrap_or_default();
        Ok((cancelled && !draws.is_empty()).then_some(draws))
    }
}
