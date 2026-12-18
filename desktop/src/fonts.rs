//! Cross-platform font catalogue for the desktop reader.
//!
//! `fontdb` enumerates system fonts on Windows, macOS and Linux. A bundled
//! Noto Sans CJK SC (SIL OFL 1.1) guarantees readable Chinese text even on a
//! minimal Linux installation with no CJK fonts; every other language falls
//! back to that font for missing glyphs.

use fontdb::{Database, Style, Weight, ID};
use std::borrow::Cow;
use std::collections::HashMap;

pub const BUNDLED_FAMILY: &str = crate::state::BUILTIN_FONT_LABEL;
/// Noto Sans CJK SC Regular, unmodified, from https://github.com/notofonts/noto-cjk.
pub const BUNDLED_FONT: &[u8] = include_bytes!("../assets/fonts/NotoSansCJKsc-Regular.otf");

#[derive(Clone)]
pub struct LoadedFont {
    pub bytes: Cow<'static, [u8]>,
    pub index: u32,
}

pub struct FontCatalog {
    db: Database,
    face_for: HashMap<String, ID>,
    families: Vec<String>,
}

fn face_score(face: &fontdb::FaceInfo) -> i32 {
    let mut score = 0i32;
    // Prefer the upright Regular face as the family representative.
    if face.style == Style::Normal {
        score += 10_000;
    }
    let weight = face.weight.0 as i32;
    score -= (weight - Weight::NORMAL.0 as i32).abs();
    if face.monospaced {
        // Keep proportional faces ahead when a family ships both.
        score -= 120;
    }
    score
}

impl FontCatalog {
    pub fn discover() -> FontCatalog {
        let mut db = Database::new();
        db.load_system_fonts();
        let mut best: HashMap<String, (i32, ID)> = HashMap::new();
        for face in db.faces() {
            let score = face_score(face);
            for (family, _lang) in &face.families {
                let name = family.trim();
                if name.is_empty() || name.starts_with('@') {
                    continue;
                }
                match best.get(name) {
                    Some((old, _)) if *old >= score => {}
                    _ => {
                        best.insert(name.to_string(), (score, face.id));
                    }
                }
            }
        }
        let mut families: Vec<String> = best.keys().cloned().collect();
        families.sort_by_key(|name| name.to_lowercase());
        let face_for = best.into_iter().map(|(name, (_, id))| (name, id)).collect();
        FontCatalog { db, face_for, families }
    }

    /// Bundled CJK font first, then all locally installed families.
    pub fn families(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.families.len() + 1);
        out.push(BUNDLED_FAMILY.to_string());
        out.extend(self.families.iter().cloned());
        out
    }

    pub fn installed_count(&self) -> usize {
        self.families.len()
    }

    /// Load font bytes and the face index for a chosen family. The bundled font
    /// is borrowed from static memory; system fonts are read through fontdb.
    pub fn load(&self, family: &str) -> Option<LoadedFont> {
        if family == BUNDLED_FAMILY || family == "__bundled__" {
            return Some(LoadedFont { bytes: Cow::Borrowed(BUNDLED_FONT), index: 0 });
        }
        let id = self.face_for.get(family)?;
        self.db.with_face_data(*id, |data, index| LoadedFont {
            bytes: Cow::Owned(data.to_vec()),
            index,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_font_is_present_and_loadable() {
        let catalog = FontCatalog { db: Database::new(), face_for: HashMap::new(), families: Vec::new() };
        let font = catalog.load(BUNDLED_FAMILY).expect("bundled font");
        assert_eq!(font.index, 0);
        assert!(font.bytes.len() > 1_000_000);
        // OpenType CFF header ("OTTO").
        assert_eq!(&font.bytes[..4], b"OTTO");
        assert!(catalog.load("definitely-not-an-installed-font").is_none());
    }

    #[test]
    fn discovers_system_families() {
        let catalog = FontCatalog::discover();
        let families = catalog.families();
        assert_eq!(families[0], BUNDLED_FAMILY);
        assert!(families.len() >= 1);
        // Every advertised family must resolve to bytes or to the bundled font.
        for family in families.iter().take(40) {
            let loaded = catalog.load(family).unwrap_or_else(|| panic!("cannot load advertised family {family}"));
            assert!(!loaded.bytes.is_empty());
        }
        eprintln!("system font families discovered: {}", catalog.installed_count());
    }
}
