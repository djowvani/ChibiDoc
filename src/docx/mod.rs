//! Native `.docx` parser.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::model::*;
use crate::zipsafe::SafeZip;

mod body;
mod drawing;
mod headers;
mod styles;
pub(crate) mod xml;

#[derive(Debug)]
pub enum DocError {
    Io(std::io::Error),
    Message(String),
}

impl std::fmt::Display for DocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Message(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for DocError {}

impl From<std::io::Error> for DocError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<zip::result::ZipError> for DocError {
    fn from(value: zip::result::ZipError) -> Self {
        Self::Message(format!("ZIP: {value}"))
    }
}

impl From<quick_xml::Error> for DocError {
    fn from(value: quick_xml::Error) -> Self {
        Self::Message(format!("XML: {value}"))
    }
}

pub fn parse_docx_path(path: impl AsRef<Path>) -> Result<Document, DocError> {
    let bytes = fs::read(path)?;
    parse_docx_bytes(&bytes)
}

pub fn parse_docx_bytes(bytes: &[u8]) -> Result<Document, DocError> {
    if bytes.len() < 4 || &bytes[0..2] != b"PK" {
        return Err(DocError::Message(
            "O arquivo não parece ser um .docx (ZIP/OOXML).".into(),
        ));
    }

    let mut zip = SafeZip::from_bytes(bytes)?;
    let document_xml = zip
        .read_text_exact("word/document.xml")?
        .ok_or_else(|| DocError::Message("word/document.xml não encontrado.".into()))?;
    if document_xml.len() > 32 * 1024 * 1024 {
        return Err(DocError::Message(
            "O XML do documento é grande demais.".into(),
        ));
    }

    let styles_xml = zip.read_text_exact("word/styles.xml")?.unwrap_or_default();
    let numbering_xml = zip
        .read_text_exact("word/numbering.xml")?
        .unwrap_or_default();
    let rels_xml = zip
        .read_text_exact("word/_rels/document.xml.rels")?
        .unwrap_or_default();
    let settings_xml = zip
        .read_text_exact("word/settings.xml")?
        .unwrap_or_default();

    let styles = styles::parse_styles(&styles_xml)?;
    let numbering = styles::parse_numbering(&numbering_xml)?;
    let rels = xml::parse_rels(&rels_xml)?;

    let mut images = HashMap::new();
    for (id, rel) in &rels {
        if rel.rel_type.contains("/image") {
            let target = resolve_word_target(&rel.target);
            if let Some(data) = zip.read_exact(&target)? {
                images.insert(
                    id.clone(),
                    EmbeddedImage {
                        bytes: data,
                        content_type: rel.target.clone(),
                    },
                );
            }
        }
    }

    let mut parser = body::BodyParser::new(styles.clone(), numbering.clone(), rels.clone());
    parser.parse(&document_xml)?;
    let bands = headers::load_bands(
        &mut zip,
        &rels,
        &document_xml,
        &settings_xml,
        &styles,
        &numbering,
        &mut images,
    )?;
    Ok(Document {
        page: parser.page,
        blocks: parser.blocks,
        images,
        bands,
    })
}

fn resolve_word_target(target: &str) -> String {
    let t = target.trim_start_matches('/');
    if t.starts_with("word/") {
        t.to_string()
    } else {
        format!("word/{t}")
    }
}
