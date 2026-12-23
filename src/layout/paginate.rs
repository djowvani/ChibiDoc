//! Paragraph and page pagination.

use crate::fonts::{Face, FontSystem};
use crate::layout::{LaidDocument, LaidItem, LaidPage};
use crate::model::*;

#[derive(Clone, Debug)]
struct LinePiece {
    text: String,
    props: RunProps,
    width: f32,
    is_space: bool,
}

#[derive(Clone, Debug)]
struct BuiltLine {
    pieces: Vec<LinePiece>,
    width: f32,
    height: f32,
    ascent: f32,
    image: Option<(String, f32, f32)>,
    rule: Option<RuleLine>,
    marker: Option<(String, RunProps, f32)>,
}

#[derive(Clone, Debug)]
struct RuleLine {
    color: Rgb,
    height_pt: f32,
    width_pt: Option<f32>,
    width_frac: Option<f32>,
    align: Align,
}

pub(super) struct LayoutEngine<'a> {
    pub(super) fonts: &'a FontSystem,
    pub(super) doc: &'a Document,
    pub(super) page: PageSetup,
    pub(super) pages: Vec<LaidPage>,
    pub(super) cursor_y: f32,
    pub(super) page_number: usize,
    pub(super) page_count: usize,
}

pub fn layout_document(doc: &Document, fonts: &FontSystem) -> LaidDocument {
    let mut laid = layout_once(doc, fonts, 1);
    let count = laid.pages.len().max(1);
    if count != 1 {
        laid = layout_once(doc, fonts, count);
    }
    let count = laid.pages.len().max(1);
    stamp_bands(&mut laid, doc, fonts, count);
    laid
}

fn layout_once(doc: &Document, fonts: &FontSystem, page_count: usize) -> LaidDocument {
    let mut engine = LayoutEngine {
        fonts,
        doc,
        page: doc.page.clone(),
        pages: vec![LaidPage { items: Vec::new() }],
        cursor_y: doc.page.margin_top,
        page_number: 1,
        page_count: page_count.max(1),
    };
    engine.layout_blocks(&doc.blocks, doc.page.margin_left, doc.page.content_width());
    if engine
        .pages
        .last()
        .map(|p| p.items.is_empty())
        .unwrap_or(false)
        && engine.pages.len() > 1
    {
        engine.pages.pop();
    }
    if engine.pages.is_empty() {
        engine.pages.push(LaidPage { items: Vec::new() });
    }
    LaidDocument {
        page: doc.page.clone(),
        pages: engine.pages,
    }
}

impl<'a> LayoutEngine<'a> {
    pub(super) fn content_bottom(&self) -> f32 {
        self.page.height_pt - self.page.margin_bottom
    }

    fn new_page(&mut self) {
        self.pages.push(LaidPage { items: Vec::new() });
        self.cursor_y = self.page.margin_top;
        self.page_number = self.pages.len();
    }

    pub(super) fn ensure_space(&mut self, height: f32) {
        if self.cursor_y + height > self.content_bottom() + 0.1
            && self.cursor_y > self.page.margin_top + 0.1
        {
            self.new_page();
        }
    }

    pub(super) fn current_items(&mut self) -> &mut Vec<LaidItem> {
        &mut self.pages.last_mut().unwrap().items
    }

    fn layout_blocks(&mut self, blocks: &[Block], x: f32, width: f32) {
        for block in blocks {
            match block {
                Block::PageBreak => {
                    if self.cursor_y > self.page.margin_top + 0.1 {
                        self.new_page();
                    }
                }
                Block::Paragraph(p) => self.layout_paragraph(p, x, width, true),
                Block::Table(t) => self.layout_table(t, x, width),
            }
        }
    }

