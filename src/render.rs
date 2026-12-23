use std::collections::HashMap;

use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::fonts::FontSystem;
use crate::layout::{LaidDocument, LaidItem, LaidPage};
use crate::model::{Document, Rgb};
use crate::search::SearchHit;

pub const PAGE_GAP_PT: f32 = 18.0;
pub const VIEW_PAD_PT: f32 = 24.0;

pub fn render_page(
    laid: &LaidDocument,
    page_index: usize,
    doc: &Document,
    fonts: &FontSystem,
    scale: f32,
    hits: &[SearchHit],
    active_hit: Option<usize>,
) -> Option<Pixmap> {
    let page = laid.pages.get(page_index)?;
    let w = (laid.page.width_pt * scale).ceil().max(1.0) as u32;
    let h = (laid.page.height_pt * scale).ceil().max(1.0) as u32;
    let mut pixmap = Pixmap::new(w, h)?;
    pixmap.fill(Color::WHITE);

    // Search highlights first so text stays readable.
    for (i, hit) in hits.iter().enumerate() {
        if hit.page != page_index {
            continue;
        }
        let color = if Some(i) == active_hit {
            Rgb {
                r: 255,
                g: 176,
                b: 46,
            }
        } else {
            Rgb {
                r: 255,
                g: 230,
                b: 120,
            }
        };
        fill_rect(
            &mut pixmap,
            hit.x * scale,
            hit.y * scale,
            hit.w * scale,
            hit.h * scale,
            color,
        );
    }

    let decoded = decode_images(doc);
    draw_page_items(&mut pixmap, page, fonts, scale, &decoded);
    Some(pixmap)
}

fn decode_images(doc: &Document) -> HashMap<String, image::RgbaImage> {
    let mut map = HashMap::new();
    for (id, img) in &doc.images {
        if let Ok(decoded) = image::load_from_memory(&img.bytes) {
            map.insert(id.clone(), decoded.to_rgba8());
        }
    }
    map
}

fn draw_page_items(
    pixmap: &mut Pixmap,
    page: &LaidPage,
    fonts: &FontSystem,
    scale: f32,
    images: &HashMap<String, image::RgbaImage>,
) {
    for item in &page.items {
        match item {
            LaidItem::FillRect { x, y, w, h, color } => {
                fill_rect(pixmap, x * scale, y * scale, w * scale, h * scale, *color);
            }
            LaidItem::StrokeRect {
                x,
                y,
                w,
                h,
                width,
                color,
            } => {
                stroke_rect(
                    pixmap,
                    x * scale,
                    y * scale,
                    w * scale,
                    h * scale,
                    (width * scale).max(1.0),
                    *color,
                );
            }
            LaidItem::Line {
                x1,
                y1,
                x2,
                y2,
                width,
                color,
            } => {
                stroke_line(
                    pixmap,
                    x1 * scale,
                    y1 * scale,
                    x2 * scale,
                    y2 * scale,
                    (width * scale).max(1.0),
                    *color,
                );
            }
            LaidItem::Text {
                x,
                y,
                text,
                face,
                size_pt,
                color,
                underline,
                strike,
                width,
                ..
            } => {
                draw_text(
                    pixmap,
                    fonts,
                    *face,
                    text,
                    x * scale,
                    y * scale,
                    size_pt * scale,
                    *color,
                );
                if *underline {
                    let uy = y * scale + 1.2 * scale;
                    stroke_line(
                        pixmap,
                        x * scale,
                        uy,
                        (x + width) * scale,
                        uy,
                        (scale * 0.7).max(1.0),
                        *color,
                    );
                }
                if *strike {
                    let sy = y * scale - size_pt * scale * 0.3;
                    stroke_line(
                        pixmap,
                        x * scale,
                        sy,
                        (x + width) * scale,
                        sy,
                        (scale * 0.7).max(1.0),
                        *color,
                    );
                }
            }
            LaidItem::Image {
                x,
                y,
                w,
                h,
                rel_id,
            } => {
                if let Some(img) = images.get(rel_id) {
                    blit_image(
                        pixmap,
                        img,
                        x * scale,
                        y * scale,
                        w * scale,
                        h * scale,
                    );
                } else {
                    fill_rect(
                        pixmap,
                        x * scale,
                        y * scale,
                        w * scale,
                        h * scale,
                        Rgb {
                            r: 235,
                            g: 235,
                            b: 235,
                        },
                    );
                    stroke_rect(
                        pixmap,
                        x * scale,
                        y * scale,
                        w * scale,
                        h * scale,
                        1.0,
                        Rgb {
                            r: 160,
                            g: 160,
                            b: 160,
                        },
                    );
                }
            }
        }
    }
}

