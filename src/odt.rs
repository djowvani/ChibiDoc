//! OpenDocument Text (.odt) reader.

use std::collections::HashMap;
use std::io::{Read, Seek};

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::docx::DocError;
use crate::model::*;
use crate::zipsafe::SafeZip;

#[derive(Clone, Default)]
struct Style {
    parent: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    size_pt: Option<f32>,
    color: Option<Rgb>,
    font: Option<String>,
    align: Option<Align>,
    margin_left: Option<f32>,
    margin_right: Option<f32>,
    indent_first: Option<f32>,
    space_before: Option<f32>,
    space_after: Option<f32>,
    break_before: bool,
    col_width: Option<f32>,
}

pub fn parse_odt_bytes(bytes: &[u8]) -> Result<Document, DocError> {
    let mut zip = crate::zipsafe::SafeZip::from_bytes(bytes)?;
    let content = zip
        .read_text_suffix("content.xml")?
        .ok_or_else(|| DocError::Message("content.xml não encontrado no .odt.".into()))?;
    let styles = zip.read_text_suffix("styles.xml")?.unwrap_or_default();

    let mut style_map = HashMap::new();
    let mut list_ordered = HashMap::new();
    parse_styles(&styles, &mut style_map, &mut list_ordered)?;
    parse_styles(&content, &mut style_map, &mut list_ordered)?;
    let page = parse_page(&styles).unwrap_or_default();

    let mut images = HashMap::new();
    let mut blocks = Vec::new();
    parse_content(
        &content,
        &style_map,
        &list_ordered,
        &mut zip,
        &mut images,
        &mut blocks,
    )?;
    let bands = parse_master_bands(&styles, &style_map, &list_ordered, &mut zip, &mut images)?;

    Ok(Document {
        page,
        blocks,
        images,
        bands,
    })
}

fn local(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|b| *b == b':') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

fn attr(e: &BytesStart<'_>, key: &[u8]) -> Option<String> {
    for a in e.attributes().flatten() {
        if local(a.key.as_ref()) == key {
            return Some(String::from_utf8_lossy(&a.value).into_owned());
        }
    }
    None
}

