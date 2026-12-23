use std::collections::HashMap;

/// Page geometry in PostScript points (1/72 inch).
#[derive(Clone, Debug)]
pub struct PageSetup {
    pub width_pt: f32,
    pub height_pt: f32,
    pub margin_top: f32,
    pub margin_right: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    /// Distance from the top page edge to the header band.
    pub header_distance: f32,
    /// Distance from the bottom page edge to the footer band.
    pub footer_distance: f32,
}

impl Default for PageSetup {
    fn default() -> Self {
        // A4 with 1 inch margins — Word's common default when sectPr is missing.
        Self {
            width_pt: 595.3,
            height_pt: 841.9,
            margin_top: 72.0,
            margin_right: 72.0,
            margin_bottom: 72.0,
            margin_left: 72.0,
            header_distance: 36.0,
            footer_distance: 36.0,
        }
    }
}

impl PageSetup {
    pub fn content_width(&self) -> f32 {
        (self.width_pt - self.margin_left - self.margin_right).max(36.0)
    }

    pub fn content_height(&self) -> f32 {
        (self.height_pt - self.margin_top - self.margin_bottom).max(36.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
    };

    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        if s.eq_ignore_ascii_case("auto") || s.is_empty() {
            return None;
        }
        if s.len() != 6 {
            return None;
        }
        let n = u32::from_str_radix(s, 16).ok()?;
        Some(Self {
            r: ((n >> 16) & 0xff) as u8,
            g: ((n >> 8) & 0xff) as u8,
            b: (n & 0xff) as u8,
        })
    }
}

#[derive(Clone, Debug)]
pub struct RunProps {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub size_pt: f32,
    pub color: Rgb,
    pub highlight: Option<Rgb>,
    pub font: String,
    pub hyperlink: Option<String>,
}

