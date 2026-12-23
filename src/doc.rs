//! Legacy Word 97–2003 (.doc) reader: OLE2/CFB + FIB piece table.

use crate::docx::DocError;
use crate::load::{looks_like_html, looks_like_rtf};
use crate::model::*;
use crate::rtf::parse_rtf_bytes;

const ENDOFCHAIN: u32 = 0xFFFFFFFE;
const FREESECT: u32 = 0xFFFFFFFF;

const MAX_DOC_BYTES: usize = 64 * 1024 * 1024;

pub fn parse_doc_bytes(bytes: &[u8]) -> Result<Document, DocError> {
    if bytes.len() > MAX_DOC_BYTES {
        return Err(DocError::Message("O arquivo .doc é grande demais.".into()));
    }
    if looks_like_rtf(bytes) {
        return parse_rtf_bytes(bytes);
    }
    if looks_like_html(bytes) {
        return Ok(parse_html_fallback(bytes));
    }
    if bytes.len() < 8 || bytes[..8] != [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
        return Err(DocError::Message(
            "O arquivo não parece ser um .doc OLE.".into(),
        ));
    }

    let ole = OleFile::parse(bytes)?;
    if let Some(word) = ole.stream("WordDocument") {
        let table_name = which_table(&word);
        if let Some(table) = ole.stream(table_name) {
            if let Ok(text) = extract_word_text(&word, &table) {
                return Ok(document_from_word_text(&text));
            }
        }
    }

    // Some ".doc" files are RTF or HTML stored inside an OLE wrapper, or the
    // Word stream is missing. Fall back to any readable text stream.
    for name in ["WordDocument", "Contents", "Package"] {
        if let Some(stream) = ole.stream(name) {
            if looks_like_rtf(&stream) {
                return parse_rtf_bytes(&stream);
            }
            if looks_like_html(&stream) {
                return Ok(parse_html_fallback(&stream));
            }
        }
    }
    if looks_like_rtf(bytes) {
        return parse_rtf_bytes(bytes);
    }
    Err(DocError::Message(
        "Não foi possível ler o texto deste arquivo .doc.".into(),
    ))
}

fn which_table(word: &[u8]) -> &'static str {
    if word.len() > 0x0B {
        let flags = u16::from_le_bytes([word[0x0A], word[0x0B]]);
        if flags & 0x0200 != 0 {
            return "1Table";
        }
    }
    "0Table"
}

fn extract_word_text(word: &[u8], table: &[u8]) -> Result<String, DocError> {
    if word.len() < 64 {
        return Err(DocError::Message("FIB incompleto.".into()));
    }
    let nfib = u16::from_le_bytes([word[2], word[3]]);
    if nfib < 0x00C0 {
        return Err(DocError::Message(
            "Versão do Word anterior ao Word 97.".into(),
        ));
    }

    let mut off = 32usize;
    let csw = read_u16(word, off)? as usize;
    off += 2 + csw * 2;
    let cslw = read_u16(word, off)? as usize;
    off += 2;
    if cslw < 4 || off + cslw * 4 > word.len() {
        return Err(DocError::Message("FibRgLw incompleto.".into()));
    }
    let ccp_text = read_u32(word, off + 3 * 4)? as usize;
    off += cslw * 4;
    let cb_fc = read_u16(word, off)? as usize;
    off += 2;
    // fcClx/lcbClx is pair 33 in FibRgFcLcb97.
    if cb_fc <= 33 || off + (33 + 1) * 8 > word.len() {
        return Err(DocError::Message("Tabela de peças não encontrada.".into()));
    }
    let fc_clx = read_u32(word, off + 33 * 8)? as usize;
    let lcb_clx = read_u32(word, off + 33 * 8 + 4)? as usize;
    if lcb_clx == 0 || fc_clx + lcb_clx > table.len() {
        return Err(DocError::Message("CLX fora do fluxo de tabela.".into()));
    }
    let clx = &table[fc_clx..fc_clx + lcb_clx];
    let pieces = parse_clx(clx)?;
    let mut out = String::new();
    let mut chars_left = ccp_text;
    for piece in pieces {
        if chars_left == 0 {
            break;
        }
        let take = piece.chars.min(chars_left);
        let text = read_piece(word, &piece, take)?;
        out.push_str(&text);
        chars_left = chars_left.saturating_sub(take);
    }
    Ok(out)
}