fn parse_styles(
    xml: &str,
    map: &mut HashMap<String, Style>,
    lists: &mut HashMap<String, bool>,
) -> Result<(), DocError> {
    if xml.is_empty() {
        return Ok(());
    }
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut current: Option<(String, Style)> = None;
    let mut list_name: Option<String> = None;
    let mut list_is_ordered = false;
    let mut events = 0usize;
    loop {
        events += 1;
        if events > 1_000_000 {
            return Err(DocError::Message(
                "O XML do documento é grande ou profundo demais.".into(),
            ));
        }
        match reader.read_event()? {
            Event::Start(e) | Event::Empty(e) => {
                let name = local(e.name().as_ref()).to_vec();
                match name.as_slice() {
                    b"style" => {
                        if let Some(style_name) = attr(&e, b"name") {
                            current = Some((
                                style_name,
                                Style {
                                    parent: attr(&e, b"parent-style-name"),
                                    ..Style::default()
                                },
                            ));
                        }
                    }
                    b"text-properties" => {
                        if let Some((_, style)) = current.as_mut() {
                            apply_text_props(&e, style);
                        }
                    }
                    b"paragraph-properties" => {
                        if let Some((_, style)) = current.as_mut() {
                            apply_para_props(&e, style);
                        }
                    }
                    b"table-column-properties" => {
                        if let Some((_, style)) = current.as_mut() {
                            if let Some(v) = attr(&e, b"column-width") {
                                style.col_width = length_pt(&v);
                            }
                        }
                    }
                    b"list-style" => {
                        list_name = attr(&e, b"name");
                        list_is_ordered = false;
                    }
                    b"list-level-style-number" => list_is_ordered = true,
                    b"list-level-style-bullet" => list_is_ordered = false,
                    _ => {}
                }
            }
            Event::End(e) => {
                let end_name = e.name();
                let name = local(end_name.as_ref());
                if name == b"style" {
                    if let Some((style_name, style)) = current.take() {
                        map.insert(style_name, style);
                    }
                } else if name == b"list-style" {
                    if let Some(style_name) = list_name.take() {
                        lists.insert(style_name, list_is_ordered);
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}

fn apply_text_props(e: &BytesStart<'_>, style: &mut Style) {
    if let Some(v) = attr(e, b"font-weight") {
        style.bold = Some(v == "bold" || v.parse::<i32>().unwrap_or(400) >= 600);
    }
    if let Some(v) = attr(e, b"font-style") {
        style.italic = Some(v == "italic" || v == "oblique");
    }
    if let Some(v) = attr(e, b"text-underline-style") {
        style.underline = Some(v != "none");
    }
    if let Some(v) = attr(e, b"font-size") {
        style.size_pt = length_pt(&v);
    }
    if let Some(v) = attr(e, b"color") {
        style.color = Rgb::from_hex(&v);
    }
    if let Some(v) = attr(e, b"font-name").or_else(|| attr(e, b"font-family")) {
        style.font = Some(v.trim_matches('\'').to_string());
    }
}

fn apply_para_props(e: &BytesStart<'_>, style: &mut Style) {
    if let Some(v) = attr(e, b"text-align") {
        style.align = Some(match v.as_str() {
            "center" => Align::Center,
            "end" | "right" => Align::Right,
            "justify" => Align::Justify,
            _ => Align::Left,
        });
    }
    if let Some(v) = attr(e, b"margin-left") {
        style.margin_left = length_pt(&v);
    }
    if let Some(v) = attr(e, b"margin-right") {
        style.margin_right = length_pt(&v);
    }
    if let Some(v) = attr(e, b"text-indent") {
        style.indent_first = length_pt(&v);
    }
    if let Some(v) = attr(e, b"margin-top") {
        style.space_before = length_pt(&v);
    }
    if let Some(v) = attr(e, b"margin-bottom") {
        style.space_after = length_pt(&v);
    }
    if attr(e, b"break-before").as_deref() == Some("page") {
        style.break_before = true;
    }
}

fn parse_page(styles: &str) -> Option<PageSetup> {
    let mut reader = Reader::from_str(styles);
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) | Event::Empty(e) => {
                if local(e.name().as_ref()) == b"page-layout-properties" {
                    let mut page = PageSetup::default();
                    if let Some(v) = attr(&e, b"page-width").and_then(|s| length_pt(&s)) {
                        page.width_pt = v;
                    }
                    if let Some(v) = attr(&e, b"page-height").and_then(|s| length_pt(&s)) {
                        page.height_pt = v;
                    }
                    if let Some(v) = attr(&e, b"margin-top").and_then(|s| length_pt(&s)) {
                        page.margin_top = v;
                    }
                    if let Some(v) = attr(&e, b"margin-bottom").and_then(|s| length_pt(&s)) {
                        page.margin_bottom = v;
                    }
                    if let Some(v) = attr(&e, b"margin-left").and_then(|s| length_pt(&s)) {
                        page.margin_left = v;
                    }
                    if let Some(v) = attr(&e, b"margin-right").and_then(|s| length_pt(&s)) {
                        page.margin_right = v;
                    }
                    return Some(page);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    None
}

fn resolve(map: &HashMap<String, Style>, name: &str) -> Style {
    let mut chain = Vec::new();
    let mut cur = Some(name.to_string());
    let mut guard = 0;
    while let Some(n) = cur {
        if guard > 12 {
            break;
        }
        guard += 1;
        if let Some(style) = map.get(&n) {
            chain.push(style.clone());
            cur = style.parent.clone();
        } else {
            break;
        }
    }
    let mut out = Style::default();
    for style in chain.into_iter().rev() {
        if style.bold.is_some() {
            out.bold = style.bold;
        }
        if style.italic.is_some() {
            out.italic = style.italic;
        }
        if style.underline.is_some() {
            out.underline = style.underline;
        }
        if style.size_pt.is_some() {
            out.size_pt = style.size_pt;
        }
        if style.color.is_some() {
            out.color = style.color;
        }
        if style.font.is_some() {
            out.font = style.font;
        }
        if style.align.is_some() {
            out.align = style.align;
        }
        if style.margin_left.is_some() {
            out.margin_left = style.margin_left;
        }
        if style.margin_right.is_some() {
            out.margin_right = style.margin_right;
        }
        if style.indent_first.is_some() {
            out.indent_first = style.indent_first;
        }
        if style.space_before.is_some() {
            out.space_before = style.space_before;
        }
        if style.space_after.is_some() {
            out.space_after = style.space_after;
        }
        out.break_before |= style.break_before;
        if style.col_width.is_some() {
            out.col_width = style.col_width;
        }
    }
    out
}

fn run_from(style: &Style, heading: bool) -> RunProps {
    RunProps {
        bold: style.bold.unwrap_or(heading),
        italic: style.italic.unwrap_or(false),
        underline: style.underline.unwrap_or(false),
        size_pt: style.size_pt.unwrap_or(if heading { 16.0 } else { 12.0 }),
        color: style.color.unwrap_or(Rgb::BLACK),
        font: style
            .font
            .clone()
            .unwrap_or_else(|| RunProps::default().font),
        ..RunProps::default()
    }
}

fn para_from(style: &Style) -> ParaProps {
    let mut props = ParaProps::with_defaults();
    if let Some(a) = style.align {
        props.align = a;
    }
    props.indent_left = style.margin_left.unwrap_or(0.0);
    props.indent_right = style.margin_right.unwrap_or(0.0);
    props.indent_first = style.indent_first.unwrap_or(0.0);
    props.space_before = style.space_before.unwrap_or(0.0);
    props.space_after = style.space_after.unwrap_or(6.0);
    props.page_break_before = style.break_before;
    props
}

struct Content<'a, R: Read + Seek> {
    styles: &'a HashMap<String, Style>,
    lists: &'a HashMap<String, bool>,
    zip: &'a mut SafeZip<R>,
    images: &'a mut HashMap<String, EmbeddedImage>,
    blocks: Vec<Block>,
    para: Option<Paragraph>,
    run: RunProps,
    heading: bool,
    span_stack: Vec<RunProps>,
    list_stack: Vec<(bool, usize)>,
    table: Option<Table>,
    row: Option<TableRow>,
    cell_blocks: Option<Vec<Block>>,
    frame_w: f32,
    frame_h: f32,
    skip_field_text: usize,
}

fn parse_content<R: Read + Seek>(
    xml: &str,
    styles: &HashMap<String, Style>,
    lists: &HashMap<String, bool>,
    zip: &mut SafeZip<R>,
    images: &mut HashMap<String, EmbeddedImage>,
    blocks: &mut Vec<Block>,
) -> Result<(), DocError> {
    if xml.len() > 32 * 1024 * 1024 {
        return Err(DocError::Message(
            "O XML do documento é grande demais.".into(),
        ));
    }
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut cx = Content {
        styles,
        lists,
        zip,
        images,
        blocks: Vec::new(),
        para: None,
        run: RunProps::default(),
        heading: false,
        span_stack: Vec::new(),
        list_stack: Vec::new(),
        table: None,
        row: None,
        cell_blocks: None,
        frame_w: 160.0,
        frame_h: 120.0,
        skip_field_text: 0,
    };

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
                cx.start(&e)?;
            }
            Event::Empty(e) => cx.empty(&e)?,
            Event::Text(t) => {
                if cx.para.is_some() && cx.skip_field_text == 0 {
                    let text = t.unescape().unwrap_or_default();
                    if !text.is_empty() {
                        cx.push_text(&text);
                    }
                }
            }
            Event::End(e) => {
                let name_owned = e.name().as_ref().to_vec();
                let name = local(&name_owned);
                if name == b"page-number" || name == b"page-count" {
                    cx.skip_field_text = cx.skip_field_text.saturating_sub(1);
                }
                depth = depth.saturating_sub(1);
                cx.end(name)?;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    cx.flush_para();
    blocks.append(&mut cx.blocks);
    Ok(())
}

impl<R: Read + Seek> Content<'_, R> {
    fn start(&mut self, e: &BytesStart<'_>) -> Result<(), DocError> {
        match local(e.name().as_ref()) {
            b"h" | b"p" => {
                self.flush_para();
                let style_name = attr(e, b"style-name").unwrap_or_default();
                let style = resolve(self.styles, &style_name);
                self.heading = local(e.name().as_ref()) == b"h";
                if style.break_before {
                    self.push_block(Block::PageBreak);
                }
                let mut para = Paragraph {
                    props: para_from(&style),
                    inlines: Vec::new(),
                    list_marker: None,
                    list_marker_props: None,
                };
                if let Some((ordered, n)) = self.list_stack.last_mut() {
                    para.list_marker = Some(if *ordered {
                        let m = format!("{n}.");
                        *n += 1;
                        m
                    } else {
                        "•".into()
                    });
                    para.list_marker_props = Some(RunProps::default());
                    para.props.indent_left = para
                        .props
                        .indent_left
                        .max(18.0 * self.list_stack.len() as f32);
                }
                if self.heading {
                    let level = attr(e, b"outline-level")
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(1);
                    para.props.space_before = para.props.space_before.max(8.0);
                    self.run = run_from(&style, true);
                    if style.size_pt.is_none() {
                        self.run.size_pt = match level {
                            1 => 20.0,
                            2 => 16.0,
                            3 => 14.0,
                            _ => 12.5,
                        };
                    }
                } else {
                    self.run = run_from(&style, false);
                }
                self.para = Some(para);
            }
            b"span" | b"a" => {
                self.span_stack.push(self.run.clone());
                if let Some(name) = attr(e, b"style-name") {
                    let style = resolve(self.styles, &name);
                    let base = self.run.clone();
                    self.run = run_from(&style, false);
                    if style.size_pt.is_none() {
                        self.run.size_pt = base.size_pt;
                    }
                    if style.font.is_none() {
                        self.run.font = base.font;
                    }
                    if style.bold.is_none() {
                        self.run.bold = base.bold;
                    }
                    if style.italic.is_none() {
                        self.run.italic = base.italic;
                    }
                }
                if local(e.name().as_ref()) == b"a" {
                    if let Some(href) = attr(e, b"href") {
                        self.run.hyperlink = Some(href);
                        self.run.underline = true;
                        self.run.color = Rgb {
                            r: 30,
                            g: 90,
                            b: 180,
                        };
                    }
                }
            }
            b"list" => {
                let ordered = attr(e, b"style-name")
                    .and_then(|s| self.lists.get(&s).copied())
                    .unwrap_or_else(|| {
                        attr(e, b"style-name")
                            .map(|s| {
                                let lower = s.to_ascii_lowercase();
                                lower.contains("number") || lower.contains("enum")
                            })
                            .unwrap_or(false)
                    });
                self.list_stack.push((ordered, 1));
            }
            b"table" => {
                self.flush_para();
                self.table = Some(Table {
                    col_widths: Vec::new(),
                    rows: Vec::new(),
                    borders: simple_borders(),
                    cell_margin: 4.0,
                });
            }
            b"table-column" => {
                let width = attr(e, b"style-name")
                    .map(|n| resolve(self.styles, &n))
                    .and_then(|s| s.col_width)
                    .unwrap_or(110.0);
                if let Some(table) = self.table.as_mut() {
                    table.col_widths.push(width.max(24.0));
                }
            }
            b"table-row" => {
                self.row = Some(TableRow {
                    cells: Vec::new(),
                    height_pt: None,
                });
            }
            b"table-cell" => {
                self.cell_blocks = Some(Vec::new());
            }
            b"frame" => {
                self.frame_w = attr(e, b"width")
                    .and_then(|s| length_pt(&s))
                    .unwrap_or(160.0);
                self.frame_h = attr(e, b"height")
                    .and_then(|s| length_pt(&s))
                    .unwrap_or(120.0);
            }
            b"image" => self.take_image(e)?,
            b"page-number" => {
                self.push_field(FieldKind::Page);
                self.skip_field_text += 1;
            }
            b"page-count" => {
                self.push_field(FieldKind::NumPages);
                self.skip_field_text += 1;
            }
            _ => {}
        }
        Ok(())
    }

    fn empty(&mut self, e: &BytesStart<'_>) -> Result<(), DocError> {
        match local(e.name().as_ref()) {
            b"s" => {
                let n = attr(e, b"c")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1);
                self.push_text(&" ".repeat(n));
            }
            b"tab" => {
                if let Some(p) = self.para.as_mut() {
                    p.inlines.push(Inline::Tab {
                        props: self.run.clone(),
                    });
                }
            }
            b"line-break" => {
                if let Some(p) = self.para.as_mut() {
                    p.inlines.push(Inline::Break);
                }
            }
            b"image" => self.take_image(e)?,
            b"table-column" => {
                let width = attr(e, b"style-name")
                    .map(|n| resolve(self.styles, &n))
                    .and_then(|s| s.col_width)
                    .unwrap_or(110.0);
                if let Some(table) = self.table.as_mut() {
                    table.col_widths.push(width.max(24.0));
                }
            }
            _ => self.start(e)?,
        }
        Ok(())
    }

    fn end(&mut self, name: &[u8]) -> Result<(), DocError> {
        match name {
            b"h" | b"p" => self.flush_para(),
            b"span" | b"a" => {
                if let Some(prev) = self.span_stack.pop() {
                    self.run = prev;
                }
            }
            b"list" => {
                self.list_stack.pop();
            }
            b"table-cell" => {
                self.flush_para();
                if let (Some(row), Some(blocks)) = (self.row.as_mut(), self.cell_blocks.take()) {
                    row.cells.push(TableCell {
                        blocks,
                        grid_span: 1,
                        v_merge: VMerge::None,
                        shading: None,
                        borders: simple_borders(),
                        width_pt: None,
                    });
                }
            }
            b"table-row" => {
                if let (Some(table), Some(row)) = (self.table.as_mut(), self.row.take()) {
                    table.rows.push(row);
                }
            }
            b"table" => {
                if let Some(mut table) = self.table.take() {
                    if table.col_widths.is_empty() {
                        let cols = table.rows.iter().map(|r| r.cells.len()).max().unwrap_or(1);
                        table.col_widths = vec![110.0; cols.max(1)];
                    }
                    self.push_block(Block::Table(table));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn take_image(&mut self, e: &BytesStart<'_>) -> Result<(), DocError> {
        let Some(href) = attr(e, b"href") else {
            return Ok(());
        };
        let path = href.trim_start_matches("./");
        if let Some(bytes) = self.zip.read_suffix(path)? {
            let id = format!("odt-{}", self.images.len() + 1);
            self.images.insert(
                id.clone(),
                EmbeddedImage {
                    bytes,
                    content_type: path.to_string(),
                },
            );
            if self.para.is_none() {
                self.para = Some(Paragraph {
                    props: ParaProps::with_defaults(),
                    inlines: Vec::new(),
                    list_marker: None,
                    list_marker_props: None,
                });
            }
            if let Some(p) = self.para.as_mut() {
                let mut w = self.frame_w;
                let mut h = self.frame_h;
                if w < 0.5 || h < 0.5 {
                    return Ok(());
                }
                if w > 450.0 {
                    let s = 450.0 / w;
                    w *= s;
                    h *= s;
                }
                p.inlines.push(Inline::Image {
                    rel_id: id,
                    width_pt: w.max(0.5),
                    height_pt: h.max(0.5),
                    float: None,
                });
            }
        }
        Ok(())
    }

    fn push_field(&mut self, kind: FieldKind) {
        if self.para.is_none() {
            self.para = Some(Paragraph {
                props: ParaProps::with_defaults(),
                inlines: Vec::new(),
                list_marker: None,
                list_marker_props: None,
            });
        }
        if let Some(p) = self.para.as_mut() {
            p.inlines.push(Inline::Field {
                kind,
                props: self.run.clone(),
            });
        }
    }

    fn push_text(&mut self, text: &str) {
        if let Some(p) = self.para.as_mut() {
            p.inlines.push(Inline::Text {
                text: text.to_string(),
                props: self.run.clone(),
            });
        }
    }

    fn flush_para(&mut self) {
        if let Some(para) = self.para.take() {
            self.push_block(Block::Paragraph(para));
        }
    }

    fn push_block(&mut self, block: Block) {
        if let Some(cell) = self.cell_blocks.as_mut() {
            cell.push(block);
        } else {
            self.blocks.push(block);
        }
    }
}

fn parse_master_bands<R: Read + Seek>(
    styles_xml: &str,
    styles: &HashMap<String, Style>,
    lists: &HashMap<String, bool>,
    zip: &mut SafeZip<R>,
    images: &mut HashMap<String, EmbeddedImage>,
) -> Result<PageBands, DocError> {
    let mut bands = PageBands::default();
    if styles_xml.is_empty() {
        return Ok(bands);
    }
    let parts = extract_master_parts(styles_xml)?;
    if let Some(xml) = parts.header {
        parse_content(&xml, styles, lists, zip, images, &mut bands.header)?;
    }
    if let Some(xml) = parts.footer {
        parse_content(&xml, styles, lists, zip, images, &mut bands.footer)?;
    }
    if let Some(xml) = parts.header_first {
        parse_content(&xml, styles, lists, zip, images, &mut bands.header_first)?;
        bands.title_page = true;
    }
    if let Some(xml) = parts.footer_first {
        parse_content(&xml, styles, lists, zip, images, &mut bands.footer_first)?;
        bands.title_page = true;
    }
    if let Some(xml) = parts.header_left {
        parse_content(&xml, styles, lists, zip, images, &mut bands.header_even)?;
        bands.even_and_odd = true;
    }
    if let Some(xml) = parts.footer_left {
        parse_content(&xml, styles, lists, zip, images, &mut bands.footer_even)?;
        bands.even_and_odd = true;
    }
    Ok(bands)
}

#[derive(Default)]
struct MasterParts {
    header: Option<String>,
    footer: Option<String>,
    header_first: Option<String>,
    footer_first: Option<String>,
    header_left: Option<String>,
    footer_left: Option<String>,
}

fn extract_master_parts(xml: &str) -> Result<MasterParts, DocError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut parts = MasterParts::default();
    let mut in_master = false;
    let mut saw_master = false;
    let mut capture: Option<(&'static str, usize, usize)> = None;
    let mut depth = 0usize;
    loop {
        let before = reader.buffer_position() as usize;
        match reader.read_event()? {
            Event::Start(e) => {
                depth += 1;
                let name_owned = e.name().as_ref().to_vec();
                let name = local(&name_owned);
                if name == b"master-page" && !saw_master {
                    in_master = true;
                    saw_master = true;
                } else if in_master && capture.is_none() {
                    let slot = match name {
                        b"header" => Some("header"),
                        b"footer" => Some("footer"),
                        b"header-first" => Some("header-first"),
                        b"footer-first" => Some("footer-first"),
                        b"header-left" => Some("header-left"),
                        b"footer-left" => Some("footer-left"),
                        _ => None,
                    };
                    if let Some(slot) = slot {
                        capture = Some((slot, depth, reader.buffer_position() as usize));
                    }
                }
            }
            Event::Empty(e) => {
                let name_owned = e.name().as_ref().to_vec();
                let name = local(&name_owned);
                if in_master {
                    let empty = Some(String::new());
                    match name {
                        b"header" if parts.header.is_none() => parts.header = empty,
                        b"footer" if parts.footer.is_none() => parts.footer = empty,
                        _ => {}
                    }
                }
            }
            Event::End(e) => {
                let name_owned = e.name().as_ref().to_vec();
                let name = local(&name_owned);
                if let Some((slot, start_depth, inner_start)) = capture {
                    if depth == start_depth {
                        let inner_end = before;
                        let inner = xml.get(inner_start..inner_end).unwrap_or("").to_string();
                        match slot {
                            "header" if parts.header.is_none() => parts.header = Some(inner),
                            "footer" if parts.footer.is_none() => parts.footer = Some(inner),
                            "header-first" if parts.header_first.is_none() => {
                                parts.header_first = Some(inner)
                            }
                            "footer-first" if parts.footer_first.is_none() => {
                                parts.footer_first = Some(inner)
                            }
                            "header-left" if parts.header_left.is_none() => {
                                parts.header_left = Some(inner)
                            }
                            "footer-left" if parts.footer_left.is_none() => {
                                parts.footer_left = Some(inner)
                            }
                            _ => {}
                        }
                        capture = None;
                    }
                }
                if name == b"master-page" {
                    in_master = false;
                }
                depth = depth.saturating_sub(1);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(parts)
}

fn length_pt(s: &str) -> Option<f32> {
    let s = s.trim();
    let (num, unit) = split_unit(s)?;
    let v: f32 = num.parse().ok()?;
    Some(match unit {
        "pt" => v,
        "cm" => v * 72.0 / 2.54,
        "mm" => v * 72.0 / 25.4,
        "in" => v * 72.0,
        "px" => v * 0.75,
        "pc" => v * 12.0,
        _ => v,
    })
}

fn split_unit(s: &str) -> Option<(&str, &str)> {
    let idx = s.find(|c: char| c.is_ascii_alphabetic() || c == '%')?;
    Some((&s[..idx], &s[idx..]))
}

fn simple_borders() -> Borders {
    let b = Border {
        width_pt: 0.6,
        color: Rgb {
            r: 160,
            g: 166,
            b: 174,
        },
    };
    Borders {
        top: Some(b),
        right: Some(b),
        bottom: Some(b),
        left: Some(b),
        inside_h: Some(b),
        inside_v: Some(b),
    }
}
