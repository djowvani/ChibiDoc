//! Small Markdown reader that emits the shared paginated document model.

use crate::docx::DocError;
use crate::model::*;

const MAX_MD_BYTES: usize = 16 * 1024 * 1024;

pub fn parse_markdown_bytes(bytes: &[u8]) -> Result<Document, DocError> {
    if bytes.len() > MAX_MD_BYTES {
        return Err(DocError::Message(
            "O arquivo Markdown é grande demais.".into(),
        ));
    }
    let text = decode_text(bytes);
    Ok(parse_markdown(&text))
}

fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn parse_markdown(text: &str) -> Document {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fence = &trimmed[..3];
            i += 1;
            let mut code = Vec::new();
            while i < lines.len() && !lines[i].trim_start().starts_with(fence) {
                code.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            blocks.push(code_block(&code.join("\n")));
            continue;
        }
        if is_hr(trimmed) {
            blocks.push(Block::Paragraph(Paragraph {
                props: ParaProps {
                    space_before: 6.0,
                    space_after: 6.0,
                    ..ParaProps::with_defaults()
                },
                inlines: vec![Inline::Rule {
                    color: Rgb {
                        r: 160,
                        g: 166,
                        b: 174,
                    },
                    height_pt: 0.8,
                    width_pt: None,
                    width_frac: None,
                    align: Align::Left,
                }],
                list_marker: None,
                list_marker_props: None,
            }));
            i += 1;
            continue;
        }
        if let Some((level, title)) = heading(trimmed) {
            blocks.push(heading_block(level, title));
            i += 1;
            continue;
        }
        if trimmed.starts_with('>') {
            let mut quote = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                let t = lines[i].trim_start().trim_start_matches('>').trim_start();
                quote.push(t.to_string());
                i += 1;
            }
            blocks.push(quote_block(&quote.join(" ")));
            continue;
        }
        if let Some((ordered, marker, _)) = list_item(trimmed) {
            let mut n = marker;
            while i < lines.len() {
                let Some((ord, _, body)) = list_item(lines[i].trim()) else {
                    break;
                };
                if ord != ordered {
                    break;
                }
                let label = if ordered {
                    let s = format!("{n}.");
                    n += 1;
                    s
                } else {
                    "•".into()
                };
                blocks.push(list_block(&label, body));
                i += 1;
            }
            continue;
        }
        if is_table_start(&lines, i) {
            let (table, next) = parse_table(&lines, i);
            blocks.push(Block::Table(table));
            i = next;
            continue;
        }

        let mut para = vec![trimmed.to_string()];
        i += 1;
        while i < lines.len() {
            let t = lines[i].trim();
            if t.is_empty()
                || heading(t).is_some()
                || is_hr(t)
                || t.starts_with("```")
                || t.starts_with('>')
                || list_item(t).is_some()
                || is_table_start(&lines, i)
            {
                break;
            }
            para.push(t.to_string());
            i += 1;
        }
        blocks.push(paragraph_block(&para.join(" ")));
    }

    Document {
        page: PageSetup::default(),
        blocks,
        images: Default::default(),
        bands: Default::default(),
    }
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&level) && line.as_bytes().get(level) == Some(&b' ') {
        Some((level, line[level + 1..].trim()))
    } else {
        None
    }
}

fn is_hr(line: &str) -> bool {
    let s: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    s.len() >= 3
        && (s.chars().all(|c| c == '-')
            || s.chars().all(|c| c == '*')
            || s.chars().all(|c| c == '_'))
}

fn list_item(line: &str) -> Option<(bool, usize, &str)> {
    let bytes = line.as_bytes();
    if bytes.len() >= 2 && matches!(bytes[0], b'-' | b'*' | b'+') && bytes[1] == b' ' {
        return Some((false, 0, line[2..].trim()));
    }
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0
        && line.as_bytes().get(digits) == Some(&b'.')
        && line.as_bytes().get(digits + 1) == Some(&b' ')
    {
        let n = line[..digits].parse().unwrap_or(1);
        return Some((true, n, line[digits + 2..].trim()));
    }
    None
}