fn draw_text(
    pixmap: &mut Pixmap,
    fonts: &FontSystem,
    face: crate::fonts::Face,
    text: &str,
    mut x: f32,
    baseline: f32,
    size_px: f32,
    color: Rgb,
) {
    let font = fonts.get(face);
    let mut prev: Option<char> = None;
    for ch in text.chars() {
        if let Some(p) = prev {
            x += font.horizontal_kern(p, ch, size_px).unwrap_or(0.0);
        }
        let (metrics, bitmap) = font.rasterize(ch, size_px);
        let gx = (x + metrics.xmin as f32).round() as i32;
        let gy = (baseline - metrics.ymin as f32 - metrics.height as f32).round() as i32;
        blit_glyph(pixmap, &bitmap, metrics.width, metrics.height, gx, gy, color);
        x += metrics.advance_width;
        prev = Some(ch);
    }
}

fn blit_glyph(
    pixmap: &mut Pixmap,
    bitmap: &[u8],
    gw: usize,
    gh: usize,
    dx: i32,
    dy: i32,
    color: Rgb,
) {
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let stride = pixmap.width();
    let data = pixmap.data_mut();
    for row in 0..gh {
        let py = dy + row as i32;
        if py < 0 || py >= ph {
            continue;
        }
        for col in 0..gw {
            let px = dx + col as i32;
            if px < 0 || px >= pw {
                continue;
            }
            let cover = bitmap[row * gw + col] as u32;
            if cover == 0 {
                continue;
            }
            let i = ((py as u32 * stride + px as u32) * 4) as usize;
            let inv = 255 - cover;
            data[i] = ((color.r as u32 * cover + data[i] as u32 * inv) / 255) as u8;
            data[i + 1] = ((color.g as u32 * cover + data[i + 1] as u32 * inv) / 255) as u8;
            data[i + 2] = ((color.b as u32 * cover + data[i + 2] as u32 * inv) / 255) as u8;
            data[i + 3] = 255;
        }
    }
}

fn blit_image(pixmap: &mut Pixmap, img: &image::RgbaImage, x: f32, y: f32, w: f32, h: f32) {
    let dw = w.max(1.0) as u32;
    let dh = h.max(1.0) as u32;
    let resized = image::imageops::resize(img, dw, dh, image::imageops::FilterType::Triangle);
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let stride = pixmap.width();
    let dx = x.round() as i32;
    let dy = y.round() as i32;
    let data = pixmap.data_mut();
    for row in 0..dh {
        let py = dy + row as i32;
        if py < 0 || py >= ph {
            continue;
        }
        for col in 0..dw {
            let px = dx + col as i32;
            if px < 0 || px >= pw {
                continue;
            }
            let p = resized.get_pixel(col, row).0;
            let a = p[3] as u32;
            if a == 0 {
                continue;
            }
            let i = ((py as u32 * stride + px as u32) * 4) as usize;
            let inv = 255 - a;
            data[i] = ((p[0] as u32 * a + data[i] as u32 * inv) / 255) as u8;
            data[i + 1] = ((p[1] as u32 * a + data[i + 1] as u32 * inv) / 255) as u8;
            data[i + 2] = ((p[2] as u32 * a + data[i + 2] as u32 * inv) / 255) as u8;
            data[i + 3] = 255;
        }
    }
}

fn fill_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Rgb) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, 255);
    paint.anti_alias = false;
    if let Some(rect) = Rect::from_xywh(x, y, w, h) {
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

fn stroke_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, width: f32, color: Rgb) {
    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x + w, y);
    pb.line_to(x + w, y + h);
    pb.line_to(x, y + h);
    pb.close();
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, 255);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn stroke_line(
    pixmap: &mut Pixmap,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    width: f32,
    color: Rgb,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, 255);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

