//! The fonts that are files the kit brings (Kition platform E9c,
//! [`kition_board_text::package`]): which of them the board's text needs. A diagram's and a mind
//! map's boxes are stored as wide as their labels, so a command's text is looked through before it
//! runs, and all of the board's once it is open.

use kition_board_kdm::Element;
use kition_board_text::{Family, markdown, package};
use kition_kit::kdm::ObjectId;
use serde_json::Value;

use crate::BoardDocument;

/// Every string in `value`.
fn strings<'a>(value: &'a Value, found: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => found.push(text),
        Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
        Value::Object(fields) => fields.values().for_each(|item| strings(item, found)),
        _ => {}
    }
}

/// The text of `element` once `fields` are written to it: their `text` in place of its own, or among it when
/// they are a batch's `text.insert` (`index` counts characters).
fn written(fields: &serde_json::Map<String, Value>, element: Option<&Element>) -> String {
    let before = element.map(|element| element.text.as_str()).unwrap_or_default();
    let Some(text) = fields.get("text").and_then(Value::as_str) else { return before.to_owned() };
    if fields.get("op").and_then(Value::as_str) != Some("text.insert") {
        return text.to_owned();
    }
    let index = fields.get("index").and_then(Value::as_u64).and_then(|index| usize::try_from(index).ok()).unwrap_or(usize::MAX);
    before.chars().take(index).chain(text.chars()).chain(before.chars().skip(index)).collect()
}

impl BoardDocument {
    /// The files the board's text needs and the engine has not got: the first font, for the words
    /// written next, and those of all its text, looked through once it is open and after a change
    /// from outside: a text set in serif or monospace, and code in Markdown, has a face of its own.
    /// What a command brings in was asked for before it ran.
    pub(crate) fn fonts_needed(&self) -> Vec<String> {
        if !self.fonts_looked.replace(true) {
            package::want_first();
            let model = self.session.model();
            let mut found = Vec::new();
            for element in model.pages().iter().flat_map(|page| model.elements_of(page)) {
                found.push(element.text.as_str());
                element.card.iter().for_each(|card| strings(card, &mut found));
                package::want_family(Family::parse(element.register("fontFamily").and_then(Value::as_str)));
                if element.register("textFormat").and_then(Value::as_str) == Some("markdown") && markdown::has_code(&element.text) {
                    package::want_family(Family::Mono);
                }
            }
            package::want_for(found);
        }
        package::wanted()
    }

    /// Asks for the files the text of a command needs, before it runs and measures it, and for the face
    /// of the family it sets text in; answers their families, so the page has the command wait for them.
    pub(crate) fn want_command_fonts(&self, params: &Value) -> Vec<&'static str> {
        let (mut found, mut set) = (Vec::new(), Vec::new());
        strings(params, &mut found);
        self.families(&kition_board_model::ids::lenient("", params), None, &mut set);
        let mut families = package::want_for(found);
        families.extend([Family::Serif, Family::Mono].into_iter().filter(|family| set.contains(family)).filter_map(package::want_family));
        families
    }

    /// The families of the text a command writes, `element` the one it writes to: what a `fontFamily`
    /// of it names, and monospace for code in Markdown. Whether a text is Markdown says the `textFormat`
    /// beside it, or that of the element. The words of a text name no family.
    fn families(&self, value: &Value, element: Option<&Element>, set: &mut Vec<Family>) {
        match value {
            Value::Array(items) => items.iter().for_each(|item| self.families(item, element, set)),
            Value::Object(fields) => {
                let field = |name: &str| fields.get(name).and_then(Value::as_str);
                // An operation of a batch names the element by `target`, and what it sets by `field`.
                let named = |key: &str| field(key).and_then(|id| self.session.model().element(&ObjectId::from_string(id)));
                let element = named("target").or_else(|| named("id")).or(element);
                let family = field("fontFamily").or_else(|| field("value").filter(|_| field("field") == Some("fontFamily")));
                set.extend(family.map(|family| Family::parse(Some(family))));
                let format = field("textFormat").or_else(|| field("value").filter(|_| field("field") == Some("textFormat")));
                if fields.contains_key("text") || format.is_some() {
                    let format = format.or_else(|| element?.register("textFormat")?.as_str());
                    if format == Some("markdown") && markdown::has_code(&written(fields, element)) {
                        set.push(Family::Mono);
                    }
                }
                fields.values().for_each(|field| self.families(field, element, set));
            }
            _ => {}
        }
    }
}