struct Piece {
    chars: usize,
    fc: u32,
    compressed: bool,
}

fn parse_clx(clx: &[u8]) -> Result<Vec<Piece>, DocError> {
    let mut i = 0;
    while i < clx.len() {
        match clx[i] {
            0x01 => {
                if i + 3 > clx.len() {
                    break;
                }
                let cb = u16::from_le_bytes([clx[i + 1], clx[i + 2]]) as usize;
                i += 3 + cb;
            }
            0x02 => {
                if i + 5 > clx.len() {
                    break;
                }
                let lcb = u32::from_le_bytes(clx[i + 1..i + 5].try_into().unwrap()) as usize;
                let start = i + 5;
                if start + lcb > clx.len() || lcb < 16 {
                    return Err(DocError::Message("PlcPcd inválido.".into()));
                }
                return parse_plc_pcd(&clx[start..start + lcb]);
            }
            _ => break,
        }
    }
    Err(DocError::Message("CLX sem tabela de peças.".into()))
}

fn parse_plc_pcd(plc: &[u8]) -> Result<Vec<Piece>, DocError> {
    if !(plc.len() - 4).is_multiple_of(12) {
        return Err(DocError::Message("Tamanho de PlcPcd inválido.".into()));
    }
    let n = (plc.len() - 4) / 12;
    let mut cps = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let o = i * 4;
        cps.push(u32::from_le_bytes(plc[o..o + 4].try_into().unwrap()) as usize);
    }
    let pcd_base = (n + 1) * 4;
    let mut pieces = Vec::with_capacity(n);
    for i in 0..n {
        let o = pcd_base + i * 8;
        let fc_raw = u32::from_le_bytes(plc[o + 2..o + 6].try_into().unwrap());
        let compressed = fc_raw & 0x4000_0000 != 0;
        let fc = fc_raw & 0x3FFF_FFFF;
        let chars = cps[i + 1].saturating_sub(cps[i]);
        pieces.push(Piece {
            chars,
            fc,
            compressed,
        });
    }
    Ok(pieces)
}

fn read_piece(word: &[u8], piece: &Piece, take: usize) -> Result<String, DocError> {
    if piece.compressed {
        let start = (piece.fc / 2) as usize;
        let end = start + take;
        if end > word.len() {
            return Err(DocError::Message(
                "Peça compactada fora do WordDocument.".into(),
            ));
        }
        Ok(word[start..end].iter().map(|b| cp1252(*b)).collect())
    } else {
        let start = piece.fc as usize;
        let end = start + take * 2;
        if end > word.len() {
            return Err(DocError::Message(
                "Peça Unicode fora do WordDocument.".into(),
            ));
        }
        let mut out = String::new();
        let mut i = start;
        while i + 1 < end {
            let u = u16::from_le_bytes([word[i], word[i + 1]]);
            out.push(char::from_u32(u as u32).unwrap_or('\u{FFFD}'));
            i += 2;
        }
        Ok(out)
    }
}

