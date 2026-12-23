<p align="center">
  <img src="assets/icon-256.png" alt="ChibiDoc icon" width="136" />
</p>

<h1 align="center">ChibiDoc</h1>

<p align="center">
  <strong>Ultra-lightweight, instant-launch native <code>.docx</code> viewer for Windows, written in Rust.</strong><br />
  Open Word documents and read them like a PDF — single ~2 MB executable, frosted-glass UI, zero bloat.
</p>

<p align="center">
  <a href="https://github.com/djowvani/ChibiDoc/releases/latest">
    <img src="https://img.shields.io/github/v/release/djowvani/ChibiDoc?style=flat-square&color=2563eb" alt="Latest Release" />
  </a>
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0ea5e9?style=flat-square" alt="Windows x64" />
  <img src="https://img.shields.io/badge/built%20with-Rust-f97316?style=flat-square" alt="Built with Rust" />
  <img src="https://img.shields.io/badge/size-~2%20MB%20standalone-10b981?style=flat-square" alt="~2 MB standalone" />
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/license-MIT-64748b?style=flat-square" alt="MIT License" />
  </a>
</p>

---

## Why ChibiDoc?

Opening a `.docx` just to read it shouldn't take several seconds or require gigabytes of office suites. **ChibiDoc** is built in the spirit of SumatraPDF — pure native Rust, no Electron, no WebView2, no LibreOffice, and no Microsoft Word required. Double-click a `.docx` and it's on screen immediately as crisp, paginated paper sheets.

## Features

- **Instant native startup**: single standalone `ChibiDoc.exe` (~2 MB), Windows GUI subsystem (no console flash)
- **Modern frosted-glass UI**: floating rounded translucent toolbar on a dark slate canvas with smooth hover/active states and `Ctrl+F` floating search pill
- **PDF-like pagination**: renders A4/Letter sheets honoring `w:pgSz` and `w:pgMar` with soft shadows and smooth scrolling
- **Rich `.docx` (OOXML) support**:
  - Headings, Word styles, alignment (left, center, right, justify), spacing, and indentation
  - Bold, italic, underline, strikethrough, text colors, highlight colors, and clickable hyperlinks
  - Bulleted and numbered lists, including nested levels
  - Tables with borders, shading, and merged cells (`gridSpan`)
  - Embedded PNG and JPEG images honoring explicit OOXML extents
  - Paragraph borders, horizontal rules, page breaks, and full UTF-8 support (including Portuguese accents `ç, ã, õ, á, é, í, ó, ú`)
- **Effortless workflow**: CLI launch (`ChibiDoc.exe file.docx`), drag-and-drop onto the window, zoom, in-document search, and keyboard navigation

## Quick Install (Windows)

1. Download **`ChibiDoc-v0.1.0-windows-x64.zip`** from the [Releases page](https://github.com/djowvani/ChibiDoc/releases/latest).
2. Extract it anywhere — no installer and no administrator rights needed.
3. Run `ChibiDoc.exe`, or drag any `.docx` file onto the window.

### Set as default `.docx` viewer (1-click)

The release ZIP includes two ready-to-use scripts right next to `ChibiDoc.exe`:

- **`Set-As-Default-DOCX.bat`** — registers `ChibiDoc.exe` for your Windows user account (works from whatever folder you extracted to)
- **`Remove-Default-DOCX.bat`** — removes the registration cleanly

> **Tip for Windows 10/11:** If another app (like Word) was previously locked as default, right-click any `.docx` → **Open with** → **Choose another app** → select **ChibiDoc** → **Always**.

## Keyboard Shortcuts

| Action | Shortcut |
| --- | --- |
| Open a file | `Ctrl+O` |
| Find in document | `Ctrl+F` |
| Next / previous match | `Enter` / `Shift+Enter` |
| Zoom in / out / reset | `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl` + scroll wheel |
| Fit to width | `Ctrl+W` or **Ajustar** |
| Previous / next page | `PageUp` / `PageDown` |
| Jump to start / end | `Home` / `End` |
| Scroll | Arrow keys or mouse wheel |

You can also open files directly from the command line:

```bat
ChibiDoc.exe C:\path\to\document.docx
```

## Build from Source

### Windows

Prerequisites: [Rust](https://rustup.rs/) (stable MSVC toolchain) and Visual Studio Build Tools (**Desktop development with C++**).

```powershell
cargo build --release
```

Output: `target\release\ChibiDoc.exe` (with `assets/chibidoc.ico` embedded in the executable).

### Cross-compile from Linux

```bash
sudo apt-get install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

Output: `target/x86_64-pc-windows-gnu/release/ChibiDoc.exe`.

### Tests & Sample Document

[`samples/amostra.docx`](samples/amostra.docx) exercises headings, Portuguese accents, inline styles, lists, tables, images, and multi-page pagination.

```bash
cargo test
cargo run -- samples/amostra.docx
cargo run -- --screenshot preview.png samples/amostra.docx
```

## Architecture

- **`zip` + `quick-xml`**: direct OOXML parsing with graceful fallback on unknown Word/Google Docs tags
- **Custom typographic layout engine**: point-based pagination, borders, shading, lists, tables, and image extents
- **`fontdue`**: fast glyph rasterization using native system fonts
- **`tiny-skia` + `softbuffer` + `winit`**: native window & crisp software rendering with zero GPU/WebView overhead

## Scope & Limitations

ChibiDoc is focused on fast, clean **reading** (not editing). Complex features like headers/footers, floating text boxes, SmartArt, or embedded custom fonts may appear simplified.

## License

Released under the [MIT License](LICENSE).