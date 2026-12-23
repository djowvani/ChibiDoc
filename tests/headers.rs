use std::io::{Cursor, Write};

use chibidoc::docx::parse_docx_bytes;
use chibidoc::fonts::{Face, FontSystem};
use chibidoc::layout::{layout_document, LaidItem};
use chibidoc::load::parse_document_bytes;
use chibidoc::model::{Block, FieldKind, Inline};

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

fn header_footer_docx() -> Vec<u8> {
    let document = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p><w:r><w:t>Corpo da primeira pagina</w:t></w:r></w:p>
    <w:p><w:r><w:br w:type="page"/></w:r></w:p>
    <w:p><w:r><w:t>Corpo da segunda pagina</w:t></w:r></w:p>
    <w:sectPr>
      <w:headerReference w:type="default" r:id="rIdH"/>
      <w:footerReference w:type="default" r:id="rIdF"/>
      <w:pgSz w:w="12240" w:h="15840"/>
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720"/>
    </w:sectPr>
  </w:body>
</w:document>"#;
    let header = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:r><w:t>Cabecalho ChibiDoc</w:t></w:r></w:p>
</w:hdr>"#;
    let footer = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p>
    <w:r><w:t>Pagina </w:t></w:r>
    <w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple>
    <w:r><w:t> de </w:t></w:r>
    <w:r><w:fldChar w:fldCharType="begin"/></w:r>
    <w:r><w:instrText xml:space="preserve"> NUMPAGES </w:instrText></w:r>
    <w:r><w:fldChar w:fldCharType="separate"/></w:r>
    <w:r><w:t>2</w:t></w:r>
    <w:r><w:fldChar w:fldCharType="end"/></w:r>
  </w:p>
</w:ftr>"#;
    let rels = br#"<?xml version="1.0"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdH" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
  <Relationship Id="rIdF" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
</Relationships>"#;
    zip_bytes(&[
        (
            "[Content_Types].xml",
            br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        ("word/document.xml", document),
        ("word/_rels/document.xml.rels", rels),
        ("word/header1.xml", header),
        ("word/footer1.xml", footer),
    ])
}

fn laid_text(laid: &chibidoc::layout::LaidDocument) -> String {
    let mut out = String::new();
    for page in &laid.pages {
        for item in &page.items {
            if let LaidItem::Text { text, .. } = item {
                out.push_str(text);
                out.push(' ');
            }
        }
        out.push('\n');
    }
    out
}

#[test]
fn docx_headers_footers_and_page_fields_are_laid_out() {
    let doc = parse_docx_bytes(&header_footer_docx()).expect("parse");
    assert!(
        doc.bands
            .header
            .iter()
            .any(|b| matches!(b, Block::Paragraph(p) if p.plain_text().contains("Cabecalho"))),
        "header missing: {:?}",
        doc.bands.header
    );
    let footer_has_fields = doc.bands.footer.iter().any(|b| match b {
        Block::Paragraph(p) => p.inlines.iter().any(|i| {
            matches!(
                i,
                Inline::Field {
                    kind: FieldKind::Page | FieldKind::NumPages,
                    ..
                }
            )
        }),
        _ => false,
    });
    assert!(footer_has_fields, "PAGE/NUMPAGES missing from footer");

    let fonts = FontSystem::load();
    let laid = layout_document(&doc, &fonts);
    assert!(
        laid.pages.len() >= 2,
        "expected two pages, got {}",
        laid.pages.len()
    );
    let text = laid_text(&laid);
    assert!(text.contains("Cabecalho"), "{text}");
    assert!(text.contains("Pagina"), "{text}");
    assert!(text.contains('1') && text.contains('2'), "{text}");

    let header_ys: Vec<f32> = laid.pages[0]
        .items
        .iter()
        .filter_map(|item| match item {
            LaidItem::Text { text, y, .. } if text.contains("Cabecalho") => Some(*y),
            _ => None,
        })
        .collect();
    assert!(!header_ys.is_empty());
    assert!(
        header_ys[0] < doc.page.margin_top,
        "header should sit in the top band, y={}",
        header_ys[0]
    );
}

#[test]
fn odt_master_page_headers_and_page_numbers() {
    let styles = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
 xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
 xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
 xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
 <office:master-styles>
  <style:master-page style:name="Standard" style:page-layout-name="pm1">
   <style:header>
    <text:p>Cabecalho ODT <text:page-number text:select-page="current">1</text:page-number></text:p>
   </style:header>
   <style:footer>
    <text:p>Rodape <text:page-count>1</text:page-count></text:p>
   </style:footer>
  </style:master-page>
 </office:master-styles>
 <office:automatic-styles>
  <style:page-layout style:name="pm1">
   <style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm"
     fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm"/>
  </style:page-layout>
 </office:automatic-styles>
</office:document-styles>"#;
    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
 xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
 <office:body><office:text>
  <text:p>Corpo ODT</text:p>
 </office:text></office:body>
</office:document-content>"#;
    let bytes = zip_bytes(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("styles.xml", styles.as_bytes()),
        ("content.xml", content.as_bytes()),
    ]);
    let doc = parse_document_bytes(&bytes, Some("odt")).expect("odt");
    assert!(
        !doc.bands.header.is_empty(),
        "ODT header was not parsed: {:?}",
        doc.bands
    );
    let fonts = FontSystem::load();
    let laid = layout_document(&doc, &fonts);
    let text = laid_text(&laid);
    assert!(text.contains("Cabecalho"), "{text}");
    assert!(text.contains("Rodape"), "{text}");
    assert!(text.contains("Corpo"), "{text}");
}

#[test]
fn metric_compatible_fonts_map_to_the_right_face() {
    let fonts = FontSystem::load();
    assert_eq!(fonts.face_for("Calibri", false, false), Face::Sans);
    assert_eq!(fonts.face_for("Carlito", true, false), Face::SansBold);
    assert_eq!(fonts.face_for("Segoe UI", false, true), Face::SansItalic);
    assert_eq!(fonts.face_for("Aptos", false, false), Face::Sans);
    assert_eq!(fonts.face_for("Cambria", false, false), Face::Serif);
    assert_eq!(fonts.face_for("Caladea", true, true), Face::SerifBoldItalic);
    assert_eq!(fonts.face_for("Times New Roman", false, false), Face::Serif);
    assert_eq!(fonts.face_for("Consolas", false, false), Face::Mono);
    assert_eq!(
        chibidoc::layout::fonts::font_class("Liberation Sans"),
        chibidoc::layout::fonts::FontClass::Sans
    );
}
