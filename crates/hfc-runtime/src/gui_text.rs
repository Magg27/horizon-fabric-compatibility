use crate::{
    heap::Heap,
    value::{JavaObject, Value},
};
use serde_json::{Value as Json, json};
use std::collections::HashMap;

type Measure = dyn Fn(&Json) -> i32 + Send;

#[derive(Default)]
pub struct GuiFont {
    epoch: Option<u64>,
    measure: Option<Box<Measure>>,
}

impl std::fmt::Debug for GuiFont {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GuiFont")
            .field("epoch", &self.epoch)
            .finish()
    }
}

impl GuiFont {
    pub fn epoch(&self) -> Option<u64> {
        self.epoch
    }

    pub fn set(&mut self, epoch: u64, measure: impl Fn(&Json) -> i32 + Send + 'static) {
        self.epoch = Some(epoch);
        self.measure = Some(Box::new(measure));
    }

    pub(crate) fn width(&self, text: &Json) -> i32 {
        self.measure
            .as_ref()
            .map_or_else(|| fallback_width(text, false), |f| f(text))
    }
}

fn fallback_width(text: &Json, bold: bool) -> i32 {
    let bold = text.get("bold").and_then(Json::as_bool).unwrap_or(bold);
    let mut width = if text.get("object").is_some() { 8 } else { 0 };
    if let Some(text) = text
        .as_str()
        .or_else(|| text.get("text").and_then(Json::as_str))
    {
        let mut chars = text.chars();
        let mut bold = bold;
        while let Some(c) = chars.next() {
            if c == '§' {
                if let Some(code) = chars.next() {
                    match code.to_ascii_lowercase() {
                        'l' => bold = true,
                        '0'..='9' | 'a'..='f' | 'r' => bold = false,
                        _ => {}
                    }
                }
                continue;
            }
            width += match c {
                '\n' | '\r' => 0,
                ' ' => 4,
                '!' | '.' | ',' | ':' | ';' | 'i' | '|' | '\'' => 2,
                'l' | '`' => 3,
                'I' | '[' | ']' | '(' | ')' | 't' | '"' | '*' => 4,
                'f' | 'k' | '<' | '>' | '{' | '}' => 5,
                _ => 6,
            } + i32::from(bold && c != '\n' && c != '\r');
        }
    }
    if let Some(children) = text
        .as_array()
        .or_else(|| text.get("extra").and_then(Json::as_array))
    {
        width += children
            .iter()
            .map(|child| fallback_width(child, bold))
            .sum::<i32>();
    }
    width
}

pub(crate) fn component(heap: &Heap, value: &Value) -> Option<Json> {
    let JavaObject::Instance { fields, .. } = heap.get(value.as_obj()?)? else {
        return None;
    };
    (fields.contains_key("text")
        || fields.contains_key("siblings")
        || fields.contains_key("contents"))
    .then(|| crate::chat_component::encode(heap, value))
}

pub(crate) fn width(heap: &Heap, value: &Value) -> i32 {
    let payload = component(heap, value)
        .unwrap_or_else(|| json!(crate::builtins::text_of_value(heap, value)));
    heap.gui_font.width(&payload)
}

fn instance(heap: &mut Heap, class: &str, fields: HashMap<String, Value>) -> Value {
    Value::Object(Some(heap.alloc(JavaObject::Instance {
        class_name: class.into(),
        fields,
    })))
}

fn string(heap: &mut Heap, s: &str) -> Value {
    Value::Object(Some(heap.alloc_string(s)))
}

fn field<'a>(heap: &'a Heap, value: &Value, name: &str) -> Option<&'a Value> {
    let JavaObject::Instance { fields, .. } = heap.get(value.as_obj()?)? else {
        return None;
    };
    fields.get(name).filter(|v| !v.is_null())
}

pub(crate) fn sequence_from_text(heap: &mut Heap, text: String, style: Value) -> Value {
    let text = string(heap, &text);
    instance(
        heap,
        "net/minecraft/util/FormattedCharSequence",
        [("text".into(), text), ("style".into(), style)].into(),
    )
}

pub(crate) fn sequence_from_parts(heap: &mut Heap, parts: Vec<Value>) -> Value {
    let list = Value::Object(Some(heap.alloc_list(parts)));
    instance(
        heap,
        "net/minecraft/util/FormattedCharSequence",
        [("siblings".into(), list)].into(),
    )
}

fn merge_style(heap: &mut Heap, style: Value, parent: Value) -> Value {
    if style.is_null() {
        return parent;
    }
    if parent.is_null() || parent == style {
        return style;
    }
    let Some(JavaObject::Instance { fields: own, .. }) = style.as_obj().and_then(|id| heap.get(id))
    else {
        return style;
    };
    let Some(JavaObject::Instance { fields: base, .. }) =
        parent.as_obj().and_then(|id| heap.get(id))
    else {
        return style;
    };
    if base.values().all(Value::is_null) {
        return style;
    }
    if own.values().all(Value::is_null) {
        return parent;
    }
    let mut fields = base.clone();
    for (key, value) in own {
        if !value.is_null() {
            fields.insert(key.clone(), value.clone());
        }
    }
    instance(heap, "net/minecraft/network/chat/Style", fields)
}

