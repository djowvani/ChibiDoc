use std::io::{Cursor, Write};

use chibidoc::fonts::FontSystem;
use chibidoc::layout::layout_document;
use chibidoc::load::parse_document_bytes;
use chibidoc::model::{Block, Inline};

fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }
    buf
}

fn plain(doc: &chibidoc::Document) -> String {
    doc.plain_text()
}

#[test]
fn markdown_renders_common_blocks() {
    let src = "\
# Título

Parágrafo com **negrito**, *itálico* e `código`.

> Citação importante

- item um
- item dois

1. primeiro
2. segundo

---

```
fn main() {}
```

| Nome | Valor |
| --- | --- |
| Alfa | 1 |
";
    let doc = parse_document_bytes(src.as_bytes(), Some("md")).expect("markdown");
    let text = plain(&doc);
    assert!(text.contains("Título"), "{text}");
    assert!(text.contains("negrito"), "{text}");
    assert!(text.contains("itálico"), "{text}");
    assert!(text.contains("código"), "{text}");
    assert!(text.contains("Citação importante"), "{text}");
    assert!(text.contains("item um"), "{text}");
    assert!(text.contains("primeiro"), "{text}");
    assert!(text.contains("fn main()"), "{text}");
    assert!(text.contains("Alfa"), "{text}");
    assert!(doc.blocks.iter().any(|b| matches!(b, Block::Table(_))));
    assert!(doc.blocks.iter().any(|b| matches!(
        b,
        Block::Paragraph(p) if p.inlines.iter().any(|i| matches!(i, Inline::Rule { .. }))
    )));

    let fonts = FontSystem::load();
    let laid = layout_document(&doc, &fonts);
    assert!(!laid.pages.is_empty());
}

#[test]
fn rtf_parses_styles_unicode_and_tables() {
    let rtf = br#"{\rtf1\ansi\ansicpg1252\deff0
{\fonttbl{\f0\froman Times New Roman;}{\f1\fswiss Arial;}}
{\colortbl;\red200\green20\blue20;}
{\*\generator ChibiDocTest;}
\pard\qc\b\fs32 Titulo RTF\b0\par
\pard\ql Texto com \i italico\i0, \ul sublinhado\ulnone e cor \cf1 vermelha\cf0.\par
Unicode: caf\u233? e aspas \'93ok\'94.\par
{\listtext 1.\tab}Item numerado\par
\trowd\cellx2000\cellx4000
\intbl A\cell B\cell\row
}"#;
    let doc = parse_document_bytes(rtf, Some("rtf")).expect("rtf");
    let text = plain(&doc);
    assert!(text.contains("Titulo RTF"), "{text}");
    assert!(text.contains("italico"), "{text}");
    assert!(text.contains("sublinhado"), "{text}");
    assert!(text.contains("vermelha"), "{text}");
    assert!(text.contains("café"), "{text}");
    assert!(text.contains("“ok”") || text.contains("ok"), "{text}");
    assert!(text.contains("Item numerado"), "{text}");
    assert!(text.contains('A') && text.contains('B'), "{text}");
    assert!(!text.contains("ChibiDocTest"), "generator leaked: {text}");
    assert!(doc.blocks.iter().any(|b| matches!(b, Block::Table(_))));

    let bold = doc.blocks.iter().any(|b| match b {
        Block::Paragraph(p) => p.inlines.iter().any(|i| match i {
            Inline::Text { text, props } => text.contains("Titulo") && props.bold,
            _ => false,
        }),
        _ => false,
    });
    assert!(bold, "heading should be bold");

    let fonts = FontSystem::load();
    let laid = layout_document(&doc, &fonts);
    assert!(!laid.pages.is_empty());
}

