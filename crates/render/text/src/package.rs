//! The fonts that are files the kit brings (Kition platform E9c): Inter, Droid Sans
//! Fallback for Chinese and Japanese, and Nanum Gothic for Korean, and for text set in serif or in
//! monospace Lora and JetBrains Mono, 7 MB together. The engine knows
//! which characters each has before it has any of them, picks a face as if it had them all, and asks
//! for the file of the one a text needs ([`wanted`]). Until it came the text takes a guessed room.
//!
//! A diagram's and a mind map's boxes are as wide as their labels, so what is stored must not be
//! measured with a guess: [`want_for`] and [`want_family`] find what a command's text needs before it
//! runs.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kition_fontbook::kition_fonts::{DROID_SANS_FALLBACK_FULL, INTER_VARIABLE, JET_BRAINS_MONO_VARIABLE, LORA_VARIABLE, NANUM_GOTHIC_REGULAR};
use kition_fontbook::{Package, PackagedFont};

use crate::{EPOCH, FONTS, Family, Font, Ordering, registry};

/// In fallback order: Droid Sans Fallback has no Latin letters, and Nanum Gothic draws what it lacks.
/// Then the faces of [`OWN`].
static PACKAGE: [&PackagedFont; 5] = [&INTER_VARIABLE, &DROID_SANS_FALLBACK_FULL, &NANUM_GOTHIC_REGULAR, &LORA_VARIABLE, &JET_BRAINS_MONO_VARIABLE];
/// The faces of text set in serif and in monospace, by their place: before the others in that text, and
/// in no other.
const OWN: [(Family, usize); 2] = [(Family::Serif, 3), (Family::Mono, 4)];
static FILES: Mutex<Package> = Mutex::new(Package::new(&PACKAGE));

fn files() -> MutexGuard<'static, Package> {
    FILES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The package's fonts, their files still to come.
pub(crate) fn to_come() -> Vec<Arc<Font>> {
    PACKAGE.iter().enumerate().map(|(at, font)| Arc::new(Font::to_come(font.family, at))).collect()
}

/// Whether the package's font at `at` has `ch`.
pub(crate) fn covers(at: usize, ch: char) -> bool {
    PACKAGE.get(at).is_some_and(|font| font.covers(ch))
}

/// The family whose text alone the face named `name` draws; `None` for a face of all text.
pub fn family_of(name: &str) -> Option<Family> {
    OWN.into_iter().find(|(_, at)| PACKAGE.get(*at).is_some_and(|font| font.family == name)).map(|(family, _)| family)
}

/// The place of the face `family` alone is drawn in.
fn own(family: Family) -> Option<usize> {
    OWN.into_iter().find(|(own, _)| *own == family).map(|(_, at)| at)
}

/// Whether the file of the face `family` alone is drawn in was asked for and could not be read.
pub(crate) fn did_not_come(family: Family) -> bool {
    let files = files();
    own(family).is_some_and(|own| files.fonts().any(|(at, _, to_come)| at == own && !to_come))
}

/// The room, in ems, `ch` takes in the font at `at` before its file came, for a character as wide as
/// its square; `None` for another.
pub(crate) fn room(at: usize, ch: char) -> Option<f64> {
    let font = PACKAGE.get(at)?;
    font.full_width.filter(|_| crate::is_wide(ch)).map(|_| f64::from(font.room_for(u32::from(ch))) / 1000.0)
}

/// A text is measured with the font at `at`, whose file is still to come.
pub(crate) fn want(at: usize) {
    files().want(at);
}

/// The files of the package that text needs and that have not come, by name.
pub fn wanted() -> Vec<String> {
    files().wanted().into_iter().map(str::to_owned).collect()
}

/// Asks for the font of the board's Latin text: every board has it, for the words written next.
pub fn want_first() {
    want_each([0]);
}

/// Asks for the files the characters of `texts` are drawn with, for each the first face of all text that
/// has it. Answers the families of those that have not come; cheap for text that needs none.
pub fn want_for<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<&'static str> {
    let fonts = crate::faces(Family::Sans);
    if fonts.iter().all(|font| font.place_to_come().is_none()) {
        return Vec::new();
    }
    let characters: BTreeSet<char> = texts.into_iter().flat_map(str::chars).filter(|ch| !ch.is_control()).collect();
    let places: BTreeSet<usize> = characters.into_iter().filter_map(|ch| fonts.iter().find(|font| font.has(ch))?.place_to_come()).collect();
    want_each(places)
}

/// Asks for the face text set in `family` alone is drawn in, for the words it has and those written
/// next; answers its name when its file has not come, nothing for sans.
pub fn want_family(family: Family) -> Option<&'static str> {
    want_each(own(family)).pop()
}

/// Asks for the files of the fonts at `places` that have not come; answers their families.
fn want_each(places: impl IntoIterator<Item = usize>) -> Vec<&'static str> {
    let fonts = registry();
    let mut files = files();
    let to_come = places.into_iter().filter(|at| fonts.iter().any(|font| font.place_to_come() == Some(*at)));
    to_come
        .filter_map(|at| {
            files.want(at);
            Some(PACKAGE.get(at)?.family)
        })
        .collect()
}

/// Adds a file of the package; `bytes` is empty when it could not be read, and the engine does
/// without it then. Answers how many faces it added.
pub fn add(file: &str, bytes: Vec<u8>) -> usize {
    let Some(at) = files().settle(file) else { return 0 };
    let came = PACKAGE.get(at).and_then(|font| Font::read(font.family.to_owned(), &Arc::new(bytes), 0));
    let added = usize::from(came.is_some());
    let mut fonts = FONTS.write().unwrap_or_else(PoisonError::into_inner);
    if let Some(place) = fonts.iter().position(|font| font.place_to_come() == Some(at)) {
        fonts.splice(place..=place, came.map(Arc::new));
        EPOCH.fetch_add(1, Ordering::SeqCst);
    }
    added
}

/// Has this process draw with the kit's fonts, their files still to come: what a page does from the
/// start, and `kition-board` before it serves. Without it a process has the faces it is given
/// ([`crate::add_font`]).
pub fn fonts_from_package() {
    *files() = Package::new(&PACKAGE);
    *FONTS.write().unwrap_or_else(PoisonError::into_inner) = to_come();
    EPOCH.fetch_add(1, Ordering::SeqCst);
}
