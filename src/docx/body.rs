//! WordprocessingML body parser.

use std::collections::HashMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::docx::drawing::DrawingCapture;
use crate::docx::styles::{
    apply_para_border, apply_ppr_tag, apply_rpr_tag, bullet_glyph, format_num, NumLevel, Numbering,
    ParaPropsPartial, RunPropsPartial, StyleSheet,
};
use crate::docx::xml::{attr, attr_f32, attr_u32, local_name, parse_border, shading_fill, Rel};
use crate::docx::DocError;
use crate::model::*;

pub(super) struct BodyParser {
    pub(super) styles: StyleSheet,
    pub(super) numbering: Numbering,
    pub(super) rels: HashMap<String, Rel>,
    pub(super) page: PageSetup,
    pub(super) blocks: Vec<Block>,
    pub(super) counters: HashMap<(u32, u32), u32>,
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
    pub(super) fn new(
        styles: StyleSheet,
        numbering: Numbering,
        rels: HashMap<String, Rel>,
    ) -> Self {
        Self {
            styles,
            numbering,
            rels,
            page: PageSetup::default(),
            blocks: Vec::new(),
            counters: HashMap::new(),
        }
    }

    pub(super) fn parse(&mut self, xml: &str) -> Result<(), DocError> {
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
        let mut drawing = DrawingCapture::default();
        let mut in_drawing = false;
        let mut skip_instr = false;
        let mut field_instr = String::new();
        let mut in_field_result = false;
        let mut sect_seen_page = false;
        let mut events = 0usize;
        let mut depth = 0usize;

        loop {
            events += 1;
            if events > 1_000_000 {
                return Err(DocError::Message(
                    "O XML do documento é grande ou profundo demais.".into(),
                ));
            }
            match reader.read_event()? {
                Event::Start(e) => {
                    depth += 1;
                    if depth > 256 {
                        return Err(DocError::Message(
                            "O XML do documento é grande ou profundo demais.".into(),
                        ));
                    }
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
                            hyperlink = attr(&e, b"id")
                                .and_then(|id| self.rels.get(&id).map(|r| r.target.clone()))
                                .or_else(|| attr(&e, b"anchor").map(|a| format!("#{a}")));
                        }
                        b"drawing" | b"pict" => {
                            in_drawing = true;
                            drawing.reset();
                        }
                        b"instrText" => skip_instr = true,
                        b"fldSimple" => {
                            if let Some(kind) = field_kind(&attr(&e, b"instr").unwrap_or_default())
                            {
                                if let Some(p) = para.as_mut() {
                                    let props = self.finish_run_props(
                                        p,
                                        &RunBuild {
                                            props: RunPropsPartial::default(),
                                            style_id: None,
                                            text: String::new(),
                                        },
                                        hyperlink.as_deref(),
                                    );
                                    p.inlines.push(Inline::Field { kind, props });
                                }
                            }
                            in_field_result = true;
                        }
                        b"fldChar" => match attr(&e, b"fldCharType").as_deref() {
                            Some("begin") => {
                                field_instr.clear();
                                skip_instr = true;
                                in_field_result = false;
                            }
                            Some("separate") => {
                                skip_instr = false;
                                in_field_result = true;
                            }
                            Some("end") => {
                                if let Some(kind) = field_kind(&field_instr) {
                                    if let Some(p) = para.as_mut() {
                                        p.inlines.push(Inline::Field {
                                            kind,
                                            props: RunProps::default(),
                                        });
                                    }
                                }
                                field_instr.clear();
                                skip_instr = false;
                                in_field_result = false;
                            }
                            _ => {}
                        },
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
                                drawing.on_start(name, &e);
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
                        b"fldChar" => match attr(&e, b"fldCharType").as_deref() {
                            Some("begin") => {
                                field_instr.clear();
                                skip_instr = true;
                                in_field_result = false;
                            }
                            Some("separate") => {
                                skip_instr = false;
                                in_field_result = true;
                            }
                            Some("end") => {
                                if let Some(kind) = field_kind(&field_instr) {
                                    if let Some(p) = para.as_mut() {
                                        p.inlines.push(Inline::Field {
                                            kind,
                                            props: RunProps::default(),
                                        });
                                    }
                                }
                                field_instr.clear();
                                skip_instr = false;
                                in_field_result = false;
                            }
                            _ => {}
                        },
                        b"fldSimple" => {
                            if let Some(kind) = field_kind(&attr(&e, b"instr").unwrap_or_default())
                            {
                                if let Some(p) = para.as_mut() {
                                    p.inlines.push(Inline::Field {
                                        kind,
                                        props: RunProps::default(),
                                    });
                                }
                            }
                        }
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
                                drawing.on_start(name, &e);
                            }
                        }
                    }
                }
                Event::Text(t) => {
                    let text = t.unescape().unwrap_or_default();
                    if in_drawing {
                        drawing.on_text(&text);
                    }
                    if skip_instr {
                        field_instr.push_str(&text);
                    } else if in_text && !in_field_result {
                        if let Some(r) = run.as_mut() {
                            r.text.push_str(&text);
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
                    depth = depth.saturating_sub(1);
                    let name_owned = e.name().as_ref().to_vec();
                    let name = local_name(&name_owned);
                    if in_drawing {
                        drawing.on_end(name);
                    }
                    match name {
                        b"t" => in_text = false,
                        b"instrText" => {}
                        b"fldSimple" => in_field_result = false,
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
                                if let Some(rule) = drawing.rule.take() {
                                    p.inlines.push(rule);
                                } else if let Some(rel) = drawing.embed.take() {
                                    // Honor the drawing extent. `cy="1270"` is 0.1 pt:
                                    // clamping that up to 8 pt turns a Google Docs
                                    // hairline image into a thick black bar.
                                    let w = drawing.cx.map(emu_to_pt);
                                    let h = drawing.cy.map(emu_to_pt);
                                    let degenerate =
                                        w.is_some_and(|v| v < 0.5) || h.is_some_and(|v| v < 0.5);
                                    if !degenerate {
                                        p.inlines.push(Inline::Image {
                                            rel_id: rel,
                                            width_pt: w.unwrap_or(200.0).max(0.5),
                                            height_pt: h.unwrap_or(150.0).max(0.5),
                                            float: drawing.float_anchor(),
                                        });
                                    }
                                }
                            }
                            in_drawing = false;
                            drawing.reset();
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

    fn finish_run_props(
        &self,
        para: &ParaBuild,
        run: &RunBuild,
        hyperlink: Option<&str>,
    ) -> RunProps {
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
        let counter = self
            .counters
            .entry((num_id, ilvl))
            .or_insert(level.start.saturating_sub(1));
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

fn field_kind(instr: &str) -> Option<FieldKind> {
    let upper = instr.to_ascii_uppercase();
    if upper.contains("NUMPAGES") {
        Some(FieldKind::NumPages)
    } else if upper.split_whitespace().any(|w| w == "PAGE") {
        Some(FieldKind::Page)
    } else {
        None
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
            if let Some(v) = attr_f32(e, b"header") {
                page.header_distance = twips_to_pt(v);
            }
            if let Some(v) = attr_f32(e, b"footer") {
                page.footer_distance = twips_to_pt(v);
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
            } else if t.current_cell.is_none() || name == b"insideH" || name == b"insideV" {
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
