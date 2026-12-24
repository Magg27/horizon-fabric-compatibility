use crate::{
    heap::Heap,
    value::{JavaObject, Value},
};
use serde_json::{Value as Json, json};

fn field<'a>(heap: &'a Heap, value: &Value, name: &str) -> Option<&'a Value> {
    let JavaObject::Instance { fields, .. } = heap.get(value.as_obj()?)? else {
        return None;
    };
    fields.get(name).filter(|v| !v.is_null())
}

pub(crate) fn encode(heap: &Heap, message: &Value) -> Json {
    encode_node(heap, message, 0, &mut 4096)
}

fn encode_node(heap: &Heap, v: &Value, depth: usize, left: &mut usize) -> Json {
    if depth >= 64 || *left == 0 {
        return Json::Null;
    }
    *left -= 1;
    let string = |v: &Value| v.as_obj().and_then(|id| heap.get_string(id));
    if let Some(s) = string(v) {
        return json!(s);
    }
    let mut out = json!({"text":field(heap,v,"text").and_then(string).unwrap_or("")});
    if let Some(object) = field(heap, v, "hostObject")
        .and_then(string)
        .and_then(|s| serde_json::from_str::<Json>(s).ok())
    {
        out = object;
    }
    if let Some(sprite) = field(heap, v, "contents").and_then(|c| field(heap, c, "contents"))
        && let Some(player) = field(heap, sprite, "player")
        && let Some(profile) =
            field(heap, player, "partialProfile").or_else(|| field(heap, player, "profile"))
        && let Some(name) = field(heap, profile, "name")
            .and_then(string)
            .filter(|s| !s.is_empty())
    {
        out = json!({"object":"player","player":{"name":name},"hat":field(heap,sprite,"hat").is_none_or(Value::as_bool)});
    }
    if let Some(style) = field(heap, v, "style") {
        if out.get("text").and_then(Json::as_str) == Some("\u{fffc}")
            && let Some(object) = field(heap, style, "font")
                .and_then(|font| field(heap, font, "hostObject"))
                .and_then(string)
                .and_then(|s| serde_json::from_str::<Json>(s).ok())
        {
            out = object;
        }
        if let Some(font) = field(heap, style, "font").and_then(|font| field(heap, font, "id")) {
            if let (Some(namespace), Some(path)) = (
                field(heap, font, "namespace").and_then(string),
                field(heap, font, "path").and_then(string),
            ) {
                out["font"] = json!(format!("{namespace}:{path}"));
            }
        }
        if let Some(rgb) = field(heap, style, "color").and_then(|c| field(heap, c, "value")) {
            out["color"] = json!(format!("#{:06x}", rgb.as_int() & 0xffffff));
        }
        for key in [
            "bold",
            "italic",
            "underlined",
            "strikethrough",
            "obfuscated",
        ] {
            if let Some(flag) = field(heap, style, key) {
                out[key] = json!(field(heap, flag, "value").unwrap_or(flag).as_bool());
            }
        }
        if let Some(event) = field(heap, style, "clickEvent")
            && let Some(JavaObject::Instance { class_name, .. }) =
                event.as_obj().and_then(|id| heap.get(id))
            && let Some(command) = field(heap, event, "command").and_then(string)
        {
            let action = match class_name.as_str() {
                "net/minecraft/network/chat/ClickEvent$RunCommand" => Some("run_command"),
                "net/minecraft/network/chat/ClickEvent$SuggestCommand" => Some("suggest_command"),
                _ => None,
            };
            if let Some(action) = action {
                out["click_event"] = json!({"action":action,"command":command})
            }
        }
        if let Some(event) = field(heap, style, "hoverEvent")
            && let Some(JavaObject::Instance { class_name, .. }) =
                event.as_obj().and_then(|id| heap.get(id))
            && class_name == "net/minecraft/network/chat/HoverEvent$ShowText"
            && let Some(text) = field(heap, event, "value")
        {
            out["hover_event"] =
                json!({"action":"show_text","value":encode_node(heap,text,depth+1,left)});
        }
    }
    if let Some(JavaObject::List(items)) = field(heap, v, "siblings")
        .and_then(Value::as_obj)
        .and_then(|id| heap.get(id))
        && !items.is_empty()
    {
        let mut children = Vec::new();
        for child in items {
            if *left == 0 || depth >= 63 {
                break;
            }
            children.push(encode_node(heap, child, depth + 1, left));
        }
        out["extra"] = Json::Array(children);
    }
    out
}