    pub(super) fn layout_paragraph(
        &mut self,
        para: &Paragraph,
        x: f32,
        width: f32,
        paginate: bool,
    ) {
        if para.props.page_break_before && paginate && self.cursor_y > self.page.margin_top + 0.1 {
            self.new_page();
        }

        let avail = (width - para.props.indent_left - para.props.indent_right).max(12.0);
        let lines = self.build_lines(para, avail);
        if lines.is_empty() {
            let h = 11.0 * para.props.line_mult.max(1.0)
                + para.props.space_before
                + para.props.space_after;
            if paginate {
                self.ensure_space(h);
            }
            let top = self.cursor_y + para.props.space_before;
            self.draw_para_borders(para, x, width, top, top + 11.0);
            self.place_floats(para, x, top);
            self.cursor_y += h;
            return;
        }

        self.cursor_y += para.props.space_before;

        let block_top = self.cursor_y;
        // Lists without a hanging indent still need a gutter so the marker is not
        // painted underneath the first character of the item.
        let list_gutter = if para.list_marker.is_some()
            && para.list_marker_props.is_some()
            && para.props.indent_first >= 0.0
        {
            lines
                .first()
                .and_then(|line| line.marker.as_ref().map(|(_, _, mw)| (*mw + 6.0).max(14.0)))
                .unwrap_or(18.0)
        } else {
            0.0
        };
        for (i, line) in lines.iter().enumerate() {
            if paginate {
                self.ensure_space(line.height);
            }
            let first = i == 0;
            let indent_x = x + para.props.indent_left;
            let body_x = indent_x + list_gutter;
            // Hanging lists keep the marker in the gutter and start text at the body indent.
            let mut line_x = body_x;
            if first && para.list_marker.is_none() {
                line_x += para.props.indent_first;
            }
            let line_avail = if first && para.list_marker.is_none() {
                (avail - para.props.indent_first - list_gutter).max(8.0)
            } else {
                (avail - list_gutter).max(8.0)
            };

            let extra = (line_avail - line.width).max(0.0);
            let mut cursor_x = match para.props.align {
                Align::Left | Align::Justify => line_x,
                Align::Center => line_x + extra / 2.0,
                Align::Right => line_x + extra,
            };

            let cursor_y = self.cursor_y;
            if let Some(color) = para.props.shading {
                self.current_items().push(LaidItem::FillRect {
                    x: x + para.props.indent_left,
                    y: cursor_y,
                    w: avail,
                    h: line.height,
                    color,
                });
            }

            if first {
                if let Some((marker, props, mw)) = &line.marker {
                    let face = Face::Sans;
                    let baseline = cursor_y + line.ascent;
                    let mx = if list_gutter > 0.0 {
                        indent_x
                    } else {
                        indent_x + para.props.indent_first.min(0.0)
                    };
                    self.current_items().push(LaidItem::Text {
                        x: mx,
                        y: baseline,
                        text: marker.clone(),
                        face,
                        size_pt: props.size_pt,
                        color: props.color,
                        underline: false,
                        strike: false,
                        hyperlink: None,
                        width: *mw,
                    });
                }
            }

            if let Some((rel, iw, ih)) = &line.image {
                self.current_items().push(LaidItem::Image {
                    x: cursor_x,
                    y: cursor_y,
                    w: *iw,
                    h: *ih,
                    rel_id: rel.clone(),
                });
                self.cursor_y += line.height;
                continue;
            }

            if let Some(rule) = &line.rule {
                let span = avail;
                let mut rule_w = rule
                    .width_frac
                    .map(|f| span * f)
                    .or(rule.width_pt)
                    .unwrap_or(span)
                    .min(span)
                    .max(4.0);
                if rule_w > span {
                    rule_w = span;
                }
                let rule_x = match rule.align {
                    Align::Center => body_x + (span - rule_w) / 2.0,
                    Align::Right => body_x + (span - rule_w),
                    _ => body_x,
                };
                let y = cursor_y + line.height / 2.0;
                self.current_items().push(LaidItem::Line {
                    x1: rule_x,
                    y1: y,
                    x2: rule_x + rule_w,
                    y2: y,
                    width: rule.height_pt,
                    color: rule.color,
                });
                self.cursor_y += line.height;
                continue;
            }

            let justify = para.props.align == Align::Justify
                && i + 1 != lines.len()
                && line.pieces.iter().filter(|p| p.is_space).count() > 0;
            let spaces = line.pieces.iter().filter(|p| p.is_space).count() as f32;
            let gap = if justify && spaces > 0.0 {
                extra / spaces
            } else {
                0.0
            };

            let baseline = cursor_y + line.ascent;
            for piece in &line.pieces {
                if piece.text.is_empty() {
                    continue;
                }
                if let Some(hl) = piece.props.highlight {
                    self.current_items().push(LaidItem::FillRect {
                        x: cursor_x,
                        y: cursor_y + 1.0,
                        w: piece.width + if piece.is_space { gap } else { 0.0 },
                        h: (line.height - 2.0).max(2.0),
                        color: hl,
                    });
                }
                let face =
                    self.fonts
                        .face_for(&piece.props.font, piece.props.bold, piece.props.italic);
                self.current_items().push(LaidItem::Text {
                    x: cursor_x,
                    y: baseline,
                    text: piece.text.clone(),
                    face,
                    size_pt: piece.props.size_pt,
                    color: piece.props.color,
                    underline: piece.props.underline || piece.props.hyperlink.is_some(),
                    strike: piece.props.strike,
                    hyperlink: piece.props.hyperlink.clone(),
                    width: piece.width + if piece.is_space { gap } else { 0.0 },
                });
                cursor_x += piece.width + if piece.is_space { gap } else { 0.0 };
            }
            self.cursor_y += line.height;
        }

        self.draw_para_borders(para, x, width, block_top, self.cursor_y);
        self.place_floats(para, x, block_top);
        self.cursor_y += para.props.space_after;
    }

