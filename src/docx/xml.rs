//! OOXML XML helpers shared by the Word parser.

use std::collections::HashMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::docx::DocError;
use crate::model::*;

pub(super) fn local_name(raw: &[u8]) -> &[u8] {
    match raw.iter().rposition(|b| *b == b':') {
        Some(i) => &raw[i + 1..],
        None => raw,
    }
}

pub(super) fn attr(e: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    for a in e.attributes().flatten() {
        if local_name(a.key.as_ref()) == key {
            return a
                .unescape_value()
                .ok()
                .map(|v| v.into_owned())
                .or_else(|| Some(String::from_utf8_lossy(&a.value).into_owned()));
        }
    }
    None
}

pub(super) fn attr_f32(e: &BytesStart<'_>, key: &[u8]) -> Option<f32> {
    attr(e, key)?.parse().ok()
}

pub(super) fn attr_u32(e: &BytesStart<'_>, key: &[u8]) -> Option<u32> {
    attr(e, key)?.parse().ok()
}

pub(super) fn on_off(e: &BytesStart<'_>) -> bool {
    match attr(e, b"val") {
        None => true,
        Some(v) => !matches!(
            v.to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "none"
        ),
    }
}

pub(super) fn parse_align(val: &str) -> Align {
    match val {
        "center" => Align::Center,
        "right" | "end" => Align::Right,
        "both" | "distribute" | "justify" => Align::Justify,
        _ => Align::Left,
    }
}

/// Resolve `w:shd` to a visible fill.
///
/// `nil` / `none` means no shading, even when `w:fill` is present. Google Docs
/// and Word emit `<w:shd w:val="nil" w:fill="000000"/>` as a shading reset;
/// painting that fill produces a solid black bar. `clear` paints `w:fill`.
/// `solid` paints `w:color`. `auto` is not a colour.
pub(super) fn shading_fill(e: &BytesStart<'_>) -> Option<Rgb> {
    let val = attr(e, b"val")
        .unwrap_or_else(|| "clear".into())
        .to_ascii_lowercase();
    if val == "nil" || val == "none" {
        return None;
    }

    let fill = shading_color(
        attr(e, b"fill").as_deref(),
        attr(e, b"themeFill").as_deref(),
    );
    let pattern = shading_color(
        attr(e, b"color").as_deref(),
        attr(e, b"themeColor").as_deref(),
    );

    if val == "solid" {
        return pattern.or(Some(Rgb::BLACK));
    }
    if val == "clear" {
        return fill;
    }

    // Patterned shading: approximate with the fill, darkened toward the pattern colour.
    match (fill, pattern) {
        (Some(f), Some(p)) => Some(Rgb {
            r: ((f.r as u16 + p.r as u16) / 2) as u8,
            g: ((f.g as u16 + p.g as u16) / 2) as u8,
            b: ((f.b as u16 + p.b as u16) / 2) as u8,
        }),
        (Some(f), None) => Some(f),
        (None, Some(p)) => Some(p),
        (None, None) => None,
    }
}

fn shading_color(hex: Option<&str>, theme: Option<&str>) -> Option<Rgb> {
    if let Some(theme) = theme {
        if let Some(c) = theme_color(theme) {
            return Some(c);
        }
    }
    let hex = hex?;
    if hex.eq_ignore_ascii_case("auto") || hex.is_empty() {
        return None;
    }
    Rgb::from_hex(hex)
}

pub(super) fn theme_color(name: &str) -> Option<Rgb> {
    Some(match name {
        "dk1" | "dk2" | "tx1" | "text1" => Rgb::BLACK,
        "lt1" | "lt2" | "bg1" | "background1" => Rgb::WHITE,
        "accent1" => Rgb::from_hex("5B9BD5")?,
        "accent2" => Rgb::from_hex("ED7D31")?,
        "accent3" => Rgb::from_hex("A5A5A5")?,
        "accent4" => Rgb::from_hex("FFC000")?,
        "accent5" => Rgb::from_hex("4472C4")?,
        "accent6" => Rgb::from_hex("70AD47")?,
        "hlink" | "hyperlink" => Rgb::from_hex("0563C1")?,
        "folHlink" => Rgb::from_hex("954F72")?,
        _ => return None,
    })
}

