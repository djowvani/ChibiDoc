use std::io::Write;

use minidocviewer::docx::parse_docx_bytes;
use minidocviewer::fonts::FontSystem;
use minidocviewer::layout::{layout_document, LaidItem};
use minidocviewer::model::{Block, Inline};
use minidocviewer::render::render_page;

fn docx_with(body: &str) -> Vec<u8> {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:v="urn:schemas-microsoft-com:vml"
            xmlns:o="urn:schemas-microsoft-com:office:office">
  <w:body>
    {body}
    <w:sectPr>
      <w:pgSz w:w="12240" w:h="15840"/>
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>
    </w:sectPr>
  </w:body>
</w:document>"#
    );
    let mut buf = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("[Content_Types].xml", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
        )
        .unwrap();
        zip.start_file("_rels/.rels", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        )
        .unwrap();
        zip.start_file("word/document.xml", opts).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    buf
}

fn render(body: &str) -> tiny_skia::Pixmap {
    let doc = parse_docx_bytes(&docx_with(body)).expect("parse");
    let fonts = FontSystem::load();
    let laid = layout_document(&doc, &fonts);
    render_page(&laid, 0, &doc, &fonts, 96.0 / 72.0, &[], None).expect("render")
}

fn widest_black_run(page: &tiny_skia::Pixmap) -> (u32, u32) {
    let mut best_w = 0;
    let mut best_h = 0;
    let w = page.width();
    let h = page.height();
    let data = page.data();
    let mut y = 0;
    while y < h {
        let mut run = 0u32;
        let mut max_run = 0u32;
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let black = data[i] < 8 && data[i + 1] < 8 && data[i + 2] < 8;
            if black {
                run += 1;
                max_run = max_run.max(run);
            } else {
                run = 0;
            }
        }
        if max_run > 200 {
            let mut thickness = 1;
            let mut yy = y + 1;
            while yy < h {
                let mut row_run = 0u32;
                let mut row_max = 0u32;
                for x in 0..w {
                    let i = ((yy * w + x) * 4) as usize;
                    let black = data[i] < 8 && data[i + 1] < 8 && data[i + 2] < 8;
                    if black {
                        row_run += 1;
                        row_max = row_max.max(row_run);
                    } else {
                        row_run = 0;
                    }
                }
                if row_max > 200 {
                    thickness += 1;
                    yy += 1;
                } else {
                    break;
                }
            }
            if max_run > best_w {
                best_w = max_run;
                best_h = thickness;
            }
            y = yy;
        } else {
            y += 1;
        }
    }
    (best_w, best_h)
}

fn dark_line_thickness(page: &tiny_skia::Pixmap) -> u32 {
    let w = page.width();
    let h = page.height();
    let data = page.data();
    let mut best = 0;
    let mut y = 0;
    while y < h {
        let mut dark = 0;
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if data[i] < 180 && data[i + 1] < 180 && data[i + 2] < 180 {
                dark += 1;
            }
        }
        if dark > 200 {
            let mut thickness = 1;
            let mut yy = y + 1;
            while yy < h {
                let mut row = 0;
                for x in 0..w {
                    let i = ((yy * w + x) * 4) as usize;
                    if data[i] < 180 && data[i + 1] < 180 && data[i + 2] < 180 {
                        row += 1;
                    }
                }
                if row > 200 {
                    thickness += 1;
                    yy += 1;
                } else {
                    break;
                }
            }
            best = best.max(thickness);
            y = yy;
        } else {
            y += 1;
        }
    }
    best
}

#[test]
fn nil_paragraph_shading_does_not_paint_black_bar() {
    let page = render(
        r#"
        <w:p><w:r><w:t>Profile: linkedin.com/in/seu-linkedin</w:t></w:r></w:p>
        <w:p>
          <w:pPr><w:shd w:val="nil" w:color="auto" w:fill="000000"/></w:pPr>
        </w:p>
        <w:p><w:r><w:t>Summary of Qualification</w:t></w:r></w:p>
        "#,
    );
    let (w, h) = widest_black_run(&page);
    assert!(
        w < 200,
        "nil shading painted a black bar {w}x{h}"
    );
}

