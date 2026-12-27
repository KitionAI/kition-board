//! The fonts that are files the kit brings (Kition platform E9c,
//! [`kition_board_text::package`]): which of them the board's text needs. A diagram's and a mind
//! map's boxes are stored as wide as their labels, so a command's text is looked through before it
//! runs, and all of the board's once it is open.

use std::collections::BTreeMap;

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

/// The texts a command writes, by the element's id or the name a batch gives it (`$note`): each as the
/// operations so far leave it, with its `textFormat`.
#[derive(Default)]
struct Texts(BTreeMap<String, (String, Option<String>)>);

impl Texts {
    /// The text of `target`, whose words and format before the command are `before`.
    fn of(&mut self, target: &str, before: Option<&Element>) -> &mut (String, Option<String>) {
        self.0.entry(target.to_owned()).or_insert_with(|| before.map(text_and_format).unwrap_or_default())
    }
}

fn text_and_format(element: &Element) -> (String, Option<String>) {
    (element.text.clone(), element.register("textFormat").and_then(Value::as_str).map(str::to_owned))
}

/// Writes to `text` what `fields` say of it: `text` and `textFormat` themselves, or an operation of a batch
/// that sets one of them (`field`, `value`) or changes letters (`index` and `count` count characters).
/// Answers whether they say anything.
fn write_text((text, format): &mut (String, Option<String>), fields: &serde_json::Map<String, Value>) -> bool {
    let field = |name: &str| fields.get(name).and_then(Value::as_str);
    let number = |name: &str| fields.get(name).and_then(Value::as_u64).and_then(|number| usize::try_from(number).ok()).unwrap_or(usize::MAX);
    let set = |name: &str| field(name).or_else(|| field("value").filter(|_| field("field") == Some(name)));
    let (words, new) = (set("text"), set("textFormat"));
    if let Some(new) = new {
        *format = Some(new.to_owned());
    }
    let (index, count) = (number("index"), number("count"));
    match (field("op"), words) {
        (Some("text.insert"), Some(words)) => {
            *text = text.chars().take(index).chain(words.chars()).chain(text.chars().skip(index)).collect();
        }
        (Some("text.delete"), _) if field("field") == Some("text") => {
            *text = text.chars().take(index).chain(text.chars().skip(index.saturating_add(count))).collect();
        }
        (_, Some(words)) => words.clone_into(text),
        _ => return new.is_some(),
    }
    true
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
        self.families(&kition_board_model::ids::lenient("", params), None, &mut Texts::default(), &mut set);
        let mut families = package::want_for(found);
        families.extend([Family::Serif, Family::Mono].into_iter().filter(|family| set.contains(family)).filter_map(package::want_family));
        families
    }

    /// The families of the text a command writes, `element` the one it writes to: what a `fontFamily`
    /// of it names, and monospace for code in Markdown. Whether a text is Markdown says the `textFormat`
    /// beside it, or that of the element, as the operations before it in a batch leave it (`texts`). The
    /// words of a text name no family.
    fn families(&self, value: &Value, element: Option<&str>, texts: &mut Texts, set: &mut Vec<Family>) {
        match value {
            Value::Array(items) => items.iter().for_each(|item| self.families(item, element, texts, set)),
            Value::Object(fields) => {
                let field = |name: &str| fields.get(name).and_then(Value::as_str);
                let on_board = |id: &str| self.session.model().element(&ObjectId::from_string(id));
                // An operation of a batch names the element by `target`, or by the `ref` it gives a new one,
                // and what it sets by `field`.
                let named = |key: &str| field(key).filter(|id| id.starts_with('$') || on_board(id).is_some());
                let element = named("target").or_else(|| named("ref")).or_else(|| named("id")).or(element);
                let family = field("fontFamily").or_else(|| field("value").filter(|_| field("field") == Some("fontFamily")));
                set.extend(family.map(|family| Family::parse(Some(family))));
                let mut alone = Default::default();
                let text = element.map_or(&mut alone, |id| texts.of(id, on_board(id)));
                if write_text(text, fields) && text.1.as_deref() == Some("markdown") && markdown::has_code(&text.0) {
                    set.push(Family::Mono);
                }
                fields.values().for_each(|field| self.families(field, element, texts, set));
            }
            _ => {}
        }
    }
}