    fn place_floats(&mut self, para: &Paragraph, x: f32, para_top: f32) {
        for inline in &para.inlines {
            let Inline::Image {
                rel_id,
                width_pt,
                height_pt,
                float: Some(anchor),
            } = inline
            else {
                continue;
            };
            let (fx, fy) = float_origin(anchor, &self.page, x, para_top, *width_pt, *height_pt);
            let item = LaidItem::Image {
                x: fx,
                y: fy,
                w: *width_pt,
                h: *height_pt,
                rel_id: rel_id.clone(),
            };
            if anchor.behind {
                self.current_items().insert(0, item);
            } else {
                self.current_items().push(item);
            }
        }
    }

    fn draw_para_borders(&mut self, para: &Paragraph, x: f32, width: f32, top: f32, bottom: f32) {
        let borders = para.props.borders;
        if borders.top.is_none()
            && borders.bottom.is_none()
            && borders.left.is_none()
            && borders.right.is_none()
        {
            return;
        }
        let left = x + para.props.indent_left;
        let right = x + width - para.props.indent_right;
        if right <= left || bottom <= top {
            return;
        }
        let mut push = |x1: f32, y1: f32, x2: f32, y2: f32, border: Border| {
            // White borders are invisible on the page and must not become a dark bar.
            if border.color == Rgb::WHITE {
                return;
            }
            self.current_items().push(LaidItem::Line {
                x1,
                y1,
                x2,
                y2,
                width: border.width_pt,
                color: border.color,
            });
        };
        if let Some(border) = borders.top {
            push(left, top, right, top, border);
        }
        if let Some(border) = borders.bottom {
            push(left, bottom, right, bottom, border);
        }
        if let Some(border) = borders.left {
            push(left, top, left, bottom, border);
        }
        if let Some(border) = borders.right {
            push(right, top, right, bottom, border);
        }
    }

