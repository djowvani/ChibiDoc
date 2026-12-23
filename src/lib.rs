//! Native multi-format document parser, layout engine, and page renderer.

pub mod chrome;
pub mod doc;
pub mod docx;
pub mod fonts;
pub mod layout;
pub mod load;
pub mod markdown;
pub mod model;
pub mod odt;
pub mod render;
pub mod rtf;
pub mod search;
pub mod zipsafe;

// GUI lives in the binary; the library stays headless for tests and tooling.

pub use docx::parse_docx_bytes;
pub use docx::parse_docx_path;
pub use fonts::FontSystem;
pub use layout::{layout_document, LaidDocument};
pub use load::{parse_document_bytes, parse_document_path};
pub use model::Document;
