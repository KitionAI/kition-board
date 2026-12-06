//! Writes the editor's sample board with the kit's own commands and writer and the ids the
//! committed file has (`inputs::sample`):
//! `cargo run -p kition-board-kit --example sample -- web/public/sample/Sample.kboard`.
//! `bindings/wasm/tests/committed_boards.rs` checks the committed file is what this writes.

#[path = "inputs.rs"]
#[allow(dead_code)]
mod inputs;

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).ok_or("usage: sample <out.kboard>")?;
    std::fs::write(&path, inputs::sample()?).map_err(|error| format!("{path}: {error}"))
}
