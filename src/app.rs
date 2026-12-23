use std::collections::HashMap;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use softbuffer::{Context, Surface};
use tiny_skia::Pixmap;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Icon, Window, WindowId};

use chibidoc::load::{is_supported_path, parse_document_path};
use chibidoc::fonts::FontSystem;
use chibidoc::layout::{layout_document, LaidDocument};
use chibidoc::model::Document;
use chibidoc::chrome::{chrome_layout, hit_chrome, ChromeHit, ChromeView};
use chibidoc::render::{
    content_height, hit_test_hyperlink, page_at_scroll, render_viewer_frame, FrameParams,
};
use chibidoc::search::{find_hits, SearchHit};
use winit::window::CursorIcon;

const WINDOW_ICON_PNG: &[u8] = include_bytes!("../assets/icon-256.png");

fn window_icon() -> Option<Icon> {
    let image = image::load_from_memory(WINDOW_ICON_PNG).ok()?.into_rgba8();
    let (width, height) = image.dimensions();
    Icon::from_rgba(image.into_raw(), width, height).ok()
}

pub fn run(initial: Option<PathBuf>) {
    #[cfg(windows)]
    enable_windows_dpi();

    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App::new(initial);
    event_loop.run_app(&mut app).expect("run app");
}

struct Loaded {
    path: PathBuf,
    doc: Document,
    laid: LaidDocument,
}

struct App {
    fonts: FontSystem,
    window: Option<Rc<Window>>,
    context: Option<Context<Rc<Window>>>,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    loaded: Option<Loaded>,
    error: Option<String>,
    scroll_y: f32,
    zoom: f32,
    fit_width: bool,
    modifiers: ModifiersState,
    cursor: PhysicalPosition<f64>,
    search_open: bool,
    search_query: String,
    hits: Vec<SearchHit>,
    active_hit: usize,
    page_cache: HashMap<(usize, u32), Pixmap>,
    pending_open: Option<PathBuf>,
    hover: Option<ChromeHit>,
    pressed: Option<ChromeHit>,
}

impl App {
    fn new(initial: Option<PathBuf>) -> Self {
        Self {
            fonts: FontSystem::load(),
            window: None,
            context: None,
            surface: None,
            loaded: None,
            error: None,
            scroll_y: 0.0,
            zoom: 1.0,
            fit_width: true,
            modifiers: ModifiersState::empty(),
            cursor: PhysicalPosition::new(0.0, 0.0),
            search_open: false,
            search_query: String::new(),
            hits: Vec::new(),
            active_hit: 0,
            page_cache: HashMap::new(),
            pending_open: initial,
            hover: None,
            pressed: None,
        }
    }

    fn dpi(&self) -> f32 {
        self.window
            .as_ref()
            .map(|w| w.scale_factor() as f32)
            .unwrap_or(1.0)
    }

    fn view_size(&self) -> (u32, u32) {
        self.window
            .as_ref()
            .map(|w| {
                let s = w.inner_size();
                (s.width.max(1), s.height.max(1))
            })
            .unwrap_or((1100, 800))
    }

    fn open_path(&mut self, path: PathBuf) {
        match parse_document_path(&path) {
            Ok(doc) => {
                let laid = layout_document(&doc, &self.fonts);
                let title = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("documento");
                if let Some(w) = &self.window {
                    w.set_title(&format!("{title} — ChibiDoc"));
                }
                self.loaded = Some(Loaded { path, doc, laid });
                self.error = None;
                self.scroll_y = 0.0;
                self.page_cache.clear();
                self.hits.clear();
                self.active_hit = 0;
                if self.fit_width {
                    self.apply_fit_width();
                }
                if self.search_open && !self.search_query.is_empty() {
                    self.refresh_search();
                }
            }
            Err(err) => {
                self.error = Some(format!("Não foi possível abrir o arquivo:\n{err}"));
                self.loaded = None;
                self.page_cache.clear();
            }
        }
        self.request_redraw();
    }