fn document_from_word_text(text: &str) -> Document {
    let mut blocks = Vec::new();
    let mut para = String::new();
    let mut cells: Vec<String> = Vec::new();
    let mut rows: Vec<Vec<String>> = Vec::new();

    let flush_para = |para: &mut String, blocks: &mut Vec<Block>| {
        let t = para.trim_end_matches('\r').to_string();
        para.clear();
        if t.is_empty() {
            return;
        }
        blocks.push(plain_para(&t));
    };

    for ch in text.chars() {
        match ch {
            '\u{0007}' => {
                cells.push(std::mem::take(&mut para));
            }
            '\r' | '\u{000B}' => {
                if !cells.is_empty() {
                    if !para.is_empty() {
                        cells.push(std::mem::take(&mut para));
                    } else {
                        para.clear();
                    }
                    rows.push(std::mem::take(&mut cells));
                } else {
                    if !rows.is_empty() {
                        blocks.push(table_from_rows(&rows));
                        rows.clear();
                    }
                    flush_para(&mut para, &mut blocks);
                }
            }
            '\u{000C}' => {
                if !rows.is_empty() {
                    blocks.push(table_from_rows(&rows));
                    rows.clear();
                }
                flush_para(&mut para, &mut blocks);
                blocks.push(Block::PageBreak);
            }
            '\u{0002}' | '\u{0005}' | '\u{0008}' | '\u{0013}' | '\u{0014}' | '\u{0015}' => {}
            c if c.is_control() && c != '\t' => {}
            c => para.push(c),
        }
    }
    if !cells.is_empty() {
        if !para.is_empty() {
            cells.push(std::mem::take(&mut para));
        }
        rows.push(cells);
    }
    if !rows.is_empty() {
        blocks.push(table_from_rows(&rows));
    } else {
        flush_para(&mut para, &mut blocks);
    }

    Document {
        page: PageSetup::default(),
        blocks,
        images: Default::default(),
        bands: Default::default(),
    }
}

fn plain_para(text: &str) -> Block {
    Block::Paragraph(Paragraph {
        props: ParaProps::with_defaults(),
        inlines: vec![Inline::Text {
            text: text.to_string(),
            props: RunProps::default(),
        }],
        list_marker: None,
        list_marker_props: None,
    })
}

fn table_from_rows(rows: &[Vec<String>]) -> Block {
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let width = 110.0;
    let border = Border {
        width_pt: 0.6,
        color: Rgb {
            r: 160,
            g: 166,
            b: 174,
        },
    };
    let borders = Borders {
        top: Some(border),
        right: Some(border),
        bottom: Some(border),
        left: Some(border),
        inside_h: Some(border),
        inside_v: Some(border),
    };
    Block::Table(Table {
        col_widths: vec![width; cols],
        rows: rows
            .iter()
            .map(|row| TableRow {
                cells: (0..cols)
                    .map(|i| TableCell {
                        blocks: vec![plain_para(row.get(i).map(|s| s.as_str()).unwrap_or(""))],
                        grid_span: 1,
                        v_merge: VMerge::None,
                        shading: None,
                        borders: borders.clone(),
                        width_pt: Some(width),
                    })
                    .collect(),
                height_pt: None,
            })
            .collect(),
        borders,
        cell_margin: 4.0,
    })
}

pub fn parse_html_fallback(bytes: &[u8]) -> Document {
    let html = String::from_utf8_lossy(bytes);
    let mut text = String::new();
    let mut in_tag = false;
    let mut tag = String::new();
    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                tag.clear();
            }
            '>' => {
                in_tag = false;
                let t = tag.trim().to_ascii_lowercase();
                if t.starts_with("br")
                    || t.starts_with("/p")
                    || t.starts_with("/div")
                    || t.starts_with("/h")
                    || t.starts_with("/tr")
                    || t.starts_with("/li")
                {
                    text.push('\n');
                }
            }
            _ if in_tag => tag.push(ch),
            _ => text.push(ch),
        }
    }
    let decoded = text
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"");
    let mut blocks = Vec::new();
    for line in decoded.lines() {
        let line = line.trim();
        if !line.is_empty() {
            blocks.push(plain_para(line));
        }
    }
    Document {
        page: PageSetup::default(),
        blocks,
        images: Default::default(),
        bands: Default::default(),
    }
}

struct OleFile<'a> {
    data: &'a [u8],
    sector_size: usize,
    mini_sector_size: usize,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    dir: Vec<DirEntry>,
    mini_stream: Vec<u8>,
    mini_cutoff: u32,
}

#[derive(Clone)]
struct DirEntry {
    name: String,
    kind: u8,
    start: u32,
    size: u32,
}

