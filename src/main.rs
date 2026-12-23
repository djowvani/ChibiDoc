#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

use std::env;
use std::fs;
use std::path::PathBuf;

use minidocviewer::docx::parse_docx_path;
use minidocviewer::fonts::FontSystem;
use minidocviewer::layout::layout_document;
use minidocviewer::render::{render_page, render_viewer_frame, FrameParams};
use minidocviewer::search::find_hits;

fn main() {
    let mut args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return;
    }

    if let Some(i) = args.iter().position(|a| a == "--screenshot") {
        let out = args.get(i + 1).cloned().unwrap_or_else(|| "preview.png".into());
        let input = args
            .iter()
            .find(|a| !a.starts_with('-') && a.as_str() != out)
            .cloned();
        if let Err(err) = write_screenshot(input.as_deref(), &out) {
            eprintln!("{err}");
            std::process::exit(1);
        }
        return;
    }

    if let Some(i) = args.iter().position(|a| a == "--export-pages") {
        let dir = args
            .get(i + 1)
            .cloned()
            .unwrap_or_else(|| "pages".into());
        let input = args
            .iter()
            .find(|a| !a.starts_with('-') && a.as_str() != dir)
            .cloned();
        if let Err(err) = export_pages(input.as_deref(), &dir) {
            eprintln!("{err}");
            std::process::exit(1);
        }
        return;
    }

    let initial = args
        .drain(..)
        .find(|a| !a.starts_with('-'))
        .map(PathBuf::from)
        .filter(|p| p.exists());

    app::run(initial);
}

fn print_help() {
    println!(
        "MiniDocViewer — leitor leve de arquivos .docx\n\n\
         Uso:\n  MiniDocViewer [arquivo.docx]\n  MiniDocViewer --screenshot saida.png arquivo.docx\n  MiniDocViewer --export-pages pasta arquivo.docx\n\n\
         Atalhos: Ctrl+O abrir, Ctrl+F buscar, Ctrl+/-/0 zoom, Ctrl+roda zoom,\n\
         PageUp/PageDown, Home/End, setas."
    );
}

fn write_screenshot(input: Option<&str>, out: &str) -> Result<(), String> {
    let fonts = FontSystem::load();
    let mut cache = std::collections::HashMap::new();
    let (laid, doc, hits, title) = if let Some(path) = input {
        let doc = parse_docx_path(path).map_err(|e| e.to_string())?;
        let laid = layout_document(&doc, &fonts);
        let hits = find_hits(&laid, "");
        let title = PathBuf::from(path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("documento.docx")
            .to_string();
        (Some(laid), Some(doc), hits, title)
    } else {
        (None, None, Vec::new(), "MiniDocViewer".into())
    };

    let page_label = laid
        .as_ref()
        .map(|l| format!("1 / {}", l.pages.len()))
        .unwrap_or_else(|| "—".into());
    let empty = if laid.is_none() {
        Some("Arraste um arquivo .docx para cá ou pressione Ctrl+O")
    } else {
        None
    };
    let frame = render_viewer_frame(
        laid.as_ref(),
        doc.as_ref(),
        &fonts,
        &hits,
        None,
        &FrameParams {
            width: 1100,
            height: 800,
            title: &title,
            page_label: &page_label,
            zoom_label: "100%",
            search_query: None,
            search_hits: 0,
            search_active: 0,
            empty_message: empty,
            scroll_y: 0.0,
            zoom: 1.0,
            dpi: 1.0,
            hover: None,
            pressed: None,
        },
        &mut cache,
    );
    frame
        .save_png(out)
        .map_err(|e| format!("falha ao gravar PNG: {e}"))?;
    Ok(())
}

fn export_pages(input: Option<&str>, dir: &str) -> Result<(), String> {
    let path = input.ok_or_else(|| "informe o arquivo .docx".to_string())?;
    let fonts = FontSystem::load();
    let doc = parse_docx_path(path).map_err(|e| e.to_string())?;
    let laid = layout_document(&doc, &fonts);
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let scale = 96.0 / 72.0;
    for i in 0..laid.pages.len() {
        let page = render_page(&laid, i, &doc, &fonts, scale, &[], None)
            .ok_or_else(|| "falha ao renderizar página".to_string())?;
        let out = PathBuf::from(dir).join(format!("page-{:02}.png", i + 1));
        page.save_png(&out)
            .map_err(|e| format!("falha ao gravar {}: {e}", out.display()))?;
    }
    Ok(())
}