    fn apply_fit_width(&mut self) {
        let Some(loaded) = &self.loaded else { return };
        let (ww, _) = self.view_size();
        let dpi = self.dpi();
        let avail = (ww as f32 - 48.0 * dpi).max(120.0);
        let page_px_at_100 = loaded.laid.page.width_pt * dpi * (96.0 / 72.0);
        if page_px_at_100 > 1.0 {
            self.zoom = (avail / page_px_at_100).clamp(0.25, 4.0);
        }
        self.page_cache.clear();
    }

    fn set_zoom(&mut self, zoom: f32) {
        self.fit_width = false;
        self.zoom = zoom.clamp(0.25, 5.0);
        self.page_cache.clear();
        self.clamp_scroll();
        self.request_redraw();
    }

    fn clamp_scroll(&mut self) {
        let Some(loaded) = &self.loaded else {
            self.scroll_y = 0.0;
            return;
        };
        let (_, wh) = self.view_size();
        let view_h = (wh as f32 - self.content_top()).max(1.0);
        let max = (content_height(&loaded.laid, self.zoom, self.dpi()) - view_h).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, max);
    }

    fn refresh_search(&mut self) {
        self.hits = if let Some(loaded) = &self.loaded {
            find_hits(&loaded.laid, &self.search_query)
        } else {
            Vec::new()
        };
        if self.active_hit >= self.hits.len() {
            self.active_hit = 0;
        }
        self.page_cache.clear();
        self.scroll_to_active_hit();
    }

    fn scroll_to_active_hit(&mut self) {
        let Some(hit) = self.hits.get(self.active_hit) else {
            return;
        };
        let Some(loaded) = &self.loaded else { return };
        let scale = self.zoom * self.dpi() * (96.0 / 72.0);
        let page_h = loaded.laid.page.height_pt * scale;
        let gap = chibidoc::render::PAGE_GAP_PT * scale;
        let y = chibidoc::render::VIEW_PAD_PT * scale
            + hit.page as f32 * (page_h + gap)
            + hit.y * scale;
        let (_, wh) = self.view_size();
        let view_h = (wh as f32 - self.content_top()).max(1.0);
        self.scroll_y = (y - view_h * 0.3).max(0.0);
        self.clamp_scroll();
    }

    fn request_redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn current_page_label(&self) -> String {
        let Some(loaded) = &self.loaded else {
            return "—".into();
        };
        let page = page_at_scroll(&loaded.laid, self.scroll_y, self.zoom, self.dpi()) + 1;
        format!("{page} / {}", loaded.laid.pages.len())
    }

    fn draw(&mut self) {
        let (ww, wh) = self.view_size();
        let dpi = self.dpi();
        if self.fit_width && self.loaded.is_some() {
            self.apply_fit_width();
        }
        self.clamp_scroll();

        let title = self
            .loaded
            .as_ref()
            .and_then(|l| l.path.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("ChibiDoc")
            .to_string();
        let page_label = self.current_page_label();
        let zoom_label = format!("{}%", (self.zoom * 100.0).round() as i32);
        let empty = if let Some(err) = &self.error {
            Some(err.as_str())
        } else if self.loaded.is_none() {
            Some("Arraste .docx, .odt, .rtf, .md ou .doc para cá ou pressione Ctrl+O")
        } else {
            None
        };
        let search = if self.search_open {
            Some(self.search_query.as_str())
        } else {
            None
        };

        let laid = self.loaded.as_ref().map(|l| &l.laid);
        let doc = self.loaded.as_ref().map(|l| &l.doc);
        let frame = render_viewer_frame(
            laid,
            doc,
            &self.fonts,
            &self.hits,
            if self.hits.is_empty() {
                None
            } else {
                Some(self.active_hit)
            },
            &FrameParams {
                width: ww,
                height: wh,
                title: &title,
                page_label: &page_label,
                zoom_label: &zoom_label,
                search_query: search,
                search_hits: self.hits.len(),
                search_active: self.active_hit,
                empty_message: empty,
                scroll_y: self.scroll_y,
                zoom: self.zoom,
                dpi,
                hover: self.hover,
                pressed: self.pressed,
            },
            &mut self.page_cache,
        );

        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        let (Some(nw), Some(nh)) = (NonZeroU32::new(ww), NonZeroU32::new(wh)) else {
            return;
        };
        if surface.resize(nw, nh).is_err() {
            return;
        }
        let Ok(mut buffer) = surface.buffer_mut() else {
            return;
        };
        let data = frame.data();
        for (i, px) in buffer.iter_mut().enumerate() {
            let o = i * 4;
            if o + 2 >= data.len() {
                break;
            }
            let r = data[o] as u32;
            let g = data[o + 1] as u32;
            let b = data[o + 2] as u32;
            *px = (r << 16) | (g << 8) | b;
        }
        let _ = buffer.present();
    }

    fn handle_key(&mut self, event: &KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }
        let ctrl = self.modifiers.control_key() || self.modifiers.super_key();
        let shift = self.modifiers.shift_key();

        if self.search_open {
            match &event.logical_key {
                Key::Named(NamedKey::Escape) => {
                    self.search_open = false;
                    self.hits.clear();
                    self.page_cache.clear();
                    self.request_redraw();
                    return;
                }
                Key::Named(NamedKey::Enter) => {
                    if !self.hits.is_empty() {
                        if shift {
                            self.active_hit = (self.active_hit + self.hits.len() - 1) % self.hits.len();
                        } else {
                            self.active_hit = (self.active_hit + 1) % self.hits.len();
                        }
                        self.scroll_to_active_hit();
                        self.page_cache.clear();
                        self.request_redraw();
                    }
                    return;
                }
                Key::Named(NamedKey::Backspace) => {
                    self.search_query.pop();
                    self.refresh_search();
                    self.request_redraw();
                    return;
                }
                _ => {
                    if !ctrl {
                        if let Some(text) = &event.text {
                            for ch in text.chars() {
                                if !ch.is_control() {
                                    self.search_query.push(ch);
                                }
                            }
                            self.refresh_search();
                            self.request_redraw();
                            return;
                        }
                    }
                }
            }
        }

        if ctrl {
            match &event.logical_key {
                Key::Character(c) if c.eq_ignore_ascii_case("o") => {
                    self.open_dialog();
                    return;
                }
                Key::Character(c) if c.eq_ignore_ascii_case("f") => {
                    self.search_open = true;
                    self.request_redraw();
                    return;
                }
                Key::Character(c) if c.as_str() == "+" || c.as_str() == "=" => {
                    self.set_zoom(self.zoom * 1.1);
                    return;
                }
                Key::Character(c) if c.as_str() == "-" => {
                    self.set_zoom(self.zoom / 1.1);
                    return;
                }
                Key::Character(c) if c.as_str() == "0" => {
                    self.set_zoom(1.0);
                    return;
                }
                Key::Character(c) if c.eq_ignore_ascii_case("w") => {
                    self.fit_width = true;
                    self.apply_fit_width();
                    self.clamp_scroll();
                    self.request_redraw();
                    return;
                }
                _ => {}
            }
        }

        let page_step = {
            let (_, wh) = self.view_size();
            (wh as f32 - self.content_top()) * 0.9
        };
        match &event.logical_key {
            Key::Named(NamedKey::PageDown) | Key::Named(NamedKey::Space) if !self.search_open => {
                self.scroll_y += page_step;
                self.clamp_scroll();
                self.request_redraw();
            }
            Key::Named(NamedKey::PageUp) => {
                self.scroll_y -= page_step;
                self.clamp_scroll();
                self.request_redraw();
            }
            Key::Named(NamedKey::Home) => {
                self.scroll_y = 0.0;
                self.request_redraw();
            }
            Key::Named(NamedKey::End) => {
                self.scroll_y = f32::MAX / 4.0;
                self.clamp_scroll();
                self.request_redraw();
            }
            Key::Named(NamedKey::ArrowDown) => {
                self.scroll_y += 48.0 * self.dpi();
                self.clamp_scroll();
                self.request_redraw();
            }
            Key::Named(NamedKey::ArrowUp) => {
                self.scroll_y -= 48.0 * self.dpi();
                self.clamp_scroll();
                self.request_redraw();
            }
            Key::Named(NamedKey::ArrowRight) => {
                self.scroll_y += page_step;
                self.clamp_scroll();
                self.request_redraw();
            }
            Key::Named(NamedKey::ArrowLeft) => {
                self.scroll_y -= page_step;
                self.clamp_scroll();
                self.request_redraw();
            }
            Key::Named(NamedKey::Escape) => {
                if self.search_open {
                    self.search_open = false;
                    self.hits.clear();
                    self.page_cache.clear();
                    self.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn open_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Documentos suportados",
                &["docx", "odt", "rtf", "md", "markdown", "doc"],
            )
            .add_filter("Word", &["docx", "doc"])
            .add_filter("OpenDocument", &["odt"])
            .add_filter("Rich Text", &["rtf"])
            .add_filter("Markdown", &["md", "markdown"])
            .add_filter("Todos os arquivos", &["*"])
            .set_title("Abrir documento")
            .pick_file()
        {
            self.open_path(path);
        }
    }

    fn chrome_view_labels(&self) -> (String, String, String, Option<String>) {
        let title = self
            .loaded
            .as_ref()
            .and_then(|l| l.path.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("ChibiDoc")
            .to_string();
        let page_label = self.current_page_label();
        let zoom_label = format!("{}%", (self.zoom * 100.0).round() as i32);
        let empty = if let Some(err) = &self.error {
            Some(err.clone())
        } else if self.loaded.is_none() {
            Some("Arraste .docx, .odt, .rtf, .md ou .doc para cá ou pressione Ctrl+O".into())
        } else {
            None
        };
        (title, page_label, zoom_label, empty)
    }

    fn layout_chrome(&self) -> chibidoc::chrome::ChromeLayout {
        let (ww, wh) = self.view_size();
        let (title, page_label, zoom_label, empty) = self.chrome_view_labels();
        let search = if self.search_open {
            Some(self.search_query.as_str())
        } else {
            None
        };
        let view = ChromeView {
            width: ww,
            height: wh,
            dpi: self.dpi(),
            title: &title,
            page_label: &page_label,
            zoom_label: &zoom_label,
            search_query: search,
            search_hits: self.hits.len(),
            search_active: self.active_hit,
            empty: empty.is_some(),
            empty_message: empty.as_deref(),
            hover: self.hover,
            pressed: self.pressed,
        };
        chrome_layout(&view, &self.fonts)
    }

    fn content_top(&self) -> f32 {
        self.layout_chrome().content_top
    }

    fn chrome_hit_at_cursor(&self) -> Option<ChromeHit> {
        let layout = self.layout_chrome();
        hit_chrome(
            &layout,
            self.cursor.x as f32,
            self.cursor.y as f32,
            self.loaded.is_none(),
        )
    }

    fn update_hover(&mut self) {
        let hit = self.chrome_hit_at_cursor();
        if hit != self.hover {
            self.hover = hit;
            if let Some(window) = &self.window {
                window.set_cursor(if hit.is_some() {
                    CursorIcon::Pointer
                } else {
                    CursorIcon::Default
                });
            }
            self.request_redraw();
        }
    }

    fn activate_chrome(&mut self, hit: ChromeHit) {
        match hit {
            ChromeHit::Open | ChromeHit::EmptyOpen => self.open_dialog(),
            ChromeHit::Search => {
                self.search_open = !self.search_open;
                if !self.search_open {
                    self.hits.clear();
                    self.page_cache.clear();
                }
                self.clamp_scroll();
                self.request_redraw();
            }
            ChromeHit::ZoomOut => self.set_zoom(self.zoom / 1.1),
            ChromeHit::ZoomIn => self.set_zoom(self.zoom * 1.1),
            ChromeHit::Fit => {
                self.fit_width = true;
                self.apply_fit_width();
                self.clamp_scroll();
                self.request_redraw();
            }
            ChromeHit::SearchPrev => self.step_search(true),
            ChromeHit::SearchNext => self.step_search(false),
            ChromeHit::SearchClose => {
                self.search_open = false;
                self.hits.clear();
                self.page_cache.clear();
                self.clamp_scroll();
                self.request_redraw();
            }
        }
    }

    fn step_search(&mut self, backward: bool) {
        if self.hits.is_empty() {
            return;
        }
        if backward {
            self.active_hit = (self.active_hit + self.hits.len() - 1) % self.hits.len();
        } else {
            self.active_hit = (self.active_hit + 1) % self.hits.len();
        }
        self.scroll_to_active_hit();
        self.page_cache.clear();
        self.request_redraw();
    }

    fn on_click(&mut self) {
        let dpi = self.dpi();
        let x = self.cursor.x as f32;
        let y = self.cursor.y as f32;
        if let Some(hit) = self.chrome_hit_at_cursor() {
            self.activate_chrome(hit);
            return;
        }
        if y <= self.content_top() {
            return;
        }

        let Some(loaded) = &self.loaded else { return };
        let scale = self.zoom * dpi * (96.0 / 72.0);
        let page_w = loaded.laid.page.width_pt * scale;
        let page_h = loaded.laid.page.height_pt * scale;
        let gap = chibidoc::render::PAGE_GAP_PT * scale;
        let (ww, _) = self.view_size();
        let page_x = ((ww as f32 - page_w) / 2.0).max(8.0);
        let mut py = self.content_top() + chibidoc::render::VIEW_PAD_PT * scale - self.scroll_y;
        for page in &loaded.laid.pages {
            if y >= py && y <= py + page_h && x >= page_x && x <= page_x + page_w {
                let lx = (x - page_x) / scale;
                let ly = (y - py) / scale;
                if let Some(url) = hit_test_hyperlink(page, lx, ly) {
                    open_url(&url);
                }
                return;
            }
            py += page_h + gap;
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_title("ChibiDoc")
            .with_inner_size(LogicalSize::new(1100.0, 800.0))
            .with_min_inner_size(LogicalSize::new(480.0, 320.0));
        if let Some(icon) = window_icon() {
            attrs = attrs.with_window_icon(Some(icon));
        }
        let window = Rc::new(event_loop.create_window(attrs).expect("window"));
        if let Some(icon) = window_icon() {
            window.set_window_icon(Some(icon));
        }
        let context = Context::new(window.clone()).expect("softbuffer context");
        let surface = Surface::new(&context, window.clone()).expect("softbuffer surface");
        self.window = Some(window);
        self.context = Some(context);
        self.surface = Some(surface);
        if let Some(path) = self.pending_open.take() {
            self.open_path(path);
        }
        self.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(_) => {
                if self.fit_width {
                    self.apply_fit_width();
                }
                self.clamp_scroll();
                self.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                self.page_cache.clear();
                self.request_redraw();
            }
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::KeyboardInput { event, .. } => self.handle_key(&event),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position;
                self.update_hover();
            }
            WindowEvent::CursorLeft { .. } => {
                if self.hover.is_some() || self.pressed.is_some() {
                    self.hover = None;
                    self.pressed = None;
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.pressed = self.chrome_hit_at_cursor();
                if self.pressed.is_some() {
                    self.request_redraw();
                }
                self.on_click();
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                if self.pressed.is_some() {
                    self.pressed = None;
                    self.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let ctrl = self.modifiers.control_key() || self.modifiers.super_key();
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * 48.0 * self.dpi(),
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if ctrl {
                    if dy > 0.0 {
                        self.set_zoom(self.zoom * 1.08);
                    } else if dy < 0.0 {
                        self.set_zoom(self.zoom / 1.08);
                    }
                } else {
                    self.scroll_y -= dy;
                    self.clamp_scroll();
                    self.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                if is_supported_path(&path) {
                    self.open_path(path);
                }
            }
            _ => {}
        }
    }
}

fn open_url(url: &str) {
    let url = url.trim();
    let ok = url.starts_with("https://")
        || url.starts_with("http://")
        || url.starts_with("mailto:");
    if !ok {
        return;
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(windows)]
fn enable_windows_dpi() {
    use windows_sys::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

// Silence unused import warning on some toolchains.
#[allow(dead_code)]
fn _arc_keepalive() {
    let _: Option<Arc<()>> = None;
}
