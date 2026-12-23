use super::*;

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