fn is_table_start(lines: &[&str], i: usize) -> bool {
    if i + 1 >= lines.len() || !lines[i].contains('|') {
        return false;
    }
    let sep = lines[i + 1].trim();
    sep.contains('|')
        && sep.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
        && sep.contains('-')
}

fn parse_table(lines: &[&str], start: usize) -> (Table, usize) {
    let mut rows_raw = vec![split_row(lines[start])];
    let mut i = start + 2;
    while i < lines.len() && lines[i].contains('|') && !lines[i].trim().is_empty() {
        rows_raw.push(split_row(lines[i]));
        i += 1;
    }
    let cols = rows_raw.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let width = 451.3 / cols as f32;
    let border = Border {
        width_pt: 0.6,
        color: Rgb {
            r: 180,
            g: 186,
            b: 194,
        },
    };
    let mut rows = Vec::new();
    for (ri, raw) in rows_raw.iter().enumerate() {
        let mut cells = Vec::new();
        for c in 0..cols {
            let text = raw.get(c).map(|s| s.as_str()).unwrap_or("");
            let props = RunProps {
                bold: ri == 0,
                ..RunProps::default()
            };
            cells.push(TableCell {
                blocks: vec![Block::Paragraph(Paragraph {
                    props: ParaProps {
                        space_after: 2.0,
                        ..ParaProps::with_defaults()
                    },
                    inlines: parse_inlines(text, props),
                    list_marker: None,
                    list_marker_props: None,
                })],
                grid_span: 1,
                v_merge: VMerge::None,
                shading: if ri == 0 {
                    Some(Rgb {
                        r: 241,
                        g: 244,
                        b: 248,
                    })
                } else {
                    None
                },
                borders: Borders {
                    top: Some(border),
                    right: Some(border),
                    bottom: Some(border),
                    left: Some(border),
                    inside_h: None,
                    inside_v: None,
                },
                width_pt: Some(width),
            });
        }
        rows.push(TableRow {
            cells,
            height_pt: None,
        });
    }
    (
        Table {
            col_widths: vec![width; cols],
            rows,
            borders: Borders {
                top: Some(border),
                right: Some(border),
                bottom: Some(border),
                left: Some(border),
                inside_h: Some(border),
                inside_v: Some(border),
            },
            cell_margin: 4.0,
        },
        i,
    )
}

fn split_row(line: &str) -> Vec<String> {
    let mut s = line.trim();
    if s.starts_with('|') {
        s = &s[1..];
    }
    if s.ends_with('|') {
        s = &s[..s.len() - 1];
    }
    s.split('|').map(|c| c.trim().to_string()).collect()
}

fn heading_block(level: usize, text: &str) -> Block {
    let size = match level {
        1 => 22.0,
        2 => 18.0,
        3 => 15.0,
        4 => 13.0,
        _ => 12.0,
    };
    let props = RunProps {
        bold: true,
        size_pt: size,
        ..RunProps::default()
    };
    Block::Paragraph(Paragraph {
        props: ParaProps {
            space_before: if level <= 2 { 12.0 } else { 8.0 },
            space_after: 6.0,
            ..ParaProps::with_defaults()
        },
        inlines: parse_inlines(text, props),
        list_marker: None,
        list_marker_props: None,
    })
}

fn paragraph_block(text: &str) -> Block {
    Block::Paragraph(Paragraph {
        props: ParaProps::with_defaults(),
        inlines: parse_inlines(text, RunProps::default()),
        list_marker: None,
        list_marker_props: None,
    })
}

fn list_block(marker: &str, text: &str) -> Block {
    let marker_props = RunProps::default();
    Block::Paragraph(Paragraph {
        props: ParaProps {
            indent_left: 18.0,
            space_after: 3.0,
            ..ParaProps::with_defaults()
        },
        inlines: parse_inlines(text, RunProps::default()),
        list_marker: Some(marker.to_string()),
        list_marker_props: Some(marker_props),
    })
}