    fn build_lines(&self, para: &Paragraph, avail: f32) -> Vec<BuiltLine> {
        let mut lines = Vec::new();
        let mut current = BuiltLine {
            pieces: Vec::new(),
            width: 0.0,
            height: 0.0,
            ascent: 0.0,
            image: None,
            rule: None,
            marker: None,
        };

        if let (Some(marker), Some(props)) = (&para.list_marker, &para.list_marker_props) {
            let face = self.fonts.face_for(&props.font, props.bold, props.italic);
            let mw = self.fonts.measure(face, marker, props.size_pt);
            current.marker = Some((marker.clone(), props.clone(), mw));
        }

        let first_avail = if para.list_marker.is_some() {
            avail
        } else {
            (avail - para.props.indent_first).max(8.0)
        };
        let mut limit = first_avail;

        let flush = |current: &mut BuiltLine, lines: &mut Vec<BuiltLine>, fonts: &FontSystem| {
            if current.pieces.is_empty()
                && current.image.is_none()
                && current.rule.is_none()
                && current.marker.is_none()
            {
                return;
            }
            finish_line_metrics(current, fonts);
            lines.push(current.clone());
            current.pieces.clear();
            current.width = 0.0;
            current.image = None;
            current.rule = None;
            current.marker = None;
        };

        for inline in &para.inlines {
            match inline {
                Inline::Break => {
                    flush(&mut current, &mut lines, self.fonts);
                    limit = avail;
                }
                Inline::Rule {
                    color,
                    height_pt,
                    width_pt,
                    width_frac,
                    align,
                } => {
                    if !current.pieces.is_empty() {
                        flush(&mut current, &mut lines, self.fonts);
                    }
                    current.rule = Some(RuleLine {
                        color: *color,
                        height_pt: *height_pt,
                        width_pt: *width_pt,
                        width_frac: *width_frac,
                        align: *align,
                    });
                    current.height = height_pt.max(4.0) + 2.0;
                    current.ascent = current.height;
                    current.width = 0.0;
                    flush(&mut current, &mut lines, self.fonts);
                    limit = avail;
                }
                Inline::Field { kind, props } => {
                    let text = match kind {
                        FieldKind::Page => self.page_number.to_string(),
                        FieldKind::NumPages => self.page_count.to_string(),
                    };
                    let face = self.fonts.face_for(&props.font, props.bold, props.italic);
                    let w = self.fonts.measure(face, &text, props.size_pt);
                    current.pieces.push(LinePiece {
                        text,
                        props: props.clone(),
                        width: w,
                        is_space: false,
                    });
                    current.width += w;
                }
                Inline::Image {
                    rel_id,
                    width_pt,
                    height_pt,
                    float,
                } => {
                    if float.is_some() {
                        // Anchored images are placed after the paragraph and do not
                        // consume text flow. Hairlines were already dropped by the parser.
                        continue;
                    }
                    if !current.pieces.is_empty() {
                        flush(&mut current, &mut lines, self.fonts);
                    }
                    let max_w = avail;
                    let mut w = *width_pt;
                    let mut h = *height_pt;
                    if w > max_w {
                        let s = max_w / w;
                        w *= s;
                        h *= s;
                    }
                    current.image = Some((rel_id.clone(), w, h));
                    current.height = h;
                    current.ascent = h;
                    current.width = w;
                    flush(&mut current, &mut lines, self.fonts);
                    limit = avail;
                }
                Inline::Tab { props } => {
                    let tab = 36.0;
                    let next = ((current.width / tab).floor() + 1.0) * tab;
                    let w = (next - current.width).max(8.0);
                    if current.width + w > limit && current.width > 0.0 {
                        flush(&mut current, &mut lines, self.fonts);
                        limit = avail;
                    }
                    current.pieces.push(LinePiece {
                        text: " ".into(),
                        props: props.clone(),
                        width: w,
                        is_space: true,
                    });
                    current.width += w;
                }
                Inline::Text { text, props } => {
                    for token in split_tokens(text) {
                        let face = self.fonts.face_for(&props.font, props.bold, props.italic);
                        let w = self.fonts.measure(face, &token.text, props.size_pt);
                        if !token.is_space && current.width + w > limit && current.width > 0.1 {
                            // trim trailing spaces on previous line
                            while current.pieces.last().map(|p| p.is_space).unwrap_or(false) {
                                if let Some(sp) = current.pieces.pop() {
                                    current.width -= sp.width;
                                }
                            }
                            flush(&mut current, &mut lines, self.fonts);
                            limit = avail;
                        }
                        if token.is_space && current.pieces.is_empty() {
                            continue;
                        }
                        // Hard-break extremely long tokens.
                        if !token.is_space && w > limit && current.pieces.is_empty() {
                            let mut buf = String::new();
                            let mut buf_w = 0.0;
                            for ch in token.text.chars() {
                                let cw = self.fonts.measure(face, &ch.to_string(), props.size_pt);
                                if buf_w + cw > limit && !buf.is_empty() {
                                    current.pieces.push(LinePiece {
                                        text: buf.clone(),
                                        props: props.clone(),
                                        width: buf_w,
                                        is_space: false,
                                    });
                                    current.width += buf_w;
                                    flush(&mut current, &mut lines, self.fonts);
                                    limit = avail;
                                    buf.clear();
                                    buf_w = 0.0;
                                }
                                buf.push(ch);
                                buf_w += cw;
                            }
                            if !buf.is_empty() {
                                current.pieces.push(LinePiece {
                                    text: buf,
                                    props: props.clone(),
                                    width: buf_w,
                                    is_space: false,
                                });
                                current.width += buf_w;
                            }
                            continue;
                        }
                        current.pieces.push(LinePiece {
                            text: token.text,
                            props: props.clone(),
                            width: w,
                            is_space: token.is_space,
                        });
                        current.width += w;
                    }
                }
            }
        }
        flush(&mut current, &mut lines, self.fonts);
        if lines.is_empty() {
            let mut empty = BuiltLine {
                pieces: Vec::new(),
                width: 0.0,
                height: 0.0,
                ascent: 0.0,
                image: None,
                rule: None,
                marker: para.list_marker.as_ref().and_then(|m| {
                    para.list_marker_props.as_ref().map(|p| {
                        let face = self.fonts.face_for(&p.font, p.bold, p.italic);
                        let mw = self.fonts.measure(face, m, p.size_pt);
                        (m.clone(), p.clone(), mw)
                    })
                }),
            };
            finish_line_metrics(&mut empty, self.fonts);
            if para.props.line_exact.is_some() || empty.marker.is_some() {
                lines.push(empty);
            } else {
                // Keep a blank line for empty paragraphs so spacing is preserved.
                lines.push(empty);
            }
        }

        if let Some(exact) = para.props.line_exact {
            for line in &mut lines {
                if line.image.is_none() {
                    line.height = exact.max(line.height * 0.7);
                    line.ascent = line.ascent.min(line.height * 0.8);
                }
            }
        } else {
            for line in &mut lines {
                if line.image.is_none() {
                    line.height *= para.props.line_mult.max(0.8);
                }
            }
        }
        lines
    }
}

