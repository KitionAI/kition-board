#![allow(dead_code)]

use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;
use kition_kits::{
    KitDefinition, KitManager,
    tools::{self, CallOptions},
};
use serde_json::{Value, json};
use std::path::PathBuf;

pub struct Fixture {
    pub kits: KitManager,
    pub dir: tempfile::TempDir,
    pub a: Value,
    pub b: Value,
    pub frame: Value,
    pub child: Value,
    pub page: Value,
    pub other_page: Value,
}

impl Fixture {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = BoardDocument::create("Test.kboard", 1920, 1080).unwrap();
        let page = json!(format!("page:{}", doc.model().pages()[0].id.as_str()));
        let made = doc
            .execute(
                "element.add",
                json!({"elements":[
                    {"kind":"shape","frame":{"x":0,"y":0,"width":160,"height":100},"text":"A"},
                    {"kind":"shape","frame":{"x":300,"y":0,"width":160,"height":100},"text":"B"},
                    {"kind":"shape","frame":{"x":30,"y":430,"width":160,"height":100},"text":"Child"}
                ]}),
            )
            .unwrap();
        let (a, b, child) = (made["ids"][0].clone(), made["ids"][1].clone(), made["ids"][2].clone());
        let frame = doc
            .execute("frame.add", json!({"frame": { "x": 0, "y": 400, "width": 500, "height": 300 },"children":[child],"text":"Frame"}))
            .unwrap()["id"]
            .clone();
        let other_page = doc.execute("page.add", json!({"name":"Other"})).unwrap()["id"].clone();
        // As an agent reads them: `shape:…`, `page:…`.
        let shape = |id: Value| json!(format!("shape:{}", id.as_str().unwrap()));
        let (a, b, child, frame) = (shape(a), shape(b), shape(child), shape(frame));
        let other_page = json!(format!("page:{}", other_page.as_str().unwrap()));
        std::fs::write(dir.path().join("Test.kboard"), doc.save(None).unwrap()).unwrap();
        let definition = KitDefinition::from_manifest_text(include_str!("../../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(dir.path().to_path_buf()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-board"))))]);
        Self { kits, dir, a, b, child, frame, page, other_page }
    }

    pub fn file(&self) -> Vec<u8> {
        std::fs::read(self.dir.path().join("Test.kboard")).unwrap()
    }
    pub fn doc(&self) -> BoardDocument {
        BoardDocument::open("Test.kboard", &self.file()).unwrap()
    }

    /// A separate actor opens the current file and really replaces its bytes between calls: the
    /// editor's commands, which name objects by their KDM state ids (the typed ids are read as them).
    pub fn outside(&self, steps: &[(&str, Value)]) {
        let mut doc = self.doc();
        for (command, params) in steps {
            doc.execute(command, untyped(params)).unwrap();
        }
        std::fs::write(self.dir.path().join("Test.kboard"), doc.save(None).unwrap()).unwrap();
    }

    pub async fn call(&self, action: &str, input: Value) -> Result<Value, Value> {
        self.call_with(action, input, CallOptions::default()).await
    }

    pub async fn call_with(&self, action: &str, mut input: Value, options: CallOptions) -> Result<Value, Value> {
        input["path"] = json!("Test.kboard");
        // The object model's `board_batch` is the environment's (kition-env), not an agent's: the
        // kit offers it to no agent (no `agent.batch`), so these calls take the environment's path.
        let name = format!("board_{action}");
        let called = if action == "batch" {
            tools::call_as_environment(&self.kits, &name, &input, options, "agent-test").await
        } else {
            tools::call_as(&self.kits, &name, &input, options, "agent-test").await
        };
        match called {
            Some(Ok(output)) => Ok(output.output),
            Some(Err(error)) => Err(error.structured()),
            None => panic!("no board_{action}"),
        }
    }
    pub async fn ok(&self, action: &str, input: Value) -> Value {
        self.call(action, input).await.unwrap_or_else(|error| panic!("board_{action}: {error}"))
    }
    pub async fn basis(&self) -> Value {
        self.ok("inspect", json!({})).await["revision"].clone()
    }
    pub async fn write(&self, basis: Value, command: &str, params: Value) -> Result<Value, Value> {
        self.call("run", json!({"basis":basis,"steps":[{"command":command,"params":params}]})).await
    }
    pub async fn shutdown(self) {
        self.kits.shutdown().await;
    }
}

/// `value` with every `shape:…` and `page:…` id as the KDM state id it names.
pub fn untyped(value: &Value) -> Value {
    match value {
        Value::String(text) => json!(text.strip_prefix("shape:").or_else(|| text.strip_prefix("page:")).unwrap_or(text)),
        Value::Array(items) => Value::Array(items.iter().map(untyped).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(key, value)| (key.clone(), untyped(value))).collect()),
        other => other.clone(),
    }
}

/// A KDM state id as an agent reads it: an element's `shape:…`.
pub fn shape_id(id: &Value) -> Value {
    json!(format!("shape:{}", id.as_str().unwrap()))
}

/// A KDM state id as an agent reads it: a page's `page:…`.
pub fn page_id(id: &Value) -> Value {
    json!(format!("page:{}", id.as_str().unwrap()))
}

/// `id` as the KDM state names it.
pub fn bare(id: &Value) -> String {
    untyped(id).as_str().unwrap().to_owned()
}

pub fn conflict(answer: &Value, id: &Value, reason: &str) {
    assert_eq!(answer["error"]["code"], "conflict", "{answer}");
    assert!(answer["conflicts"].as_array().unwrap().iter().any(|item| item["id"] == *id && item["reason"] == reason), "{answer}");
}

/// `element.reparent`'s parameters that put `id` into `parent` where it is in the stacking order:
/// just behind the element now in front of it (`before`), as a new parent alone does not reorder.
pub fn in_place(doc: &BoardDocument, id: &Value, parent: &Value) -> Value {
    let bare_id = bare(id);
    let object = kition_kit::kdm::ObjectId::from_string(&bare_id);
    let page = doc.model().page_of(&object).unwrap().clone();
    let moving = doc.model().with_descendants(&object);
    let at = page.elements.iter().position(|item| item.as_str() == bare_id).unwrap();
    let mut params = json!({"ids":[id],"parent":parent});
    if let Some(next) = page.elements.iter().skip(at + 1).find(|item| !moving.contains(item)) {
        params["before"] = json!(format!("shape:{}", next.as_str()));
    }
    params
}
