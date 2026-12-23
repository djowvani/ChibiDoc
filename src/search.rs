use crate::layout::{LaidDocument, LaidItem};

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn find_hits(laid: &LaidDocument, query: &str) -> Vec<SearchHit> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let needle = q.to_lowercase();
    let mut hits = Vec::new();

    for (pi, page) in laid.pages.iter().enumerate() {
        // Group text items by approximate baseline so a match can span runs.
        let mut lines: Vec<Vec<&LaidItem>> = Vec::new();
        for item in &page.items {
            if let LaidItem::Text { y, .. } = item {
                if let Some(line) = lines.last_mut() {
                    if let Some(LaidItem::Text { y: ly, .. }) = line.first() {
                        if (ly - y).abs() < 1.5 {
                            line.push(item);
                            continue;
                        }
                    }
                }
                lines.push(vec![item]);
            }
        }

        for line in lines {
            let mut texts = Vec::new();
            let mut spans = Vec::new();
            let mut cursor = 0usize;
            for item in &line {
                if let LaidItem::Text {
                    x,
                    y,
                    text,
                    size_pt,
                    width,
                    ..
                } = item
                {
                    let lower = text.to_lowercase();
                    let start = cursor;
                    cursor += lower.chars().count();
                    texts.push(lower);
                    spans.push((
                        start,
                        cursor,
                        *x,
                        *y,
                        *width,
                        *size_pt,
                        text.chars().count(),
                    ));
                }
            }
            let hay = texts.concat();
            let mut from = 0usize;
            while let Some(rel) = hay[from..].find(&needle) {
                let byte_pos = from + rel;
                let char_start = hay[..byte_pos].chars().count();
                let char_end = char_start + needle.chars().count();
                if let Some(hit) = hit_from_spans(pi, char_start, char_end, &spans) {
                    hits.push(hit);
                }
                from = byte_pos + needle.len().max(1);
                if from >= hay.len() {
                    break;
                }
            }
        }
    }
    hits
}

fn hit_from_spans(
    page: usize,
    start: usize,
    end: usize,
    spans: &[(usize, usize, f32, f32, f32, f32, usize)],
) -> Option<SearchHit> {
    let mut x0: Option<f32> = None;
    let mut x1: f32 = 0.0;
    let mut y: f32 = 0.0;
    let mut size: f32 = 11.0;
    for (s, e, x, baseline, width, size_pt, chars) in spans {
        if *e <= start || *s >= end {
            continue;
        }
        let local_start = start.saturating_sub(*s);
        let local_end = (end.min(*e)).saturating_sub(*s);
        let frac0 = if *chars == 0 {
            0.0
        } else {
            local_start as f32 / *chars as f32
        };
        let frac1 = if *chars == 0 {
            1.0
        } else {
            local_end as f32 / *chars as f32
        };
        let a = x + width * frac0;
        let b = x + width * frac1;
        x0 = Some(x0.map(|v| v.min(a)).unwrap_or(a));
        x1 = x1.max(b);
        y = *baseline;
        size = *size_pt;
    }
    let x = x0?;
    Some(SearchHit {
        page,
        x,
        y: y - size,
        w: (x1 - x).max(4.0),
        h: size * 1.35,
    })
}
