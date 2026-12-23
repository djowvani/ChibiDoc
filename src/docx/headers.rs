//! Header and footer parts referenced from `w:sectPr`.

use std::collections::HashMap;
use std::io::{Read, Seek};

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::docx::body::BodyParser;
use crate::docx::styles::{Numbering, StyleSheet};
use crate::docx::xml::{attr, local_name, parse_rels, Rel};
use crate::docx::DocError;
use crate::model::*;
use crate::zipsafe::SafeZip;

pub(super) fn load_bands<R: Read + Seek>(
    zip: &mut SafeZip<R>,
    rels: &HashMap<String, Rel>,
    document_xml: &str,
    settings_xml: &str,
    styles: &StyleSheet,
    numbering: &Numbering,
    images: &mut HashMap<String, EmbeddedImage>,
) -> Result<PageBands, DocError> {
    let refs = parse_section_refs(document_xml)?;
    let mut bands = PageBands {
        title_page: refs.title_page,
        even_and_odd: settings_xml.contains("evenAndOddHeaders"),
        ..PageBands::default()
    };

    bands.header = load_part(zip, rels, refs.header.as_deref(), styles, numbering, images)?;
    bands.footer = load_part(zip, rels, refs.footer.as_deref(), styles, numbering, images)?;
    bands.header_first = load_part(
        zip,
        rels,
        refs.header_first.as_deref(),
        styles,
        numbering,
        images,
    )?;
    bands.footer_first = load_part(
        zip,
        rels,
        refs.footer_first.as_deref(),
        styles,
        numbering,
        images,
    )?;
    bands.header_even = load_part(
        zip,
        rels,
        refs.header_even.as_deref(),
        styles,
        numbering,
        images,
    )?;
    bands.footer_even = load_part(
        zip,
        rels,
        refs.footer_even.as_deref(),
        styles,
        numbering,
        images,
    )?;
    Ok(bands)
}

struct SectionRefs {
    header: Option<String>,
    footer: Option<String>,
    header_first: Option<String>,
    footer_first: Option<String>,
    header_even: Option<String>,
    footer_even: Option<String>,
    title_page: bool,
}

fn parse_section_refs(xml: &str) -> Result<SectionRefs, DocError> {
    let mut refs = SectionRefs {
        header: None,
        footer: None,
        header_first: None,
        footer_first: None,
        header_even: None,
        footer_even: None,
        title_page: false,
    };
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event()? {
            Event::Start(e) | Event::Empty(e) => {
                let name = local_name(e.name().as_ref()).to_vec();
                match name.as_slice() {
                    b"headerReference" | b"footerReference" => {
                        let kind = attr(&e, b"type").unwrap_or_else(|| "default".into());
                        let id = attr(&e, b"id");
                        let slot = match (name.as_slice(), kind.as_str()) {
                            (b"headerReference", "first") => &mut refs.header_first,
                            (b"headerReference", "even") => &mut refs.header_even,
                            (b"headerReference", _) => &mut refs.header,
                            (b"footerReference", "first") => &mut refs.footer_first,
                            (b"footerReference", "even") => &mut refs.footer_even,
                            _ => &mut refs.footer,
                        };
                        if slot.is_none() {
                            *slot = id;
                        }
                    }
                    b"titlePg" => refs.title_page = true,
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(refs)
}

fn load_part<R: Read + Seek>(
    zip: &mut SafeZip<R>,
    rels: &HashMap<String, Rel>,
    rel_id: Option<&str>,
    styles: &StyleSheet,
    numbering: &Numbering,
    images: &mut HashMap<String, EmbeddedImage>,
) -> Result<Vec<Block>, DocError> {
    let Some(rel_id) = rel_id else {
        return Ok(Vec::new());
    };
    let Some(rel) = rels.get(rel_id) else {
        return Ok(Vec::new());
    };
    let target = resolve_word_target(&rel.target);
    let Some(xml) = zip.read_text_exact(&target)? else {
        return Ok(Vec::new());
    };
    let rels_name = part_rels_path(&target);
    let part_rels = match zip.read_text_exact(&rels_name)? {
        Some(xml) => parse_rels(&xml)?,
        None => HashMap::new(),
    };
    let prefix = target.replace(['/', '.'], "_");
    for (id, part_rel) in &part_rels {
        if part_rel.rel_type.contains("/image") {
            let image_target = resolve_part_target(&target, &part_rel.target);
            if let Some(data) = zip.read_exact(&image_target)? {
                images.insert(
                    format!("{prefix}-{id}"),
                    EmbeddedImage {
                        bytes: data,
                        content_type: part_rel.target.clone(),
                    },
                );
            }
        }
    }
    let mut parser = BodyParser::new(styles.clone(), numbering.clone(), part_rels);
    parser.parse(&xml)?;
    let mut blocks = parser.blocks;
    rewrite_image_ids(&mut blocks, &prefix);
    Ok(blocks)
}

fn resolve_part_target(part: &str, target: &str) -> String {
    if target.starts_with('/') {
        return target.trim_start_matches('/').to_string();
    }
    let dir = part.rsplit_once('/').map(|(d, _)| d).unwrap_or("word");
    let mut stack: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for piece in target.split('/') {
        if piece == ".." {
            stack.pop();
        } else if piece != "." && !piece.is_empty() {
            stack.push(piece);
        }
    }
    stack.join("/")
}

fn rewrite_image_ids(blocks: &mut [Block], prefix: &str) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => {
                for inline in &mut p.inlines {
                    if let Inline::Image { rel_id, .. } = inline {
                        *rel_id = format!("{prefix}-{rel_id}");
                    }
                }
            }
            Block::Table(t) => {
                for row in &mut t.rows {
                    for cell in &mut row.cells {
                        rewrite_image_ids(&mut cell.blocks, prefix);
                    }
                }
            }
            Block::PageBreak => {}
        }
    }
}

fn resolve_word_target(target: &str) -> String {
    let t = target.trim_start_matches('/');
    if t.starts_with("word/") {
        t.to_string()
    } else {
        format!("word/{t}")
    }
}

fn part_rels_path(part: &str) -> String {
    let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
    if dir.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{dir}/_rels/{file}.rels")
    }
}
