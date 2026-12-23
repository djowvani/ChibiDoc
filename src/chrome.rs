//! Floating frosted-glass viewer chrome: toolbar, search pill, and empty state.

use std::sync::OnceLock;

use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::fonts::{Face, FontSystem};
use crate::render::draw_text;

pub const CANVAS: (u8, u8, u8) = (22, 26, 32);

const MASCOT_PNG: &[u8] = include_bytes!("../assets/icon-256.png");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeHit {
    Open,
    Search,
    ZoomOut,
    ZoomIn,
    Fit,
    SearchPrev,
    SearchNext,
    SearchClose,
    EmptyOpen,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x <= self.x + self.w && y <= self.y + self.h
    }

    fn inset(self, d: f32) -> Self {
        Self {
            x: self.x + d,
            y: self.y + d,
            w: (self.w - d * 2.0).max(0.0),
            h: (self.h - d * 2.0).max(0.0),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ChromeLayout {
    pub toolbar: Rect,
    pub open: Rect,
    pub filename_x: f32,
    pub filename_max_w: f32,
    pub page: Rect,
    pub zoom_group: Rect,
    pub zoom_out: Rect,
    pub zoom_label: Rect,
    pub zoom_in: Rect,
    pub fit: Rect,
    pub search_btn: Rect,
    pub search_bar: Option<Rect>,
    pub search_field: Rect,
    pub search_count: Rect,
    pub search_prev: Rect,
    pub search_next: Rect,
    pub search_close: Rect,
    pub empty_card: Rect,
    pub empty_open: Rect,
    pub content_top: f32,
}

pub struct ChromeView<'a> {
    pub width: u32,
    pub height: u32,
    pub dpi: f32,
    pub title: &'a str,
    pub page_label: &'a str,
    pub zoom_label: &'a str,
    pub search_query: Option<&'a str>,
    pub search_hits: usize,
    pub search_active: usize,
    pub empty: bool,
    pub empty_message: Option<&'a str>,
    pub hover: Option<ChromeHit>,
    pub pressed: Option<ChromeHit>,
}

pub fn chrome_layout(view: &ChromeView<'_>, fonts: &FontSystem) -> ChromeLayout {
    let dpi = view.dpi.max(0.5);
    let width = view.width as f32;
    let height = view.height as f32;
    let margin = 12.0 * dpi;
    let bar_h = 46.0 * dpi;
    let toolbar = Rect {
        x: margin,
        y: 10.0 * dpi,
        w: (width - margin * 2.0).max(120.0),
        h: bar_h,
    };

    let btn_h = 32.0 * dpi;
    let btn_y = toolbar.y + (toolbar.h - btn_h) * 0.5;
    let text = 13.0 * dpi;
    let open_w = fonts.measure(Face::Sans, "Abrir", text) + 22.0 * dpi;
    let open = Rect {
        x: toolbar.x + 8.0 * dpi,
        y: btn_y,
        w: open_w,
        h: btn_h,
    };

    let icon = 32.0 * dpi;
    let gap = 6.0 * dpi;
    let mut right = toolbar.x + toolbar.w - 8.0 * dpi;

    let search_btn = Rect {
        x: right - icon,
        y: btn_y,
        w: icon,
        h: btn_h,
    };
    right = search_btn.x - gap;

    let fit_w = fonts.measure(Face::Sans, "Ajustar", text) + 20.0 * dpi;
    let fit = Rect {
        x: right - fit_w,
        y: btn_y,
        w: fit_w,
        h: btn_h,
    };
    right = fit.x - gap;

    let zoom_btn = 30.0 * dpi;
    let zoom_label_w = fonts
        .measure(Face::Sans, view.zoom_label, text)
        .max(fonts.measure(Face::Sans, "100%", text))
        + 12.0 * dpi;
    let zoom_w = zoom_btn * 2.0 + zoom_label_w;
    let zoom_group = Rect {
        x: right - zoom_w,
        y: btn_y,
        w: zoom_w,
        h: btn_h,
    };
    let zoom_out = Rect {
        x: zoom_group.x,
        y: btn_y,
        w: zoom_btn,
        h: btn_h,
    };
    let zoom_label = Rect {
        x: zoom_out.x + zoom_out.w,
        y: btn_y,
        w: zoom_label_w,
        h: btn_h,
    };
    let zoom_in = Rect {
        x: zoom_label.x + zoom_label.w,
        y: btn_y,
        w: zoom_btn,
        h: btn_h,
    };
    right = zoom_group.x - gap;

    let page_w = fonts.measure(Face::Sans, view.page_label, text) + 18.0 * dpi;
    let page = Rect {
        x: right - page_w,
        y: btn_y,
        w: page_w.max(44.0 * dpi),
        h: btn_h,
    };

    let filename_x = open.x + open.w + 10.0 * dpi;
    let filename_max_w = (page.x - 12.0 * dpi - filename_x).max(0.0);

    let mut content_top = toolbar.y + toolbar.h + 10.0 * dpi;
    let mut search_bar = None;
    let mut search_field = Rect::default();
    let mut search_count = Rect::default();
    let mut search_prev = Rect::default();
    let mut search_next = Rect::default();
    let mut search_close = Rect::default();
    if view.search_query.is_some() {
        let bar_w = (360.0 * dpi).min(toolbar.w);
        let bar = Rect {
            x: toolbar.x + toolbar.w - bar_w,
            y: toolbar.y + toolbar.h + 8.0 * dpi,
            w: bar_w,
            h: 40.0 * dpi,
        };
        let inner_y = bar.y + 5.0 * dpi;
        let inner_h = 30.0 * dpi;
        search_close = Rect {
            x: bar.x + bar.w - 8.0 * dpi - 28.0 * dpi,
            y: inner_y,
            w: 28.0 * dpi,
            h: inner_h,
        };
        search_next = Rect {
            x: search_close.x - 4.0 * dpi - 28.0 * dpi,
            y: inner_y,
            w: 28.0 * dpi,
            h: inner_h,
        };
        search_prev = Rect {
            x: search_next.x - 2.0 * dpi - 28.0 * dpi,
            y: inner_y,
            w: 28.0 * dpi,
            h: inner_h,
        };
        search_count = Rect {
            x: search_prev.x - 6.0 * dpi - 52.0 * dpi,
            y: inner_y,
            w: 52.0 * dpi,
            h: inner_h,
        };
        search_field = Rect {
            x: bar.x + 12.0 * dpi,
            y: inner_y,
            w: (search_count.x - 8.0 * dpi - (bar.x + 12.0 * dpi)).max(40.0 * dpi),
            h: inner_h,
        };
        content_top = bar.y + bar.h + 10.0 * dpi;
        search_bar = Some(bar);
    }

    let card_w = (380.0 * dpi).min(width - 32.0 * dpi);
    let card_h = 292.0 * dpi;
    let empty_card = Rect {
        x: ((width - card_w) * 0.5).max(16.0 * dpi),
        y: content_top + ((height - content_top - card_h) * 0.42).max(12.0 * dpi),
        w: card_w,
        h: card_h,
    };
    let open_label_w = fonts.measure(Face::Sans, "Abrir arquivo", text) + 28.0 * dpi;
    let empty_open = Rect {
        x: empty_card.x + (empty_card.w - open_label_w) * 0.5,
        y: empty_card.y + empty_card.h - 78.0 * dpi,
        w: open_label_w,
        h: 36.0 * dpi,
    };

    ChromeLayout {
        toolbar,
        open,
        filename_x,
        filename_max_w,
        page,
        zoom_group,
        zoom_out,
        zoom_label,
        zoom_in,
        fit,
        search_btn,
        search_bar,
        search_field,
        search_count,
        search_prev,
        search_next,
        search_close,
        empty_card,
        empty_open,
        content_top,
    }
}

pub fn hit_chrome(layout: &ChromeLayout, x: f32, y: f32, empty: bool) -> Option<ChromeHit> {
    if empty && layout.empty_open.contains(x, y) {
        return Some(ChromeHit::EmptyOpen);
    }
    if layout.open.contains(x, y) {
        return Some(ChromeHit::Open);
    }
    if layout.search_btn.contains(x, y) {
        return Some(ChromeHit::Search);
    }
    if layout.zoom_out.contains(x, y) {
        return Some(ChromeHit::ZoomOut);
    }
    if layout.zoom_in.contains(x, y) {
        return Some(ChromeHit::ZoomIn);
    }
    if layout.fit.contains(x, y) {
        return Some(ChromeHit::Fit);
    }
    if layout.search_bar.is_some() {
        if layout.search_prev.contains(x, y) {
            return Some(ChromeHit::SearchPrev);
        }
        if layout.search_next.contains(x, y) {
            return Some(ChromeHit::SearchNext);
        }
        if layout.search_close.contains(x, y) {
            return Some(ChromeHit::SearchClose);
        }
    }
    None
}

pub fn draw_chrome(
    frame: &mut Pixmap,
    fonts: &FontSystem,
    view: &ChromeView<'_>,
    layout: &ChromeLayout,
) {
    let dpi = view.dpi.max(0.5);
    frost_panel(frame, layout.toolbar, 16.0 * dpi, dpi);
    draw_toolbar_contents(frame, fonts, view, layout, dpi);

    if let Some(bar) = layout.search_bar {
        frost_panel(frame, bar, 14.0 * dpi, dpi);
        draw_search_contents(frame, fonts, view, layout, dpi);
    }

    if view.empty {
        frost_panel(frame, layout.empty_card, 20.0 * dpi, dpi);
        draw_empty_contents(frame, fonts, view, layout, dpi);
    }
}

fn draw_toolbar_contents(
    frame: &mut Pixmap,
    fonts: &FontSystem,
    view: &ChromeView<'_>,
    layout: &ChromeLayout,
    dpi: f32,
) {
    draw_text_button(
        frame,
        fonts,
        layout.open,
        "Abrir",
        view,
        ChromeHit::Open,
        dpi,
        true,
    );

    let title = ellipsize(fonts, view.title, 13.0 * dpi, layout.filename_max_w);
    if !title.is_empty() {
        let baseline = layout.open.y + layout.open.h * 0.68;
        draw_text(
            frame,
            fonts,
            Face::Sans,
            &title,
            layout.filename_x,
            baseline,
            13.0 * dpi,
            rgb(186, 194, 204),
        );
    }

    fill_round(
        frame,
        layout.page,
        layout.page.h * 0.5,
        rgba(255, 255, 255, 16),
    );
    draw_centered_label(
        frame,
        fonts,
        layout.page,
        view.page_label,
        12.5 * dpi,
        (214, 220, 228),
    );

    fill_round(
        frame,
        layout.zoom_group,
        layout.zoom_group.h * 0.5,
        rgba(255, 255, 255, 14),
    );
    stroke_round(
        frame,
        layout.zoom_group,
        layout.zoom_group.h * 0.5,
        1.0,
        rgba(255, 255, 255, 28),
    );
    draw_icon_button(
        frame,
        layout.zoom_out,
        view,
        ChromeHit::ZoomOut,
        dpi,
        Icon::Minus,
    );
    draw_centered_label(
        frame,
        fonts,
        layout.zoom_label,
        view.zoom_label,
        12.5 * dpi,
        (236, 239, 243),
    );
    draw_icon_button(
        frame,
        layout.zoom_in,
        view,
        ChromeHit::ZoomIn,
        dpi,
        Icon::Plus,
    );
    fill_rect_soft(
        frame,
        layout.zoom_label.x,
        layout.zoom_group.y + 8.0 * dpi,
        1.0,
        layout.zoom_group.h - 16.0 * dpi,
        rgba(255, 255, 255, 28),
    );
    fill_rect_soft(
        frame,
        layout.zoom_in.x,
        layout.zoom_group.y + 8.0 * dpi,
        1.0,
        layout.zoom_group.h - 16.0 * dpi,
        rgba(255, 255, 255, 28),
    );

    draw_text_button(
        frame,
        fonts,
        layout.fit,
        "Ajustar",
        view,
        ChromeHit::Fit,
        dpi,
        false,
    );
    draw_icon_button(
        frame,
        layout.search_btn,
        view,
        ChromeHit::Search,
        dpi,
        Icon::Search,
    );
}

fn draw_search_contents(
    frame: &mut Pixmap,
    fonts: &FontSystem,
    view: &ChromeView<'_>,
    layout: &ChromeLayout,
    dpi: f32,
) {
    let query = view.search_query.unwrap_or("");
    let baseline = layout.search_field.y + layout.search_field.h * 0.70;
    if query.is_empty() {
        draw_text(
            frame,
            fonts,
            Face::Sans,
            "Buscar",
            layout.search_field.x,
            baseline,
            13.0 * dpi,
            rgb(156, 166, 178),
        );
    } else {
        let shown = ellipsize(fonts, query, 13.0 * dpi, layout.search_field.w - 4.0 * dpi);
        draw_text(
            frame,
            fonts,
            Face::Sans,
            &shown,
            layout.search_field.x,
            baseline,
            13.0 * dpi,
            rgb(236, 239, 243),
        );
    }

    let count = if view.search_hits == 0 {
        "0".to_string()
    } else {
        format!("{} / {}", view.search_active + 1, view.search_hits)
    };
    fill_round(
        frame,
        layout.search_count,
        layout.search_count.h * 0.5,
        rgba(255, 255, 255, 18),
    );
    draw_centered_label(
        frame,
        fonts,
        layout.search_count,
        &count,
        11.5 * dpi,
        (214, 220, 228),
    );
    draw_icon_button(
        frame,
        layout.search_prev,
        view,
        ChromeHit::SearchPrev,
        dpi,
        Icon::ChevronUp,
    );
    draw_icon_button(
        frame,
        layout.search_next,
        view,
        ChromeHit::SearchNext,
        dpi,
        Icon::ChevronDown,
    );
    draw_icon_button(
        frame,
        layout.search_close,
        view,
        ChromeHit::SearchClose,
        dpi,
        Icon::Close,
    );
}

fn draw_empty_contents(
    frame: &mut Pixmap,
    fonts: &FontSystem,
    view: &ChromeView<'_>,
    layout: &ChromeLayout,
    dpi: f32,
) {
    let icon = 78.0 * dpi;
    let ix = layout.empty_card.x + (layout.empty_card.w - icon) * 0.5;
    let iy = layout.empty_card.y + 28.0 * dpi;
    blit_mascot(frame, ix, iy, icon);

    let title = "ChibiDoc";
    let tw = fonts.measure(Face::Sans, title, 20.0 * dpi);
    draw_text(
        frame,
        fonts,
        Face::Sans,
        title,
        layout.empty_card.x + (layout.empty_card.w - tw) * 0.5,
        iy + icon + 32.0 * dpi,
        20.0 * dpi,
        rgb(236, 239, 243),
    );

    let hint = view
        .empty_message
        .unwrap_or("Abra um documento ou arraste-o para esta janela")
        .replace('\n', " ");
    let shown = ellipsize(fonts, &hint, 13.0 * dpi, layout.empty_card.w - 40.0 * dpi);
    let hw = fonts.measure(Face::Sans, &shown, 13.0 * dpi);
    draw_text(
        frame,
        fonts,
        Face::Sans,
        &shown,
        layout.empty_card.x + (layout.empty_card.w - hw) * 0.5,
        layout.empty_open.y - 16.0 * dpi,
        13.0 * dpi,
        rgb(176, 186, 198),
    );

    draw_text_button(
        frame,
        fonts,
        layout.empty_open,
        "Abrir arquivo",
        view,
        ChromeHit::EmptyOpen,
        dpi,
        true,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_text_button(
    frame: &mut Pixmap,
    fonts: &FontSystem,
    rect: Rect,
    label: &str,
    view: &ChromeView<'_>,
    hit: ChromeHit,
    dpi: f32,
    emphasis: bool,
) {
    paint_control(frame, rect, view, hit, dpi, emphasis);
    draw_centered_label(frame, fonts, rect, label, 13.0 * dpi, (236, 239, 243));
}

fn draw_icon_button(
    frame: &mut Pixmap,
    rect: Rect,
    view: &ChromeView<'_>,
    hit: ChromeHit,
    dpi: f32,
    icon: Icon,
) {
    let grouped = matches!(hit, ChromeHit::ZoomOut | ChromeHit::ZoomIn);
    if !grouped {
        paint_control(frame, rect, view, hit, dpi, false);
    } else if view.hover == Some(hit) || view.pressed == Some(hit) {
        paint_control(frame, rect.inset(2.0 * dpi), view, hit, dpi, false);
    }
    let ink = (232, 236, 241);
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    let s = 5.5 * dpi;
    match icon {
        Icon::Minus => stroke_line(frame, cx - s, cy, cx + s, cy, 1.6 * dpi, ink),
        Icon::Plus => {
            stroke_line(frame, cx - s, cy, cx + s, cy, 1.6 * dpi, ink);
            stroke_line(frame, cx, cy - s, cx, cy + s, 1.6 * dpi, ink);
        }
        Icon::Search => {
            stroke_circle(
                frame,
                cx - 1.2 * dpi,
                cy - 1.2 * dpi,
                5.2 * dpi,
                1.5 * dpi,
                ink,
            );
            stroke_line(
                frame,
                cx + 2.6 * dpi,
                cy + 2.6 * dpi,
                cx + 6.2 * dpi,
                cy + 6.2 * dpi,
                1.6 * dpi,
                ink,
            );
        }
        Icon::ChevronUp => {
            stroke_line(
                frame,
                cx - s,
                cy + 2.0 * dpi,
                cx,
                cy - 3.0 * dpi,
                1.5 * dpi,
                ink,
            );
            stroke_line(
                frame,
                cx,
                cy - 3.0 * dpi,
                cx + s,
                cy + 2.0 * dpi,
                1.5 * dpi,
                ink,
            );
        }
        Icon::ChevronDown => {
            stroke_line(
                frame,
                cx - s,
                cy - 2.0 * dpi,
                cx,
                cy + 3.0 * dpi,
                1.5 * dpi,
                ink,
            );
            stroke_line(
                frame,
                cx,
                cy + 3.0 * dpi,
                cx + s,
                cy - 2.0 * dpi,
                1.5 * dpi,
                ink,
            );
        }
        Icon::Close => {
            stroke_line(frame, cx - s, cy - s, cx + s, cy + s, 1.5 * dpi, ink);
            stroke_line(frame, cx + s, cy - s, cx - s, cy + s, 1.5 * dpi, ink);
        }
    }
}

fn paint_control(
    frame: &mut Pixmap,
    rect: Rect,
    view: &ChromeView<'_>,
    hit: ChromeHit,
    dpi: f32,
    emphasis: bool,
) {
    let hovered = view.hover == Some(hit);
    let pressed = view.pressed == Some(hit);
    let fill = if pressed {
        rgba(255, 255, 255, 46)
    } else if hovered {
        rgba(255, 255, 255, 28)
    } else if emphasis {
        rgba(255, 255, 255, 18)
    } else {
        rgba(255, 255, 255, 8)
    };
    let border = if hovered || pressed {
        rgba(255, 255, 255, 92)
    } else {
        rgba(255, 255, 255, 36)
    };
    let radius = rect.h * 0.5;
    fill_round(frame, rect, radius, fill);
    stroke_round(frame, rect, radius, 1.0 * dpi.max(1.0), border);
}

fn draw_centered_label(
    frame: &mut Pixmap,
    fonts: &FontSystem,
    rect: Rect,
    label: &str,
    size: f32,
    color: (u8, u8, u8),
) {
    let w = fonts.measure(Face::Sans, label, size);
    let x = rect.x + (rect.w - w) * 0.5;
    let baseline = rect.y + rect.h * 0.68;
    draw_text(
        frame,
        fonts,
        Face::Sans,
        label,
        x,
        baseline,
        size,
        color_rgb(color),
    );
}

fn ellipsize(fonts: &FontSystem, text: &str, size: f32, max_w: f32) -> String {
    if max_w <= 8.0 {
        return String::new();
    }
    if fonts.measure(Face::Sans, text, size) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut next = out.clone();
        next.push(ch);
        next.push('…');
        if fonts.measure(Face::Sans, &next, size) > max_w {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        String::new()
    } else {
        out.push('…');
        out
    }
}

fn frost_panel(frame: &mut Pixmap, rect: Rect, radius: f32, dpi: f32) {
    draw_soft_shadow(frame, rect, radius, dpi);
    let pad = (10.0 * dpi).ceil() as i32;
    let x0 = (rect.x.floor() as i32 - pad).max(0);
    let y0 = (rect.y.floor() as i32 - pad).max(0);
    let x1 = ((rect.x + rect.w).ceil() as i32 + pad).min(frame.width() as i32);
    let y1 = ((rect.y + rect.h).ceil() as i32 + pad).min(frame.height() as i32);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let bw = (x1 - x0) as usize;
    let bh = (y1 - y0) as usize;
    let mut sample = vec![0u8; bw * bh * 3];
    {
        let src = frame.data();
        let stride = frame.width() as usize;
        for y in 0..bh {
            for x in 0..bw {
                let si = (((y0 as usize + y) * stride) + (x0 as usize + x)) * 4;
                let di = (y * bw + x) * 3;
                sample[di] = src[si];
                sample[di + 1] = src[si + 1];
                sample[di + 2] = src[si + 2];
            }
        }
    }
    let radius_px = (7.0 * dpi).round().clamp(2.0, 14.0) as usize;
    box_blur(&mut sample, bw, bh, radius_px);
    box_blur(&mut sample, bw, bh, radius_px);

    let tint = (32, 38, 48, 214);
    let fw = frame.width();
    let data = frame.data_mut();
    for y in 0..bh {
        for x in 0..bw {
            let px = x0 as f32 + x as f32 + 0.5;
            let py = y0 as f32 + y as f32 + 0.5;
            let cover = rounded_coverage(px, py, rect, radius);
            if cover <= 0.0 {
                continue;
            }
            let di = (y * bw + x) * 3;
            let mut r = sample[di] as f32;
            let mut g = sample[di + 1] as f32;
            let mut b = sample[di + 2] as f32;
            // Frost: blurred backdrop pulled toward a cool slate, then a light glass wash.
            r = r * 0.28 + tint.0 as f32 * 0.72;
            g = g * 0.28 + tint.1 as f32 * 0.72;
            b = b * 0.28 + tint.2 as f32 * 0.72;
            let glass = tint.3 as f32 / 255.0;
            r = r * glass + sample[di] as f32 * (1.0 - glass);
            g = g * glass + sample[di + 1] as f32 * (1.0 - glass);
            b = b * glass + sample[di + 2] as f32 * (1.0 - glass);
            let edge = rounded_coverage(
                px,
                py,
                rect.inset(1.15 * dpi),
                (radius - 1.15 * dpi).max(0.0),
            );
            let rim = (cover - edge).clamp(0.0, 1.0);
            let top = ((rect.y + 10.0 * dpi - py) / (10.0 * dpi)).clamp(0.0, 1.0);
            let rim_a = rim * (0.22 + 0.16 * top);
            r = r * (1.0 - rim_a) + 236.0 * rim_a;
            g = g * (1.0 - rim_a) + 242.0 * rim_a;
            b = b * (1.0 - rim_a) + 248.0 * rim_a;
            let i = (((y0 as u32 + y as u32) * fw) + (x0 as u32 + x as u32)) as usize * 4;
            let a = cover;
            data[i] = (r * a + data[i] as f32 * (1.0 - a))
                .round()
                .clamp(0.0, 255.0) as u8;
            data[i + 1] = (g * a + data[i + 1] as f32 * (1.0 - a))
                .round()
                .clamp(0.0, 255.0) as u8;
            data[i + 2] = (b * a + data[i + 2] as f32 * (1.0 - a))
                .round()
                .clamp(0.0, 255.0) as u8;
            data[i + 3] = 255;
        }
    }
}

fn draw_soft_shadow(frame: &mut Pixmap, rect: Rect, radius: f32, dpi: f32) {
    let layers = 7;
    for i in (1..=layers).rev() {
        let spread = i as f32 * 1.15 * dpi;
        let shadow = Rect {
            x: rect.x - spread,
            y: rect.y - spread + 3.0 * dpi,
            w: rect.w + spread * 2.0,
            h: rect.h + spread * 2.0,
        };
        let alpha = (10 + (layers - i) * 3) as u8;
        fill_round(frame, shadow, radius + spread, rgba(0, 0, 0, alpha));
    }
}

fn box_blur(buf: &mut [u8], w: usize, h: usize, radius: usize) {
    if radius == 0 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0u8; buf.len()];
    let window = (radius * 2 + 1) as u32;
    for y in 0..h {
        for c in 0..3 {
            let mut sum = 0u32;
            for x in 0..=radius.min(w - 1) {
                sum += buf[(y * w + x) * 3 + c] as u32;
            }
            for x in 0..w {
                let count = {
                    let left = x.saturating_sub(radius);
                    let right = (x + radius).min(w - 1);
                    (right - left + 1) as u32
                };
                let _ = window;
                tmp[(y * w + x) * 3 + c] = (sum / count.max(1)) as u8;
                let add = x + radius + 1;
                if add < w {
                    sum += buf[(y * w + add) * 3 + c] as u32;
                }
                if x >= radius {
                    sum -= buf[(y * w + (x - radius)) * 3 + c] as u32;
                }
            }
        }
    }
    for x in 0..w {
        for c in 0..3 {
            let mut sum = 0u32;
            for y in 0..=radius.min(h - 1) {
                sum += tmp[(y * w + x) * 3 + c] as u32;
            }
            for y in 0..h {
                let left = y.saturating_sub(radius);
                let right = (y + radius).min(h - 1);
                let count = (right - left + 1) as u32;
                buf[(y * w + x) * 3 + c] = (sum / count.max(1)) as u8;
                let add = y + radius + 1;
                if add < h {
                    sum += tmp[(add * w + x) * 3 + c] as u32;
                }
                if y >= radius {
                    sum -= tmp[((y - radius) * w + x) * 3 + c] as u32;
                }
            }
        }
    }
}

fn rounded_coverage(px: f32, py: f32, rect: Rect, radius: f32) -> f32 {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return 0.0;
    }
    let r = radius.min(rect.w * 0.5).min(rect.h * 0.5).max(0.0);
    let cx = px.clamp(rect.x + r, rect.x + rect.w - r);
    let cy = py.clamp(rect.y + r, rect.y + rect.h - r);
    let dx = px - cx;
    let dy = py - cy;
    let dist = (dx * dx + dy * dy).sqrt() - r;
    (0.5 - dist).clamp(0.0, 1.0)
}

pub fn blit_rounded_page(dst: &mut Pixmap, src: &Pixmap, dx: i32, dy: i32, radius: f32) {
    let dw = dst.width() as i32;
    let dh = dst.height() as i32;
    let sw = src.width() as i32;
    let sh = src.height() as i32;
    let rect = Rect {
        x: dx as f32,
        y: dy as f32,
        w: sw as f32,
        h: sh as f32,
    };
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
            let cover = rounded_coverage(tx as f32 + 0.5, ty as f32 + 0.5, rect, radius);
            if cover <= 0.0 {
                continue;
            }
            let si = ((y * sw + x) * 4) as usize;
            let di = ((ty as u32 * dst_w + tx as u32) * 4) as usize;
            if cover >= 0.999 {
                data[di] = src_data[si];
                data[di + 1] = src_data[si + 1];
                data[di + 2] = src_data[si + 2];
            } else {
                let a = cover;
                data[di] = (src_data[si] as f32 * a + data[di] as f32 * (1.0 - a)).round() as u8;
                data[di + 1] =
                    (src_data[si + 1] as f32 * a + data[di + 1] as f32 * (1.0 - a)).round() as u8;
                data[di + 2] =
                    (src_data[si + 2] as f32 * a + data[di + 2] as f32 * (1.0 - a)).round() as u8;
            }
            data[di + 3] = 255;
        }
    }
}

