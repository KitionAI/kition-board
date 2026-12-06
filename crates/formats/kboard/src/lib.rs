//! The `.kboard` file (board design note sections 2.1–2.4): the Kition document file of
//! `KitModel` M25 to M27, read and written by kition-sdk's `kition-container` for this kit's
//! format ([`BOARD`]). A ZIP whose entries are, in this order,
//!
//! | Entry | Compression | Content |
//! | --- | --- | --- |
//! | `mimetype` | STORE, first, no extra field | the ASCII bytes `application/vnd.kition.board+zip` |
//! | `meta.json` | DEFLATE | [`Meta`] |
//! | `content.json` | DEFLATE (level 6) | the document's content: the KDM content encoding (kition-sdk data model 7.4), its state and nothing else |
//!
//! The file holds no picture bytes: a picture is a reference to an asset the host keeps
//! (`kition-asset:<sha256>`, `KitModel` M30), and a copy sent to someone else is packed with its
//! assets by the host. The file holds no history (kition-sdk data model 7.3, rule M16b): no change
//! log, no deleted content, no person's or agent's origin. The history lives in the host's history
//! store. Any other entry with a safe name is kept byte for byte and written back
//! ([`Container::extra`]). This crate knows bytes only: what `content.json` holds is the KDM's
//! business (`kition-board-kdm` opens it).
//!
//! The reader refuses, opening nothing and never panicking, by name: `not-a-board`
//! ([`ContainerError::NotOurs`]: no `mimetype` first entry naming the board's media type, or a
//! `meta.json` naming another format), `damaged` ([`ContainerError::Damaged`]: a missing part, an
//! unsafe or duplicate entry name, encryption, ZIP64, a limit broken) and `newer-version`
//! ([`ContainerError::TooNew`]: a newer `formatVersion`).

pub use kition_container::{Container, ContainerError, FORMAT_VERSION, Format, MAX_ENTRIES, MAX_ENTRY_BYTES, MAX_META_RATIO, MAX_TOTAL_BYTES, Meta};

/// The `.kboard` file's media type (its stored `mimetype` entry).
pub const MIME: &str = "application/vnd.kition.board+zip";
/// `meta.json`'s `format`.
pub const FORMAT: &str = "kition.board";

/// Kition Board's file format.
pub const BOARD: Format =
    Format { media_type: MIME, name: FORMAT, kit: "kit.board", product: "Kition Board", not_ours: "not-a-board", too_new: "newer-version" };

/// Whether `bytes` start like a `.kboard` file (a ZIP whose first entry is the stored
/// `mimetype` naming the board's media type), without unzipping.
pub fn is_container(bytes: &[u8]) -> bool {
    BOARD.is_container(bytes)
}

/// Reads a `.kboard` file's parts. Never writes, never panics on bad input.
pub fn read(bytes: &[u8]) -> Result<Container, ContainerError> {
    BOARD.read(bytes)
}

/// Writes a `.kboard` file: the entries in the order of the crate docs, unknown entries last.
/// `meta.format`, `meta.formatVersion` and `meta.kit` are set here. The same parts give the same
/// bytes (no entry carries a time).
pub fn write(container: &Container) -> Result<Vec<u8>, ContainerError> {
    BOARD.write(container)
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |n: usize| chunk.get(n).copied().unwrap_or(0);
        let n = u32::from(byte(0)) << 16 | u32::from(byte(1)) << 8 | u32::from(byte(2));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET.get(((n >> (18 - 6 * i)) & 63) as usize).copied().unwrap_or(b'A')));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Decodes [`base64_encode`]'s text; characters outside the alphabet are skipped.
pub fn base64_decode(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut buf, mut bits) = (0u32, 0);
    for byte in text.bytes() {
        let Some(v) = ALPHABET.iter().position(|a| *a == byte) else { continue };
        buf = buf << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests;
