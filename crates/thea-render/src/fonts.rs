//! Fonts: only the bundled fonts and board fonts, never the caller's system
//! fonts, so every caller sees the same picture (docs/terminal.md §3, D-26).

use cosmic_text::{FontSystem, fontdb};
use std::collections::BTreeMap;
use std::path::Path;

/// Logical faces and the family each maps to (docs/screen-format.md §6.3,
/// D-26). All are SIL Open Font License fonts in `assets/fonts/`.
const FACES: [(&str, &str); 7] = [
    ("serif", "Liberation Serif"),
    ("sans", "Liberation Sans"),
    ("mono", "Liberation Mono"),
    // Greek letters and mathematical signs (the classic "Symbol" face).
    ("symbol", "Noto Sans Math"),
    // Pictures: arrows, stars, hands, chess, cards ("Wingdings", "Tapestry").
    ("dingbats", "Noto Sans Symbols 2"),
    // Joined-up handwriting (a classic script face).
    ("script", "Great Vibes"),
    // Engraved capitals for titles (a classic logotype face).
    ("logotype", "Cinzel"),
];

/// The font set used for drawing.
pub struct Fonts {
    pub(crate) system: FontSystem,
    faces: BTreeMap<String, String>,
}

impl std::fmt::Debug for Fonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fonts")
            .field("faces", &self.faces)
            .finish_non_exhaustive()
    }
}

impl Fonts {
    /// Loads every `.ttf` and `.otf` in `dir` (not system fonts).
    pub fn from_dir(dir: &Path) -> std::io::Result<Fonts> {
        let mut db = fontdb::Database::new();
        let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let p = e.path();
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or_default();
            if ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf") {
                db.load_font_file(&p)?;
            }
        }
        if db.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("no fonts in {}", dir.display()),
            ));
        }
        db.set_serif_family("Liberation Serif");
        db.set_sans_serif_family("Liberation Sans");
        db.set_monospace_family("Liberation Mono");
        let faces = FACES
            .iter()
            .map(|(f, fam)| (f.to_string(), fam.to_string()))
            .collect();
        Ok(Fonts {
            system: FontSystem::new_with_locale_and_db("en".into(), db),
            faces,
        })
    }

    /// The bundled fonts: in a release, `share/theabbs/fonts`; in the
    /// source tree, `assets/fonts/` (D-77).
    pub fn bundled() -> std::io::Result<Fonts> {
        Fonts::from_dir(&thea_screen::shared::folder(thea_screen::shared::Shared::Fonts))
    }

    /// The family for a logical face, or the face itself for a board font
    /// installed under its family name. Unknown faces fall back to `sans`.
    pub fn family(&self, face: &str) -> String {
        if let Some(f) = self.faces.get(face) {
            return f.clone();
        }
        let known = self
            .system
            .db()
            .faces()
            .any(|f| f.families.iter().any(|(n, _)| n == face));
        if known {
            face.to_string()
        } else {
            self.faces.get("sans").cloned().unwrap_or_default()
        }
    }
}