#[test]
fn clear_black_paragraph_shading_still_paints() {
    let page = render(
        r#"
        <w:p>
          <w:pPr><w:shd w:val="clear" w:fill="000000"/></w:pPr>
          <w:r><w:rPr><w:color w:val="FFFFFF"/></w:rPr><w:t>Highlighted</w:t></w:r></w:p>
        "#,
    );
    let (w, h) = widest_black_run(&page);
    assert!(w > 200, "real black shading should paint, got {w}x{h}");
    assert!(h >= 8, "real shading should be a band, got height {h}");
}

#[test]
fn auto_fill_and_white_fill_do_not_paint_black() {
    for shd in [
        r#"<w:shd w:val="clear" w:fill="auto"/>"#,
        r#"<w:shd w:val="clear" w:color="000000" w:fill="auto"/>"#,
        r#"<w:shd w:val="nil" w:fill="FFFFFF"/>"#,
        r#"<w:shd w:val="clear" w:fill="FFFFFF"/>"#,
    ] {
        let page = render(&format!(
            r#"<w:p><w:pPr>{shd}</w:pPr><w:r><w:t>Texto</w:t></w:r></w:p>"#
        ));
        let (w, h) = widest_black_run(&page);
        assert!(w < 200, "{shd} painted a black bar {w}x{h}");
    }
}

#[test]
fn nil_cell_and_run_shading_do_not_paint_black() {
    let cell = render(
        r#"
        <w:tbl>
          <w:tblPr><w:tblW w:w="5000" w:type="pct"/>
            <w:tblBorders>
              <w:top w:val="nil"/><w:left w:val="nil"/><w:bottom w:val="nil"/><w:right w:val="nil"/>
              <w:insideH w:val="nil"/><w:insideV w:val="nil"/>
            </w:tblBorders>
          </w:tblPr>
          <w:tr><w:tc>
            <w:tcPr><w:shd w:val="nil" w:fill="000000"/></w:tcPr>
            <w:p><w:r><w:t>Celula</w:t></w:r></w:p>
          </w:tc></w:tr>
        </w:tbl>
        "#,
    );
    let (w, h) = widest_black_run(&cell);
    assert!(w < 200, "nil cell shading painted a black bar {w}x{h}");

    let run = render(
        r#"
        <w:p><w:r>
          <w:rPr><w:shd w:val="nil" w:fill="000000"/></w:rPr>
          <w:t xml:space="preserve">                    </w:t>
        </w:r></w:p>
        "#,
    );
    let (w, h) = widest_black_run(&run);
    assert!(w < 200, "nil run shading painted a black bar {w}x{h}");
}

#[test]
fn paragraph_border_nil_and_white_are_not_drawn() {
    for border in [
        r#"<w:bottom w:val="nil" w:sz="48" w:color="000000"/>"#,
        r#"<w:bottom w:val="none" w:sz="48" w:color="000000"/>"#,
        r#"<w:bottom w:val="single" w:sz="48" w:color="FFFFFF"/>"#,
        r#"<w:bottom w:val="single" w:sz="48" w:color="000000" w:themeColor="background1"/>"#,
    ] {
        let page = render(&format!(
            r#"<w:p><w:pPr><w:pBdr>{border}</w:pBdr></w:pPr><w:r><w:t>Profile</w:t></w:r></w:p>
               <w:p><w:r><w:t>Summary of Qualification</w:t></w:r></w:p>"#
        ));
        let (w, h) = widest_black_run(&page);
        assert!(w < 200, "{border} painted a black bar {w}x{h}");
    }
}