impl<'a> OleFile<'a> {
    fn parse(data: &'a [u8]) -> Result<Self, DocError> {
        if data.len() < 512 {
            return Err(DocError::Message("Cabeçalho OLE incompleto.".into()));
        }
        let sector_shift = u16::from_le_bytes([data[0x1E], data[0x1F]]);
        let mini_shift = u16::from_le_bytes([data[0x20], data[0x21]]);
        let sector_size = 1usize << sector_shift;
        let mini_sector_size = 1usize << mini_shift;
        if sector_size < 512 || data.len() < sector_size {
            return Err(DocError::Message("Tamanho de setor OLE inválido.".into()));
        }
        let fat_count = read_u32(data, 0x2C)? as usize;
        let dir_start = read_u32(data, 0x30)?;
        let mini_cutoff = read_u32(data, 0x38)?;
        let mini_fat_start = read_u32(data, 0x3C)?;
        let mini_fat_count = read_u32(data, 0x40)? as usize;
        let difat_start = read_u32(data, 0x44)?;
        let difat_count = read_u32(data, 0x48)? as usize;

        let mut fat_sectors = Vec::new();
        for i in 0..109 {
            let s = read_u32(data, 0x4C + i * 4)?;
            if s != FREESECT {
                fat_sectors.push(s);
            }
        }
        let mut next = difat_start;
        for _ in 0..difat_count {
            if next >= 0xFFFF_FFFE {
                break;
            }
            let sector = read_sector(data, sector_size, next)?;
            let entries = sector_size / 4 - 1;
            for i in 0..entries {
                let s = u32::from_le_bytes(sector[i * 4..i * 4 + 4].try_into().unwrap());
                if s != FREESECT {
                    fat_sectors.push(s);
                }
            }
            next = u32::from_le_bytes(sector[entries * 4..entries * 4 + 4].try_into().unwrap());
        }
        if fat_sectors.len() < fat_count {
            // Keep going with whatever DIFAT listed; some writers under-count.
        }

        let mut fat = Vec::new();
        for sec in fat_sectors.iter().take(fat_count.max(fat_sectors.len())) {
            let sector = read_sector(data, sector_size, *sec)?;
            for chunk in sector.as_chunks::<4>().0 {
                fat.push(u32::from_le_bytes(*chunk));
            }
        }

        let dir_bytes = read_chain(data, sector_size, &fat, dir_start, None)?;
        let mut dir = Vec::new();
        for chunk in dir_bytes.as_chunks::<128>().0 {
            dir.push(parse_dir_entry(chunk));
        }

        let mut mini_fat = Vec::new();
        if mini_fat_count > 0 && mini_fat_start < 0xFFFF_FFFE {
            let bytes = read_chain(data, sector_size, &fat, mini_fat_start, None)?;
            for chunk in bytes.as_chunks::<4>().0 {
                mini_fat.push(u32::from_le_bytes(*chunk));
            }
        }

        let mini_stream = if let Some(root) = dir.iter().find(|d| d.kind == 5) {
            read_chain(
                data,
                sector_size,
                &fat,
                root.start,
                Some(root.size as usize),
            )?
        } else {
            Vec::new()
        };

        Ok(Self {
            data,
            sector_size,
            mini_sector_size,
            fat,
            mini_fat,
            dir,
            mini_stream,
            mini_cutoff,
        })
    }

    fn stream(&self, name: &str) -> Option<Vec<u8>> {
        let entry = self
            .dir
            .iter()
            .find(|d| d.kind == 2 && d.name.eq_ignore_ascii_case(name))?;
        if entry.size < self.mini_cutoff {
            read_mini_chain(
                &self.mini_stream,
                self.mini_sector_size,
                &self.mini_fat,
                entry.start,
                entry.size as usize,
            )
            .ok()
        } else {
            read_chain(
                self.data,
                self.sector_size,
                &self.fat,
                entry.start,
                Some(entry.size as usize),
            )
            .ok()
        }
    }
}