fn quote_block(text: &str) -> Block {
    let props = RunProps {
        italic: true,
        color: Rgb {
            r: 70,
            g: 78,
            b: 88,
        },
        ..RunProps::default()
    };
    Block::Paragraph(Paragraph {
        props: ParaProps {
            indent_left: 16.0,
            space_before: 4.0,
            space_after: 6.0,
            borders: ParaBorders {
                left: Some(Border {
                    width_pt: 2.0,
                    color: Rgb {
                        r: 120,
                        g: 150,
                        b: 190,
                    },
                }),
                ..ParaBorders::default()
            },
            ..ParaProps::with_defaults()
        },
        inlines: parse_inlines(text, props),
        list_marker: None,
        list_marker_props: None,
    })
}

fn code_block(text: &str) -> Block {
    let props = RunProps {
        font: "Consolas".into(),
        size_pt: 10.0,
        ..RunProps::default()
    };
    let mut inlines = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            inlines.push(Inline::Break);
        }
        inlines.push(Inline::Text {
            text: line.to_string(),
            props: props.clone(),
        });
    }
    if inlines.is_empty() {
        inlines.push(Inline::Text {
            text: String::new(),
            props,
        });
    }
    Block::Paragraph(Paragraph {
        props: ParaProps {
            space_before: 6.0,
            space_after: 8.0,
            shading: Some(Rgb {
                r: 244,
                g: 246,
                b: 248,
            }),
            ..ParaProps::with_defaults()
        },
        inlines,
        list_marker: None,
        list_marker_props: None,
    })
}

pub fn parse_inlines(text: &str, base: RunProps) -> Vec<Inline> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut buf = String::new();
    let mut props = base.clone();

    let flush = |buf: &mut String, props: &RunProps, out: &mut Vec<Inline>| {
        if !buf.is_empty() {
            out.push(Inline::Text {
                text: std::mem::take(buf),
                props: props.clone(),
            });
        }
    };

    while i < chars.len() {
        if chars[i] == '`' {
            flush(&mut buf, &props, &mut out);
            i += 1;
            let mut code = String::new();
            while i < chars.len() && chars[i] != '`' {
                code.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                i += 1;
            }
            let mut cp = base.clone();
            cp.font = "Consolas".into();
            cp.size_pt = (base.size_pt - 0.5).max(9.0);
            out.push(Inline::Text {
                text: code,
                props: cp,
            });
            continue;
        }
        if chars[i] == '[' {
            if let Some((label, url, next)) = link_at(&chars, i) {
                flush(&mut buf, &props, &mut out);
                let mut lp = props.clone();
                lp.hyperlink = Some(url);
                lp.color = Rgb {
                    r: 30,
                    g: 90,
                    b: 180,
                };
                lp.underline = true;
                out.push(Inline::Text {
                    text: label,
                    props: lp,
                });
                i = next;
                continue;
            }
        }
        if i + 1 < chars.len()
            && ((chars[i] == '*' && chars[i + 1] == '*')
                || (chars[i] == '_' && chars[i + 1] == '_'))
        {
            flush(&mut buf, &props, &mut out);
            props.bold = !props.bold;
            i += 2;
            continue;
        }
        if chars[i] == '*' || chars[i] == '_' {
            flush(&mut buf, &props, &mut out);
            props.italic = !props.italic;
            i += 1;
            continue;
        }
        buf.push(chars[i]);
        i += 1;
    }
    flush(&mut buf, &props, &mut out);
    if out.is_empty() {
        out.push(Inline::Text {
            text: String::new(),
            props: base,
        });
    }
    out
}

fn link_at(chars: &[char], start: usize) -> Option<(String, String, usize)> {
    let mut i = start + 1;
    let mut label = String::new();
    while i < chars.len() && chars[i] != ']' {
        label.push(chars[i]);
        i += 1;
    }
    if i + 1 >= chars.len() || chars[i] != ']' || chars[i + 1] != '(' {
        return None;
    }
    i += 2;
    let mut url = String::new();
    while i < chars.len() && chars[i] != ')' {
        url.push(chars[i]);
        i += 1;
    }
    if i >= chars.len() {
        return None;
    }
    Some((label, url, i + 1))
}
