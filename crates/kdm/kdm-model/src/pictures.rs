//! The picture bytes the engine draws with, in this session only: a cache, never the document.
//!
//! The board holds references (`kition-asset:<sha256>`, [`crate::asset`]); the bytes are the
//! host's. The editor reads the pictures the board shows through the host (`asset.get`) and hands
//! them to the engine, which keeps them here for what it draws itself (the minimap, thumbnails,
//! exports to PNG, SVG and PDF). Nothing here is saved, exchanged with other KDM states or written to
//! a file. The session holds one clone as its blob store (kition-sdk `KitSession` takes one) and
//! the document another, to read what it holds.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use kition_kit::kdm::asset::AssetRef;
use kition_kit::session::{BlobSink, BlobSource, sha256_hex};

/// Picture bytes by their SHA-256 (lower-case hex), shared by clones.
#[derive(Clone, Debug, Default)]
pub struct PictureCache(Arc<Mutex<BTreeMap<String, Arc<[u8]>>>>);

impl PictureCache {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Arc<[u8]>>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Adds bytes under `hash`; answers whether they were new. Bytes that do not hash to `hash`
    /// are refused.
    pub fn insert(&self, hash: &str, bytes: &[u8]) -> Result<bool, String> {
        if sha256_hex(bytes) != hash {
            return Err(format!("invalid-params: the bytes do not hash to {hash}"));
        }
        let mut store = self.lock();
        if store.contains_key(hash) {
            return Ok(false);
        }
        store.insert(hash.to_owned(), Arc::from(bytes));
        Ok(true)
    }

    pub fn contains(&self, hash: &str) -> bool {
        self.lock().contains_key(hash)
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }
}

impl BlobSource for PictureCache {
    fn get(&self, hash: &str) -> Option<Arc<[u8]>> {
        self.lock().get(hash).cloned()
    }
}

/// The session's blob sink: the board's commands put nothing (pictures are the host's), so this
/// only keeps what a caller puts, like [`PictureCache::insert`].
impl BlobSink for PictureCache {
    fn put(&mut self, bytes: &[u8], mime: &str) -> AssetRef {
        let reference = AssetRef::of_bytes(bytes, mime);
        let hash = sha256_hex(bytes);
        self.lock().entry(hash).or_insert_with(|| Arc::from(bytes));
        reference
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_is_shared_by_clones_and_checks_hashes() {
        let cache = PictureCache::default();
        let hash = sha256_hex(b"bytes");
        assert!(cache.clone().insert(&hash, b"bytes").unwrap());
        assert!(cache.contains(&hash));
        assert_eq!(cache.get(&hash).unwrap().as_ref(), b"bytes");
        assert!(!cache.insert(&hash, b"bytes").unwrap(), "already there");
        assert!(cache.insert(&hash, b"other").is_err(), "bytes that do not hash to their name");
        assert_eq!(cache.len(), 1);
    }
}