pub(super) fn content_height_of_page(page: &LaidPage, origin_y: f32) -> f32 {
    let mut max_y: f32 = origin_y;
    for item in &page.items {
        let y2 = match item {
            LaidItem::FillRect { y, h, .. } | LaidItem::StrokeRect { y, h, .. } => y + h,
            LaidItem::Image { y, h, .. } => y + h,
            LaidItem::Text { y, size_pt, .. } => y + size_pt * 0.3,
            LaidItem::Line { y1, y2, .. } => y1.max(*y2),
        };
        if y2 > max_y {
            max_y = y2;
        }
    }
    max_y - origin_y
}

pub(super) fn translate_item(item: &LaidItem, dx: f32, dy: f32) -> LaidItem {
    match item {
        LaidItem::FillRect { x, y, w, h, color } => LaidItem::FillRect {
            x: x + dx,
            y: y + dy,
            w: *w,
            h: *h,
            color: *color,
        },
        LaidItem::StrokeRect {
            x,
            y,
            w,
            h,
            width,
            color,
        } => LaidItem::StrokeRect {
            x: x + dx,
            y: y + dy,
            w: *w,
            h: *h,
            width: *width,
            color: *color,
        },
        LaidItem::Line {
            x1,
            y1,
            x2,
            y2,
            width,
            color,
        } => LaidItem::Line {
            x1: x1 + dx,
            y1: y1 + dy,
            x2: x2 + dx,
            y2: y2 + dy,
            width: *width,
            color: *color,
        },
        LaidItem::Text {
            x,
            y,
            text,
            face,
            size_pt,
            color,
            underline,
            strike,
            hyperlink,
            width,
        } => LaidItem::Text {
            x: x + dx,
            y: y + dy,
            text: text.clone(),
            face: *face,
            size_pt: *size_pt,
            color: *color,
            underline: *underline,
            strike: *strike,
            hyperlink: hyperlink.clone(),
            width: *width,
        },
        LaidItem::Image { x, y, w, h, rel_id } => LaidItem::Image {
            x: x + dx,
            y: y + dy,
            w: *w,
            h: *h,
            rel_id: rel_id.clone(),
        },
    }
}

fn float_origin(
    anchor: &FloatAnchor,
    page: &PageSetup,
    para_x: f32,
    para_y: f32,
    w: f32,
    h: f32,
) -> (f32, f32) {
    let (hx, hw) = match anchor.h_from {
        AnchorFrom::Page => (0.0, page.width_pt),
        AnchorFrom::Margin => (page.margin_left, page.content_width()),
        AnchorFrom::Column | AnchorFrom::Character | AnchorFrom::Paragraph => {
            (para_x, page.content_width())
        }
    };
    let (vy, vh) = match anchor.v_from {
        AnchorFrom::Page => (0.0, page.height_pt),
        AnchorFrom::Margin => (page.margin_top, page.content_height()),
        AnchorFrom::Paragraph | AnchorFrom::Character | AnchorFrom::Column => {
            (para_y, page.content_height())
        }
    };
    let x = match anchor.h_align {
        Some(AnchorAlign::Center) => hx + (hw - w) / 2.0,
        Some(AnchorAlign::Right | AnchorAlign::Outside) => hx + hw - w,
        Some(_) => hx,
        None => hx + anchor.h_offset_pt,
    };
    let y = match anchor.v_align {
        Some(AnchorAlign::Center) => vy + (vh - h) / 2.0,
        Some(AnchorAlign::Bottom) => vy + vh - h,
        Some(_) => vy,
        None => vy + anchor.v_offset_pt,
    };
    (x, y)
}

