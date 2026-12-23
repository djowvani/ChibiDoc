//! Rich Text Format reader for the shared document model.

use crate::docx::DocError;
use crate::model::*;

const MAX_RTF_BYTES: usize = 32 * 1024 * 1024;
const MAX_RTF_DEPTH: usize = 256;

pub fn parse_rtf_bytes(bytes: &[u8]) -> Result<Document, DocError> {
    if bytes.len() > MAX_RTF_BYTES {
        return Err(DocError::Message("O arquivo RTF é grande demais.".into()));
    }
    let text = String::from_utf8_lossy(bytes);
    if !crate::load::looks_like_rtf(bytes) && !text.trim_start().starts_with("{\\rtf") {
        return Err(DocError::Message("O arquivo não parece ser RTF.".into()));
    }
    parse_rtf_checked(&text)
}

fn parse_rtf_checked(input: &str) -> Result<Document, DocError> {
    let mut depth = 0usize;
    let mut max_depth = 0usize;
    for ch in input.chars() {
        match ch {
            '{' => {
                depth += 1;
                max_depth = max_depth.max(depth);
                if max_depth > MAX_RTF_DEPTH {
                    return Err(DocError::Message(
                        "O arquivo RTF está aninhado demais.".into(),
                    ));
                }
            }
            '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(parse_rtf(input))
}

#[derive(Clone)]
struct CharState {
    bold: bool,
    italic: bool,
    underline: bool,
    size_pt: f32,
    color: Rgb,
    font: String,
    uc: i32,
}

impl Default for CharState {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            size_pt: 12.0,
            color: Rgb::BLACK,
            font: "Calibri".into(),
            uc: 1,
        }
    }
}

#[derive(Clone, Default)]
struct ParaState {
    align: Align,
    indent_left: f32,
    indent_right: f32,
    indent_first: f32,
    space_before: f32,
    space_after: f32,
    in_table: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dest {
    Normal,
    FontTable,
    ColorTable,
    Skip,
    ListText,
}

struct Parser {
    chars: Vec<char>,
    i: usize,
    fonts: Vec<String>,
    font_buf: String,
    colors: Vec<Rgb>,
    cr: u8,
    cg: u8,
    cb: u8,
    codepage: u32,
    stack: Vec<(CharState, ParaState, Dest)>,
    cs: CharState,
    ps: ParaState,
    dest: Dest,
    blocks: Vec<Block>,
    para: Paragraph,
    row_cells: Vec<TableCell>,
    cell_blocks: Vec<Block>,
    table_rows: Vec<TableRow>,
    table_widths: Vec<f32>,
    table_col_widths: Vec<f32>,
    pending_skip: i32,
    list_buf: String,
    ignorable: bool,
}

pub fn parse_rtf(input: &str) -> Document {
    let mut p = Parser {
        chars: input.chars().collect(),
        i: 0,
        fonts: Vec::new(),
        font_buf: String::new(),
        colors: Vec::new(),
        cr: 0,
        cg: 0,
        cb: 0,
        codepage: 1252,
        stack: Vec::new(),
        cs: CharState::default(),
        ps: ParaState::default(),
        dest: Dest::Normal,
        blocks: Vec::new(),
        para: empty_para(),
        row_cells: Vec::new(),
        cell_blocks: Vec::new(),
        table_rows: Vec::new(),
        table_widths: Vec::new(),
        table_col_widths: Vec::new(),
        pending_skip: 0,
        list_buf: String::new(),
        ignorable: false,
    };
    p.run();
    p.finish_paragraph();
    p.flush_table();
    Document {
        page: PageSetup::default(),
        blocks: p.blocks,
        images: Default::default(),
        bands: Default::default(),
    }
}

fn empty_para() -> Paragraph {
    Paragraph {
        props: ParaProps::with_defaults(),
        inlines: Vec::new(),
        list_marker: None,
        list_marker_props: None,
    }
}

impl Parser {
    fn run(&mut self) {
        while self.i < self.chars.len() {
            let ch = self.chars[self.i];
            self.i += 1;
            match ch {
                '{' => self
                    .stack
                    .push((self.cs.clone(), self.ps.clone(), self.dest)),
                '}' => {
                    if self.dest == Dest::FontTable {
                        self.flush_font_name();
                    }
                    if self.dest == Dest::ListText {
                        let marker = self.list_buf.trim().to_string();
                        if !marker.is_empty() {
                            self.para.list_marker = Some(marker);
                            self.para.list_marker_props = Some(self.run_props());
                        }
                        self.list_buf.clear();
                    }
                    if let Some((cs, ps, dest)) = self.stack.pop() {
                        self.cs = cs;
                        self.ps = ps;
                        self.dest = dest;
                    }
                }
                '\\' => self.control(),
                '\r' | '\n' => {}
                _ => self.push_char(ch),
            }
        }
    }