fn parse_dir_entry(chunk: &[u8]) -> DirEntry {
    let name_len = u16::from_le_bytes([chunk[64], chunk[65]]) as usize;
    let mut name = String::new();
    let chars = name_len.saturating_sub(2) / 2;
    for i in 0..chars {
        let o = i * 2;
        if o + 1 >= 64 {
            break;
        }
        let u = u16::from_le_bytes([chunk[o], chunk[o + 1]]);
        if let Some(c) = char::from_u32(u as u32) {
            name.push(c);
        }
    }
    DirEntry {
        name,
        kind: chunk[66],
        start: u32::from_le_bytes(chunk[116..120].try_into().unwrap()),
        size: u32::from_le_bytes(chunk[120..124].try_into().unwrap()),
    }
}

fn read_sector(data: &[u8], sector_size: usize, sector: u32) -> Result<&[u8], DocError> {
    let off = (sector as usize + 1) * sector_size;
    // Version 3 files keep a 512-byte header even though the first sector index is 0
    // and sector 0 starts at offset 512. That matches (sector + 1) * 512.
    if sector_size != 512 {
        let off = sector_size + sector as usize * sector_size;
        if off + sector_size > data.len() {
            return Err(DocError::Message("Setor OLE fora do arquivo.".into()));
        }
        return Ok(&data[off..off + sector_size]);
    }
    if off + sector_size > data.len() {
        return Err(DocError::Message("Setor OLE fora do arquivo.".into()));
    }
    Ok(&data[off..off + sector_size])
}

fn read_chain(
    data: &[u8],
    sector_size: usize,
    fat: &[u32],
    start: u32,
    size: Option<usize>,
) -> Result<Vec<u8>, DocError> {
    let mut out = Vec::new();
    let mut sec = start;
    let mut guard = 0;
    while sec < 0xFFFF_FFFE {
        guard += 1;
        if guard > fat.len() + 2 {
            return Err(DocError::Message("Cadeia FAT cíclica.".into()));
        }
        out.extend_from_slice(read_sector(data, sector_size, sec)?);
        sec = *fat
            .get(sec as usize)
            .ok_or_else(|| DocError::Message("FAT incompleta.".into()))?;
        if sec == ENDOFCHAIN || sec == FREESECT {
            break;
        }
    }
    if let Some(size) = size {
        out.truncate(size);
    }
    Ok(out)
}

fn read_mini_chain(
    mini: &[u8],
    mini_sector: usize,
    mini_fat: &[u32],
    start: u32,
    size: usize,
) -> Result<Vec<u8>, DocError> {
    let mut out = Vec::new();
    let mut sec = start;
    let mut guard = 0;
    while sec < 0xFFFF_FFFE {
        guard += 1;
        if guard > mini_fat.len() + 2 {
            return Err(DocError::Message("Cadeia MiniFAT cíclica.".into()));
        }
        let off = sec as usize * mini_sector;
        if off + mini_sector > mini.len() {
            return Err(DocError::Message("Mini setor fora do fluxo.".into()));
        }
        out.extend_from_slice(&mini[off..off + mini_sector]);
        sec = *mini_fat
            .get(sec as usize)
            .ok_or_else(|| DocError::Message("MiniFAT incompleta.".into()))?;
    }
    out.truncate(size);
    Ok(out)
}

fn read_u16(data: &[u8], off: usize) -> Result<u16, DocError> {
    if off + 2 > data.len() {
        return Err(DocError::Message("Leitura além do fim do arquivo.".into()));
    }
    Ok(u16::from_le_bytes([data[off], data[off + 1]]))
}

fn read_u32(data: &[u8], off: usize) -> Result<u32, DocError> {
    if off + 4 > data.len() {
        return Err(DocError::Message("Leitura além do fim do arquivo.".into()));
    }
    Ok(u32::from_le_bytes(data[off..off + 4].try_into().unwrap()))
}

fn cp1252(b: u8) -> char {
    crate_cp1252(b)
}

fn crate_cp1252(b: u8) -> char {
    // Same Windows-1252 map used by the RTF reader.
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
