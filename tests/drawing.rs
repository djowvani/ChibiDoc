use std::io::{Cursor, Write};

use image::{ImageBuffer, Rgb};
use minidocviewer::docx::parse_docx_bytes;
use minidocviewer::fonts::FontSystem;
use minidocviewer::layout::{layout_document, LaidItem};
use minidocviewer::model::{Block, Inline};
use minidocviewer::render::render_page;

fn png_bytes(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let img: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(width, height, Rgb(color));
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn docx_with_images(body: &str, images: &[(&str, &[u8])]) -> Vec<u8> {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
            xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
            xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">
  <w:body>
    {body}
    <w:sectPr>
      <w:pgSz w:w="12240" w:h="15840"/>
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>
    </w:sectPr>
  </w:body>
</w:document>"#
    );

    let mut rels = String::from(
        r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for (i, (name, _)) in images.iter().enumerate() {
        rels.push_str(&format!(
            r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{}"/>"#,
            i + 1,
            name
        ));
    }
    rels.push_str("</Relationships>");

    let mut buf = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("[Content_Types].xml", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
        )
        .unwrap();
        zip.start_file("_rels/.rels", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        )
        .unwrap();
        zip.start_file("word/document.xml", opts).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        zip.start_file("word/_rels/document.xml.rels", opts).unwrap();
        zip.write_all(rels.as_bytes()).unwrap();
        for (name, bytes) in images {
            zip.start_file(format!("word/media/{name}"), opts).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }
    buf
}

fn drawing(rel: &str, cx: i64, cy: i64, behind: bool) -> String {
    let behind = if behind { "1" } else { "0" };
    format!(
        r#"<w:p><w:r><w:drawing><wp:anchor allowOverlap="1" behindDoc="{behind}" distB="0" distT="0" distL="0" distR="0" hidden="0" layoutInCell="1" locked="0" relativeHeight="0" simplePos="0"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent b="0" l="0" r="0" t="0"/><wp:wrapNone/><wp:docPr id="1" name="pic.png"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="0" name="pic.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rel}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"/></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>"#
    )
}

fn image_inlines(doc: &minidocviewer::model::Document) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for block in &doc.blocks {
        if let Block::Paragraph(p) = block {
            for inline in &p.inlines {
                if let Inline::Image {
                    width_pt,
                    height_pt,
                    ..
                } = inline
                {
                    out.push((*width_pt, *height_pt));
                }
            }
        }
    }
    out
}

#[test]
fn hairline_drawing_is_not_inflated_into_a_black_bar() {
    // Matches the Google Docs export: 5436870 x 1270 EMU is about 428.1 x 0.1 pt.
    let black = png_bytes(128, 1, [0, 0, 0]);
    let body = format!(
        "<w:p><w:r><w:t>Profile</w:t></w:r></w:p>{}<w:p><w:r><w:t>Summary</w:t></w:r></w:p>",
        drawing("rId1", 5_436_870, 1_270, true)
    );
    let bytes = docx_with_images(&body, &[("hairline.png", &black)]);
    let doc = parse_docx_bytes(&bytes).expect("parse");
    assert!(
        image_inlines(&doc).is_empty(),
        "a 0.1 pt drawing must not become a laid-out image: {:?}",
        image_inlines(&doc)
    );

    let fonts = FontSystem::load();
    let laid = layout_document(&doc, &fonts);
    let page = render_page(&laid, 0, &doc, &fonts, 96.0 / 72.0, &[], None).expect("render");
    let mut thick_rows = 0;
    for y in 0..page.height() {
        let mut run = 0u32;
        let mut best = 0u32;
        for x in 0..page.width() {
            let p = page.pixel(x, y).unwrap();
            if p.red() < 8 && p.green() < 8 && p.blue() < 8 {
                run += 1;
                best = best.max(run);
            } else {
                run = 0;
            }
        }
        if best > 200 {
            thick_rows += 1;
        }
    }
    assert_eq!(thick_rows, 0, "hairline drawing painted a wide black bar");
}

#[test]
fn explicit_drawing_extent_is_kept() {
    // 72 pt x 36 pt, even though the bitmap is square.
    let red = png_bytes(32, 32, [220, 20, 20]);
    let body = drawing("rId1", 914_400, 457_200, false);
    let bytes = docx_with_images(&body, &[("square.png", &red)]);
    let doc = parse_docx_bytes(&bytes).expect("parse");
    let sizes = image_inlines(&doc);
    assert_eq!(sizes.len(), 1);
    assert!((sizes[0].0 - 72.0).abs() < 0.05, "width {}", sizes[0].0);
    assert!((sizes[0].1 - 36.0).abs() < 0.05, "height {}", sizes[0].1);

    let fonts = FontSystem::load();
    let laid = layout_document(&doc, &fonts);
    let mut found = None;
    for page in &laid.pages {
        for item in &page.items {
            if let LaidItem::Image { w, h, .. } = item {
                found = Some((*w, *h));
            }
        }
    }
    let (w, h) = found.expect("image laid out");
    assert!((w - 72.0).abs() < 0.05, "laid width {w}");
    assert!((h - 36.0).abs() < 0.05, "laid height {h}");

    let page = render_page(&laid, 0, &doc, &fonts, 96.0 / 72.0, &[], None).expect("render");
    let mut min_x = page.width();
    let mut max_x = 0;
    let mut min_y = page.height();
    let mut max_y = 0;
    for y in 0..page.height() {
        for x in 0..page.width() {
            let p = page.pixel(x, y).unwrap();
            if p.red() > 180 && p.green() < 60 && p.blue() < 60 {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    let drawn_w = max_x.saturating_sub(min_x) + 1;
    let drawn_h = max_y.saturating_sub(min_y) + 1;
    assert!(
        (drawn_w as i32 - 96).abs() <= 2,
        "drawn width {drawn_w}, expected about 96 px"
    );
    assert!(
        (drawn_h as i32 - 48).abs() <= 2,
        "drawn height {drawn_h}, expected about 48 px"
    );
}

#[test]
fn two_point_drawing_is_not_clamped_to_eight_points() {
    let black = png_bytes(64, 4, [0, 0, 0]);
    // 40 pt x 2 pt
    let body = drawing("rId1", 508_000, 25_400, false);
    let bytes = docx_with_images(&body, &[("thin.png", &black)]);
    let doc = parse_docx_bytes(&bytes).expect("parse");
    let sizes = image_inlines(&doc);
    assert_eq!(sizes.len(), 1);
    assert!((sizes[0].1 - 2.0).abs() < 0.05, "height {}", sizes[0].1);
}
