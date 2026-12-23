use std::io::{Cursor, Write};

use chibidoc::load::parse_document_bytes;
use chibidoc::zipsafe::{SafeZip, MAX_ENTRIES};

fn zip_bytes(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }
    buf
}

#[test]
fn zip_with_too_many_entries_is_rejected() {
    let mut files = Vec::new();
    for i in 0..=MAX_ENTRIES {
        files.push((format!("part{i}.xml"), b"<x/>".to_vec()));
    }
    let refs: Vec<(&str, Vec<u8>)> = files.iter().map(|(n, d)| (n.as_str(), d.clone())).collect();
    let bytes = zip_bytes(&refs);
    match SafeZip::from_bytes(&bytes) {
        Ok(_) => panic!("too many entries should be rejected"),
        Err(err) => {
            let msg = err.to_string();
            assert!(msg.contains("entradas demais"), "{msg}");
        }
    }
}

#[test]
fn zip_bomb_ratio_is_rejected() {
    let payload = vec![0u8; 256 * 1024];
    let bytes = zip_bytes(&[("word/document.xml", payload)]);
    let mut zip = SafeZip::from_bytes(&bytes).expect("open");
    let err = zip
        .read_exact("word/document.xml")
        .expect_err("bomb should fail");
    let msg = err.to_string();
    assert!(msg.contains("bomba ZIP"), "{msg}");
}

#[test]
fn deeply_nested_rtf_is_rejected() {
    let mut rtf = String::from("{\\rtf1");
    for _ in 0..300 {
        rtf.push('{');
    }
    rtf.push('x');
    for _ in 0..300 {
        rtf.push('}');
    }
    rtf.push('}');
    let err = parse_document_bytes(rtf.as_bytes(), Some("rtf")).expect_err("nested rtf");
    let msg = err.to_string();
    assert!(msg.contains("aninhado"), "{msg}");
}

#[test]
fn oversized_markdown_is_rejected() {
    let huge = vec![b'a'; 16 * 1024 * 1024 + 8];
    let err = parse_document_bytes(&huge, Some("md")).expect_err("huge markdown");
    let msg = err.to_string();
    assert!(msg.contains("grande demais"), "{msg}");
}

#[test]
fn truncated_docx_does_not_panic() {
    let err = parse_document_bytes(b"PK\x03\x04truncated", Some("docx"));
    assert!(err.is_err());
}

#[test]
fn deeply_nested_docx_xml_is_rejected() {
    let mut xml = String::from(
        r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
    );
    for _ in 0..300 {
        xml.push_str("<w:p>");
    }
    xml.push_str("<w:r><w:t>x</w:t></w:r>");
    for _ in 0..300 {
        xml.push_str("</w:p>");
    }
    xml.push_str("</w:body></w:document>");
    let bytes = zip_bytes(&[
        (
            "[Content_Types].xml",
            br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_vec(),
        ),
        ("word/document.xml", xml.into_bytes()),
    ]);
    let err = parse_document_bytes(&bytes, Some("docx")).expect_err("deep xml");
    let msg = err.to_string();
    assert!(msg.contains("profundo") || msg.contains("grande"), "{msg}");
}
