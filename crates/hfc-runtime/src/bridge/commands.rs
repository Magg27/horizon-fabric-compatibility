use super::*;
use hfc_core::Error;
use std::collections::HashSet;

const LISTENER: &str = "net/minecraft/client/multiplayer/ClientPacketListener";
const SEND_COMMAND: &str = "sendCommand";
const COMMAND_DESCRIPTOR: &str = "(Ljava/lang/String;)V";

impl FabricBridge {
    pub fn take_client_chat(&mut self) -> std::collections::VecDeque<(serde_json::Value, bool)> {
        std::mem::take(&mut self.interp.heap.client_chat)
    }

    pub fn intercept_client_command(&mut self, command: &str) -> Result<Flow> {
        if !self
            .interp
            .has_host_head(LISTENER, SEND_COMMAND, COMMAND_DESCRIPTOR)
        {
            return Ok(Flow::Continue);
        }
        let listener = match self.interp.heap.get_singleton(LISTENER) {
            Some(listener) => listener,
            None => {
                let listener = self.interp.alloc_uninitialized(LISTENER);
                self.interp.heap.set_singleton(LISTENER, listener);
                listener
            }
        };
        let command = self.interp.heap.alloc_string(command);
        let cancelled = self.interp.dispatch_host_head(
            LISTENER,
            SEND_COMMAND,
            COMMAND_DESCRIPTOR,
            &[Value::Object(Some(listener)), Value::Object(Some(command))],
            ENTRYPOINT_BUDGET,
        )?;
        if cancelled.is_some() {
            log::debug!("Fabric client command cancelled by Mixin");
        }
        Ok(if cancelled.is_some() {
            Flow::Cancel
        } else {
            Flow::Continue
        })
    }
}

impl FabricBridge {
    pub fn intercept_run_command_click(&mut self, command: &str, insert: bool) -> Result<Flow> {
        const CHAT: &str = "net/minecraft/client/gui/screens/ChatScreen";
        const METHOD: &str = "handleComponentClicked";
        const DESC: &str = "(Lnet/minecraft/network/chat/Style;Z)Z";
        if !self.interp.has_host_head(CHAT, METHOD, DESC) {
            return Ok(Flow::Continue);
        }
        let screen = self.interp.alloc_uninitialized(CHAT);
        let command = self.interp.heap.alloc_string(command);
        let click = self.interp.heap.alloc(JavaObject::Instance {
            class_name: "net/minecraft/network/chat/ClickEvent$RunCommand".into(),
            fields: [("command".into(), Value::Object(Some(command)))].into(),
        });
        let style = self.interp.heap.alloc(JavaObject::Instance {
            class_name: "net/minecraft/network/chat/Style".into(),
            fields: [("clickEvent".into(), Value::Object(Some(click)))].into(),
        });
        let result = self.interp.dispatch_host_head(
            CHAT,
            METHOD,
            DESC,
            &[
                Value::Object(Some(screen)),
                Value::Object(Some(style)),
                Value::from_bool(insert),
            ],
            ENTRYPOINT_BUDGET,
        )?;
        Ok(if result.is_some() {
            Flow::Cancel
        } else {
            Flow::Continue
        })
    }
}

const DISPATCHER: &str = "com/mojang/brigadier/CommandDispatcher";
const ROOT: &str = "com/mojang/brigadier/tree/RootCommandNode";
const LITERAL: &str = "com/mojang/brigadier/tree/LiteralCommandNode";
const BUILDER: &str = "com/mojang/brigadier/builder/LiteralArgumentBuilder";
const HANDLE: &str = "(Lnet/minecraft/network/protocol/game/ClientboundCommandsPacket;)V";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientCommandLiteral {
    pub path: Vec<String>,
    pub executable: bool,
}

