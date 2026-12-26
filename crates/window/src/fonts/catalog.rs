//! System font discovery, face mapping, and fallback selection.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use harfrust::Tag;
use swash::FontRef;

/// Families tried in order when none is set or the one set is not installed.
const FAMILIES: &[&str] = &[
    "Adwaita Mono",
    "Source Code Pro",
    "DejaVu Sans Mono",
    "Noto Sans Mono",
    "Liberation Mono",
    "Cascadia Mono",
    "JetBrains Mono",
    "Fira Mono",
    "Ubuntu Mono",
];

/// Families tried first for a character the terminal's font lacks, before every other
/// face installed.
const FALLBACKS: &[&str] = &[
    "Noto Color Emoji",
    "Symbols Nerd Font Mono",
    "Noto Sans Symbols 2",
    "Noto Sans Symbols",
    "Noto Sans Mono CJK SC",
    "Noto Sans CJK SC",
    "DejaVu Sans",
    "Noto Sans",
];

const WEIGHT_AXIS: swash::Tag = swash::tag_from_bytes(b"wght");

#[derive(Clone)]
pub(super) struct Face {
    pub(super) data: Arc<dyn AsRef<[u8]> + Send + Sync>,
    pub(super) index: u32,
    /// Names the face to the scaler's cache of hinting, which otherwise takes each
    /// [`FontRef`] made for a glyph for a face it has not seen and sets hinting up again.
    pub(super) key: u64,
    /// Drawn heavier, standing in for a bold face the family lacks.
    pub(super) embolden: bool,
    /// The weight a variable face is drawn at, from its own axis.
    pub(super) weight: Option<f32>,
    /// Slanted, standing in for an italic face the family lacks.
    pub(super) slant: bool,
}

impl Face {
    pub(super) fn bytes(&self) -> &[u8] {
        (*self.data).as_ref()
    }

    pub(super) fn font(&self) -> Option<FontRef<'_>> {
        FontRef::from_index(self.bytes(), self.index as usize)
    }

    pub(super) fn has(&self, c: char) -> bool {
        self.font().is_some_and(|font| font.charmap().map(c) != 0)
    }

    /// Whether it draws glyphs in colours of its own.
    fn colored(&self) -> bool {
        colored(self.bytes(), self.index)
    }

    /// Draws the face at `weight`: from its weight axis if it has one that reaches it,
    /// else heavier than it is. Drawing heavier would garble the overlapping outlines
    /// variable faces have.
    pub(super) fn weigh(&mut self, weight: fontdb::Weight) {
        let weight = f32::from(weight.0);
        let reaches = self.font().is_some_and(|font| {
            font.variations()
                .any(|axis| axis.tag() == WEIGHT_AXIS && axis.max_value() >= weight)
        });
        if reaches {
            self.weight = Some(weight);
        } else {
            self.embolden = true;
        }
    }
}

/// Where a character a face lacks is drawn from, among all the fonts installed.
pub(super) struct Fallbacks {
    pub(super) database: fontdb::Database,
    /// The face found for each character, and whether it had to be of one colour.
    faces: HashMap<(char, bool), Option<Face>>,
    /// The faces of the families tried first for a missing character, in their order,
    /// once looked up; then the faces found among all others before, tried before all
    /// are searched again; and the faces mapped for missing characters.
    preferred: Option<Vec<fontdb::ID>>,
    found: Vec<fontdb::ID>,
    mapped: HashMap<fontdb::ID, Face>,
    /// The characters some regular face has, made when the first character turns out to have
    /// none. Looking for such a character opens every font file, which output of arbitrary
    /// bytes would otherwise do for each one, with the window's keys waiting.
    pub(super) drawable: Option<CharSet>,
}

/// A set of characters, a bit for each.
pub(super) struct CharSet(Vec<u64>);

impl CharSet {
    pub(super) fn new() -> Self {
        Self(vec![0; (char::MAX as usize + 1).div_ceil(64)])
    }

    pub(super) fn insert(&mut self, code: u32) {
        if let Some(word) = self.0.get_mut(code as usize / 64) {
            *word |= 1 << (code % 64);
        }
    }

    pub(super) fn contains(&self, c: char) -> bool {
        self.0[c as usize / 64] & (1 << (c as u32 % 64)) != 0
    }
}

impl Fallbacks {
    pub(super) fn new(database: fontdb::Database) -> Self {
        Self {
            database,
            faces: HashMap::new(),
            preferred: None,
            found: Vec::new(),
            mapped: HashMap::new(),
            drawable: None,
        }
    }

    /// A face with `c`; one drawing it in the text's own colour if `plain`.
    pub(super) fn face(&mut self, c: char, plain: bool) -> Option<Face> {
        if let Some(found) = self.faces.get(&(c, plain)) {
            return found.clone();
        }
        let preferred = self
            .preferred
            .take()
            .unwrap_or_else(|| preferred_faces(&self.database));
        let found = std::mem::take(&mut self.found);
        let known = preferred.iter().chain(&found).find_map(|&id| {
            self.mapped(id)
                .filter(|face| face.has(c) && !(plain && face.colored()))
        });
        self.preferred = Some(preferred);
        self.found = found;
        let found = known.or_else(|| {
            if self.drawable.as_ref().is_some_and(|set| !set.contains(c)) {
                return None;
            }
            let id = self
                .database
                .faces()
                .find(|info| regular(info) && face_has(&self.database, info.id, c, plain))
                .map(|info| info.id);
            let Some(id) = id else {
                self.drawable
                    .get_or_insert_with(|| drawable(&self.database));
                return None;
            };
            self.found.push(id);
            self.mapped(id)
        });
        self.faces.insert((c, plain), found.clone());
        found
    }

