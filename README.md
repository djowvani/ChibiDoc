# MiniDocViewer

MiniDocViewer is a native, ultra-lightweight `.docx` reader for Windows, written in Rust.

It opens a Word document and shows the pages immediately, in the same spirit as a PDF reader such as SumatraPDF: fast startup, low memory use, and a single `.exe` with no Electron, WebView2, LibreOffice, or Microsoft Word.

## Features

- Opens `.docx` (OOXML) directly, with no external tools
- Shows the document as paginated sheets (A4 by default, honoring `w:pgSz` / `w:pgMar`)
- Headings, styles, bold, italic, underline, strikethrough, colors, highlighting, and hyperlinks
- Bulleted and numbered lists, including nested levels
- Tables with borders, shading, and merged cells (`gridSpan`)
- Embedded PNG and JPEG images
- Paragraph borders and horizontal rules, with OOXML sizes interpreted in eighths of a point
- Page breaks and automatic pagination
- UTF-8 text, including Portuguese accents (`ç, ã, õ, á, é, í, ó, ú`)
- Drag and drop, `Ctrl+O`, zoom, search, and keyboard navigation

## Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| Open a file | `Ctrl+O` |
| Find | `Ctrl+F` |
| Next / previous match | `Enter` / `Shift+Enter` |
| Zoom | `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl` + mouse wheel |
| Fit to width | `Ctrl+W` or the **Ajustar** button |
| Previous / next page | `PageUp` / `PageDown` |
| Start / end | `Home` / `End` |
| Scroll | Arrow keys, mouse wheel |

A file can also be opened from the command line:

```bat
MiniDocViewer.exe C:\path\document.docx
```

Windows passes that same argument when a `.docx` file is opened with MiniDocViewer.

## Install from the release ZIP

1. Download `MiniDocViewer-v0.1.0-windows-x64.zip`.
2. Extract it to any folder. No installer and no administrator rights are required.
3. Run `MiniDocViewer.exe`, or drag a `.docx` file onto it.

The release build uses the Windows GUI subsystem, so opening a document does not flash a console window.

### Open `.docx` files with MiniDocViewer

Windows 10 and 11 protect the default-app choice with a user hash, so a script cannot silently replace Word. The ZIP includes two double-click scripts that work from whatever folder you extracted:

- `Set-As-Default-DOCX.bat` registers `MiniDocViewer.exe` for the current user, using the copy sitting next to the script.
- `Remove-Default-DOCX.bat` removes that registration.

After registering, if a `.docx` still opens in another program:

1. Right-click the `.docx` file.
2. Choose **Open with** → **Choose another app**.
3. Select **MiniDocViewer** and tick **Always use this app**.

You can also choose MiniDocViewer under **Settings → Apps → Default apps**.

## Build from source

### Windows

Prerequisites:

1. [Rust](https://rustup.rs/) (stable toolchain, MSVC)
2. Visual Studio Build Tools with the **Desktop development with C++** workload

```powershell
rustup default stable
cargo build --release
```

The executable is written to:

```text
target\release\MiniDocViewer.exe
```

The Windows build embeds `assets/minidocviewer.ico` in the executable, so Explorer, Alt+Tab, and Open with show the application icon.

### Cross-compile from Linux

```bash
sudo apt-get install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

The `.exe` is written to `target/x86_64-pc-windows-gnu/release/MiniDocViewer.exe`.

The release profile uses `lto`, `strip`, `codegen-units = 1`, and `opt-level = 3`.

## Sample and tests

[`samples/amostra.docx`](samples/amostra.docx) includes headings, Portuguese text, inline formatting, lists, a table, an image, and several pages.

```bash
cargo test
cargo run -- samples/amostra.docx
cargo run -- --screenshot preview.png samples/amostra.docx
cargo run -- --export-pages pages samples/amostra.docx
```

## Architecture

- `zip` + `quick-xml`: OOXML package reading
- Custom layout in typographic points, with pagination
- `fontdue`: glyph rasterization (Calibri/Carlito/Liberation/Segoe from the system)
- `tiny-skia` + `softbuffer` + `winit`: native window with software rendering, no GPU required

Unknown XML tags are ignored so real Word and Google Docs files do not crash the reader. Shading marked `w:val="nil"` is treated as no shading, even when a fill color is present.

## Limitations

This is a reader, not an editor. Headers and footers, floating text boxes, SmartArt, and complex embedded fonts may appear in simplified form. Body text, lists, tables, and images are the focus.

## License

MIT. See [LICENSE](LICENSE).
