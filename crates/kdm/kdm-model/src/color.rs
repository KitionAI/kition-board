//! An element's colours (`strokeColor`, `fillColor`): the shared colour type `kdm.Color`, either
//! one of the board's named colours, `{ "preset": "purple" }`, which a theme restyles, or a fixed
//! colour, `{ "rgb": "#5645D4" }`, which is never restyled. The scene names a colour by its token
//! or by its `#rrggbb` (in lower case); these functions go between the two.

use kition_kit::kdm::color::{Color, ColorBase, Rgb};
use serde_json::Value;

/// The board's named colours, which a theme restyles.
pub const COLOR_TOKENS: &[&str] = &["ink", "gray", "purple", "green", "orange", "red", "yellow", "blue", "white"];

/// The stored colour `value` as the scene names it: the token of a named colour, or `#rrggbb`.
/// `None` for anything else (it is not a board colour).
pub fn color_name(value: &Value) -> Option<String> {
    let color: Color = serde_json::from_value(value.clone()).ok()?;
    if color.alpha.is_some() || !color.mods.is_empty() {
        return None;
    }
    match color.base {
        ColorBase::Preset(name) if COLOR_TOKENS.contains(&name.as_str()) => Some(name),
        ColorBase::Rgb(Rgb(r, g, b)) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        _ => None,
    }
}

/// The stored colour of a scene name: `{ "preset": token }` for a token, `{ "rgb": "#RRGGBB" }` for
/// `#rrggbb`; `None` for anything else.
pub fn color_value(name: &str) -> Option<Value> {
    let color = if COLOR_TOKENS.contains(&name) {
        Color::preset(name)
    } else if name.starts_with('#') {
        Color::rgb(Rgb::parse(name)?)
    } else {
        return None;
    };
    serde_json::to_value(color).ok()
}

/// The stored colour of a scene name the engine itself writes (a token or `#rrggbb` it knows is
/// valid); `null` when it is not one.
pub fn color_json(name: &str) -> Value {
    color_value(name).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn named_and_fixed_colours_go_both_ways() {
        assert_eq!(color_value("purple"), Some(json!({ "preset": "purple" })));
        assert_eq!(color_value("#5645d4"), Some(json!({ "rgb": "#5645D4" })));
        assert_eq!(color_name(&json!({ "preset": "purple" })).as_deref(), Some("purple"));
        assert_eq!(color_name(&json!({ "rgb": "#5645D4" })).as_deref(), Some("#5645d4"));
        assert_eq!(color_name(&json!({ "preset": "violet" })), None);
        assert_eq!(color_name(&json!({ "theme": "accent1" })), None);
        assert_eq!(color_name(&json!("purple")), None, "a bare string is no colour");
        assert_eq!(color_value("violet"), None);
    }
}