pub fn hit_test_hyperlink(page: &LaidPage, x: f32, y: f32) -> Option<String> {
    for item in page.items.iter().rev() {
        if let LaidItem::Text {
            x: tx,
            y: baseline,
            size_pt,
            width,
            hyperlink: Some(url),
            ..
        } = item
        {
            let top = baseline - size_pt;
            let bottom = baseline + size_pt * 0.3;
            if x >= *tx && x <= *tx + *width && y >= top && y <= bottom {
                return Some(url.clone());
            }
        }
    }
    None
}

/// Compose a Sumatra-like viewer frame for screenshots and the live window.
pub struct FrameParams<'a> {
    pub width: u32,
    pub height: u32,
    pub title: &'a str,
    pub page_label: &'a str,
    pub zoom_label: &'a str,
    pub search_query: Option<&'a str>,
    pub empty_message: Option<&'a str>,
    pub scroll_y: f32,
    pub zoom: f32,
    pub dpi: f32,
}

pub fn render_viewer_frame(
    laid: Option<&LaidDocument>,
    doc: Option<&Document>,
    fonts: &FontSystem,
    hits: &[SearchHit],
    active_hit: Option<usize>,
    params: &FrameParams<'_>,
    page_cache: &mut HashMap<(usize, u32), Pixmap>,
) -> Pixmap {
    let mut frame = Pixmap::new(params.width.max(1), params.height.max(1)).unwrap();
    frame.fill(Color::from_rgba8(82, 86, 89, 255));

    let toolbar_h = (36.0 * params.dpi).round() as u32;
    draw_toolbar(&mut frame, fonts, params, toolbar_h);

    if let Some(msg) = params.empty_message {
        draw_centered_message(&mut frame, fonts, msg, toolbar_h, params.dpi);
        return frame;
    }

    let (Some(laid), Some(doc)) = (laid, doc) else {
        draw_centered_message(
            &mut frame,
            fonts,
            "Arraste um arquivo .docx para cá ou pressione Ctrl+O",
            toolbar_h,
            params.dpi,
        );
        return frame;
    };

    let scale = params.zoom * params.dpi * (96.0 / 72.0);
    let page_w = laid.page.width_pt * scale;
    let page_h = laid.page.height_pt * scale;
    let gap = PAGE_GAP_PT * scale;
    let view_top = toolbar_h as f32;
    let view_h = params.height as f32 - view_top;

    let mut y = view_top + VIEW_PAD_PT * scale - params.scroll_y;
    for (i, _) in laid.pages.iter().enumerate() {
        let page_bottom = y + page_h;
        if page_bottom >= view_top - 40.0 && y <= view_top + view_h + 40.0 {
            let key = (i, (scale * 100.0).round() as u32);
            if !page_cache.contains_key(&key) {
                if let Some(px) = render_page(laid, i, doc, fonts, scale, hits, active_hit) {
                    page_cache.insert(key, px);
                }
            }
            if let Some(px) = page_cache.get(&key) {
                let x = ((params.width as f32 - page_w) / 2.0).max(8.0);
                // shadow
                fill_rect(
                    &mut frame,
                    x + 3.0 * params.dpi,
                    y + 4.0 * params.dpi,
                    page_w,
                    page_h,
                    Rgb {
                        r: 40,
                        g: 42,
                        b: 44,
                    },
                );
                blit_pixmap(&mut frame, px, x.round() as i32, y.round() as i32);
            }
        }
        y += page_h + gap;
    }

    frame
}

