use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use zip::ZipArchive;

use crate::model::*;

const MAX_PART: u64 = 64 * 1024 * 1024;
const MAX_TOTAL: u64 = 256 * 1024 * 1024;

#[derive(Debug)]
pub enum DocError {
    Io(std::io::Error),
    Message(String),
}

impl std::fmt::Display for DocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Message(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for DocError {}

impl From<std::io::Error> for DocError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<zip::result::ZipError> for DocError {
    fn from(value: zip::result::ZipError) -> Self {
        Self::Message(format!("ZIP: {value}"))
    }
}

impl From<quick_xml::Error> for DocError {
    fn from(value: quick_xml::Error) -> Self {
        Self::Message(format!("XML: {value}"))
    }
}

pub fn parse_docx_path(path: impl AsRef<Path>) -> Result<Document, DocError> {
    let bytes = fs::read(path)?;
    parse_docx_bytes(&bytes)
}

pub fn parse_docx_bytes(bytes: &[u8]) -> Result<Document, DocError> {
    if bytes.len() < 4 || &bytes[0..2] != b"PK" {
        return Err(DocError::Message(
            "O arquivo não parece ser um .docx (ZIP/OOXML).".into(),
        ));
    }

    let mut zip = ZipArchive::new(Cursor::new(bytes.to_vec()))?;
    let mut total = 0u64;

    let document_xml = read_zip_text(&mut zip, "word/document.xml", &mut total)?
        .ok_or_else(|| DocError::Message("word/document.xml não encontrado.".into()))?;

    let styles_xml = read_zip_text(&mut zip, "word/styles.xml", &mut total)?.unwrap_or_default();
    let numbering_xml =
        read_zip_text(&mut zip, "word/numbering.xml", &mut total)?.unwrap_or_default();
    let rels_xml =
        read_zip_text(&mut zip, "word/_rels/document.xml.rels", &mut total)?.unwrap_or_default();

    let styles = parse_styles(&styles_xml)?;
    let numbering = parse_numbering(&numbering_xml)?;
    let rels = parse_rels(&rels_xml)?;

    let mut images = HashMap::new();
    for (id, rel) in &rels {
        if rel.rel_type.contains("/image") {
            let target = resolve_word_target(&rel.target);
            if let Some(data) = read_zip_bytes(&mut zip, &target, &mut total)? {
                images.insert(
                    id.clone(),
                    EmbeddedImage {
                        bytes: data,
                        content_type: rel.target.clone(),
                    },
                );
            }
        }
    }

    let mut parser = BodyParser::new(styles, numbering, rels);
    parser.parse(&document_xml)?;
    Ok(Document {
        page: parser.page,
        blocks: parser.blocks,
        images,
    })
}

fn resolve_word_target(target: &str) -> String {
    let t = target.trim_start_matches('/');
    if t.starts_with("word/") {
        t.to_string()
    } else {
        format!("word/{t}")
    }
}

fn find_zip_index<R: Read + std::io::Seek>(
    zip: &mut ZipArchive<R>,
    name: &str,
) -> Option<usize> {
    let want = name.replace('\\', "/").to_ascii_lowercase();
    for i in 0..zip.len() {
        if let Ok(file) = zip.by_index(i) {
            let n = file.name().replace('\\', "/").to_ascii_lowercase();
            if n == want {
                return Some(i);
            }
        }
    }
    None
}

fn read_zip_bytes<R: Read + std::io::Seek>(
    zip: &mut ZipArchive<R>,
    name: &str,
    total: &mut u64,
) -> Result<Option<Vec<u8>>, DocError> {
    let Some(idx) = find_zip_index(zip, name) else {
        return Ok(None);
    };
    let mut file = zip.by_index(idx)?;
    let size = file.size();
    if size > MAX_PART {
        return Err(DocError::Message(format!(
            "Parte OOXML grande demais: {name}"
        )));
    }
    *total = total.saturating_add(size);
    if *total > MAX_TOTAL {
        return Err(DocError::Message("Documento OOXML grande demais.".into()));
    }
    let mut buf = Vec::with_capacity(size as usize);
    file.read_to_end(&mut buf)?;
    Ok(Some(buf))
}

fn read_zip_text<R: Read + std::io::Seek>(
    zip: &mut ZipArchive<R>,
    name: &str,
    total: &mut u64,
) -> Result<Option<String>, DocError> {
    match read_zip_bytes(zip, name, total)? {
        Some(bytes) => Ok(Some(decode_xml_bytes(&bytes))),
        None => Ok(None),
    }
}

fn decode_xml_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn local_name(raw: &[u8]) -> &[u8] {
    match raw.iter().rposition(|b| *b == b':') {
        Some(i) => &raw[i + 1..],
        None => raw,
    }
}

fn attr(e: &BytesStart<'_>, key: &[u8]) -> Option<String> {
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

fn attr_f32(e: &BytesStart<'_>, key: &[u8]) -> Option<f32> {
    attr(e, key)?.parse().ok()
}

fn attr_u32(e: &BytesStart<'_>, key: &[u8]) -> Option<u32> {
    attr(e, key)?.parse().ok()
}

fn on_off(e: &BytesStart<'_>) -> bool {
    match attr(e, b"val") {
        None => true,
        Some(v) => !matches!(
            v.to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "none"
        ),
    }
}

fn parse_align(val: &str) -> Align {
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
fn shading_fill(e: &BytesStart<'_>) -> Option<Rgb> {
    let val = attr(e, b"val")
        .unwrap_or_else(|| "clear".into())
        .to_ascii_lowercase();
    if val == "nil" || val == "none" {
        return None;
    }

    let fill = shading_color(attr(e, b"fill").as_deref(), attr(e, b"themeFill").as_deref());
    let pattern = shading_color(attr(e, b"color").as_deref(), attr(e, b"themeColor").as_deref());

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

fn theme_color(name: &str) -> Option<Rgb> {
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

fn highlight_color(name: &str) -> Option<Rgb> {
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

#[derive(Clone, Debug, Default)]
struct Style {
    based_on: Option<String>,
    para: ParaPropsPartial,
    run: RunPropsPartial,
}

#[derive(Clone, Debug, Default)]
struct ParaPropsPartial {
    align: Option<Align>,
    space_before: Option<f32>,
    space_after: Option<f32>,
    line_mult: Option<f32>,
    line_exact: Option<f32>,
    indent_left: Option<f32>,
    indent_right: Option<f32>,
    indent_first: Option<f32>,
    page_break_before: Option<bool>,
    /// `None` = unspecified. `Some(None)` = explicit no shading (`nil`).
    shading: Option<Option<Rgb>>,
    border_top: Option<Option<Border>>,
    border_right: Option<Option<Border>>,
    border_bottom: Option<Option<Border>>,
    border_left: Option<Option<Border>>,
}

#[derive(Clone, Debug, Default)]
struct RunPropsPartial {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    size_pt: Option<f32>,
    color: Option<Rgb>,
    highlight: Option<Option<Rgb>>,
    font: Option<String>,
}

impl ParaPropsPartial {
    fn apply_to(&self, dst: &mut ParaProps) {
        if let Some(v) = self.align {
            dst.align = v;
        }
        if let Some(v) = self.space_before {
            dst.space_before = v;
        }
        if let Some(v) = self.space_after {
            dst.space_after = v;
        }
        if let Some(v) = self.line_mult {
            dst.line_mult = v;
        }
        if self.line_exact.is_some() {
            dst.line_exact = self.line_exact;
        }
        if let Some(v) = self.indent_left {
            dst.indent_left = v;
        }
        if let Some(v) = self.indent_right {
            dst.indent_right = v;
        }
        if let Some(v) = self.indent_first {
            dst.indent_first = v;
        }
        if let Some(v) = self.page_break_before {
            dst.page_break_before = v;
        }
        if let Some(v) = self.shading {
            dst.shading = v;
        }
        if let Some(v) = self.border_top {
            dst.borders.top = v;
        }
        if let Some(v) = self.border_right {
            dst.borders.right = v;
        }
        if let Some(v) = self.border_bottom {
            dst.borders.bottom = v;
        }
        if let Some(v) = self.border_left {
            dst.borders.left = v;
        }
    }
}

impl RunPropsPartial {
    fn apply_to(&self, dst: &mut RunProps) {
        if let Some(v) = self.bold {
            dst.bold = v;
        }
        if let Some(v) = self.italic {
            dst.italic = v;
        }
        if let Some(v) = self.underline {
            dst.underline = v;
        }
        if let Some(v) = self.strike {
            dst.strike = v;
        }
        if let Some(v) = self.size_pt {
            dst.size_pt = v;
        }
        if let Some(v) = self.color {
            dst.color = v;
        }
        if let Some(v) = self.highlight {
            dst.highlight = v;
        }
        if let Some(v) = &self.font {
            dst.font = v.clone();
        }
    }
}

#[derive(Clone, Debug, Default)]
struct StyleSheet {
    defaults_para: ParaProps,
    defaults_run: RunProps,
    styles: HashMap<String, Style>,
    default_para_style: Option<String>,
}

impl StyleSheet {
    fn resolve_para(&self, style_id: Option<&str>) -> (ParaProps, RunProps) {
        let mut para = self.defaults_para.clone();
        let mut run = self.defaults_run.clone();
        let id = style_id
            .map(|s| s.to_string())
            .or_else(|| self.default_para_style.clone())
            .unwrap_or_else(|| "Normal".into());
        self.apply_style_chain(&id, &mut para, &mut run, 0);
        (para, run)
    }

    fn resolve_char(&self, style_id: &str, run: &mut RunProps) {
        let mut para = ParaProps::with_defaults();
        self.apply_style_chain(style_id, &mut para, run, 0);
    }

    fn apply_style_chain(&self, id: &str, para: &mut ParaProps, run: &mut RunProps, depth: u8) {
        if depth > 16 {
            return;
        }
        let Some(style) = self.styles.get(id) else {
            apply_builtin_heading(id, para, run);
            return;
        };
        if let Some(base) = &style.based_on {
            self.apply_style_chain(base, para, run, depth + 1);
        } else {
            apply_builtin_heading(id, para, run);
        }
        style.para.apply_to(para);
        style.run.apply_to(run);
    }
}

fn apply_builtin_heading(id: &str, para: &mut ParaProps, run: &mut RunProps) {
    let key = id.to_ascii_lowercase();
    let (size, before, after, color) = match key.as_str() {
        "heading1" | "titulo1" | "título1" => (16.0, 12.0, 6.0, "2F5496"),
        "heading2" | "titulo2" | "título2" => (13.0, 10.0, 4.0, "2F5496"),
        "heading3" | "titulo3" | "título3" => (12.0, 8.0, 4.0, "1F4D78"),
        "heading4" | "titulo4" => (11.0, 8.0, 2.0, "2F5496"),
        "heading5" | "titulo5" => (11.0, 8.0, 2.0, "2F5496"),
        "heading6" | "titulo6" => (11.0, 8.0, 2.0, "1F4D78"),
        "title" | "titulo" | "título" => (28.0, 0.0, 8.0, "000000"),
        _ => return,
    };
    run.bold = true;
    run.size_pt = size;
    if let Some(c) = Rgb::from_hex(color) {
        run.color = c;
    }
    para.space_before = before;
    para.space_after = after;
    para.line_mult = 1.08;
}

fn parse_styles(xml: &str) -> Result<StyleSheet, DocError> {
    let mut sheet = StyleSheet {
        defaults_para: ParaProps::with_defaults(),
        defaults_run: RunProps::default(),
        styles: HashMap::new(),
        default_para_style: Some("Normal".into()),
    };
    if xml.trim().is_empty() {
        seed_builtin_styles(&mut sheet);
        return Ok(sheet);
    }

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut current: Option<(String, Style)> = None;
    let mut in_ppr = false;
    let mut in_rpr = false;
    let mut in_pbdr = false;
    let mut in_doc_defaults = false;
    let mut in_rpr_default = false;
    let mut in_ppr_default = false;

    loop {
        match reader.read_event()? {
            Event::Start(e) | Event::Empty(e) => {
                let name = local_name(e.name().as_ref()).to_vec();
                match name.as_slice() {
                    b"docDefaults" => in_doc_defaults = true,
                    b"rPrDefault" => in_rpr_default = true,
                    b"pPrDefault" => in_ppr_default = true,
                    b"style" => {
                        let id = attr(&e, b"styleId").unwrap_or_default();
                        let ty = attr(&e, b"type").unwrap_or_default();
                        let is_default = attr(&e, b"default")
                            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                            .unwrap_or(false);
                        if is_default && ty == "paragraph" {
                            sheet.default_para_style = Some(id.clone());
                        }
                        let _ = ty;
                        current = Some((id, Style::default()));
                    }
                    b"basedOn" => {
                        if let Some((_, style)) = current.as_mut() {
                            style.based_on = attr(&e, b"val");
                        }
                    }
                    b"pPr" => in_ppr = true,
                    b"rPr" => in_rpr = true,
                    b"pBdr" => in_pbdr = in_ppr || in_ppr_default,
                    _ => {
                        if in_pbdr {
                            if let Some((_, style)) = current.as_mut() {
                                apply_para_border(&name, &e, &mut style.para);
                            } else if in_doc_defaults {
                                let mut tmp = ParaPropsPartial::default();
                                apply_para_border(&name, &e, &mut tmp);
                                tmp.apply_to(&mut sheet.defaults_para);
                            }
                        } else if in_ppr || in_ppr_default {
                            if let Some((_, style)) = current.as_mut() {
                                apply_ppr_tag(&name, &e, &mut style.para);
                            } else if in_doc_defaults {
                                let mut tmp = ParaPropsPartial::default();
                                apply_ppr_tag(&name, &e, &mut tmp);
                                tmp.apply_to(&mut sheet.defaults_para);
                            }
                        }
                        if in_rpr || in_rpr_default {
                            if let Some((_, style)) = current.as_mut() {
                                apply_rpr_tag(&name, &e, &mut style.run);
                            } else if in_doc_defaults {
                                let mut tmp = RunPropsPartial::default();
                                apply_rpr_tag(&name, &e, &mut tmp);
                                tmp.apply_to(&mut sheet.defaults_run);
                            }
                        }
                    }
                }
            }
            Event::End(e) => {
                let name = local_name(e.name().as_ref()).to_vec();
                match name.as_slice() {
                    b"docDefaults" => in_doc_defaults = false,
                    b"rPrDefault" => in_rpr_default = false,
                    b"pPrDefault" => in_ppr_default = false,
                    b"pPr" => {
                        in_ppr = false;
                        in_pbdr = false;
                    }
                    b"pBdr" => in_pbdr = false,
                    b"rPr" => in_rpr = false,
                    b"style" => {
                        if let Some((id, style)) = current.take() {
                            if !id.is_empty() {
                                sheet.styles.insert(id, style);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    seed_builtin_styles(&mut sheet);
    Ok(sheet)
}

fn seed_builtin_styles(sheet: &mut StyleSheet) {
    for id in [
        "Heading1", "Heading2", "Heading3", "Heading4", "Heading5", "Heading6", "Title",
    ] {
        sheet.styles.entry(id.to_string()).or_insert_with(|| Style {
            based_on: Some("Normal".into()),
            ..Style::default()
        });
    }
}

fn apply_ppr_tag(name: &[u8], e: &BytesStart<'_>, dst: &mut ParaPropsPartial) {
    match name {
        b"jc" => {
            if let Some(v) = attr(e, b"val") {
                dst.align = Some(parse_align(&v));
            }
        }
        b"spacing" => {
            if let Some(v) = attr_f32(e, b"before") {
                dst.space_before = Some(twips_to_pt(v));
            }
            if let Some(v) = attr_f32(e, b"after") {
                dst.space_after = Some(twips_to_pt(v));
            }
            if let Some(v) = attr_f32(e, b"line") {
                let rule = attr(e, b"lineRule").unwrap_or_else(|| "auto".into());
                if rule == "auto" {
                    dst.line_mult = Some((v / 240.0).max(0.6));
                    dst.line_exact = None;
                } else {
                    dst.line_exact = Some(twips_to_pt(v).max(1.0));
                }
            }
        }
        b"ind" => {
            if let Some(v) = attr_f32(e, b"left").or_else(|| attr_f32(e, b"start")) {
                dst.indent_left = Some(twips_to_pt(v));
            }
            if let Some(v) = attr_f32(e, b"right").or_else(|| attr_f32(e, b"end")) {
                dst.indent_right = Some(twips_to_pt(v));
            }
            if let Some(v) = attr_f32(e, b"firstLine") {
                dst.indent_first = Some(twips_to_pt(v));
            }
            if let Some(v) = attr_f32(e, b"hanging") {
                dst.indent_first = Some(-twips_to_pt(v));
            }
        }
        b"pageBreakBefore" => dst.page_break_before = Some(on_off(e)),
        b"shd" => {
            dst.shading = Some(shading_fill(e));
        }
        b"top" | b"left" | b"bottom" | b"right" => {
            // Paragraph borders are applied only while inside `w:pBdr`.
            // The caller gates that; this arm is unused unless the gate is open.
            let _ = dst;
        }
        _ => {}
    }
}

fn apply_para_border(name: &[u8], e: &BytesStart<'_>, dst: &mut ParaPropsPartial) {
    let border = parse_border(e);
    match name {
        b"top" => dst.border_top = Some(border),
        b"left" => dst.border_left = Some(border),
        b"bottom" => dst.border_bottom = Some(border),
        b"right" => dst.border_right = Some(border),
        _ => {}
    }
}

fn apply_rpr_tag(name: &[u8], e: &BytesStart<'_>, dst: &mut RunPropsPartial) {
    match name {
        b"b" => dst.bold = Some(on_off(e)),
        b"i" => dst.italic = Some(on_off(e)),
        b"u" => {
            let val = attr(e, b"val").unwrap_or_else(|| "single".into());
            dst.underline = Some(val != "none");
        }
        b"strike" | b"dstrike" => dst.strike = Some(on_off(e)),
        b"sz" | b"szCs" => {
            if let Some(v) = attr_f32(e, b"val") {
                dst.size_pt = Some(half_points_to_pt(v).clamp(1.0, 400.0));
            }
        }
        b"color" => {
            if let Some(v) = attr(e, b"val") {
                if let Some(c) = Rgb::from_hex(&v) {
                    dst.color = Some(c);
                }
            } else if let Some(theme) = attr(e, b"themeColor") {
                dst.color = theme_color(&theme);
            }
        }
        b"highlight" => {
            dst.highlight = Some(attr(e, b"val").and_then(|v| highlight_color(&v)));
        }
        b"shd" => {
            if dst.highlight.is_none() {
                dst.highlight = Some(shading_fill(e));
            }
        }
        b"rFonts" => {
            dst.font = attr(e, b"ascii")
                .or_else(|| attr(e, b"hAnsi"))
                .or_else(|| attr(e, b"cs"))
                .or_else(|| attr(e, b"eastAsia"));
        }
        _ => {}
    }
}

#[derive(Clone, Debug, Default)]
struct Numbering {
    nums: HashMap<u32, u32>,
    abstracts: HashMap<u32, AbstractNum>,
}

#[derive(Clone, Debug, Default)]
struct AbstractNum {
    levels: HashMap<u32, NumLevel>,
}

#[derive(Clone, Debug)]
struct NumLevel {
    start: u32,
    fmt: String,
    text: String,
    indent_left: f32,
    hanging: f32,
}

impl Default for NumLevel {
    fn default() -> Self {
        Self {
            start: 1,
            fmt: "decimal".into(),
            text: "%1.".into(),
            indent_left: 36.0,
            hanging: 18.0,
        }
    }
}

fn parse_numbering(xml: &str) -> Result<Numbering, DocError> {
    let mut numbering = Numbering::default();
    if xml.trim().is_empty() {
        return Ok(numbering);
    }
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut abs_id: Option<u32> = None;
    let mut num_id: Option<u32> = None;
    let mut level: Option<(u32, NumLevel)> = None;
    let mut in_lvl_ppr = false;

    loop {
        match reader.read_event()? {
            Event::Start(e) | Event::Empty(e) => {
                let name = local_name(e.name().as_ref()).to_vec();
                match name.as_slice() {
                    b"abstractNum" => abs_id = attr_u32(&e, b"abstractNumId"),
                    b"num" => num_id = attr_u32(&e, b"numId"),
                    b"abstractNumId" => {
                        if let (Some(nid), Some(aid)) = (num_id, attr_u32(&e, b"val")) {
                            numbering.nums.insert(nid, aid);
                        }
                    }
                    b"lvl" => {
                        let ilvl = attr_u32(&e, b"ilvl").unwrap_or(0);
                        level = Some((ilvl, NumLevel::default()));
                    }
                    b"start" => {
                        if let Some((_, lvl)) = level.as_mut() {
                            if let Some(v) = attr_u32(&e, b"val") {
                                lvl.start = v;
                            }
                        }
                    }
                    b"numFmt" => {
                        if let Some((_, lvl)) = level.as_mut() {
                            if let Some(v) = attr(&e, b"val") {
                                lvl.fmt = v;
                            }
                        }
                    }
                    b"lvlText" => {
                        if let Some((_, lvl)) = level.as_mut() {
                            if let Some(v) = attr(&e, b"val") {
                                lvl.text = v;
                            }
                        }
                    }
                    b"pPr" => in_lvl_ppr = level.is_some(),
                    b"ind" if in_lvl_ppr => {
                        if let Some((_, lvl)) = level.as_mut() {
                            if let Some(v) = attr_f32(&e, b"left").or_else(|| attr_f32(&e, b"start"))
                            {
                                lvl.indent_left = twips_to_pt(v);
                            }
                            if let Some(v) = attr_f32(&e, b"hanging") {
                                lvl.hanging = twips_to_pt(v);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) => {
                let name = local_name(e.name().as_ref()).to_vec();
                match name.as_slice() {
                    b"lvl" => {
                        if let (Some(aid), Some((ilvl, lvl))) = (abs_id, level.take()) {
                            numbering
                                .abstracts
                                .entry(aid)
                                .or_default()
                                .levels
                                .insert(ilvl, lvl);
                        }
                    }
                    b"abstractNum" => abs_id = None,
                    b"num" => num_id = None,
                    b"pPr" => in_lvl_ppr = false,
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(numbering)
}

#[derive(Clone, Debug)]
struct Rel {
    rel_type: String,
    target: String,
}

fn parse_rels(xml: &str) -> Result<HashMap<String, Rel>, DocError> {
    let mut map = HashMap::new();
    if xml.trim().is_empty() {
        return Ok(map);
    }
    let mut reader = Reader::from_str(xml);
    loop {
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

struct BodyParser {
    styles: StyleSheet,
    numbering: Numbering,
    rels: HashMap<String, Rel>,
    page: PageSetup,
    blocks: Vec<Block>,
    counters: HashMap<(u32, u32), u32>,
}

struct ParaBuild {
    style_id: Option<String>,
    direct_para: ParaPropsPartial,
    inlines: Vec<Inline>,
    num_id: Option<u32>,
    ilvl: u32,
}

struct RunBuild {
    props: RunPropsPartial,
    style_id: Option<String>,
    text: String,
}

struct TableBuild {
    table: Table,
    current_row: Option<TableRow>,
    current_cell: Option<TableCell>,
    cell_blocks: Vec<Block>,
}

impl BodyParser {
    fn new(styles: StyleSheet, numbering: Numbering, rels: HashMap<String, Rel>) -> Self {
        Self {
            styles,
            numbering,
            rels,
            page: PageSetup::default(),
            blocks: Vec::new(),
            counters: HashMap::new(),
        }
    }

    fn parse(&mut self, xml: &str) -> Result<(), DocError> {
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(false);

        let mut para: Option<ParaBuild> = None;
        let mut run: Option<RunBuild> = None;
        let mut in_text = false;
        let mut in_ppr = false;
        let mut in_rpr = false;
        let mut in_numpr = false;
        let mut in_pbdr = false;
        let mut in_tbl_borders = false;
        let mut in_tc_borders = false;
        let mut hyperlink: Option<String> = None;
        let mut tables: Vec<TableBuild> = Vec::new();
        let mut drawing_embed: Option<String> = None;
        let mut drawing_cx: Option<f32> = None;
        let mut drawing_cy: Option<f32> = None;
        let mut drawing_rule: Option<Inline> = None;
        let mut in_drawing = false;
        let mut skip_instr = false;
        let mut sect_seen_page = false;

        loop {
            match reader.read_event()? {
                Event::Start(e) => {
                    let name_owned = e.name().as_ref().to_vec();
                    let name = local_name(&name_owned);
                    match name {
                        b"tbl" => {
                            tables.push(TableBuild {
                                table: Table {
                                    col_widths: Vec::new(),
                                    rows: Vec::new(),
                                    borders: Borders::default(),
                                    cell_margin: 4.0,
                                },
                                current_row: None,
                                current_cell: None,
                                cell_blocks: Vec::new(),
                            });
                        }
                        b"tr" => {
                            if let Some(t) = tables.last_mut() {
                                t.current_row = Some(TableRow {
                                    cells: Vec::new(),
                                    height_pt: None,
                                });
                            }
                        }
                        b"tc" => {
                            if let Some(t) = tables.last_mut() {
                                t.current_cell = Some(TableCell {
                                    blocks: Vec::new(),
                                    grid_span: 1,
                                    v_merge: VMerge::None,
                                    shading: None,
                                    borders: Borders::default(),
                                    width_pt: None,
                                });
                                t.cell_blocks.clear();
                            }
                        }
                        b"p" => {
                            para = Some(ParaBuild {
                                style_id: None,
                                direct_para: ParaPropsPartial::default(),
                                inlines: Vec::new(),
                                num_id: None,
                                ilvl: 0,
                            });
                        }
                        b"pPr" => in_ppr = true,
                        b"pBdr" => in_pbdr = in_ppr,
                        b"tblBorders" => in_tbl_borders = true,
                        b"tcBorders" => in_tc_borders = true,
                        b"numPr" => in_numpr = true,
                        b"r" => {
                            run = Some(RunBuild {
                                props: RunPropsPartial::default(),
                                style_id: None,
                                text: String::new(),
                            });
                        }
                        b"rPr" => in_rpr = true,
                        b"t" => in_text = true,
                        b"hyperlink" => {
                            hyperlink = attr(&e, b"id").and_then(|id| {
                                self.rels.get(&id).map(|r| r.target.clone())
                            }).or_else(|| attr(&e, b"anchor").map(|a| format!("#{a}")));
                        }
                        b"drawing" | b"pict" => {
                            in_drawing = true;
                            drawing_embed = None;
                            drawing_cx = None;
                            drawing_cy = None;
                            drawing_rule = None;
                        }
                        b"instrText" => skip_instr = true,
                        b"tblGrid" | b"tcPr" | b"tblPr" | b"trPr" | b"pPrChange" => {}
                        _ => {
                            if in_pbdr {
                                if let Some(p) = para.as_mut() {
                                    apply_para_border(name, &e, &mut p.direct_para);
                                }
                            } else if in_ppr {
                                if let Some(p) = para.as_mut() {
                                    apply_ppr_start(name, &e, p, in_numpr);
                                }
                            }
                            if in_rpr {
                                if let Some(r) = run.as_mut() {
                                    if name == b"rStyle" {
                                        r.style_id = attr(&e, b"val");
                                    } else {
                                        apply_rpr_tag(name, &e, &mut r.props);
                                    }
                                }
                            }
                            apply_table_tag(
                                name,
                                &e,
                                tables.last_mut(),
                                in_tbl_borders || in_tc_borders,
                            );
                            apply_page_tag(name, &e, &mut self.page, &mut sect_seen_page);
                            if in_drawing {
                                capture_drawing(
                                    name,
                                    &e,
                                    &mut drawing_embed,
                                    &mut drawing_cx,
                                    &mut drawing_cy,
                                    &mut drawing_rule,
                                );
                            }
                        }
                    }
                }
                Event::Empty(e) => {
                    let name_owned = e.name().as_ref().to_vec();
                    let name = local_name(&name_owned);
                    match name {
                        b"tab" => {
                            if let (Some(p), Some(r)) = (para.as_mut(), run.as_ref()) {
                                let props = self.finish_run_props(p, r, hyperlink.as_deref());
                                p.inlines.push(Inline::Tab { props });
                            }
                        }
                        b"br" => {
                            let ty = attr(&e, b"type").unwrap_or_default();
                            if ty == "page" {
                                if let Some(p) = para.as_mut() {
                                    p.inlines.push(Inline::Break);
                                }
                                self.push_block(Block::PageBreak, &mut tables);
                            } else if let Some(p) = para.as_mut() {
                                p.inlines.push(Inline::Break);
                            }
                        }
                        b"cr" => {
                            if let Some(p) = para.as_mut() {
                                p.inlines.push(Inline::Break);
                            }
                        }
                        b"lastRenderedPageBreak" => {}
                        b"bookmarkStart" | b"bookmarkEnd" | b"proofErr" | b"commentRangeStart"
                        | b"commentRangeEnd" => {}
                        b"pBdr" => in_pbdr = in_ppr,
                        b"tblBorders" => in_tbl_borders = true,
                        b"tcBorders" => in_tc_borders = true,
                        _ => {
                            if in_pbdr {
                                if let Some(p) = para.as_mut() {
                                    apply_para_border(name, &e, &mut p.direct_para);
                                }
                            } else if in_ppr {
                                if let Some(p) = para.as_mut() {
                                    apply_ppr_start(name, &e, p, in_numpr);
                                }
                            }
                            if in_rpr {
                                if let Some(r) = run.as_mut() {
                                    if name == b"rStyle" {
                                        r.style_id = attr(&e, b"val");
                                    } else {
                                        apply_rpr_tag(name, &e, &mut r.props);
                                    }
                                }
                            }
                            apply_table_tag(
                                name,
                                &e,
                                tables.last_mut(),
                                in_tbl_borders || in_tc_borders,
                            );
                            apply_page_tag(name, &e, &mut self.page, &mut sect_seen_page);
                            if in_drawing {
                                capture_drawing(
                                    name,
                                    &e,
                                    &mut drawing_embed,
                                    &mut drawing_cx,
                                    &mut drawing_cy,
                                    &mut drawing_rule,
                                );
                            }
                        }
                    }
                }
                Event::Text(t) => {
                    if in_text && !skip_instr {
                        if let Some(r) = run.as_mut() {
                            r.text.push_str(&t.unescape().unwrap_or_default());
                        }
                    }
                }
                Event::CData(t) => {
                    if in_text && !skip_instr {
                        if let Some(r) = run.as_mut() {
                            r.text.push_str(&String::from_utf8_lossy(&t));
                        }
                    }
                }
                Event::End(e) => {
                    let name_owned = e.name().as_ref().to_vec();
                    let name = local_name(&name_owned);
                    match name {
                        b"t" => in_text = false,
                        b"instrText" => skip_instr = false,
                        b"pPr" => {
                            in_ppr = false;
                            in_pbdr = false;
                        }
                        b"pBdr" => in_pbdr = false,
                        b"tblBorders" => in_tbl_borders = false,
                        b"tcBorders" => in_tc_borders = false,
                        b"numPr" => in_numpr = false,
                        b"rPr" => in_rpr = false,
                        b"r" => {
                            if let (Some(p), Some(r)) = (para.as_mut(), run.take()) {
                                if !r.text.is_empty() {
                                    let props = self.finish_run_props(p, &r, hyperlink.as_deref());
                                    p.inlines.push(Inline::Text {
                                        text: r.text,
                                        props,
                                    });
                                }
                            }
                        }
                        b"hyperlink" => hyperlink = None,
                        b"drawing" | b"pict" => {
                            if let Some(p) = para.as_mut() {
                                if let Some(rule) = drawing_rule.take() {
                                    p.inlines.push(rule);
                                } else if let Some(rel) = drawing_embed.take() {
                                    // Honor the drawing extent. `cy="1270"` is 0.1 pt:
                                    // clamping that up to 8 pt turns a Google Docs
                                    // hairline image into a thick black bar.
                                    let w = drawing_cx.map(emu_to_pt);
                                    let h = drawing_cy.map(emu_to_pt);
                                    let degenerate = w.is_some_and(|v| v < 0.5) || h.is_some_and(|v| v < 0.5);
                                    if !degenerate {
                                        p.inlines.push(Inline::Image {
                                            rel_id: rel,
                                            width_pt: w.unwrap_or(200.0).max(0.5),
                                            height_pt: h.unwrap_or(150.0).max(0.5),
                                        });
                                    }
                                }
                            }
                            in_drawing = false;
                        }
                        b"p" => {
                            if let Some(p) = para.take() {
                                let paragraph = self.finish_paragraph(p);
                                let block = Block::Paragraph(paragraph);
                                if let Some(t) = tables.last_mut() {
                                    t.cell_blocks.push(block);
                                } else {
                                    self.blocks.push(block);
                                }
                            }
                        }
                        b"tc" => {
                            if let Some(t) = tables.last_mut() {
                                if let Some(mut cell) = t.current_cell.take() {
                                    cell.blocks = std::mem::take(&mut t.cell_blocks);
                                    if let Some(row) = t.current_row.as_mut() {
                                        row.cells.push(cell);
                                    }
                                }
                            }
                        }
                        b"tr" => {
                            if let Some(t) = tables.last_mut() {
                                if let Some(row) = t.current_row.take() {
                                    t.table.rows.push(row);
                                }
                            }
                        }
                        b"tbl" => {
                            if let Some(done) = tables.pop() {
                                let block = Block::Table(done.table);
                                if let Some(parent) = tables.last_mut() {
                                    parent.cell_blocks.push(block);
                                } else {
                                    self.blocks.push(block);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        Ok(())
    }

    fn finish_run_props(&self, para: &ParaBuild, run: &RunBuild, hyperlink: Option<&str>) -> RunProps {
        let (_, mut props) = self.styles.resolve_para(para.style_id.as_deref());
        if let Some(id) = &run.style_id {
            self.styles.resolve_char(id, &mut props);
        }
        run.props.apply_to(&mut props);
        if let Some(url) = hyperlink {
            props.hyperlink = Some(url.to_string());
            props.underline = true;
            if props.color == Rgb::BLACK {
                props.color = Rgb::from_hex("0563C1").unwrap();
            }
        }
        props
    }

    fn finish_paragraph(&mut self, p: ParaBuild) -> Paragraph {
        let (mut props, style_run) = self.styles.resolve_para(p.style_id.as_deref());
        p.direct_para.apply_to(&mut props);

        let mut list_marker = None;
        let mut list_marker_props = None;
        if let Some(num_id) = p.num_id {
            if num_id != 0 {
                if let Some(marker) = self.next_marker(num_id, p.ilvl) {
                    if let Some(level) = self.level(num_id, p.ilvl) {
                        if p.direct_para.indent_left.is_none() {
                            props.indent_left = level.indent_left;
                        }
                        if p.direct_para.indent_first.is_none() {
                            props.indent_first = -level.hanging;
                        }
                    }
                    let mut mp = style_run.clone();
                    mp.hyperlink = None;
                    list_marker = Some(marker);
                    list_marker_props = Some(mp);
                }
            }
        }

        Paragraph {
            props,
            inlines: p.inlines,
            list_marker,
            list_marker_props,
        }
    }

    fn level(&self, num_id: u32, ilvl: u32) -> Option<NumLevel> {
        let abs = *self.numbering.nums.get(&num_id)?;
        self.numbering
            .abstracts
            .get(&abs)?
            .levels
            .get(&ilvl)
            .cloned()
    }

    fn next_marker(&mut self, num_id: u32, ilvl: u32) -> Option<String> {
        let level = self.level(num_id, ilvl).unwrap_or_default();
        // Reset deeper levels.
        let keys: Vec<(u32, u32)> = self
            .counters
            .keys()
            .copied()
            .filter(|(n, l)| *n == num_id && *l > ilvl)
            .collect();
        for k in keys {
            self.counters.remove(&k);
        }
        let counter = self.counters.entry((num_id, ilvl)).or_insert(level.start.saturating_sub(1));
        *counter += 1;
        let n = *counter;

        if level.fmt == "bullet" {
            return Some(bullet_glyph(&level.text, ilvl));
        }

        let mut text = level.text.clone();
        for lvl in 0..=ilvl {
            let value = if lvl == ilvl {
                n
            } else {
                *self.counters.get(&(num_id, lvl)).unwrap_or(&1)
            };
            let fmt = self
                .level(num_id, lvl)
                .map(|l| l.fmt)
                .unwrap_or_else(|| "decimal".into());
            let rendered = format_num(value, &fmt);
            text = text.replace(&format!("%{}", lvl + 1), &rendered);
        }
        Some(text)
    }

    fn push_block(&mut self, block: Block, tables: &mut [TableBuild]) {
        if let Some(t) = tables.last_mut() {
            t.cell_blocks.push(block);
        } else {
            self.blocks.push(block);
        }
    }
}

fn apply_ppr_start(name: &[u8], e: &BytesStart<'_>, p: &mut ParaBuild, in_numpr: bool) {
    match name {
        b"pStyle" => p.style_id = attr(e, b"val"),
        b"ilvl" if in_numpr => p.ilvl = attr_u32(e, b"val").unwrap_or(0),
        b"numId" if in_numpr => p.num_id = attr_u32(e, b"val"),
        _ => apply_ppr_tag(name, e, &mut p.direct_para),
    }
}

fn apply_page_tag(name: &[u8], e: &BytesStart<'_>, page: &mut PageSetup, seen: &mut bool) {
    match name {
        b"pgSz" => {
            if let Some(w) = attr_f32(e, b"w") {
                page.width_pt = twips_to_pt(w);
            }
            if let Some(h) = attr_f32(e, b"h") {
                page.height_pt = twips_to_pt(h);
            }
            *seen = true;
        }
        b"pgMar" => {
            if let Some(v) = attr_f32(e, b"top") {
                page.margin_top = twips_to_pt(v);
            }
            if let Some(v) = attr_f32(e, b"right") {
                page.margin_right = twips_to_pt(v);
            }
            if let Some(v) = attr_f32(e, b"bottom") {
                page.margin_bottom = twips_to_pt(v);
            }
            if let Some(v) = attr_f32(e, b"left") {
                page.margin_left = twips_to_pt(v);
            }
        }
        _ => {}
    }
}

fn apply_table_tag(
    name: &[u8],
    e: &BytesStart<'_>,
    table: Option<&mut TableBuild>,
    in_borders: bool,
) {
    let Some(t) = table else { return };
    match name {
        b"gridCol" => {
            if let Some(w) = attr_f32(e, b"w") {
                t.table.col_widths.push(twips_to_pt(w));
            }
        }
        b"tblCellMar" => {}
        b"top" | b"left" | b"bottom" | b"right" | b"insideH" | b"insideV" if in_borders => {
            if in_borders && t.current_cell.is_some() && name != b"insideH" && name != b"insideV" {
                if let Some(cell) = t.current_cell.as_mut() {
                    set_border(&mut cell.borders, name, e);
                }
            } else if t.current_cell.is_none() {
                set_border(&mut t.table.borders, name, e);
            } else if name == b"insideH" || name == b"insideV" {
                set_border(&mut t.table.borders, name, e);
            }
        }
        b"gridSpan" => {
            if let Some(cell) = t.current_cell.as_mut() {
                cell.grid_span = attr_u32(e, b"val").unwrap_or(1).max(1);
            }
        }
        b"vMerge" => {
            if let Some(cell) = t.current_cell.as_mut() {
                cell.v_merge = match attr(e, b"val").as_deref() {
                    Some("restart") => VMerge::Restart,
                    _ => VMerge::Continue,
                };
            }
        }
        b"shd" => {
            if let Some(cell) = t.current_cell.as_mut() {
                cell.shading = shading_fill(e);
            }
        }
        b"tcW" => {
            if let Some(cell) = t.current_cell.as_mut() {
                if let Some(w) = attr_f32(e, b"w") {
                    let ty = attr(e, b"type").unwrap_or_else(|| "dxa".into());
                    if ty == "dxa" || ty == "nil" || ty.is_empty() {
                        cell.width_pt = Some(twips_to_pt(w));
                    }
                }
            }
        }
        b"trHeight" => {
            if let Some(row) = t.current_row.as_mut() {
                if let Some(h) = attr_f32(e, b"val") {
                    row.height_pt = Some(twips_to_pt(h));
                }
            }
        }
        _ => {}
    }
}

fn parse_border(e: &BytesStart<'_>) -> Option<Border> {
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
            if let Some(tint) = attr(e, b"themeTint").and_then(|v| u8::from_str_radix(&v, 16).ok()) {
                color = tint_color(color, tint);
            }
            if let Some(shade) = attr(e, b"themeShade").and_then(|v| u8::from_str_radix(&v, 16).ok()) {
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

fn set_border(borders: &mut Borders, name: &[u8], e: &BytesStart<'_>) {
    assign_border(borders, name, parse_border(e));
}

fn assign_border(borders: &mut Borders, name: &[u8], border: Option<Border>) {
    match name {
        b"top" => borders.top = border,
        b"left" => borders.left = border,
        b"bottom" => borders.bottom = border,
        b"right" => borders.right = border,
        b"insideH" => borders.inside_h = border,
        b"insideV" => borders.inside_v = border,
        _ => {}
    }
}

fn capture_drawing(
    name: &[u8],
    e: &BytesStart<'_>,
    embed: &mut Option<String>,
    cx: &mut Option<f32>,
    cy: &mut Option<f32>,
    rule: &mut Option<Inline>,
) {
    match name {
        b"extent" | b"ext" => {
            if cx.is_none() {
                *cx = attr_f32(e, b"cx");
            }
            if cy.is_none() {
                *cy = attr_f32(e, b"cy");
            }
        }
        b"blip" => {
            if let Some(id) = attr(e, b"embed") {
                *embed = Some(id);
            }
        }
        b"imagedata" => {
            if let Some(id) = attr(e, b"id") {
                *embed = Some(id);
            }
        }
        b"rect" | b"line" => {
            if rule.is_none() {
                *rule = parse_vml_rule(e);
            }
        }
        _ => {}
    }
}

fn parse_vml_rule(e: &BytesStart<'_>) -> Option<Inline> {
    let hr = attr(e, b"hr").unwrap_or_default();
    if hr != "t" && hr != "true" && hr != "1" {
        return None;
    }
    let style = attr(e, b"style").unwrap_or_default();
    let height = css_len_pt(&style, "height").unwrap_or(1.5).clamp(0.5, 6.0);
    let width = css_len_pt(&style, "width").filter(|w| *w > 1.0);
    let width_frac = attr_f32(e, b"hrpct").and_then(|pct| {
        if pct <= 0.0 {
            None
        } else {
            Some((pct / 1000.0).clamp(0.05, 1.0))
        }
    });
    let align = match attr(e, b"hralign").as_deref() {
        Some("center") => Align::Center,
        Some("right") => Align::Right,
        _ => Align::Left,
    };
    let color = attr(e, b"fillcolor")
        .and_then(|c| Rgb::from_hex(c.trim().trim_start_matches('#')))
        .unwrap_or(Rgb {
            r: 0xA0,
            g: 0xA0,
            b: 0xA0,
        });
    Some(Inline::Rule {
        color,
        height_pt: height,
        width_pt: if width_frac.is_some() { None } else { width },
        width_frac,
        align,
    })
}

fn css_len_pt(style: &str, key: &str) -> Option<f32> {
    for part in style.split(';') {
        let mut kv = part.splitn(2, ':');
        let k = kv.next()?.trim();
        let v = kv.next()?.trim();
        if k != key {
            continue;
        }
        let v = v.trim();
        if let Some(num) = v.strip_suffix("pt") {
            return num.trim().parse().ok();
        }
        if let Some(num) = v.strip_suffix("px") {
            return num.trim().parse::<f32>().ok().map(|px| px * 72.0 / 96.0);
        }
        if let Some(num) = v.strip_suffix("in") {
            return num.trim().parse::<f32>().ok().map(|inches| inches * 72.0);
        }
        return v.parse().ok();
    }
    None
}

fn bullet_glyph(text: &str, ilvl: u32) -> String {
    let mapped = text
        .replace('\u{f0b7}', "•")
        .replace('\u{f0a7}', "▪")
        .replace('\u{f06f}', "○")
        .replace('', "•")
        .replace('', "▪")
        .replace('o', "○");
    if mapped.trim().is_empty() || mapped.chars().all(|c| c == '?' || c.is_control()) {
        match ilvl % 3 {
            0 => "•".into(),
            1 => "○".into(),
            _ => "▪".into(),
        }
    } else {
        mapped
    }
}

fn format_num(n: u32, fmt: &str) -> String {
    match fmt {
        "decimal" | "decimalZero" => n.to_string(),
        "lowerLetter" => letter(n, false),
        "upperLetter" => letter(n, true),
        "lowerRoman" => roman(n).to_ascii_lowercase(),
        "upperRoman" => roman(n),
        "bullet" => "•".into(),
        _ => n.to_string(),
    }
}

fn letter(mut n: u32, upper: bool) -> String {
    if n == 0 {
        n = 1;
    }
    let mut s = String::new();
    while n > 0 {
        n -= 1;
        let c = (b'a' + (n % 26) as u8) as char;
        s.insert(0, if upper { c.to_ascii_uppercase() } else { c });
        n /= 26;
    }
    s
}

fn roman(mut n: u32) -> String {
    if n == 0 {
        return "0".into();
    }
    let vals = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (v, s) in vals {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    out
}