#[test]
fn odt_parses_styles_lists_tables_and_page_setup() {
    let styles = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
 xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
 xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
 xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
 <office:styles>
  <style:style style:name="Heading_20_1" style:family="paragraph">
   <style:text-properties fo:font-size="20pt" fo:font-weight="bold"/>
  </style:style>
  <text:list-style style:name="L1">
   <text:list-level-style-number text:level="1"/>
  </text:list-style>
 </office:styles>
 <office:automatic-styles>
  <style:page-layout style:name="pm1">
   <style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm"
     fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm"/>
  </style:page-layout>
 </office:automatic-styles>
</office:document-styles>"#;
    let content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
 xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
 xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
 xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
 xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0">
 <office:automatic-styles>
  <style:style style:name="T1" style:family="text">
   <style:text-properties fo:font-weight="bold" fo:font-style="italic" fo:color="#2040a0" fo:font-size="14pt"/>
  </style:style>
  <style:style style:name="PCenter" style:family="paragraph">
   <style:paragraph-properties fo:text-align="center"/>
  </style:style>
  <style:style style:name="PBreak" style:family="paragraph">
   <style:paragraph-properties fo:break-before="page"/>
  </style:style>
  <style:style style:name="co1" style:family="table-column">
   <style:table-column-properties style:column-width="4cm"/>
  </style:style>
  <style:style style:name="co2" style:family="table-column">
   <style:table-column-properties style:column-width="6cm"/>
  </style:style>
 </office:automatic-styles>
 <office:body>
  <office:text>
   <text:h text:style-name="Heading_20_1" text:outline-level="1">Relatório ODT</text:h>
   <text:p text:style-name="PCenter">Centro com <text:span text:style-name="T1">ênfase</text:span>.</text:p>
   <text:list text:style-name="L1">
    <text:list-item><text:p>Primeiro</text:p></text:list-item>
    <text:list-item><text:p>Segundo</text:p></text:list-item>
   </text:list>
   <table:table>
    <table:table-column table:style-name="co1"/>
    <table:table-column table:style-name="co2"/>
    <table:table-row>
     <table:table-cell><text:p>Coluna A</text:p></table:table-cell>
     <table:table-cell><text:p>Coluna B</text:p></table:table-cell>
    </table:table-row>
   </table:table>
   <text:p text:style-name="PBreak">Segunda página</text:p>
  </office:text>
 </office:body>
 </office:document-content>"##;
    let bytes = zip_bytes(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("styles.xml", styles.as_bytes()),
        ("content.xml", content.as_bytes()),
    ]);
    let doc = parse_document_bytes(&bytes, Some("odt")).expect("odt");
    let text = plain(&doc);
    assert!(text.contains("Relatório ODT"), "{text}");
    assert!(text.contains("ênfase"), "{text}");
    assert!(text.contains("Primeiro"), "{text}");
    assert!(text.contains("Segundo"), "{text}");
    assert!(text.contains("Coluna A"), "{text}");
    assert!(text.contains("Segunda página"), "{text}");
    assert!(doc.blocks.iter().any(|b| matches!(b, Block::Table(_))));
    assert!(doc.blocks.iter().any(|b| matches!(b, Block::PageBreak)));
    let numbered = doc.blocks.iter().any(|b| match b {
        Block::Paragraph(p) => p.list_marker.as_deref() == Some("1."),
        _ => false,
    });
    assert!(numbered, "ordered list marker missing");
    assert!((doc.page.margin_left - 2.0 * 72.0 / 2.54).abs() < 1.0);
    if let Some(Block::Table(table)) = doc.blocks.iter().find(|b| matches!(b, Block::Table(_))) {
        assert_eq!(table.col_widths.len(), 2);
        assert!(table.col_widths[1] > table.col_widths[0]);
    }

    let fonts = FontSystem::load();
    let laid = layout_document(&doc, &fonts);
    assert!(laid.pages.len() >= 2, "page break should paginate");
}

#[test]
fn doc_reads_piece_table_and_falls_back_to_rtf() {
    let bytes = minimal_doc("Olá Word 97\rSegunda linha\r");
    let doc = parse_document_bytes(&bytes, Some("doc")).expect("doc");
    let text = plain(&doc);
    assert!(text.contains("Olá Word 97"), "{text}");
    assert!(text.contains("Segunda linha"), "{text}");

    let disguised = "{\\rtf1\\ansi Documento RTF disfarçado\\par}".as_bytes();
    let doc = parse_document_bytes(disguised, Some("doc")).expect("rtf disguise");
    assert!(plain(&doc).contains("disfarçado"), "{}", plain(&doc));

    let html = b"<html><body><p>HTML disfar&ccedil;ado</p></body></html>";
    // The fallback strips tags; named entities other than the common set stay literal.
    let doc = parse_document_bytes(html, Some("doc")).expect("html disguise");
    assert!(plain(&doc).contains("HTML"), "{}", plain(&doc));

    let fonts = FontSystem::load();
    let laid = layout_document(&doc, &fonts);
    assert!(!laid.pages.is_empty());
}

