//! Explicit call context (kition-sdk `KitDocument::editor_state`, `set_context`; Kit Process
//! Protocol section 7a): the editor state a command may read besides its
//! parameters, taken and put back without an edit, set for one call from what the call says it acts
//! in, and kept out of an agent's commands.
//!
//! A board's only editor state is the **page the editor shows**. Commands that make content
//! (`element.add`, `frame.add`, `connector.add`, …) and `file.export` work there when
//! their parameters name no `page`; nothing else reads it. There is no selection.
//!
//! An agent's call has no context to set: it names its page in each command's own `page`
//! (`page:…`) and its elements in the command's own `id` or `ids` (`shape:…`). A part (a run's
//! `target`, a step's `at.part`), `on` and a time are refused, each naming the one way.

use kition_kit::CallContext;
use kition_kit::kdm::ObjectId;
use serde_json::{Value, json};

use crate::BoardDocument;

/// What [`kition_kit::KitDocument::inspect`] says of the editor rather than of the board, as JSON
/// Pointers: the page the editor shows (`/page`) and that page's document area (`/area`). A
/// headless host leaves them out of what an agent reads (`kition_headless::KitInfo::volatile`);
/// every page's own facts, its area included, are in `/pages`.
pub const EDITOR_STATE: &[&str] = &["/page", "/area"];

const LISTED: &str = "as board_inspect lists the pages";

/// Commands whose work is moving the editor: they keep their effect for an agent too.
pub(crate) fn moves_the_editor(command: &str, params: &Value) -> bool {
    command == "page.activate" || command == "page.add" && params.get("activate").and_then(Value::as_bool) == Some(true)
}

impl BoardDocument {
    /// The editor state ([`KitDocument::editor_state`]): the page the editor shows (`page`), and
    /// what chooses the page shown in its place once it is gone (`at`, the shown page's index;
    /// `fallback` and `cameFrom` while there are any, [`BoardDocument::settle`]).
    ///
    /// [`KitDocument::editor_state`]: kition_kit::KitDocument::editor_state
    pub(crate) fn editor_snapshot(&self) -> Value {
        let mut state = serde_json::Map::new();
        state.insert("page".into(), json!(self.active_page.as_ref().map(ObjectId::as_str)));
        state.insert("at".into(), json!(self.shown_at));
        if let Some(fallback) = &self.fallback {
            state.insert("fallback".into(), json!(fallback.as_str()));
        }
        if let Some(came_from) = &self.came_from {
            state.insert("cameFrom".into(), json!(came_from.as_str()));
        }
        Value::Object(state)
    }

    /// Puts back what [`Self::editor_snapshot`] answered. When the run deleted the page, the editor
    /// shows the page the person came from to it, else its neighbour (the page before it, or the
    /// one that took its place). No edit.
    pub(crate) fn put_back(&mut self, saved: &Value) -> Result<(), String> {
        let state = saved
            .as_object()
            .filter(|state| state.keys().all(|key| ["page", "at", "fallback", "cameFrom"].contains(&key.as_str())))
            .ok_or_else(|| format!("{saved} is not the editor state this kit answered"))?;
        let id = |key: &str| match state.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(id)) => Ok(Some(ObjectId::from_string(id))),
            Some(other) => Err(format!("{other} is not the editor state's {key}")),
        };
        let page = id("page")?;
        let fallback = id("fallback")?;
        let came_from = id("cameFrom")?;
        let at = match state.get("at") {
            None => 0,
            Some(at) => at.as_u64().and_then(|at| usize::try_from(at).ok()).ok_or_else(|| format!("{at} is not the editor state's at"))?,
        };
        self.active_page = page;
        self.shown_at = at;
        self.fallback = fallback;
        self.came_from = came_from;
        self.settle();
        Ok(())
    }

    /// A call's context: an agent names its page in each command's own `page` and its elements in
    /// the command's own `id`/`ids` (decision D17, rule R3), so a part (a run's `target`, a step's
    /// `at.part`), `on` and a time are refused, each naming the one way. Nothing changes.
    pub(crate) fn set_call_context(&mut self, context: &CallContext) -> Result<(), String> {
        if context.time.is_some() {
            return Err("a board has no timeline: leave out `at.time`".into());
        }
        if context.part.is_some() {
            return Err(format!(
                "a board names the page in each command's own `page` parameter (`page:…`, {LISTED}): leave out the run's `target` and a step's `at.part`"
            ));
        }
        if !context.on.is_empty() {
            return Err("a board names the elements a command acts on in its own `id` or `ids` (`shape:…`): leave out `on`".into());
        }
        Ok(())
    }
}
