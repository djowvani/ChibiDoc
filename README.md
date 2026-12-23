<p align="center">
  <img src="assets/icon-256.png" alt="ChibiDoc icon" width="136" />
</p>

<h1 align="center">ChibiDoc</h1>

<p align="center">
  <strong>Ultra-lightweight, instant-launch native document viewer for Windows, written in Rust.</strong><br />
  Open <code>.docx</code>, <code>.odt</code>, <code>.rtf</code>, <code>.md</code>, and <code>.doc</code> files and read them like a PDF — single ~2 MB executable, clean floating toolbar, zero bloat.
</p>

<p align="center">
  <a href="https://github.com/djowvani/ChibiDoc/releases/latest">
    <img src="https://img.shields.io/github/v/release/djowvani/ChibiDoc?style=flat-square&color=2563eb" alt="Latest Release" />
  </a>
  <a href="https://github.com/djowvani/ChibiDoc/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/djowvani/ChibiDoc/ci.yml?branch=main&style=flat-square&label=CI" alt="CI" />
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

Windows 11 no longer ships a small reader for several everyday document formats. WordPad is gone, `.odt` and legacy `.doc` still need an office suite, and opening Markdown as a paginated page is awkward. **ChibiDoc** is built in the spirit of SumatraPDF — pure native Rust, no Electron, no WebView2, no LibreOffice, and no Microsoft Word required. Double-click a supported document and it's on screen immediately as crisp, paginated paper sheets.

## Performance at a Glance (v0.3.0)

| Metric | ChibiDoc v0.3.0 | Typical Office Suites |
| --- | --- | --- |
| **Download / Binary** | **1.16 MB** `.zip` / **2.20 MB** standalone `.exe` | 286 MB (ONLYOFFICE) · 359 MB (LibreOffice) · 3+ GB (Microsoft 365) |
| **Install footprint** | **2.20 MB** (portable, zero DLLs) | 1.5 – 4+ GB installed |
| **Open time (`.docx`)** | **~374 ms** median (window up in ~30 ms; 10-page `.docx` in ~388 ms) | Full suite startup |
| **Formats** | `.docx`, `.odt`, `.rtf`, `.md`, `.doc` | Full editors (overkill for quick reading) |

*Measured on Windows 11 Pro (Ryzen 7 9800X3D, NVMe SSD), median of 5 warm runs; suite sizes from official installers and system requirements.*

## Features

- **Instant native startup**: single standalone `ChibiDoc.exe` (~2 MB), Windows GUI subsystem (no console flash), zero external DLLs
- **Clean floating toolbar**: rounded toolbar on a dark slate canvas with hover/active states and a `Ctrl+F` floating search pill
- **PDF-like pagination**: renders A4/Letter sheets with soft shadows and smooth scrolling
- **Headers, footers, and page fields**: `.docx` headers/footers (default, first, even) and `.odt` master-page bands, including `PAGE` / `NUMPAGES` and `text:page-number` / `text:page-count`
- **Floating images**: anchored drawings keep their explicit size and position without breaking text flow; hairline drawings under 0.5 pt stay suppressed
- **Metric-compatible fonts**: Calibri/Carlito/Segoe UI/Aptos/Arial, Cambria/Caladea/Georgia/Times, and Consolas/Liberation Mono substitutes
- **Five document formats** in one tiny viewer: Word `.docx`, OpenDocument `.odt`, Rich Text `.rtf`, Markdown `.md`, and legacy Word `.doc`
- **Hardened parsers**: ZIP entry, size, and compression-ratio limits, plus bounded nesting for XML, RTF, Markdown, and `.doc`
- **Effortless workflow**: CLI launch (`ChibiDoc.exe file.odt`), drag-and-drop onto the window, zoom, in-document search, and keyboard navigation

## Supported Formats

