use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fontdue::{Font, FontSettings};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Sans,
    SansBold,
    SansItalic,
    SansBoldItalic,
    Serif,
    SerifBold,
    SerifItalic,
    SerifBoldItalic,
    Mono,
    MonoBold,
    MonoItalic,
    MonoBoldItalic,
}

pub struct FontSystem {
    fonts: HashMap<Face, Arc<Font>>,
    fallback: Arc<Font>,
}

impl FontSystem {
    pub fn load() -> Self {
        let mut fonts = HashMap::new();
        for (face, candidates) in font_candidates() {
            if let Some(font) = load_first(&candidates) {
                fonts.insert(face, Arc::new(font));
            }
        }

        let fallback = fonts
            .get(&Face::Sans)
            .cloned()
            .or_else(|| fonts.values().next().cloned())
            .or_else(|| find_any_ttf().map(Arc::new))
            .unwrap_or_else(|| {
                panic!("Nenhuma fonte TrueType encontrada no sistema.");
            });

        // Fill any missing faces from the closest available sibling.
        for face in all_faces() {
            if !fonts.contains_key(&face) {
                let donor = nearest_face(face, &fonts).unwrap_or_else(|| fallback.clone());
                fonts.insert(face, donor);
            }
        }

        Self { fonts, fallback }
    }

    pub fn face_for(&self, family: &str, bold: bool, italic: bool) -> Face {
        let fam = family.to_ascii_lowercase();
        let serif = fam.contains("times")
            || fam.contains("georgia")
            || fam.contains("cambria")
            || fam.contains("garamond")
            || fam.contains("liberation serif")
            || fam.contains("noto serif")
            || fam.contains("palatino")
            || fam.contains("book antiqua")
            || fam.contains("century");
        let mono = fam.contains("consol")
            || fam.contains("courier")
            || fam.contains("mono")
            || fam.contains("cascadia")
            || fam.contains("lucida console");

        match (serif, mono, bold, italic) {
            (_, true, false, false) => Face::Mono,
            (_, true, true, false) => Face::MonoBold,
            (_, true, false, true) => Face::MonoItalic,
            (_, true, true, true) => Face::MonoBoldItalic,
            (true, _, false, false) => Face::Serif,
            (true, _, true, false) => Face::SerifBold,
            (true, _, false, true) => Face::SerifItalic,
            (true, _, true, true) => Face::SerifBoldItalic,
            (_, _, false, false) => Face::Sans,
            (_, _, true, false) => Face::SansBold,
            (_, _, false, true) => Face::SansItalic,
            (_, _, true, true) => Face::SansBoldItalic,
        }
    }

    pub fn get(&self, face: Face) -> &Font {
        self.fonts
            .get(&face)
            .map(|f| f.as_ref())
            .unwrap_or(self.fallback.as_ref())
    }

    pub fn measure(&self, face: Face, text: &str, size_px: f32) -> f32 {
        let font = self.get(face);
        let mut width = 0.0;
        let mut prev: Option<char> = None;
        for ch in text.chars() {
            if let Some(p) = prev {
                width += font.horizontal_kern(p, ch, size_px).unwrap_or(0.0);
            }
            width += font.metrics(ch, size_px).advance_width;
            prev = Some(ch);
        }
        width
    }

    pub fn line_metrics(&self, face: Face, size_px: f32) -> (f32, f32, f32) {
        let font = self.get(face);
        if let Some(m) = font.horizontal_line_metrics(size_px) {
            (m.ascent, m.descent.abs(), m.line_gap.max(0.0))
        } else {
            (size_px * 0.8, size_px * 0.2, size_px * 0.1)
        }
    }
}

fn all_faces() -> [Face; 12] {
    [
        Face::Sans,
        Face::SansBold,
        Face::SansItalic,
        Face::SansBoldItalic,
        Face::Serif,
        Face::SerifBold,
        Face::SerifItalic,
        Face::SerifBoldItalic,
        Face::Mono,
        Face::MonoBold,
        Face::MonoItalic,
        Face::MonoBoldItalic,
    ]
}

fn nearest_face(face: Face, fonts: &HashMap<Face, Arc<Font>>) -> Option<Arc<Font>> {
    let order: &[Face] = match face {
        Face::SansBoldItalic => &[Face::SansBold, Face::SansItalic, Face::Sans],
        Face::SansBold => &[Face::Sans],
        Face::SansItalic => &[Face::Sans],
        Face::SerifBoldItalic => &[Face::SerifBold, Face::SerifItalic, Face::Serif, Face::Sans],
        Face::SerifBold => &[Face::Serif, Face::SansBold, Face::Sans],
        Face::SerifItalic => &[Face::Serif, Face::SansItalic, Face::Sans],
        Face::Serif => &[Face::Sans],
        Face::MonoBoldItalic => &[Face::MonoBold, Face::MonoItalic, Face::Mono, Face::Sans],
        Face::MonoBold => &[Face::Mono, Face::SansBold, Face::Sans],
        Face::MonoItalic => &[Face::Mono, Face::SansItalic, Face::Sans],
        Face::Mono => &[Face::Sans],
        Face::Sans => &[],
    };
    for f in order {
        if let Some(font) = fonts.get(f) {
            return Some(font.clone());
        }
    }
    fonts.get(&Face::Sans).cloned()
}

fn load_first(paths: &[PathBuf]) -> Option<Font> {
    for path in paths {
        if let Ok(bytes) = fs::read(path) {
            if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                return Some(font);
            }
        }
    }
    None
}

