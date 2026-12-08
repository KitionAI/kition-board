//! A picture's reference to an asset the host keeps (the kit asset standard; Kit UI protocol
//! section 7k, `asset.put` and `asset.get`).
//!
//! A picture element's `image` field holds an [`ImageRef`]: the asset reference every kit stores
//! (`KitModel` M30, kition-kdm's [`AssetRef`]: `{ "asset": "kition-asset:<sha256>", "mime",
//! "name"?, "size" }`) with the board's own describing members beside it, the pixel size
//! (`"pixelWidth"?, "pixelHeight"?`). The board never holds the bytes: the host keeps them by the SHA-256 of
//! the bytes (on the person's machine in the workspace's `.kition/objects/`, on Kition One in its
//! object store) and a copy sent to someone else is packed with them by the host. The board
//! requires `size` (M30 makes it optional), so a picture's byte count is always known.
//!
//! The engine (headless, offline) cannot read the bytes: the editor reads them through the host and
//! hands the engine the ones it draws ([`crate::pictures::PictureCache`]).

use kition_kit::kdm::asset::{AssetRef, asset_hash_of};
use serde_json::{Value, json};

/// The picture types a board shows.
pub const PICTURE_MIMES: [&str; 5] = ["image/png", "image/jpeg", "image/gif", "image/webp", "image/svg+xml"];

/// The longest name a picture's reference keeps.
pub const MAX_NAME_CHARS: usize = 255;

/// A picture's `image` value: the asset it shows and the properties stored with the reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageRef {
    /// The asset's SHA-256 (64 lower-case hexadecimal characters).
    pub hash: String,
    /// One of [`PICTURE_MIMES`].
    pub mime: String,
    /// The asset's size in bytes.
    pub size: u64,
    /// The name the picture came with (its file's name), when it had one.
    pub name: Option<String>,
    /// The picture's pixel size, when known.
    pub pixels: Option<(u32, u32)>,
}

impl ImageRef {
    /// The reference's address, `kition-asset:<hash>`.
    pub fn reference(&self) -> String {
        kition_kit::kdm::asset::asset_ref(&self.hash)
    }

    /// The shared asset reference (M30), without the board's pixel size.
    pub fn asset_ref(&self) -> AssetRef {
        let reference = AssetRef::new(&self.hash, &self.mime).with_size(self.size);
        match &self.name {
            Some(name) => reference.with_name(name),
            None => reference,
        }
    }

