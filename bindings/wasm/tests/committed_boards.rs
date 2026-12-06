//! Every committed `.kboard` is the board its writer makes with the kit's own commands and writer,
//! with the ids the file has: the conformance fixtures (`examples/checks.rs`), the case inputs and
//! the editor's sample (`examples/inputs.rs`; `examples/sample.rs` writes the sample). Each holds
//! the settled form: a save after opening it writes the same bytes, but for
//! `check-dangling-binding`, whose dangling end the repair on open detaches (rule V6) by design.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

#[allow(dead_code)]
#[path = "../examples/inputs.rs"]
mod inputs;

use std::path::{Path, PathBuf};

use kition_board_kboard as kboard;
use kition_board_kit::BoardDocument;
use kition_kit::KitDocument;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every committed board, by its path from the repository root, with the bytes its writer makes
/// and the command that writes it.
fn written() -> Vec<(String, Vec<u8>, &'static str)> {
    let mut out = Vec::new();
    for (name, bytes) in inputs::checks::fixtures().unwrap() {
        out.push((format!("conformance/{name}"), bytes, "cargo run -p kition-board-kit --example checks -- conformance"));
    }
    for (path, bytes) in inputs::files().unwrap() {
        out.push((path.to_owned(), bytes, "cargo run -p kition-board-kit --example inputs -- ."));
    }
    out.push((
        "web/public/sample/Sample.kboard".to_owned(),
        inputs::sample().unwrap(),
        "cargo run -p kition-board-kit --example sample -- web/public/sample/Sample.kboard",
    ));
    out
}

/// The `content.json` of a `.kboard`, as text.
fn content(bytes: &[u8]) -> String {
    String::from_utf8(kboard::read(bytes).unwrap().content).unwrap()
}

#[test]
fn every_committed_board_is_what_its_writer_makes() {
    let written = written();
    let mut committed: Vec<String> = Vec::new();
    let mut stack: Vec<PathBuf> = ["conformance", "cases", "web/public/sample"].iter().map(|dir| repo().join(dir)).collect();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|extension| extension == "kboard") {
                committed.push(path.strip_prefix(repo()).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    for path in &committed {
        assert!(written.iter().any(|(written, _, _)| written == path), "{path} has a writer");
    }
    let mut differ = Vec::new();
    for (path, bytes, command) in &written {
        let file = std::fs::read(repo().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"));
        if file != *bytes {
            differ.push(format!("{path} is not what `{command}` writes:\n  committed: {}\n  written:   {}", content(&file), content(bytes)));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

#[test]
fn every_written_board_is_settled() {
    for (path, bytes, _) in written() {
        if path.ends_with("check-dangling-binding.kboard") {
            continue;
        }
        let name = path.rsplit('/').next().unwrap();
        let resaved = BoardDocument::open(name, &bytes).unwrap_or_else(|error| panic!("{path}: {error}")).save(None).unwrap();
        assert_eq!(content(&resaved), content(&bytes), "{path}: a save after opening writes the same board");
        assert!(resaved == bytes, "{path}: a save after opening writes the same bytes");
    }
}

#[test]
fn every_writer_is_deterministic() {
    let (first, second) = (written(), written());
    for ((path, a, _), (_, b, _)) in first.iter().zip(&second) {
        assert!(a == b, "{path}: two runs of its writer write the same bytes");
    }
}
