use chibidoc::chrome::{chrome_layout, hit_chrome, ChromeHit, ChromeView};
use chibidoc::fonts::FontSystem;

fn view<'a>(search: Option<&'a str>, empty: bool) -> ChromeView<'a> {
    ChromeView {
        width: 1100,
        height: 800,
        dpi: 1.0,
        title: "documento.docx",
        page_label: "1 / 4",
        zoom_label: "100%",
        search_query: search,
        search_hits: 3,
        search_active: 0,
        empty,
        empty_message: if empty {
            Some("Arraste um arquivo .docx para cá ou pressione Ctrl+O")
        } else {
            None
        },
        hover: None,
        pressed: None,
    }
}

#[test]
fn toolbar_controls_are_separate_hit_targets() {
    let fonts = FontSystem::load();
    let layout = chrome_layout(&view(None, false), &fonts);
    let open = (
        layout.open.x + layout.open.w * 0.5,
        layout.open.y + layout.open.h * 0.5,
    );
    let zoom_in = (
        layout.zoom_in.x + layout.zoom_in.w * 0.5,
        layout.zoom_in.y + layout.zoom_in.h * 0.5,
    );
    let search = (
        layout.search_btn.x + layout.search_btn.w * 0.5,
        layout.search_btn.y + layout.search_btn.h * 0.5,
    );
    assert_eq!(
        hit_chrome(&layout, open.0, open.1, false),
        Some(ChromeHit::Open)
    );
    assert_eq!(
        hit_chrome(&layout, zoom_in.0, zoom_in.1, false),
        Some(ChromeHit::ZoomIn)
    );
    assert_eq!(
        hit_chrome(&layout, search.0, search.1, false),
        Some(ChromeHit::Search)
    );
    assert!(layout.open.x + layout.open.w < layout.page.x);
    assert!(layout.zoom_out.x + layout.zoom_out.w <= layout.zoom_in.x);
    assert!(layout.content_top > layout.toolbar.y + layout.toolbar.h);
}

#[test]
fn search_pill_exposes_prev_next_and_close() {
    let fonts = FontSystem::load();
    let layout = chrome_layout(&view(Some("lorem"), false), &fonts);
    let bar = layout.search_bar.expect("search bar");
    assert!(bar.y > layout.toolbar.y + layout.toolbar.h);
    let prev = (
        layout.search_prev.x + layout.search_prev.w * 0.5,
        layout.search_prev.y + layout.search_prev.h * 0.5,
    );
    assert_eq!(
        hit_chrome(&layout, prev.0, prev.1, false),
        Some(ChromeHit::SearchPrev)
    );
    assert_eq!(
        hit_chrome(
            &layout,
            layout.search_close.x + 4.0,
            layout.search_close.y + 4.0,
            false
        ),
        Some(ChromeHit::SearchClose)
    );
}

#[test]
fn narrow_toolbar_keeps_controls_apart() {
    let fonts = FontSystem::load();
    let mut narrow = view(None, false);
    narrow.width = 480;
    narrow.height = 320;
    let layout = chrome_layout(&narrow, &fonts);
    assert!(layout.open.x + layout.open.w < layout.zoom_group.x);
    assert!(layout.fit.x + layout.fit.w < layout.search_btn.x);
    assert!(layout.search_btn.x + layout.search_btn.w <= layout.toolbar.x + layout.toolbar.w);
}

#[test]
fn empty_state_open_button_is_clickable() {
    let fonts = FontSystem::load();
    let layout = chrome_layout(&view(None, true), &fonts);
    let hit = hit_chrome(
        &layout,
        layout.empty_open.x + layout.empty_open.w * 0.5,
        layout.empty_open.y + layout.empty_open.h * 0.5,
        true,
    );
    assert_eq!(hit, Some(ChromeHit::EmptyOpen));
}
