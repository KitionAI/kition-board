//! The fonts that are files of the kit's package in a page (Kition platform E9c,
//! [`kition_board_text::package`]): which of them the board's text needs. A diagram's and a mind
//! map's boxes are stored as wide as their labels, so a command's text is looked through before it
//! runs, and all of the board's once it is open. `kition-board` has every font built in, and all of
//! this answers nothing there.

use kition_board_text::package;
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

impl BoardDocument {
    /// The files the board's text needs and the engine has not got: the first font, for the words
    /// written next, and those of all its text, looked through once it is open and after a change
    /// from outside. What a command brings in was asked for before it ran.
    pub(crate) fn fonts_needed(&self) -> Vec<String> {
        if !self.fonts_looked.replace(true) {
            package::want_first();
            let model = self.session.model();
            let mut found = Vec::new();
            for element in model.pages().iter().flat_map(|page| model.elements_of(page)) {
                found.push(element.text.as_str());
                element.card.iter().for_each(|card| strings(card, &mut found));
            }
            package::want_for(found);
        }
        package::wanted()
    }

    /// Asks for the files the text of a command needs, before it runs and measures it; answers their
    /// families, so the page has the command wait for them.
    pub(crate) fn want_command_fonts(params: &Value) -> Vec<&'static str> {
        let mut found = Vec::new();
        strings(params, &mut found);
        package::want_for(found)
    }
}