pub(crate) fn runs(heap: &mut Heap, value: &Value, default: Value) -> Vec<(String, Value)> {
    fn collect(
        heap: &mut Heap,
        value: &Value,
        style: Value,
        depth: usize,
        left: &mut usize,
        out: &mut Vec<(String, Value)>,
    ) {
        if depth >= 64 || *left == 0 {
            return;
        }
        *left -= 1;
        if let Some(text) = value.as_obj().and_then(|id| heap.get_string(id)) {
            out.push((text.into(), style));
            return;
        }
        let own = field(heap, value, "style").cloned().unwrap_or(Value::NULL);
        let style = merge_style(heap, own, style);
        if let Some(text) = field(heap, value, "text")
            .and_then(Value::as_obj)
            .and_then(|id| heap.get_string(id))
        {
            if !text.is_empty() {
                out.push((
                    if field(heap, value, "hostObject").is_some() {
                        "\u{fffc}".into()
                    } else {
                        text.into()
                    },
                    style.clone(),
                ));
            }
        }
        let children = field(heap, value, "siblings")
            .and_then(Value::as_obj)
            .and_then(|id| match heap.get(id) {
                Some(JavaObject::List(items)) => Some(items.clone()),
                _ => None,
            })
            .unwrap_or_default();
        for child in children {
            collect(heap, &child, style.clone(), depth + 1, left, out);
        }
    }
    let mut out = Vec::new();
    collect(heap, value, default, 0, &mut 16384, &mut out);
    out
}

pub(crate) fn wrap(heap: &mut Heap, value: &Value, max: i32) -> Vec<Value> {
    let runs = runs(heap, value, Value::NULL);
    let mut chars = Vec::new();
    for (text, style) in runs {
        let base = sequence_from_text(heap, String::new(), style.clone());
        let mut payload = component(heap, &base).unwrap_or_else(|| json!({"text":""}));
        for c in text.chars() {
            payload["text"] = json!(c.to_string());
            let width = if c == '\n' {
                0
            } else if c == '\u{fffc}' {
                8
            } else {
                heap.gui_font.width(&payload)
            };
            chars.push((c, style.clone(), width));
        }
    }
    let mut lines = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let mut end = start;
        let mut width = 0i32;
        let mut space = None;
        while end < chars.len() {
            let (c, _, advance) = &chars[end];
            if *c == '\n' {
                break;
            }
            if width.saturating_add(*advance) > max.max(1) && end > start {
                if let Some(i) = space {
                    end = i;
                }
                break;
            }
            width = width.saturating_add(*advance);
            if *c == ' ' {
                space = Some(end);
            }
            end += 1;
        }
        let mut parts: Vec<(String, Value)> = Vec::new();
        for (c, style, _) in &chars[start..end] {
            if let Some((text, previous)) = parts.last_mut()
                && previous == style
                && *c != '\u{fffc}'
                && !text.ends_with('\u{fffc}')
            {
                text.push(*c);
            } else {
                parts.push((c.to_string(), style.clone()));
            }
        }
        let parts = parts
            .into_iter()
            .map(|(text, style)| sequence_from_text(heap, text, style))
            .collect();
        lines.push(sequence_from_parts(heap, parts));
        start = end;
        if chars
            .get(start)
            .is_some_and(|(c, _, _)| *c == ' ' || *c == '\n')
        {
            start += 1;
        }
    }
    if chars.last().is_some_and(|(c, _, _)| *c == '\n') {
        lines.push(sequence_from_parts(heap, Vec::new()));
    }
    lines
}

fn decode_color(s: &str) -> Option<i32> {
    if let Some(hex) = s.strip_prefix('#') {
        return i32::from_str_radix(hex, 16).ok();
    }
    Some(match s {
        "black" => 0x000000,
        "dark_blue" => 0x0000aa,
        "dark_green" => 0x00aa00,
        "dark_aqua" => 0x00aaaa,
        "dark_red" => 0xaa0000,
        "dark_purple" => 0xaa00aa,
        "gold" => 0xffaa00,
        "gray" => 0xaaaaaa,
        "dark_gray" => 0x555555,
        "blue" => 0x5555ff,
        "green" => 0x55ff55,
        "aqua" => 0x55ffff,
        "red" => 0xff5555,
        "light_purple" => 0xff55ff,
        "yellow" => 0xffff55,
        "white" => 0xffffff,
        _ => return None,
    })
}