pub(super) fn highlight_color(name: &str) -> Option<Rgb> {
    let hex = match name {
        "yellow" => "FFFF00",
        "green" => "00FF00",
        "cyan" => "00FFFF",
        "magenta" => "FF00FF",
        "blue" => "0000FF",
        "red" => "FF0000",
        "darkBlue" => "000080",
        "darkCyan" => "008080",
        "darkGreen" => "008000",
        "darkMagenta" => "800080",
        "darkRed" => "800000",
        "darkYellow" => "808000",
        "darkGray" => "808080",
        "lightGray" => "C0C0C0",
        "black" => "000000",
        "white" => "FFFFFF",
        "none" => return None,
        other => other,
    };
    Rgb::from_hex(hex)
}

#[derive(Clone, Debug)]
pub(super) struct Rel {
    pub(super) rel_type: String,
    pub(super) target: String,
}

pub(super) fn parse_rels(xml: &str) -> Result<HashMap<String, Rel>, DocError> {
    let mut map = HashMap::new();
    if xml.trim().is_empty() {
        return Ok(map);
    }
    let mut reader = Reader::from_str(xml);
    let mut events = 0usize;
    loop {
        events += 1;
        if events > 100_000 {
            return Err(DocError::Message(
                "O arquivo de relacionamentos é grande demais.".into(),
            ));
        }
        match reader.read_event()? {
            Event::Start(e) | Event::Empty(e) => {
                if local_name(e.name().as_ref()) == b"Relationship" {
                    if let (Some(id), Some(target)) = (attr(&e, b"Id"), attr(&e, b"Target")) {
                        map.insert(
                            id,
                            Rel {
                                rel_type: attr(&e, b"Type").unwrap_or_default(),
                                target,
                            },
                        );
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(map)
}

pub(super) fn parse_border(e: &BytesStart<'_>) -> Option<Border> {
    let val = attr(e, b"val").unwrap_or_else(|| "single".into());
    let val = val.to_ascii_lowercase();
    if val == "nil" || val == "none" {
        return None;
    }
    // `w:sz` is in eighths of a point. `sz="6"` is 0.75 pt, not 6 pt.
    let sz = attr_f32(e, b"sz").unwrap_or(4.0);
    if sz <= 0.0 {
        return None;
    }
    let width = eighths_to_pt(sz).clamp(0.25, 24.0);
    Some(Border {
        width_pt: width,
        color: border_color(e),
    })
}

fn border_color(e: &BytesStart<'_>) -> Rgb {
    // Theme colour wins over a stale literal. Templates often keep
    // `w:color="000000"` next to `w:themeColor="background1"`, which is white.
    if let Some(theme) = attr(e, b"themeColor") {
        if let Some(mut color) = theme_color(&theme) {
            if let Some(tint) = attr(e, b"themeTint").and_then(|v| u8::from_str_radix(&v, 16).ok())
            {
                color = tint_color(color, tint);
            }
            if let Some(shade) =
                attr(e, b"themeShade").and_then(|v| u8::from_str_radix(&v, 16).ok())
            {
                color = shade_color(color, shade);
            }
            return color;
        }
    }
    match attr(e, b"color") {
        Some(c) if c.eq_ignore_ascii_case("auto") || c.is_empty() => Rgb::BLACK,
        Some(c) => Rgb::from_hex(&c).unwrap_or(Rgb::BLACK),
        None => Rgb::BLACK,
    }
}

fn tint_color(color: Rgb, tint: u8) -> Rgb {
    let t = tint as f32 / 255.0;
    Rgb {
        r: (color.r as f32 * t + 255.0 * (1.0 - t)).round() as u8,
        g: (color.g as f32 * t + 255.0 * (1.0 - t)).round() as u8,
        b: (color.b as f32 * t + 255.0 * (1.0 - t)).round() as u8,
    }
}

fn shade_color(color: Rgb, shade: u8) -> Rgb {
    let s = shade as f32 / 255.0;
    Rgb {
        r: (color.r as f32 * s).round() as u8,
        g: (color.g as f32 * s).round() as u8,
        b: (color.b as f32 * s).round() as u8,
    }
}