impl FabricBridge {
    pub fn register_client_command_literals(
        &mut self,
        server_roots: &[String],
    ) -> Result<Vec<ClientCommandLiteral>> {
        if !self
            .interp
            .has_host_tail(LISTENER, "handleCommands", HANDLE)
        {
            return Ok(Vec::new());
        }
        let hooks = self
            .interp
            .mixin_injectors
            .get(&(LISTENER.into(), "handleCommands".into()))
            .cloned()
            .unwrap_or_default();
        for hook in hooks.iter().filter(|hook| {
            hook.target_descriptor == HANDLE && hook.point == crate::mixin::InjectionPoint::Tail
        }) {
            let reads_packet = self
                .interp
                .loader
                .get_or_load(&hook.mixin_class)?
                .and_then(|class| {
                    class.methods.get(&(
                        hook.callback_method.clone(),
                        hook.callback_descriptor.clone(),
                    ))
                })
                .and_then(|method| method.code.as_ref())
                .is_none_or(|code| {
                    code.opcodes
                        .iter()
                        .any(|(_, opcode)| matches!(opcode, crate::class::Opcode::Aload(1)))
                });
            if reads_packet {
                return Err(Error::new(
                    "client command registration",
                    "command packet inspection is not implemented at the host boundary",
                ));
            }
        }
        let dispatcher = Value::Object(Some(self.interp.alloc_uninitialized(DISPATCHER)));
        self.interp.with_budget(ENTRYPOINT_BUDGET, |vm| {
            vm.execute_method(DISPATCHER, "<init>", "()V", std::slice::from_ref(&dispatcher))?;
            for name in server_roots {
                let name = Value::Object(Some(vm.heap.alloc_string(name)));
                let builder = vm.execute_method(BUILDER, "literal", "(Ljava/lang/String;)Lcom/mojang/brigadier/builder/LiteralArgumentBuilder;", &[name])?;
                vm.execute_method(DISPATCHER, "register", "(Lcom/mojang/brigadier/builder/LiteralArgumentBuilder;)Lcom/mojang/brigadier/tree/LiteralCommandNode;", &[dispatcher.clone(), builder])?;
            }
            Ok::<_, Error>(())
        })?;
        let listener = match self.interp.heap.get_singleton(LISTENER) {
            Some(listener) => listener,
            None => {
                let listener = self.interp.alloc_uninitialized(LISTENER);
                self.interp.heap.set_singleton(LISTENER, listener);
                listener
            }
        };
        if let Some(JavaObject::Instance { fields, .. }) = self.interp.heap.get_mut(listener) {
            fields.insert("commands".into(), dispatcher.clone());
        }
        self.interp.dispatch_host_tail(
            LISTENER,
            "handleCommands",
            HANDLE,
            &[Value::Object(Some(listener)), Value::NULL],
            ENTRYPOINT_BUDGET,
        )?;
        let root = self.interp.execute_method(
            DISPATCHER,
            "getRoot",
            "()Lcom/mojang/brigadier/tree/RootCommandNode;",
            &[dispatcher],
        )?;
        let mut result = Vec::new();
        let mut path = Vec::new();
        let mut visited = HashSet::new();
        self.collect_client_literals(root, &mut path, &mut visited, &mut result)?;
        result.retain(|literal| {
            literal.path.len() != 1
                || !server_roots.contains(&literal.path[0])
                || literal.executable
        });
        Ok(result)
    }

    fn collect_client_literals(
        &self,
        node: Value,
        path: &mut Vec<String>,
        visited: &mut HashSet<usize>,
        result: &mut Vec<ClientCommandLiteral>,
    ) -> Result<()> {
        let id = node
            .as_obj()
            .ok_or_else(|| Error::new("client command registration", "missing command node"))?;
        if path.len() >= 64 || !visited.insert(id) {
            return Ok(());
        }
        let Some(JavaObject::Instance { class_name, fields }) = self.interp.heap.get(id) else {
            return Err(Error::new(
                "client command registration",
                "invalid command node",
            ));
        };
        if class_name == LITERAL {
            let name = fields
                .get("literal")
                .and_then(Value::as_obj)
                .and_then(|id| self.interp.heap.get_string(id))
                .ok_or_else(|| Error::new("client command registration", "missing literal name"))?;
            path.push(name.to_owned());
            result.push(ClientCommandLiteral {
                path: path.clone(),
                executable: fields
                    .get("command")
                    .is_some_and(|value| value.as_obj().is_some()),
            });
        } else if class_name != ROOT {
            visited.remove(&id);
            return Ok(());
        }
        let children = fields
            .get("children")
            .and_then(Value::as_obj)
            .and_then(|id| self.interp.heap.get(id));
        let Some(JavaObject::Map(children)) = children else {
            return Err(Error::new(
                "client command registration",
                "missing command children",
            ));
        };
        for (_, child) in children {
            self.collect_client_literals(child.clone(), path, visited, result)?;
        }
        if class_name == LITERAL {
            path.pop();
        }
        visited.remove(&id);
        Ok(())
    }
}