    fn control(&mut self) {
        if self.i >= self.chars.len() {
            return;
        }
        let ch = self.chars[self.i];
        if ch == '\\' || ch == '{' || ch == '}' {
            self.i += 1;
            self.push_char(ch);
            return;
        }
        if ch == '\'' {
            self.i += 1;
            let h1 = self.chars.get(self.i).copied().unwrap_or('0');
            let h2 = self.chars.get(self.i + 1).copied().unwrap_or('0');
            self.i = (self.i + 2).min(self.chars.len());
            let byte = u8::from_str_radix(&format!("{h1}{h2}"), 16).unwrap_or(b'?');
            self.push_char(decode_ansi(self.codepage, byte));
            return;
        }
        if ch == '*' {
            self.i += 1;
            // {\*\destination ...} is ignorable unless it is visible list text.
            self.ignorable = true;
            return;
        }
        if !ch.is_ascii_alphabetic() {
            self.i += 1;
            match ch {
                '~' => self.push_char('\u{00A0}'),
                '-' | '_' => self.push_char('-'),
                _ => {}
            }
            return;
        }

        let start = self.i;
        while self.i < self.chars.len() && self.chars[self.i].is_ascii_alphabetic() {
            self.i += 1;
        }
        let word: String = self.chars[start..self.i].iter().collect();
        let mut sign = 1i32;
        if self.i < self.chars.len() && self.chars[self.i] == '-' {
            sign = -1;
            self.i += 1;
        }
        let num_start = self.i;
        while self.i < self.chars.len() && self.chars[self.i].is_ascii_digit() {
            self.i += 1;
        }
        let arg = if self.i > num_start {
            let n: i32 = self.chars[num_start..self.i]
                .iter()
                .collect::<String>()
                .parse()
                .unwrap_or(0);
            Some(n * sign)
        } else {
            None
        };
        if self.i < self.chars.len() && self.chars[self.i] == ' ' {
            self.i += 1;
        }
        if self.ignorable {
            self.ignorable = false;
            if word != "listtext" && word != "pntext" {
                self.dest = Dest::Skip;
                return;
            }
        }
        self.apply_word(&word, arg);
    }

    fn apply_word(&mut self, word: &str, arg: Option<i32>) {
        match word {
            "fonttbl" => self.dest = Dest::FontTable,
            "colortbl" => self.dest = Dest::ColorTable,
            "stylesheet" | "info" | "pict" | "object" | "header" | "footer" | "footerf"
            | "headerf" | "footnote" | "annotation" | "xe" | "tc" => self.dest = Dest::Skip,
            "listtext" | "pntext" => {
                self.dest = Dest::ListText;
                self.list_buf.clear();
            }
            "ansicpg" => {
                if let Some(n) = arg {
                    self.codepage = n as u32;
                }
            }
            "f" => {
                if self.dest == Dest::FontTable {
                    self.flush_font_name();
                    let idx = arg.unwrap_or(0).max(0) as usize;
                    if self.fonts.len() <= idx {
                        self.fonts.resize(idx + 1, "Calibri".into());
                    }
                } else if let Some(n) = arg {
                    if let Some(name) = self.fonts.get(n as usize) {
                        if !name.is_empty() {
                            self.cs.font = name.clone();
                        }
                    }
                }
            }
            "red" => self.cr = arg.unwrap_or(0).clamp(0, 255) as u8,
            "green" => self.cg = arg.unwrap_or(0).clamp(0, 255) as u8,
            "blue" => self.cb = arg.unwrap_or(0).clamp(0, 255) as u8,
            "fs" => {
                if let Some(n) = arg {
                    self.cs.size_pt = (n as f32 / 2.0).max(1.0);
                }
            }
            "plain" => {
                let uc = self.cs.uc;
                self.cs = CharState::default();
                self.cs.uc = uc;
            }
            "b" => self.cs.bold = arg.unwrap_or(1) != 0,
            "i" => self.cs.italic = arg.unwrap_or(1) != 0,
            "ul" => self.cs.underline = arg.unwrap_or(1) != 0,
            "ulnone" => self.cs.underline = false,
            "cf" => {
                if let Some(n) = arg {
                    if let Some(c) = self.colors.get(n as usize) {
                        self.cs.color = *c;
                    }
                }
            }
            "uc" => self.cs.uc = arg.unwrap_or(1),
            "u" => {
                if let Some(n) = arg {
                    let cp = if n < 0 { n + 65536 } else { n };
                    if let Some(ch) = char::from_u32(cp as u32) {
                        self.push_char(ch);
                    }
                    self.pending_skip = self.cs.uc.max(0);
                }
            }
            "pard" => {
                let in_table = self.ps.in_table;
                self.ps = ParaState::default();
                self.ps.in_table = in_table;
                self.apply_para_props();
            }
            "ql" => self.ps.align = Align::Left,
            "qc" => self.ps.align = Align::Center,
            "qr" => self.ps.align = Align::Right,
            "qj" => self.ps.align = Align::Justify,
            "li" => self.ps.indent_left = twips_to_pt(arg.unwrap_or(0) as f32),
            "ri" => self.ps.indent_right = twips_to_pt(arg.unwrap_or(0) as f32),
            "fi" => self.ps.indent_first = twips_to_pt(arg.unwrap_or(0) as f32),
            "sb" => self.ps.space_before = twips_to_pt(arg.unwrap_or(0) as f32),
            "sa" => self.ps.space_after = twips_to_pt(arg.unwrap_or(0) as f32),
            "par" => self.finish_paragraph(),
            "line" => self.para.inlines.push(Inline::Break),
            "tab" => {
                if self.dest == Dest::ListText {
                    self.list_buf.push(' ');
                } else {
                    self.para.inlines.push(Inline::Tab {
                        props: self.run_props(),
                    });
                }
            }
            "page" => {
                self.finish_paragraph();
                self.blocks.push(Block::PageBreak);
            }
            "bullet" => self.push_char('•'),
            "emdash" => self.push_char('—'),
            "endash" => self.push_char('–'),
            "lquote" => self.push_char('‘'),
            "rquote" => self.push_char('’'),
            "ldblquote" => self.push_char('“'),
            "rdblquote" => self.push_char('”'),
            "trowd" => {
                self.finish_paragraph();
                self.flush_table_if_needed_before_row();
                self.ps.in_table = true;
                self.table_widths.clear();
            }
            "cellx" => {
                if let Some(n) = arg {
                    self.table_widths.push(twips_to_pt(n as f32));
                }
            }
            "intbl" => self.ps.in_table = true,
            "cell" => self.finish_cell(),
            "row" => self.finish_row(),
            _ => {}
        }
        self.apply_para_props();
    }