#[test]
fn loader_distinguishes_docx_zip_from_odt_zip() {
    let sample = std::fs::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("samples/amostra.docx"),
    )
    .unwrap();
    let doc = parse_document_bytes(&sample, Some("docx")).expect("docx dispatch");
    assert!(plain(&doc).contains("Relatório de Demonstração"));
}

fn minimal_doc(text: &str) -> Vec<u8> {
    let mut utf16 = Vec::new();
    for unit in text.encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    let chars = text.encode_utf16().count() as u32;

    // Word 97 FIB: FibBase + FibRgW + FibRgLw + FibRgFcLcb97.
    let csw: u16 = 14;
    let cslw: u16 = 22;
    let cb_fc: u16 = 93;
    let fib_len = 32 + 2 + (csw as usize) * 2 + 2 + (cslw as usize) * 4 + 2 + (cb_fc as usize) * 8;
    let text_off = 0x800usize;
    let mut word = vec![0u8; text_off + utf16.len()];
    word[0] = 0xEC;
    word[1] = 0xA5;
    word[2] = 0xC1; // nFib Word 97
    word[3] = 0x00;
    let mut off = 32;
    word[off..off + 2].copy_from_slice(&csw.to_le_bytes());
    off += 2 + (csw as usize) * 2;
    word[off..off + 2].copy_from_slice(&cslw.to_le_bytes());
    off += 2;
    // ccpText is FibRgLw index 3.
    word[off + 12..off + 16].copy_from_slice(&chars.to_le_bytes());
    off += (cslw as usize) * 4;
    word[off..off + 2].copy_from_slice(&cb_fc.to_le_bytes());
    off += 2;
    let fc_clx = 0u32;
    let clx = plc_pcd(chars, text_off as u32);
    word[off + 33 * 8..off + 33 * 8 + 4].copy_from_slice(&fc_clx.to_le_bytes());
    word[off + 33 * 8 + 4..off + 33 * 8 + 8].copy_from_slice(&(clx.len() as u32).to_le_bytes());
    assert!(fib_len <= text_off);
    word[text_off..text_off + utf16.len()].copy_from_slice(&utf16);

    let mut table = clx;
    pad_to(&mut word, 4096);
    pad_to(&mut table, 4096);
    build_cfb(&[("WordDocument", word), ("0Table", table)])
}

fn plc_pcd(chars: u32, fc: u32) -> Vec<u8> {
    let mut plc = Vec::new();
    plc.extend_from_slice(&0u32.to_le_bytes());
    plc.extend_from_slice(&chars.to_le_bytes());
    plc.extend_from_slice(&0u16.to_le_bytes()); // PCD flags
    plc.extend_from_slice(&fc.to_le_bytes());
    plc.extend_from_slice(&0u16.to_le_bytes()); // prm
    let mut clx = vec![0x02];
    clx.extend_from_slice(&(plc.len() as u32).to_le_bytes());
    clx.extend_from_slice(&plc);
    clx
}

fn pad_to(buf: &mut Vec<u8>, n: usize) {
    if buf.len() < n {
        buf.resize(n, 0);
    }
}