pub(crate) fn decode(heap: &mut Heap, node: &Json, depth: usize) -> Value {
    if depth >= 64 {
        return Value::NULL;
    }
    let mut style = HashMap::new();
    if let Some(rgb) = node
        .get("color")
        .and_then(Json::as_str)
        .and_then(decode_color)
    {
        let color = instance(
            heap,
            "net/minecraft/network/chat/TextColor",
            [("value".into(), Value::Int(rgb))].into(),
        );
        style.insert("color".into(), color);
    }
    for key in [
        "bold",
        "italic",
        "underlined",
        "strikethrough",
        "obfuscated",
    ] {
        if let Some(flag) = node.get(key).and_then(Json::as_bool) {
            let boxed = instance(
                heap,
                "java/lang/Boolean",
                [("value".into(), Value::from_bool(flag))].into(),
            );
            style.insert(key.into(), boxed);
        }
    }
    if let Some(font) = node.get("font").and_then(Json::as_str) {
        let (namespace, path) = font.split_once(':').unwrap_or(("minecraft", font));
        let id = Value::Object(Some(heap.alloc_identifier(namespace, path)));
        let font = instance(
            heap,
            "net/minecraft/network/chat/FontDescription$Resource",
            [("id".into(), id)].into(),
        );
        style.insert("font".into(), font);
    }
    if node.get("object").and_then(Json::as_str) == Some("atlas") {
        let atlas = node
            .get("atlas")
            .and_then(Json::as_str)
            .unwrap_or("minecraft:blocks");
        let sprite = node.get("sprite").and_then(Json::as_str).unwrap_or("");
        let (ns, path) = atlas.split_once(':').unwrap_or(("minecraft", atlas));
        let atlas = Value::Object(Some(heap.alloc_identifier(ns, path)));
        let (ns, path) = sprite.split_once(':').unwrap_or(("minecraft", sprite));
        let sprite = Value::Object(Some(heap.alloc_identifier(ns, path)));
        let object = string(heap, &node.to_string());
        let font = instance(
            heap,
            "net/minecraft/network/chat/FontDescription$AtlasSprite",
            [
                ("atlasId".into(), atlas),
                ("spriteId".into(), sprite),
                ("hostObject".into(), object),
            ]
            .into(),
        );
        style.insert("font".into(), font);
    } else if node.get("object").and_then(Json::as_str) == Some("player") {
        let object = string(heap, &node.to_string());
        let font = instance(
            heap,
            "net/minecraft/network/chat/FontDescription$PlayerSprite",
            [("hostObject".into(), object)].into(),
        );
        style.insert("font".into(), font);
    }
    let style = if style.is_empty() {
        Value::NULL
    } else {
        instance(heap, "net/minecraft/network/chat/Style", style)
    };
    let text = node
        .as_str()
        .or_else(|| node.get("text").and_then(Json::as_str))
        .unwrap_or("");
    let mut fields = HashMap::new();
    fields.insert("text".into(), string(heap, text));
    fields.insert("style".into(), style);
    if node.get("object").is_some() {
        let fallback = node
            .get("fallback")
            .and_then(Json::as_str)
            .unwrap_or("\u{fffc}");
        fields.insert("text".into(), string(heap, fallback));
        fields.insert("hostObject".into(), string(heap, &node.to_string()));
    }
    let children = node
        .as_array()
        .or_else(|| node.get("extra").and_then(Json::as_array))
        .into_iter()
        .flatten()
        .map(|child| decode(heap, child, depth + 1))
        .collect();
    fields.insert(
        "siblings".into(),
        Value::Object(Some(heap.alloc_list(children))),
    );
    instance(heap, "net/minecraft/network/chat/MutableComponent", fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatted_components_round_trip() {
        let mut heap = Heap::new();
        let source = json!({"text":"red","color":"#ff0000","bold":true,"extra":[{"text":"blue","color":"#0000ff","bold":false,"font":"example:custom"},{"object":"atlas","atlas":"minecraft:gui","sprite":"minecraft:icon/link","fallback":"[link]"}]});
        let component_value = decode(&mut heap, &source, 0);
        let formatted = sequence_from_parts(&mut heap, vec![component_value]);
        let result = component(&heap, &formatted).unwrap();
        assert_eq!(result["extra"][0]["extra"][0]["font"], "example:custom");
        assert_eq!(result["extra"][0]["extra"][0]["bold"], false);
        assert_eq!(result["extra"][0]["extra"][1]["object"], "atlas");
        assert_eq!(result["extra"][0]["color"], "#ff0000");
        assert!(width(&heap, &formatted) > 8);
    }

    #[test]
    fn wraps_explicit_newlines_and_long_words_without_losing_style() {
        let mut heap = Heap::new();
        heap.gui_font.set(1, |v| {
            v.get("text")
                .and_then(Json::as_str)
                .map_or(0, |s| s.chars().count() as i32)
        });
        let value = decode(&mut heap, &json!({"text":"abcde\nxy","color":"#ff0000"}), 0);
        let lines = wrap(&mut heap, &value, 3);
        let text: Vec<_> = lines
            .iter()
            .map(|line| crate::builtins::text_of_value(&heap, line))
            .collect();
        assert_eq!(text, ["abc", "de", "xy"]);
        assert_eq!(
            component(&heap, &lines[1]).unwrap()["extra"][0]["color"],
            "#ff0000"
        );
    }

    #[test]
    fn width_uses_host_metrics_and_ignores_format_codes_in_fallback() {
        let mut heap = Heap::new();
        assert_eq!(heap.gui_font.width(&json!("§lIi")), 8);
        heap.gui_font.set(1, |_| 123);
        assert_eq!(heap.gui_font.width(&json!("anything")), 123);
    }
}