| Format | What ChibiDoc reads |
| --- | --- |
| `.docx` | Word OOXML: headings and styles, alignment, bold/italic/underline/strike, colors, highlights, hyperlinks, lists, tables (including merged cells), PNG/JPEG images, borders, rules, page breaks, headers/footers, PAGE/NUMPAGES fields, and floating pictures |
| `.odt` | OpenDocument Text: `content.xml`, `styles.xml`, headings, paragraphs, character styles, alignment, lists, tables, embedded `Pictures/` images, page size/margins, master-page headers/footers, and page-number fields |
| `.rtf` | Rich Text Format: groups and control words, `\uN` Unicode, `\'hh` hex escapes (Windows-1252 and common ANSI code pages), font and color tables, bold/italic/underline/size, alignment, lists, and basic tables |
| `.md` / `.markdown` | Markdown: headings, paragraphs, bold/italic, inline code, fenced code blocks, blockquotes, ordered and unordered lists, horizontal rules, and tables |
| `.doc` | Word 97–2003 OLE compound files: FIB piece table (`WordDocument` + `0Table`/`1Table`), UTF-16LE and Windows-1252 text, paragraph and section breaks. Files that are actually RTF or HTML in disguise are opened automatically |

## Quick Install (Windows)

1. Download **`ChibiDoc-v0.3.0-windows-x64.zip`** from the [Releases page](https://github.com/djowvani/ChibiDoc/releases/latest).
2. Optionally verify the download against **`SHA256SUMS.txt`** from the same release (`sha256sum -c SHA256SUMS.txt` on Linux, or `Get-FileHash` on Windows).
3. Extract it anywhere — no installer and no administrator rights needed.
4. Run `ChibiDoc.exe`, or drag a `.docx`, `.odt`, `.rtf`, `.md`, or `.doc` file onto the window.

### Set as the default document viewer (1-click)

The release ZIP includes two ready-to-use scripts right next to `ChibiDoc.exe`:

- **`Set-As-Default-ChibiDoc.bat`** — registers `ChibiDoc.exe` for `.docx`, `.odt`, `.rtf`, `.md`, and `.doc` on your Windows user account (works from whatever folder you extracted to)
- **`Remove-Default-ChibiDoc.bat`** — removes the registration cleanly

PowerShell users can register a subset of extensions:

```powershell
powershell -ExecutionPolicy Bypass -File .\windows\register-chibidoc.ps1 -ExePath .\ChibiDoc.exe
powershell -ExecutionPolicy Bypass -File .\windows\register-chibidoc.ps1 -ExePath .\ChibiDoc.exe -Extensions .docx,.rtf
powershell -ExecutionPolicy Bypass -File .\windows\register-chibidoc.ps1 -Unregister
```

> **Tip for Windows 10/11:** If another app was previously locked as default, right-click the file → **Open with** → **Choose another app** → select **ChibiDoc** → **Always**.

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
ChibiDoc.exe C:\path\to\document.odt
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

[`samples/amostra.docx`](samples/amostra.docx) exercises headings, Portuguese accents, inline styles, lists, tables, images, and multi-page pagination. The format tests also cover `.odt`, `.rtf`, `.md`, and `.doc`.

```bash
cargo test
cargo run -- samples/amostra.docx
cargo run -- --screenshot preview.png samples/amostra.docx
```

## Architecture

- **Unified loader**: magic bytes plus extension choose the parser (`PK` ZIP for `.docx`/`.odt`, `{\rtf`, OLE `D0 CF 11 E0`, or UTF-8 text)
- **`zip` + `quick-xml`**: direct OOXML and OpenDocument parsing with graceful fallback on unknown tags
- **Safe ZIP reader**: shared limits for entry count, decompressed size, and compression ratio
- **Pure Rust readers** for RTF, Markdown, and Word 97–2003 piece tables
- **Custom typographic layout engine**: point-based pagination, borders, shading, lists, tables, image extents, headers/footers, and floating pictures
- **`fontdue`**: fast glyph rasterization using native system fonts
- **`tiny-skia` + `softbuffer` + `winit`**: native window & crisp software rendering with zero GPU/WebView overhead

## Scope & Limitations

ChibiDoc is focused on fast, clean **reading** (not editing). Headers, footers, page numbers, and floating pictures are shown in the page bands; floating text boxes, SmartArt, tracked changes, or embedded custom fonts may still appear simplified. Legacy `.doc` support extracts readable text, paragraph breaks, and basic tables rather than full Word 97 formatting.

## License

Released under the [MIT License](LICENSE).