#[test]
fn paragraph_border_sz_is_eighths_of_a_point() {
    let doc = parse_docx_bytes(&docx_with(
        r#"<w:p><w:pPr><w:pBdr>
             <w:bottom w:val="single" w:sz="6" w:color="000000"/>
           </w:pBdr></w:pPr><w:r><w:t>Profile</w:t></w:r></w:p>"#,
    ))
    .unwrap();
    let border = match &doc.blocks[0] {
        Block::Paragraph(p) => p.props.borders.bottom.expect("bottom border"),
        _ => panic!("paragraph"),
    };
    assert!(
        (border.width_pt - 0.75).abs() < 0.01,
        "sz=6 must be 0.75 pt, got {}",
        border.width_pt
    );

    let hairline = render(
        r#"<w:p><w:pPr><w:pBdr>
             <w:bottom w:val="single" w:sz="6" w:color="000000"/>
           </w:pBdr></w:pPr><w:r><w:t>Profile</w:t></w:r></w:p>"#,
    );
    let thin = dark_line_thickness(&hairline);
    assert!(thin > 0 && thin <= 3, "sz=6 should be a hairline, got {thin}px");

    let thick = render(
        r#"<w:p><w:pPr><w:pBdr>
             <w:bottom w:val="single" w:sz="48" w:color="000000"/>
           </w:pBdr></w:pPr><w:r><w:t>Profile</w:t></w:r></w:p>"#,
    );
    let thick_px = dark_line_thickness(&thick);
    // sz=48 is 6 pt, about 8 px at 96 dpi. Treating sz as points would be ~64 px.
    assert!(
        (6..=12).contains(&thick_px),
        "sz=48 should be about 6 pt, got {thick_px}px"
    );
}

#[test]
fn vml_horizontal_rule_is_a_thin_line() {
    let doc = parse_docx_bytes(&docx_with(
        r##"<w:p><w:r><w:pict>
             <v:rect style="width:0;height:1.5pt" o:hr="t" o:hrstd="t" fillcolor="#000000" stroked="f"/>
           </w:pict></w:r></w:p>"##,
    ))
    .unwrap();
    let rule = match &doc.blocks[0] {
        Block::Paragraph(p) => p.inlines.iter().find_map(|i| match i {
            Inline::Rule { height_pt, color, .. } => Some((*height_pt, *color)),
            _ => None,
        }),
        _ => None,
    };
    let (height, color) = rule.expect("horizontal rule");
    assert!((height - 1.5).abs() < 0.01, "rule height {height}");
    assert_eq!(color, minidocviewer::model::Rgb::BLACK);

    let page = render(
        r##"<w:p><w:r><w:pict>
             <v:rect style="width:0;height:1.5pt" o:hr="t" fillcolor="#000000" stroked="f"/>
           </w:pict></w:r></w:p>"##,
    );
    let thickness = dark_line_thickness(&page);
    assert!(
        thickness > 0 && thickness <= 4,
        "VML rule should stay thin, got {thickness}px"
    );
}

#[test]
fn black_vml_rect_without_image_is_not_a_page_bar() {
    let page = render(
        r##"<w:p><w:r><w:pict>
             <v:rect style="width:400pt;height:12pt" fillcolor="#000000" stroked="f"/>
           </w:pict></w:r></w:p>
           <w:p><w:r><w:t>Summary of Qualification</w:t></w:r></w:p>"##,
    );
    let (w, h) = widest_black_run(&page);
    assert!(w < 200, "non-rule VML rect painted a black bar {w}x{h}");
}

#[test]
fn laid_nil_shading_emits_no_fill() {
    let doc = parse_docx_bytes(&docx_with(
        r#"<w:p><w:pPr><w:shd w:val="nil" w:fill="000000"/></w:pPr><w:r><w:t>Oi</w:t></w:r></w:p>"#,
    ))
    .unwrap();
    match &doc.blocks[0] {
        Block::Paragraph(p) => assert!(p.props.shading.is_none()),
        _ => panic!("paragraph"),
    }
    let fonts = FontSystem::load();
    let laid = layout_document(&doc, &fonts);
    let fills = laid.pages[0]
        .items
        .iter()
        .filter(|item| matches!(item, LaidItem::FillRect { color, .. } if color.r < 8 && color.g < 8 && color.b < 8))
        .count();
    assert_eq!(fills, 0);
}