pub fn draw_page_shadow(frame: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, radius: f32, dpi: f32) {
    let rect = Rect { x, y, w, h };
    for i in (1..=8).rev() {
        let spread = i as f32 * 1.4 * dpi;
        let shadow = Rect {
            x: rect.x - spread * 0.35,
            y: rect.y + 2.0 * dpi + spread * 0.15,
            w: rect.w + spread * 0.7,
            h: rect.h + spread * 0.55,
        };
        fill_round(
            frame,
            shadow,
            radius + spread * 0.4,
            rgba(0, 0, 0, 8 + i as u8),
        );
    }
}

fn blit_mascot(frame: &mut Pixmap, x: f32, y: f32, size: f32) {
    static ICON: OnceLock<Option<image::RgbaImage>> = OnceLock::new();
    let icon = ICON.get_or_init(|| {
        image::load_from_memory(MASCOT_PNG)
            .ok()
            .map(|i| i.into_rgba8())
    });
    let Some(icon) = icon else { return };
    let dw = size.max(1.0) as u32;
    let resized = image::imageops::resize(icon, dw, dw, image::imageops::FilterType::Triangle);
    let pw = frame.width() as i32;
    let ph = frame.height() as i32;
    let stride = frame.width();
    let dx = x.round() as i32;
    let dy = y.round() as i32;
    let data = frame.data_mut();
    for row in 0..dw {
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

#[derive(Clone, Copy)]
enum Icon {
    Minus,
    Plus,
    Search,
    ChevronUp,
    ChevronDown,
    Close,
}

fn rgb(r: u8, g: u8, b: u8) -> crate::model::Rgb {
    crate::model::Rgb { r, g, b }
}

fn color_rgb(c: (u8, u8, u8)) -> crate::model::Rgb {
    rgb(c.0, c.1, c.2)
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> (u8, u8, u8, u8) {
    (r, g, b, a)
}

fn fill_round(pixmap: &mut Pixmap, rect: Rect, radius: f32, color: (u8, u8, u8, u8)) {
    let Some(path) = rounded_path(rect, radius) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.0, color.1, color.2, color.3);
    paint.anti_alias = true;
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

fn stroke_round(pixmap: &mut Pixmap, rect: Rect, radius: f32, width: f32, color: (u8, u8, u8, u8)) {
    let Some(path) = rounded_path(rect, radius) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.0, color.1, color.2, color.3);
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

fn rounded_path(rect: Rect, radius: f32) -> Option<tiny_skia::Path> {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return None;
    }
    let r = radius.min(rect.w * 0.5).min(rect.h * 0.5).max(0.0);
    let mut pb = PathBuilder::new();
    pb.move_to(rect.x + r, rect.y);
    pb.line_to(rect.x + rect.w - r, rect.y);
    pb.quad_to(rect.x + rect.w, rect.y, rect.x + rect.w, rect.y + r);
    pb.line_to(rect.x + rect.w, rect.y + rect.h - r);
    pb.quad_to(
        rect.x + rect.w,
        rect.y + rect.h,
        rect.x + rect.w - r,
        rect.y + rect.h,
    );
    pb.line_to(rect.x + r, rect.y + rect.h);
    pb.quad_to(rect.x, rect.y + rect.h, rect.x, rect.y + rect.h - r);
    pb.line_to(rect.x, rect.y + r);
    pb.quad_to(rect.x, rect.y, rect.x + r, rect.y);
    pb.close();
    pb.finish()
}

fn fill_rect_soft(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: (u8, u8, u8, u8)) {
    fill_round(pixmap, Rect { x, y, w, h }, 0.0, color);
}

fn stroke_line(
    pixmap: &mut Pixmap,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    width: f32,
    color: (u8, u8, u8),
) {
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.0, color.1, color.2, 255);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn stroke_circle(pixmap: &mut Pixmap, cx: f32, cy: f32, r: f32, width: f32, color: (u8, u8, u8)) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.0, color.1, color.2, 255);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}
