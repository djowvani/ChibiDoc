//! Native `.docx` parser, layout engine, and page renderer.

pub mod docx;
pub mod fonts;
pub mod layout;
pub mod model;
pub mod chrome;
pub mod render;
pub mod search;

// GUI lives in the binary; the library stays headless for tests and tooling.

pub use docx::parse_docx_bytes;
pub use docx::parse_docx_path;
pub use fonts::FontSystem;
pub use layout::{layout_document, LaidDocument};
pub use model::Document;