impl Default for RunProps {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            size_pt: 11.0,
            color: Rgb::BLACK,
            highlight: None,
            font: "Calibri".into(),
            hyperlink: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Page,
    NumPages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorFrom {
    Page,
    Margin,
    Column,
    Paragraph,
    Character,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorAlign {
    Left,
    Center,
    Right,
    Top,
    Bottom,
    Inside,
    Outside,
}

#[derive(Clone, Debug)]
pub struct FloatAnchor {
    pub h_from: AnchorFrom,
    pub v_from: AnchorFrom,
    pub h_align: Option<AnchorAlign>,
    pub v_align: Option<AnchorAlign>,
    pub h_offset_pt: f32,
    pub v_offset_pt: f32,
    pub behind: bool,
}

#[derive(Clone, Debug)]
pub enum Inline {
    Text {
        text: String,
        props: RunProps,
    },
    Tab {
        props: RunProps,
    },
    Break,
    Field {
        kind: FieldKind,
        props: RunProps,
    },
    Image {
        rel_id: String,
        width_pt: f32,
        height_pt: f32,
        /// `Some` means the image is anchored and must not consume text flow.
        float: Option<FloatAnchor>,
    },
    /// VML horizontal rule (`v:rect` with `o:hr`).
    Rule {
        color: Rgb,
        height_pt: f32,
        /// `None` spans the paragraph width. `Some` is an explicit length.
        width_pt: Option<f32>,
        /// Fraction of the paragraph width, from `o:hrpct` (tenths of a percent).
        width_frac: Option<f32>,
        align: Align,
    },
}

#[derive(Clone, Debug, Default)]
pub struct ParaProps {
    pub align: Align,
    pub space_before: f32,
    pub space_after: f32,
    pub line_mult: f32,
    pub line_exact: Option<f32>,
    pub indent_left: f32,
    pub indent_right: f32,
    pub indent_first: f32,
    pub page_break_before: bool,
    pub shading: Option<Rgb>,
    pub borders: ParaBorders,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ParaBorders {
    pub top: Option<Border>,
    pub right: Option<Border>,
    pub bottom: Option<Border>,
    pub left: Option<Border>,
}

impl ParaProps {
    pub fn with_defaults() -> Self {
        Self {
            align: Align::Left,
            space_before: 0.0,
            space_after: 8.0,
            line_mult: 1.08,
            line_exact: None,
            indent_left: 0.0,
            indent_right: 0.0,
            indent_first: 0.0,
            page_break_before: false,
            shading: None,
            borders: ParaBorders {
                top: None,
                right: None,
                bottom: None,
                left: None,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Paragraph {
    pub props: ParaProps,
    pub inlines: Vec<Inline>,
    pub list_marker: Option<String>,
    pub list_marker_props: Option<RunProps>,
}

impl Paragraph {
    pub fn plain_text(&self) -> String {
        let mut s = String::new();
        if let Some(m) = &self.list_marker {
            s.push_str(m);
            s.push(' ');
        }
        for inline in &self.inlines {
            match inline {
                Inline::Text { text, .. } => s.push_str(text),
                Inline::Tab { .. } => s.push('\t'),
                Inline::Break => s.push('\n'),
                Inline::Field { kind, .. } => s.push_str(match kind {
                    FieldKind::Page => "1",
                    FieldKind::NumPages => "1",
                }),
                Inline::Image { .. } | Inline::Rule { .. } => {}
            }
        }
        s
    }
}

#[derive(Clone, Debug, Default)]
pub struct Borders {
    pub top: Option<Border>,
    pub right: Option<Border>,
    pub bottom: Option<Border>,
    pub left: Option<Border>,
    pub inside_h: Option<Border>,
    pub inside_v: Option<Border>,
}

#[derive(Clone, Copy, Debug)]
pub struct Border {
    pub width_pt: f32,
    pub color: Rgb,
}

#[derive(Clone, Debug)]
pub struct TableCell {
    pub blocks: Vec<Block>,
    pub grid_span: u32,
    pub v_merge: VMerge,
    pub shading: Option<Rgb>,
    pub borders: Borders,
    pub width_pt: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VMerge {
    None,
    Restart,
    Continue,
}

#[derive(Clone, Debug)]
pub struct TableRow {
    pub cells: Vec<TableCell>,
    pub height_pt: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Table {
    pub col_widths: Vec<f32>,
    pub rows: Vec<TableRow>,
    pub borders: Borders,
    pub cell_margin: f32,
}

#[derive(Clone, Debug)]
pub enum Block {
    Paragraph(Paragraph),
    Table(Table),
    PageBreak,
}

#[derive(Clone, Debug)]
pub struct EmbeddedImage {
    pub bytes: Vec<u8>,
    pub content_type: String,
}

#[derive(Clone, Debug, Default)]
pub struct PageBands {
    pub header: Vec<Block>,
    pub footer: Vec<Block>,
    pub header_first: Vec<Block>,
    pub footer_first: Vec<Block>,
    pub header_even: Vec<Block>,
    pub footer_even: Vec<Block>,
    pub title_page: bool,
    pub even_and_odd: bool,
}

impl PageBands {
    pub fn header_for(&self, page_index: usize) -> &[Block] {
        let page = page_index + 1;
        if self.title_page && page == 1 && !self.header_first.is_empty() {
            return &self.header_first;
        }
        if self.even_and_odd && page.is_multiple_of(2) && !self.header_even.is_empty() {
            return &self.header_even;
        }
        &self.header
    }

    pub fn footer_for(&self, page_index: usize) -> &[Block] {
        let page = page_index + 1;
        if self.title_page && page == 1 && !self.footer_first.is_empty() {
            return &self.footer_first;
        }
        if self.even_and_odd && page.is_multiple_of(2) && !self.footer_even.is_empty() {
            return &self.footer_even;
        }
        &self.footer
    }
}

#[derive(Clone, Debug, Default)]
pub struct Document {
    pub page: PageSetup,
    pub blocks: Vec<Block>,
    pub images: HashMap<String, EmbeddedImage>,
    pub bands: PageBands,
}

impl Document {
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        collect_text(&self.blocks, &mut out);
        out
    }
}

fn collect_text(blocks: &[Block], out: &mut String) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => {
                out.push_str(&p.plain_text());
                out.push('\n');
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        collect_text(&cell.blocks, out);
                    }
                }
            }
            Block::PageBreak => out.push('\n'),
        }
    }
}

pub fn twips_to_pt(twips: f32) -> f32 {
    twips / 20.0
}

pub fn half_points_to_pt(hp: f32) -> f32 {
    hp / 2.0
}

pub fn emu_to_pt(emu: f32) -> f32 {
    emu / 12700.0
}

pub fn eighths_to_pt(eighths: f32) -> f32 {
    eighths / 8.0
}
