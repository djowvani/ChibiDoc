//! Drawing extents, VML rules, and anchored image placement.

use quick_xml::events::BytesStart;

use crate::docx::xml::{attr, attr_f32};
use crate::model::*;

#[derive(Default)]
pub(super) struct DrawingCapture {
    pub embed: Option<String>,
    pub cx: Option<f32>,
    pub cy: Option<f32>,
    pub rule: Option<Inline>,
    pub anchored: bool,
    pub behind: bool,
    pub h_from: Option<AnchorFrom>,
    pub v_from: Option<AnchorFrom>,
    pub h_align: Option<AnchorAlign>,
    pub v_align: Option<AnchorAlign>,
    pub h_offset_emu: Option<f32>,
    pub v_offset_emu: Option<f32>,
    pub in_pos_h: bool,
    pub in_pos_v: bool,
    pub in_align: bool,
    pub in_offset: bool,
}

impl DrawingCapture {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn on_start(&mut self, name: &[u8], e: &BytesStart<'_>) {
        match name {
            b"anchor" => {
                self.anchored = true;
                self.behind = matches!(attr(e, b"behindDoc").as_deref(), Some("1" | "true"));
            }
            b"inline" => self.anchored = false,
            b"positionH" => {
                self.in_pos_h = true;
                self.h_from = Some(parse_from(attr(e, b"relativeFrom").as_deref()));
            }
            b"positionV" => {
                self.in_pos_v = true;
                self.v_from = Some(parse_from(attr(e, b"relativeFrom").as_deref()));
            }
            b"align" => self.in_align = true,
            b"posOffset" => self.in_offset = true,
            b"simplePos" => {
                if let Some(x) = attr_f32(e, b"x") {
                    self.h_offset_emu = Some(x);
                }
                if let Some(y) = attr_f32(e, b"y") {
                    self.v_offset_emu = Some(y);
                }
            }
            _ => capture_drawing(name, e, self),
        }
    }

    pub fn on_text(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if self.in_offset {
            if let Ok(v) = text.parse::<f32>() {
                if self.in_pos_h {
                    self.h_offset_emu = Some(v);
                } else if self.in_pos_v {
                    self.v_offset_emu = Some(v);
                }
            }
        } else if self.in_align {
            let align = parse_align_token(text);
            if self.in_pos_h {
                self.h_align = align;
            } else if self.in_pos_v {
                self.v_align = align;
            }
        }
    }

    pub fn on_end(&mut self, name: &[u8]) {
        match name {
            b"positionH" => self.in_pos_h = false,
            b"positionV" => self.in_pos_v = false,
            b"align" => self.in_align = false,
            b"posOffset" => self.in_offset = false,
            _ => {}
        }
    }

    pub fn float_anchor(&self) -> Option<FloatAnchor> {
        if !self.anchored {
            return None;
        }
        Some(FloatAnchor {
            h_from: self.h_from.unwrap_or(AnchorFrom::Column),
            v_from: self.v_from.unwrap_or(AnchorFrom::Paragraph),
            h_align: self.h_align,
            v_align: self.v_align,
            h_offset_pt: self.h_offset_emu.map(emu_to_pt).unwrap_or(0.0),
            v_offset_pt: self.v_offset_emu.map(emu_to_pt).unwrap_or(0.0),
            behind: self.behind,
        })
    }
}

fn parse_from(value: Option<&str>) -> AnchorFrom {
    match value.unwrap_or("column") {
        "page" => AnchorFrom::Page,
        "margin" => AnchorFrom::Margin,
        "paragraph" => AnchorFrom::Paragraph,
        "character" | "char" => AnchorFrom::Character,
        _ => AnchorFrom::Column,
    }
}

fn parse_align_token(value: &str) -> Option<AnchorAlign> {
    Some(match value {
        "left" => AnchorAlign::Left,
        "center" => AnchorAlign::Center,
        "right" => AnchorAlign::Right,
        "top" => AnchorAlign::Top,
        "bottom" => AnchorAlign::Bottom,
        "inside" => AnchorAlign::Inside,
        "outside" => AnchorAlign::Outside,
        _ => return None,
    })
}

fn capture_drawing(name: &[u8], e: &BytesStart<'_>, cap: &mut DrawingCapture) {
    match name {
        b"extent" | b"ext" => {
            if cap.cx.is_none() {
                cap.cx = attr_f32(e, b"cx");
            }
            if cap.cy.is_none() {
                cap.cy = attr_f32(e, b"cy");
            }
        }
        b"blip" => {
            if let Some(id) = attr(e, b"embed") {
                cap.embed = Some(id);
            }
        }
        b"imagedata" => {
            if let Some(id) = attr(e, b"id") {
                cap.embed = Some(id);
            }
        }
        b"rect" | b"line" if cap.rule.is_none() => {
            cap.rule = parse_vml_rule(e);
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