    fn flush_font_name(&mut self) {
        let name = self
            .font_buf
            .trim()
            .trim_end_matches(';')
            .trim()
            .to_string();
        self.font_buf.clear();
        if name.is_empty() {
            return;
        }
        if let Some(slot) = self
            .fonts
            .iter_mut()
            .rev()
            .find(|s| s.is_empty() || *s == "Calibri")
        {
            // Prefer the most recently opened empty/default slot.
            if slot.is_empty() {
                *slot = name;
                return;
            }
        }
        if let Some(last) = self.fonts.last_mut() {
            if last == "Calibri" || last.is_empty() {
                *last = name;
                return;
            }
        }
        self.fonts.push(name);
    }

    fn apply_para_props(&mut self) {
        self.para.props.align = self.ps.align;
        self.para.props.indent_left = self.ps.indent_left;
        self.para.props.indent_right = self.ps.indent_right;
        self.para.props.indent_first = self.ps.indent_first;
        self.para.props.space_before = self.ps.space_before;
        self.para.props.space_after = if self.ps.space_after > 0.0 {
            self.ps.space_after
        } else {
            6.0
        };
    }

    fn run_props(&self) -> RunProps {
        RunProps {
            bold: self.cs.bold,
            italic: self.cs.italic,
            underline: self.cs.underline,
            strike: false,
            size_pt: self.cs.size_pt,
            color: self.cs.color,
            highlight: None,
            font: self.cs.font.clone(),
            hyperlink: None,
        }
    }

    fn push_char(&mut self, ch: char) {
        if self.pending_skip > 0 {
            self.pending_skip -= 1;
            return;
        }
        match self.dest {
            Dest::Skip => {}
            Dest::FontTable => {
                if ch == ';' {
                    self.font_buf.push(ch);
                    self.flush_font_name();
                } else {
                    self.font_buf.push(ch);
                }
            }
            Dest::ColorTable => {
                if ch == ';' {
                    self.colors.push(Rgb {
                        r: self.cr,
                        g: self.cg,
                        b: self.cb,
                    });
                    self.cr = 0;
                    self.cg = 0;
                    self.cb = 0;
                }
            }
            Dest::ListText => {
                if ch != '\t' {
                    self.list_buf.push(ch);
                }
            }
            Dest::Normal => {
                let props = self.run_props();
                if let Some(Inline::Text { text, props: prev }) = self.para.inlines.last_mut() {
                    if prev.bold == props.bold
                        && prev.italic == props.italic
                        && prev.underline == props.underline
                        && (prev.size_pt - props.size_pt).abs() < 0.01
                        && prev.color == props.color
                        && prev.font == props.font
                    {
                        text.push(ch);
                        return;
                    }
                }
                self.para.inlines.push(Inline::Text {
                    text: ch.to_string(),
                    props,
                });
            }
        }
    }