fn font_candidates() -> Vec<(Face, Vec<PathBuf>)> {
    let mut dirs = Vec::new();
    #[cfg(windows)]
    {
        if let Ok(windir) = std::env::var("WINDIR") {
            dirs.push(PathBuf::from(windir).join("Fonts"));
        } else {
            dirs.push(PathBuf::from(r"C:\Windows\Fonts"));
        }
    }
    dirs.push(PathBuf::from("/usr/share/fonts/truetype/liberation"));
    dirs.push(PathBuf::from("/usr/share/fonts/truetype/liberation2"));
    dirs.push(PathBuf::from("/usr/share/fonts/truetype/dejavu"));
    dirs.push(PathBuf::from("/usr/share/fonts/truetype/croscore"));
    dirs.push(PathBuf::from("/usr/share/fonts/truetype/noto"));
    dirs.push(PathBuf::from("/usr/local/share/fonts"));

    let mut extra = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        extra.push(PathBuf::from(home).join(".local/share/fonts"));
    }

    let mut out = Vec::new();
    let families: &[(Face, &[&str])] = &[
        (
            Face::Sans,
            &[
                "calibri.ttf",
                "Carlito-Regular.ttf",
                "LiberationSans-Regular.ttf",
                "arial.ttf",
                "Arial.ttf",
                "segoeui.ttf",
                "DejaVuSans.ttf",
                "NotoSans-Regular.ttf",
            ],
        ),
        (
            Face::SansBold,
            &[
                "calibrib.ttf",
                "Carlito-Bold.ttf",
                "LiberationSans-Bold.ttf",
                "arialbd.ttf",
                "segoeuib.ttf",
                "DejaVuSans-Bold.ttf",
                "NotoSans-Bold.ttf",
            ],
        ),
        (
            Face::SansItalic,
            &[
                "calibrii.ttf",
                "Carlito-Italic.ttf",
                "LiberationSans-Italic.ttf",
                "ariali.ttf",
                "segoeuii.ttf",
                "DejaVuSans-Oblique.ttf",
                "NotoSans-Italic.ttf",
            ],
        ),
        (
            Face::SansBoldItalic,
            &[
                "calibriz.ttf",
                "Carlito-BoldItalic.ttf",
                "LiberationSans-BoldItalic.ttf",
                "arialbi.ttf",
                "segoeuiz.ttf",
                "DejaVuSans-BoldOblique.ttf",
                "NotoSans-BoldItalic.ttf",
            ],
        ),
        (
            Face::Serif,
            &[
                "times.ttf",
                "Times.ttf",
                "LiberationSerif-Regular.ttf",
                "georgia.ttf",
                "DejaVuSerif.ttf",
                "NotoSerif-Regular.ttf",
            ],
        ),
        (
            Face::SerifBold,
            &[
                "timesbd.ttf",
                "LiberationSerif-Bold.ttf",
                "georgiab.ttf",
                "DejaVuSerif-Bold.ttf",
                "NotoSerif-Bold.ttf",
            ],
        ),
        (
            Face::SerifItalic,
            &[
                "timesi.ttf",
                "LiberationSerif-Italic.ttf",
                "georgiai.ttf",
                "DejaVuSerif-Italic.ttf",
                "NotoSerif-Italic.ttf",
            ],
        ),
        (
            Face::SerifBoldItalic,
            &[
                "timesbi.ttf",
                "LiberationSerif-BoldItalic.ttf",
                "georgiaz.ttf",
                "DejaVuSerif-BoldItalic.ttf",
                "NotoSerif-BoldItalic.ttf",
            ],
        ),
        (
            Face::Mono,
            &[
                "consola.ttf",
                "cour.ttf",
                "LiberationMono-Regular.ttf",
                "DejaVuSansMono.ttf",
            ],
        ),
        (
            Face::MonoBold,
            &[
                "consolab.ttf",
                "courbd.ttf",
                "LiberationMono-Bold.ttf",
                "DejaVuSansMono-Bold.ttf",
            ],
        ),
        (
            Face::MonoItalic,
            &[
                "consolai.ttf",
                "couri.ttf",
                "LiberationMono-Italic.ttf",
                "DejaVuSansMono-Oblique.ttf",
            ],
        ),
        (
            Face::MonoBoldItalic,
            &[
                "consolaz.ttf",
                "courbi.ttf",
                "LiberationMono-BoldItalic.ttf",
                "DejaVuSansMono-BoldOblique.ttf",
            ],
        ),
    ];

    for (face, names) in families {
        let mut paths = Vec::new();
        for dir in dirs.iter().chain(extra.iter()) {
            for name in *names {
                paths.push(dir.join(name));
            }
        }
        // Also scan well-known nested dirs for the file names.
        for dir in &dirs {
            collect_named(dir, names, &mut paths);
        }
        out.push((*face, paths));
    }
    out
}

fn collect_named(dir: &Path, names: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_named(&path, names, out);
        } else if let Some(fname) = path.file_name().and_then(|s| s.to_str()) {
            if names.iter().any(|n| fname.eq_ignore_ascii_case(n)) {
                out.push(path);
            }
        }
    }
}

fn find_any_ttf() -> Option<Font> {
    let roots = [
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
        PathBuf::from(r"C:\Windows\Fonts"),
    ];
    for root in roots {
        if let Some(font) = find_ttf_in(&root) {
            return Some(font);
        }
    }
    None
}

fn find_ttf_in(dir: &Path) -> Option<Font> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(font) = find_ttf_in(&path) {
                return Some(font);
            }
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("ttf"))
            .unwrap_or(false)
        {
            if let Ok(bytes) = fs::read(&path) {
                if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                    return Some(font);
                }
            }
        }
    }
    None
}
