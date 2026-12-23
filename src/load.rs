//! Unified document loader. Dispatches by magic bytes, then by extension.

use std::fs;
use std::path::Path;

use crate::docx::{parse_docx_bytes, DocError};
use crate::model::Document;

pub const SUPPORTED_EXTENSIONS: &[&str] = &["docx", "odt", "rtf", "md", "markdown", "doc"];

pub fn is_supported_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            SUPPORTED_EXTENSIONS
                .iter()
                .any(|s| e.eq_ignore_ascii_case(s))
        })
        .unwrap_or(false)
}

pub fn parse_document_path(path: impl AsRef<Path>) -> Result<Document, DocError> {
    let path = path.as_ref();
    let bytes = fs::read(path)?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    parse_document_bytes(&bytes, ext.as_deref())
}

pub fn parse_document_bytes(bytes: &[u8], ext: Option<&str>) -> Result<Document, DocError> {
    if bytes.is_empty() {
        return Err(DocError::Message("O arquivo está vazio.".into()));
    }

    if bytes.starts_with(b"PK") {
        return parse_zip_document(bytes, ext);
    }
    if looks_like_rtf(bytes) {
        return crate::rtf::parse_rtf_bytes(bytes);
    }
    if bytes.len() >= 8 && bytes[..8] == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
        return crate::doc::parse_doc_bytes(bytes);
    }
    if looks_like_html(bytes) {
        return Ok(crate::doc::parse_html_fallback(bytes));
    }
    if is_markdown_ext(ext) || looks_like_text(bytes) {
        return crate::markdown::parse_markdown_bytes(bytes);
    }

    Err(DocError::Message(
        "Formato não suportado. Use .docx, .odt, .rtf, .md ou .doc.".into(),
    ))
}

fn parse_zip_document(bytes: &[u8], ext: Option<&str>) -> Result<Document, DocError> {
    let mut zip = crate::zipsafe::SafeZip::from_bytes(bytes)?;
    let mut has_docx = false;
    let mut has_odt = false;
    for i in 0..zip.len() {
        if let Ok(name) = zip.entry_name(i) {
            let name = name.to_ascii_lowercase();
            if name == "word/document.xml" {
                has_docx = true;
            }
            if name == "content.xml" || name == "mimetype" {
                has_odt = true;
            }
        }
    }
    if has_docx && !matches!(ext, Some("odt")) {
        return parse_docx_bytes(bytes);
    }
    if has_odt || matches!(ext, Some("odt")) {
        return crate::odt::parse_odt_bytes(bytes);
    }
    if has_docx {
        return parse_docx_bytes(bytes);
    }
    Err(DocError::Message(
        "O ZIP não parece ser um .docx nem um .odt.".into(),
    ))
}

pub fn looks_like_rtf(bytes: &[u8]) -> bool {
    let trimmed = skip_bom_ws(bytes);
    trimmed.starts_with(b"{\\rtf")
}

pub fn looks_like_html(bytes: &[u8]) -> bool {
    let trimmed = skip_bom_ws(bytes);
    let head = String::from_utf8_lossy(&trimmed[..trimmed.len().min(256)]).to_ascii_lowercase();
    head.starts_with("<!doctype html")
        || head.starts_with("<html")
        || head.starts_with("<head")
        || head.contains("<html")
}

fn looks_like_text(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(4096)];
    if sample.contains(&0) {
        return false;
    }
    std::str::from_utf8(sample).is_ok()
        || sample.iter().filter(|b| **b < 0x09).count() < sample.len() / 20
}

fn is_markdown_ext(ext: Option<&str>) -> bool {
    matches!(ext, Some("md") | Some("markdown") | Some("mdown"))
}

fn skip_bom_ws(bytes: &[u8]) -> &[u8] {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    &bytes[i..]
}