fn stamp_bands(laid: &mut LaidDocument, doc: &Document, fonts: &FontSystem, page_count: usize) {
    let width = doc.page.content_width();
    for (index, page) in laid.pages.iter_mut().enumerate() {
        let header = doc.bands.header_for(index);
        if !header.is_empty() {
            let items = layout_band(header, doc, fonts, width, index + 1, page_count);
            let dy = doc.page.header_distance;
            let dx = doc.page.margin_left;
            for item in items {
                page.items.push(translate_item(&item, dx, dy));
            }
        }
        let footer = doc.bands.footer_for(index);
        if !footer.is_empty() {
            let items = layout_band(footer, doc, fonts, width, index + 1, page_count);
            let height = band_height(&items);
            let dy = (doc.page.height_pt - doc.page.footer_distance - height).max(0.0);
            let dx = doc.page.margin_left;
            for item in items {
                page.items.push(translate_item(&item, dx, dy));
            }
        }
    }
}

fn layout_band(
    blocks: &[Block],
    doc: &Document,
    fonts: &FontSystem,
    width: f32,
    page_number: usize,
    page_count: usize,
) -> Vec<LaidItem> {
    let mut engine = LayoutEngine {
        fonts,
        doc,
        page: PageSetup {
            width_pt: width,
            height_pt: 10_000.0,
            margin_top: 0.0,
            margin_right: 0.0,
            margin_bottom: 0.0,
            margin_left: 0.0,
            header_distance: 0.0,
            footer_distance: 0.0,
        },
        pages: vec![LaidPage { items: Vec::new() }],
        cursor_y: 0.0,
        page_number,
        page_count,
    };
    engine.layout_blocks(blocks, 0.0, width);
    engine
        .pages
        .into_iter()
        .next()
        .map(|p| p.items)
        .unwrap_or_default()
}

fn band_height(items: &[LaidItem]) -> f32 {
    let mut max_y: f32 = 0.0;
    for item in items {
        let y = match item {
            LaidItem::FillRect { y, h, .. } | LaidItem::StrokeRect { y, h, .. } => y + h,
            LaidItem::Image { y, h, .. } => y + h,
            LaidItem::Text { y, size_pt, .. } => y + size_pt * 0.3,
            LaidItem::Line { y1, y2, .. } => y1.max(*y2),
        };
        max_y = max_y.max(y);
    }
    max_y
}

fn finish_line_metrics(line: &mut BuiltLine, fonts: &FontSystem) {
    if line.image.is_some() || line.rule.is_some() {
        return;
    }
    let mut ascent: f32 = 8.0;
    let mut descent: f32 = 3.0;
    let mut gap: f32 = 1.0;
    if let Some((_, props, _)) = &line.marker {
        let face = fonts.face_for(&props.font, props.bold, props.italic);
        let (a, d, g) = fonts.line_metrics(face, props.size_pt);
        ascent = ascent.max(a);
        descent = descent.max(d);
        gap = gap.max(g);
    }
    for piece in &line.pieces {
        let face = fonts.face_for(&piece.props.font, piece.props.bold, piece.props.italic);
        let (a, d, g) = fonts.line_metrics(face, piece.props.size_pt);
        ascent = ascent.max(a);
        descent = descent.max(d);
        gap = gap.max(g);
    }
    line.ascent = ascent;
    line.height = (ascent + descent + gap).max(10.0);
}

struct Token {
    text: String,
    is_space: bool,
}

fn split_tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut space: Option<bool> = None;
    for ch in text.chars() {
        let is_space = ch == ' ' || ch == '\u{00a0}';
        match space {
            None => {
                space = Some(is_space);
                buf.push(ch);
            }
            Some(s) if s == is_space => buf.push(ch),
            Some(_) => {
                out.push(Token {
                    text: std::mem::take(&mut buf),
                    is_space: space.unwrap(),
                });
                space = Some(is_space);
                buf.push(ch);
            }
        }
    }
    if !buf.is_empty() {
        out.push(Token {
            text: buf,
            is_space: space.unwrap_or(false),
        });
    }
    out
}