    /// Reads an `image` value; `Err` names what is wrong with it.
    pub fn parse(value: &Value) -> Result<Self, String> {
        let object = value.as_object().ok_or("`image` must be an object { asset, mime, size, name?, pixelWidth?, pixelHeight? }")?;
        if let Some(unknown) = object.keys().find(|key| !matches!(key.as_str(), "asset" | "mime" | "size" | "name" | "pixelWidth" | "pixelHeight")) {
            return Err(format!("`image` has no field `{unknown}`"));
        }
        let reference = object.get("asset").and_then(Value::as_str).ok_or("`image.asset` must be a kition-asset:<sha256> reference")?;
        let hash = asset_hash_of(reference)
            .ok_or_else(|| format!("`image.asset` must be kition-asset: and a lower-case SHA-256 (64 hexadecimal characters), not {reference:?}"))?;
        let mime = object.get("mime").and_then(Value::as_str).ok_or("`image.mime` must be the picture's type")?;
        if !PICTURE_MIMES.contains(&mime) {
            return Err(format!("`image.mime` must be one of {}, not {mime:?}", PICTURE_MIMES.join(", ")));
        }
        let size = object.get("size").and_then(Value::as_u64).ok_or("`image.size` must be the picture's size in bytes")?;
        let name = match object.get("name") {
            None | Some(Value::Null) => None,
            Some(Value::String(name)) if name.chars().count() <= MAX_NAME_CHARS => Some(name.clone()).filter(|name| !name.trim().is_empty()),
            Some(_) => return Err(format!("`image.name` must be text of at most {MAX_NAME_CHARS} characters")),
        };
        let side = |field: &str| match object.get(field) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => value
                .as_u64()
                .and_then(|pixels| u32::try_from(pixels).ok())
                .filter(|pixels| *pixels > 0)
                .map(Some)
                .ok_or_else(|| format!("`image.{field}` must be a whole number of pixels above 0")),
        };
        let pixels = match (side("pixelWidth")?, side("pixelHeight")?) {
            (Some(w), Some(h)) => Some((w, h)),
            (None, None) => None,
            _ => return Err("`image.pixelWidth` and `image.pixelHeight` go together".into()),
        };
        Ok(Self { hash: hash.to_owned(), mime: mime.to_owned(), size, name, pixels })
    }

    /// The stored value: the asset reference `{ asset, mime, name?, size }` (M30) with the pixel
    /// size beside it, `pixelWidth?, pixelHeight?`. A member that is not set is left out (M28).
    pub fn to_json(&self) -> Value {
        let mut out = match serde_json::to_value(self.asset_ref()) {
            Ok(Value::Object(object)) => object,
            _ => serde_json::Map::new(),
        };
        if let Some((w, h)) = self.pixels {
            out.insert("pixelWidth".into(), json!(w));
            out.insert("pixelHeight".into(), json!(h));
        }
        Value::Object(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kition_kit::kdm::asset::asset_ref;

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn references_name_a_lower_case_sha256() {
        assert_eq!(asset_hash_of(&asset_ref(HASH)), Some(HASH));
        assert_eq!(asset_hash_of("kition-asset:abc"), None);
        assert_eq!(asset_hash_of(&format!("kition-asset:{}", HASH.to_uppercase())), None);
        assert_eq!(asset_hash_of(&format!("kition-blob:{HASH}")), None);
        assert_eq!(asset_hash_of(HASH), None, "a bare hash is not a reference");
    }

    #[test]
    fn an_image_value_round_trips_and_refuses_bytes_paths_and_blobs() {
        let value = json!({ "asset": asset_ref(HASH), "mime": "image/png", "size": 67, "name": "chart.png", "pixelWidth": 640, "pixelHeight": 480 });
        let image = ImageRef::parse(&value).unwrap();
        assert_eq!(image.hash, HASH);
        assert_eq!(image.pixels, Some((640, 480)));
        assert_eq!(image.to_json(), value);
        let bare = json!({ "asset": asset_ref(HASH), "mime": "image/gif", "size": 3 });
        assert_eq!(ImageRef::parse(&bare).unwrap().to_json(), bare);
        // A KDM blob value of the retired form, a reference under another member name, bytes, a
        // path or a web address are not references.
        assert!(ImageRef::parse(&json!({ "ref": asset_ref(HASH), "mime": "image/png", "size": 67 })).is_err());
        assert!(ImageRef::parse(&json!({ "hash": HASH, "mime": "image/png", "size": 67 })).is_err());
        assert!(ImageRef::parse(&json!({ "asset": "pictures/chart.png", "mime": "image/png", "size": 1 })).is_err());
        assert!(ImageRef::parse(&json!({ "asset": "https://example.com/a.png", "mime": "image/png", "size": 1 })).is_err());
        assert!(ImageRef::parse(&json!({ "asset": asset_ref(HASH), "mime": "image/png", "size": 1, "data": "iVBO" })).is_err());
        assert!(ImageRef::parse(&json!({ "asset": asset_ref(HASH), "mime": "text/plain", "size": 1 })).is_err());
        assert!(ImageRef::parse(&json!({ "asset": asset_ref(HASH), "mime": "image/png" })).is_err());
        assert!(ImageRef::parse(&json!({ "asset": asset_ref(HASH), "mime": "image/png", "size": 1, "pixelWidth": 3 })).is_err());
        assert!(ImageRef::parse(&json!({ "asset": asset_ref(HASH), "mime": "image/png", "size": 1, "pixelWidth": 0, "pixelHeight": 3 })).is_err());
    }
}