    /// The face `id`, mapped the first time it is asked for.
    fn mapped(&mut self, id: fontdb::ID) -> Option<Face> {
        if let Some(face) = self.mapped.get(&id) {
            return Some(face.clone());
        }
        let face = shared(&mut self.database, id)?;
        self.mapped.insert(id, face.clone());
        Some(face)
    }
}

/// The fonts installed, found by reading every font file's names.
pub fn installed() -> fontdb::Database {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    database
}

pub(super) fn regular(info: &fontdb::FaceInfo) -> bool {
    info.style == fontdb::Style::Normal && info.weight == fontdb::Weight::NORMAL
}

/// Every character the regular faces of `database` have between them.
fn drawable(database: &fontdb::Database) -> CharSet {
    let mut set = CharSet::new();
    for info in database.faces().filter(|info| regular(info)) {
        database.with_face_data(info.id, |data, index| {
            if let Some(font) = FontRef::from_index(data, index as usize) {
                font.charmap().enumerate(|code, glyph| {
                    if glyph != 0 {
                        set.insert(code);
                    }
                });
            }
        });
    }
    set
}

/// The regular faces of the families tried first for a missing character, in order.
fn preferred_faces(database: &fontdb::Database) -> Vec<fontdb::ID> {
    FALLBACKS
        .iter()
        .flat_map(|family| {
            database
                .faces()
                .filter(move |info| {
                    regular(info)
                        && info
                            .families
                            .iter()
                            .any(|(name, _)| name.eq_ignore_ascii_case(family))
                })
                .map(|info| info.id)
        })
        .collect()
}

/// The family to use: the one asked for if it is installed, else the first of
/// [`FAMILIES`] that is, else the first monospaced one.
pub(super) fn choose_family(database: &fontdb::Database, wanted: Option<&str>) -> Option<String> {
    let installed = |name: &str| {
        database.faces().any(|face| {
            face.families
                .iter()
                .any(|(family, _)| family.eq_ignore_ascii_case(name))
        })
    };
    wanted
        .into_iter()
        .chain(FAMILIES.iter().copied())
        .find(|name| installed(name))
        .map(str::to_owned)
        .or_else(|| {
            let face = database.faces().find(|face| face.monospaced)?;
            Some(face.families.first()?.0.clone())
        })
}

/// The face of `family` closest to `weight` and `style`, marked to be drawn heavier or
/// slanted where the family has no face that is.
pub(super) fn face(
    database: &mut fontdb::Database,
    family: &str,
    weight: fontdb::Weight,
    style: fontdb::Style,
) -> Option<Face> {
    let id = database.query(&fontdb::Query {
        families: &[fontdb::Family::Name(family)],
        weight,
        style,
        stretch: fontdb::Stretch::Normal,
    })?;
    let info = database.face(id)?;
    if !info
        .families
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case(family))
    {
        return None;
    }
    let embolden = weight >= fontdb::Weight::SEMIBOLD && info.weight < fontdb::Weight::SEMIBOLD;
    let slant = style != fontdb::Style::Normal && info.style == fontdb::Style::Normal;
    let mut face = shared(database, id)?;
    if embolden {
        face.weigh(weight);
    }
    face.slant = slant;
    Some(face)
}

/// The face `id`, its file mapped and shared with the other faces in it.
#[expect(unsafe_code, reason = "fonts are mapped from their files")]
fn shared(database: &mut fontdb::Database, id: fontdb::ID) -> Option<Face> {
    static KEYS: AtomicU64 = AtomicU64::new(1);
    // SAFETY: a font file rewritten while it is mapped can crash the program reading
    // it, a risk every program that maps fonts takes; nothing here writes to it.
    let (data, index) = unsafe { database.make_shared_face_data(id) }?;
    Some(Face {
        data,
        index,
        key: KEYS.fetch_add(1, Ordering::Relaxed),
        embolden: false,
        weight: None,
        slant: false,
    })
}

/// Whether face `id` has a glyph for `c`, and draws it in the text's colour if `plain`,
/// read without keeping its file mapped.
pub(super) fn face_has(database: &fontdb::Database, id: fontdb::ID, c: char, plain: bool) -> bool {
    database
        .with_face_data(id, |data, index| {
            FontRef::from_index(data, index as usize).is_some_and(|font| font.charmap().map(c) != 0)
                && !(plain && colored(data, index))
        })
        .unwrap_or(false)
}

/// Whether the font at `index` of `data` draws glyphs in colours of its own.
fn colored(data: &[u8], index: u32) -> bool {
    skrifa::FontRef::from_index(data, index).is_ok_and(|font| {
        [b"COLR", b"CBDT", b"sbix"]
            .iter()
            .any(|tag| font.table_data(Tag::new(tag)).is_some())
    })
}
