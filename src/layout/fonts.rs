//! Metric-compatible font substitution used by layout and face selection.

/// Canonical family after substitution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontClass {
    Sans,
    Serif,
    Mono,
}

/// Map a document font name onto a metric-compatible class.
///
/// The pairs follow the usual metric-compatible substitutes:
/// Calibri/Carlito/Segoe UI/Aptos/Arial/Helvetica/Liberation Sans,
/// Cambria/Caladea/Georgia/Times/Liberation Serif/Garamond,
/// and Consolas/Courier/Liberation Mono.
pub fn font_class(family: &str) -> FontClass {
    let fam = family.trim().trim_matches('\'').to_ascii_lowercase();
    if fam.is_empty() {
        return FontClass::Sans;
    }
    const MONO: &[&str] = &[
        "consolas",
        "courier",
        "courier new",
        "liberation mono",
        "cascadia",
        "cascadia mono",
        "cascadia code",
        "lucida console",
        "monaco",
        "menlo",
        "dejavu sans mono",
        "noto sans mono",
        "monospace",
    ];
    const SERIF: &[&str] = &[
        "cambria",
        "caladea",
        "georgia",
        "times",
        "times new roman",
        "liberation serif",
        "garamond",
        "palatino",
        "palatino linotype",
        "book antiqua",
        "century",
        "century schoolbook",
        "noto serif",
        "dejavu serif",
        "serif",
        "cambria math",
    ];
    const SANS: &[&str] = &[
        "calibri",
        "carlito",
        "segoe ui",
        "aptos",
        "arial",
        "helvetica",
        "liberation sans",
        "candara",
        "corbel",
        "calibri light",
        "noto sans",
        "dejavu sans",
        "sans-serif",
        "sans serif",
        "tahoma",
        "verdana",
        "trebuchet ms",
        "lucida sans",
    ];
    if MONO.iter().any(|n| fam == *n || fam.contains(n)) {
        return FontClass::Mono;
    }
    if SERIF.iter().any(|n| fam == *n || fam.contains(n)) {
        return FontClass::Serif;
    }
    if SANS.iter().any(|n| fam == *n || fam.contains(n)) {
        return FontClass::Sans;
    }
    if fam.contains("mono") || fam.contains("courier") || fam.contains("consol") {
        FontClass::Mono
    } else if fam.contains("serif") && !fam.contains("sans") {
        FontClass::Serif
    } else {
        FontClass::Sans
    }
}

/// Preferred fallback chain for a document font, most specific first.
pub fn fallback_chain(family: &str) -> &'static [&'static str] {
    match font_class(family) {
        FontClass::Mono => &["Consolas", "Liberation Mono", "Courier New", "monospace"],
        FontClass::Serif => &[
            "Cambria",
            "Caladea",
            "Georgia",
            "Times New Roman",
            "Liberation Serif",
            "serif",
        ],
        FontClass::Sans => &[
            "Calibri",
            "Carlito",
            "Segoe UI",
            "Arial",
            "Liberation Sans",
            "sans-serif",
        ],
    }
}
