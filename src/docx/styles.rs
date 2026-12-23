//! Word style sheet and numbering.

use std::collections::HashMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::docx::xml::{
    attr, attr_f32, attr_u32, highlight_color, local_name, on_off, parse_align, parse_border,
    shading_fill, theme_color,
};
use crate::docx::DocError;
use crate::model::*;

#[derive(Clone, Debug, Default)]
struct Style {
    based_on: Option<String>,
    para: ParaPropsPartial,
    run: RunPropsPartial,
}

#[derive(Clone, Debug, Default)]
pub(super) struct ParaPropsPartial {
    align: Option<Align>,
    space_before: Option<f32>,
    space_after: Option<f32>,
    line_mult: Option<f32>,
    line_exact: Option<f32>,
    pub(super) indent_left: Option<f32>,
    indent_right: Option<f32>,
    pub(super) indent_first: Option<f32>,
    page_break_before: Option<bool>,
    /// `None` = unspecified. `Some(None)` = explicit no shading (`nil`).
    shading: Option<Option<Rgb>>,
    border_top: Option<Option<Border>>,
    border_right: Option<Option<Border>>,
    border_bottom: Option<Option<Border>>,
    border_left: Option<Option<Border>>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct RunPropsPartial {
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
    pub(super) fn apply_to(&self, dst: &mut ParaProps) {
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
    pub(super) fn apply_to(&self, dst: &mut RunProps) {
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
pub(super) struct StyleSheet {
    defaults_para: ParaProps,
    defaults_run: RunProps,
    styles: HashMap<String, Style>,
    default_para_style: Option<String>,
}

impl StyleSheet {
    pub(super) fn resolve_para(&self, style_id: Option<&str>) -> (ParaProps, RunProps) {
        let mut para = self.defaults_para.clone();
        let mut run = self.defaults_run.clone();
        let id = style_id
            .map(|s| s.to_string())
            .or_else(|| self.default_para_style.clone())
            .unwrap_or_else(|| "Normal".into());
        self.apply_style_chain(&id, &mut para, &mut run, 0);
        (para, run)
    }

    pub(super) fn resolve_char(&self, style_id: &str, run: &mut RunProps) {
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

pub(super) fn parse_styles(xml: &str) -> Result<StyleSheet, DocError> {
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

    let mut events = 0usize;
    loop {
        events += 1;
        if events > 1_000_000 {
            return Err(DocError::Message(
                "O XML de estilos é grande demais.".into(),
            ));
        }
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

pub(super) fn apply_ppr_tag(name: &[u8], e: &BytesStart<'_>, dst: &mut ParaPropsPartial) {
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

pub(super) fn apply_para_border(name: &[u8], e: &BytesStart<'_>, dst: &mut ParaPropsPartial) {
    let border = parse_border(e);
    match name {
        b"top" => dst.border_top = Some(border),
        b"left" => dst.border_left = Some(border),
        b"bottom" => dst.border_bottom = Some(border),
        b"right" => dst.border_right = Some(border),
        _ => {}
    }
}

pub(super) fn apply_rpr_tag(name: &[u8], e: &BytesStart<'_>, dst: &mut RunPropsPartial) {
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
pub(super) struct Numbering {
    pub(super) nums: HashMap<u32, u32>,
    pub(super) abstracts: HashMap<u32, AbstractNum>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct AbstractNum {
    pub(super) levels: HashMap<u32, NumLevel>,
}

#[derive(Clone, Debug)]
pub(super) struct NumLevel {
    pub(super) start: u32,
    pub(super) fmt: String,
    pub(super) text: String,
    pub(super) indent_left: f32,
    pub(super) hanging: f32,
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

pub(super) fn parse_numbering(xml: &str) -> Result<Numbering, DocError> {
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

    let mut events = 0usize;
    loop {
        events += 1;
        if events > 1_000_000 {
            return Err(DocError::Message(
                "O XML de numeração é grande demais.".into(),
            ));
        }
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
                            if let Some(v) =
                                attr_f32(&e, b"left").or_else(|| attr_f32(&e, b"start"))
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

pub(super) fn bullet_glyph(text: &str, ilvl: u32) -> String {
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

pub(super) fn format_num(n: u32, fmt: &str) -> String {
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