fn draw_toolbar(frame: &mut Pixmap, fonts: &FontSystem, params: &FrameParams<'_>, toolbar_h: u32) {
    fill_rect(
        frame,
        0.0,
        0.0,
        params.width as f32,
        toolbar_h as f32,
        Rgb {
            r: 245,
            g: 246,
            b: 247,
        },
    );
    fill_rect(
        frame,
        0.0,
        toolbar_h as f32 - 1.0,
        params.width as f32,
        1.0,
        Rgb {
            r: 210,
            g: 212,
            b: 214,
        },
    );

    let dpi = params.dpi;
    let size = 13.0 * dpi;
    let baseline = toolbar_h as f32 * 0.68;
    let ink = Rgb {
        r: 40,
        g: 42,
        b: 45,
    };
    draw_text(
        frame,
        fonts,
        crate::fonts::Face::Sans,
        "Abrir",
        12.0 * dpi,
        baseline,
        size,
        ink,
    );
    draw_text(
        frame,
        fonts,
        crate::fonts::Face::Sans,
        params.title,
        64.0 * dpi,
        baseline,
        size,
        Rgb {
            r: 70,
            g: 74,
            b: 78,
        },
    );

    let right = params.width as f32 - 12.0 * dpi;
    let zoom = format!("{}   {}   −  +   Ajustar", params.page_label, params.zoom_label);
    let zw = fonts.measure(crate::fonts::Face::Sans, &zoom, size);
    draw_text(
        frame,
        fonts,
        crate::fonts::Face::Sans,
        &zoom,
        (right - zw).max(200.0 * dpi),
        baseline,
        size,
        ink,
    );

    if let Some(q) = params.search_query {
        let label = format!("Busca: {q}");
        draw_text(
            frame,
            fonts,
            crate::fonts::Face::Sans,
            &label,
            64.0 * dpi,
            baseline,
            size,
            Rgb {
                r: 20,
                g: 90,
                b: 160,
            },
        );
    }
}

fn draw_centered_message(
    frame: &mut Pixmap,
    fonts: &FontSystem,
    msg: &str,
    toolbar_h: u32,
    dpi: f32,
) {
    let size = 16.0 * dpi;
    let w = fonts.measure(crate::fonts::Face::Sans, msg, size);
    let x = ((frame.width() as f32 - w) / 2.0).max(16.0);
    let y = toolbar_h as f32 + (frame.height() as f32 - toolbar_h as f32) / 2.0;
    draw_text(
        frame,
        fonts,
        crate::fonts::Face::Sans,
        msg,
        x,
        y,
        size,
        Rgb {
            r: 230,
            g: 232,
            b: 234,
        },
    );
}

pub fn blit_pixmap(dst: &mut Pixmap, src: &Pixmap, dx: i32, dy: i32) {
    let dw = dst.width() as i32;
    let dh = dst.height() as i32;
    let sw = src.width() as i32;
    let sh = src.height() as i32;
    let src_data = src.data();
    let dst_w = dst.width();
    let data = dst.data_mut();
    for y in 0..sh {
        let ty = dy + y;
        if ty < 0 || ty >= dh {
            continue;
        }
        for x in 0..sw {
            let tx = dx + x;
            if tx < 0 || tx >= dw {
                continue;
            }
            let si = ((y * sw + x) * 4) as usize;
            let di = ((ty as u32 * dst_w + tx as u32) * 4) as usize;
            data[di] = src_data[si];
            data[di + 1] = src_data[si + 1];
            data[di + 2] = src_data[si + 2];
            data[di + 3] = 255;
        }
    }
}

pub fn content_height(laid: &LaidDocument, zoom: f32, dpi: f32) -> f32 {
    let scale = zoom * dpi * (96.0 / 72.0);
    let page_h = laid.page.height_pt * scale;
    let gap = PAGE_GAP_PT * scale;
    let n = laid.pages.len() as f32;
    VIEW_PAD_PT * scale * 2.0 + n * page_h + (n - 1.0).max(0.0) * gap
}

pub fn page_at_scroll(laid: &LaidDocument, scroll_y: f32, zoom: f32, dpi: f32) -> usize {
    let scale = zoom * dpi * (96.0 / 72.0);
    let page_h = laid.page.height_pt * scale;
    let gap = PAGE_GAP_PT * scale;
    let stride = page_h + gap;
    if stride <= 0.0 {
        return 0;
    }
    let y = (scroll_y - VIEW_PAD_PT * scale).max(0.0);
    ((y / stride).floor() as usize).min(laid.pages.len().saturating_sub(1))
}

#[allow(dead_code)]
fn _keep_fill_rule() {
    let _ = FillRule::Winding;
}