    fn finish_paragraph(&mut self) {
        if self.para.inlines.is_empty() && self.para.list_marker.is_none() {
            self.para = empty_para();
            self.apply_para_props();
            return;
        }
        let para = std::mem::replace(&mut self.para, empty_para());
        if self.ps.in_table {
            self.cell_blocks.push(Block::Paragraph(para));
        } else {
            self.flush_table();
            self.blocks.push(Block::Paragraph(para));
        }
        self.apply_para_props();
    }

    fn finish_cell(&mut self) {
        if !self.para.inlines.is_empty() || self.para.list_marker.is_some() {
            let para = std::mem::replace(&mut self.para, empty_para());
            self.cell_blocks.push(Block::Paragraph(para));
        }
        let blocks = std::mem::take(&mut self.cell_blocks);
        self.row_cells.push(TableCell {
            blocks: if blocks.is_empty() {
                vec![Block::Paragraph(empty_para())]
            } else {
                blocks
            },
            grid_span: 1,
            v_merge: VMerge::None,
            shading: None,
            borders: simple_borders(),
            width_pt: None,
        });
        self.apply_para_props();
    }

    fn finish_row(&mut self) {
        if !self.row_cells.is_empty() {
            let widths = column_widths(&self.table_widths, self.row_cells.len());
            self.table_rows.push(TableRow {
                cells: std::mem::take(&mut self.row_cells),
                height_pt: None,
            });
            if self.table_col_widths.is_empty() {
                self.table_col_widths = widths;
            }
        }
        self.ps.in_table = false;
    }

    fn flush_table_if_needed_before_row(&mut self) {
        // A new \trowd continues the current table.
    }

    fn flush_table(&mut self) {
        if self.table_rows.is_empty() {
            return;
        }
        let cols = if self.table_col_widths.is_empty() {
            vec![120.0]
        } else {
            self.table_col_widths.clone()
        };
        self.blocks.push(Block::Table(Table {
            col_widths: cols,
            rows: std::mem::take(&mut self.table_rows),
            borders: simple_borders(),
            cell_margin: 4.0,
        }));
        self.table_col_widths.clear();
    }
}

fn column_widths(edges: &[f32], cells: usize) -> Vec<f32> {
    if edges.len() >= cells {
        let mut prev = 0.0;
        edges
            .iter()
            .take(cells)
            .map(|edge| {
                let w = (*edge - prev).max(24.0);
                prev = *edge;
                w
            })
            .collect()
    } else {
        vec![120.0; cells.max(1)]
    }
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

fn decode_ansi(codepage: u32, b: u8) -> char {
    if b < 0x80 {
        return b as char;
    }
    match codepage {
        1250 => cp1250(b),
        1251 => cp1251(b),
        _ => cp1252(b),
    }
}

fn cp1252(b: u8) -> char {
    const MAP: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];
    if (0x80..=0x9F).contains(&b) {
        MAP[(b - 0x80) as usize]
    } else {
        b as char
    }
}

fn cp1250(b: u8) -> char {
    const MAP: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0083}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{0088}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{015A}', '\u{0164}',
        '\u{017D}', '\u{0179}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{0098}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{015B}', '\u{0165}', '\u{017E}', '\u{017A}',
    ];
    if (0x80..=0x9F).contains(&b) {
        MAP[(b - 0x80) as usize]
    } else {
        b as char
    }
}

fn cp1251(b: u8) -> char {
    const MAP: [char; 64] = [
        '\u{0402}', '\u{0403}', '\u{201A}', '\u{0453}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{20AC}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040A}', '\u{040C}',
        '\u{040B}', '\u{040F}', '\u{0452}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{0098}', '\u{2122}', '\u{0459}', '\u{203A}',
        '\u{045A}', '\u{045C}', '\u{045B}', '\u{045F}', '\u{00A0}', '\u{040E}', '\u{045E}',
        '\u{0408}', '\u{00A4}', '\u{0490}', '\u{00A6}', '\u{00A7}', '\u{0401}', '\u{00A9}',
        '\u{0404}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{0407}', '\u{00B0}',
        '\u{00B1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00B5}', '\u{00B6}', '\u{00B7}',
        '\u{0451}', '\u{2116}', '\u{0454}', '\u{00BB}', '\u{0458}', '\u{0405}', '\u{0455}',
        '\u{0457}',
    ];
    if b >= 0xC0 {
        char::from_u32(0x0410 + (b - 0xC0) as u32).unwrap_or('\u{FFFD}')
    } else {
        MAP[(b - 0x80) as usize]
    }
}
