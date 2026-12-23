use std::path::PathBuf;

use minidocviewer::docx::parse_docx_path;
use minidocviewer::fonts::FontSystem;
use minidocviewer::layout::layout_document;
use minidocviewer::model::Block;
use minidocviewer::render::render_page;
use minidocviewer::search::find_hits;

fn sample_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("samples/amostra.docx")
}

#[test]
fn parses_sample_docx_features() {
    let doc = parse_docx_path(sample_path()).expect("parse sample");
    let text = doc.plain_text();

    assert!(text.contains("Relatório de Demonstração"), "{text}");
    assert!(text.contains("coração"), "Portuguese accents missing: {text}");
    assert!(text.contains("São Paulo"));
    assert!(text.contains("negrito"));
    assert!(text.contains("Portal do Governo Brasileiro"));
    assert!(text.contains("Abrir o arquivo"));
    assert!(text.contains("Escolher o arquivo"));
    assert!(text.contains("Recursos suportados"));
    assert!(text.contains("Segunda página"));

    assert!(
        (doc.page.width_pt - 595.3).abs() < 2.0,
        "expected A4 width, got {}",
        doc.page.width_pt
    );
    assert!(doc.images.contains_key("rId4"), "embedded image missing");

    let has_table = doc.blocks.iter().any(|b| matches!(b, Block::Table(_)));
    assert!(has_table, "table missing");

    let has_page_break = doc.blocks.iter().any(|b| matches!(b, Block::PageBreak));
    assert!(has_page_break, "explicit page break missing");

    let heading = doc.blocks.iter().find_map(|b| match b {
        Block::Paragraph(p) if p.plain_text().contains("Relatório") => Some(p),
        _ => None,
    });
    let heading = heading.expect("heading paragraph");
    let run = heading.inlines.iter().find_map(|i| match i {
        minidocviewer::model::Inline::Text { props, .. } => Some(props),
        _ => None,
    });
    let run = run.expect("heading run");
    assert!(run.bold, "heading should be bold");
    assert!(run.size_pt >= 16.0, "heading size {}", run.size_pt);

    let table = doc.blocks.iter().find_map(|b| match b {
        Block::Table(t) => Some(t),
        _ => None,
    });
    let table = table.unwrap();
    assert!(table.rows.len() >= 4);
    assert_eq!(table.rows[0].cells[0].grid_span, 3);
    assert!(table.col_widths.len() >= 3);
}

#[test]
fn layout_paginates_sample() {
    let doc = parse_docx_path(sample_path()).expect("parse sample");
    let fonts = FontSystem::load();
    let laid = layout_document(&doc, &fonts);
    assert!(
        laid.pages.len() >= 2,
        "expected multiple pages, got {}",
        laid.pages.len()
    );
    assert!(!laid.pages[0].items.is_empty());

    let hits = find_hits(&laid, "coração");
    assert!(!hits.is_empty(), "search should find coração");

    let page = render_page(&laid, 0, &doc, &fonts, 96.0 / 72.0, &hits, Some(0))
        .expect("render first page");
    assert!(page.width() > 700);
    assert!(page.height() > 1000);
}

#[test]
fn rejects_non_docx() {
    let err = minidocviewer::parse_docx_bytes(b"not a zip").unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("docx") || msg.contains("ZIP") || msg.contains("arquivo"));
}

#[test]
fn unknown_xml_does_not_crash() {
    // Minimal package with an unknown wrapper around a paragraph.
    let xml_doc = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:sdt>
      <w:sdtContent>
        <w:p><w:r><w:t>Texto dentro de sdt com ção</w:t></w:r></w:p>
      </w:sdtContent>
    </w:sdt>
    <w:customUnknown><w:p><w:r><w:t>Ainda legível</w:t></w:r></w:p></w:customUnknown>
    <w:sectPr>
      <w:pgSz w:w="11906" w:h="16838"/>
    </w:sectPr>
  </w:body>
</w:document>"#;

    let mut buf = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        use std::io::Write;
        zip.start_file("word/document.xml", opts).unwrap();
        zip.write_all(xml_doc.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    let doc = minidocviewer::parse_docx_bytes(&buf).expect("lenient parse");
    let text = doc.plain_text();
    assert!(text.contains("ção"), "{text}");
    assert!(text.contains("Ainda legível"), "{text}");
}
