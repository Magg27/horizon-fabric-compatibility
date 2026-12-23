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