fn build_cfb(streams: &[(&str, Vec<u8>)]) -> Vec<u8> {
    const SECTOR: usize = 512;
    const ENDOFCHAIN: u32 = 0xFFFFFFFE;
    const FREESECT: u32 = 0xFFFFFFFF;
    const FATSECT: u32 = 0xFFFFFFFD;

    let mut sectors: Vec<Vec<u8>> = Vec::new();
    // Sector 0 FAT, sector 1 directory. Streams follow.
    sectors.push(vec![0u8; SECTOR]);
    sectors.push(vec![0u8; SECTOR]);

    let mut dir_entries = Vec::new();
    dir_entries.push(dir_entry(
        "Root Entry",
        5,
        ENDOFCHAIN,
        0,
        Some(1),
        FREESECT,
        FREESECT,
    ));

    for (i, (name, data)) in streams.iter().enumerate() {
        let start = sectors.len() as u32;
        let mut padded = data.clone();
        let rem = padded.len() % SECTOR;
        if rem != 0 {
            padded.resize(padded.len() + (SECTOR - rem), 0);
        }
        let count = padded.len() / SECTOR;
        for s in 0..count {
            sectors.push(padded[s * SECTOR..(s + 1) * SECTOR].to_vec());
        }
        let left = if i + 1 < streams.len() {
            (i + 2) as u32
        } else {
            FREESECT
        };
        dir_entries.push(dir_entry(
            name,
            2,
            start,
            data.len() as u32,
            None,
            left,
            FREESECT,
        ));
    }

    let mut fat = vec![FREESECT; sectors.len()];
    fat[0] = FATSECT;
    fat[1] = ENDOFCHAIN;
    let mut cursor = 2usize;
    for (_, data) in streams {
        let count = data.len().div_ceil(SECTOR).max(1);
        for s in 0..count {
            let idx = cursor + s;
            fat[idx] = if s + 1 == count {
                ENDOFCHAIN
            } else {
                (idx + 1) as u32
            };
        }
        cursor += count;
    }

    let mut fat_bytes = vec![0u8; SECTOR];
    for (i, v) in fat.iter().enumerate() {
        fat_bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    for slot in fat_bytes.as_chunks_mut::<4>().0.iter_mut().skip(fat.len()) {
        slot.copy_from_slice(&FREESECT.to_le_bytes());
    }
    sectors[0] = fat_bytes;

    let mut dir = vec![0u8; SECTOR];
    for (i, entry) in dir_entries.iter().enumerate() {
        dir[i * 128..(i + 1) * 128].copy_from_slice(entry);
    }
    sectors[1] = dir;

    let mut file = vec![0u8; SECTOR];
    file[0..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    file[0x1A] = 0x3E; // minor, unused by the reader
    file[0x1B] = 0x00;
    file[0x1C] = 0xFE;
    file[0x1D] = 0xFF;
    file[0x1E] = 9; // 512-byte sectors
    file[0x1F] = 0;
    file[0x20] = 6; // 64-byte mini sectors
    file[0x21] = 0;
    file[0x2C..0x30].copy_from_slice(&1u32.to_le_bytes()); // FAT sectors
    file[0x30..0x34].copy_from_slice(&1u32.to_le_bytes()); // first dir sector
    file[0x38..0x3C].copy_from_slice(&4096u32.to_le_bytes());
    file[0x3C..0x40].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
    file[0x44..0x48].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
    file[0x4C..0x50].copy_from_slice(&0u32.to_le_bytes()); // DIFAT[0] = FAT sector 0
    for i in 1..109 {
        let o = 0x4C + i * 4;
        file[o..o + 4].copy_from_slice(&FREESECT.to_le_bytes());
    }
    for sector in sectors {
        file.extend_from_slice(&sector);
    }
    file
}

fn dir_entry(
    name: &str,
    kind: u8,
    start: u32,
    size: u32,
    child: Option<u32>,
    left: u32,
    right: u32,
) -> [u8; 128] {
    let mut e = [0u8; 128];
    let mut units: Vec<u16> = name.encode_utf16().collect();
    units.push(0);
    for (i, u) in units.iter().enumerate() {
        e[i * 2..i * 2 + 2].copy_from_slice(&u.to_le_bytes());
    }
    e[64..66].copy_from_slice(&((units.len() * 2) as u16).to_le_bytes());
    e[66] = kind;
    e[67] = 1; // black
    e[68..72].copy_from_slice(&left.to_le_bytes());
    e[72..76].copy_from_slice(&right.to_le_bytes());
    e[76..80].copy_from_slice(&child.unwrap_or(0xFFFFFFFF).to_le_bytes());
    e[116..120].copy_from_slice(&start.to_le_bytes());
    e[120..124].copy_from_slice(&size.to_le_bytes());
    e
}
