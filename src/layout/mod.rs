//! Paginated layout of the shared document model.

use crate::fonts::Face;
use crate::model::*;

pub mod fonts;
mod paginate;
mod table;

pub use paginate::layout_document;

#[derive(Clone, Debug)]
pub struct LaidDocument {
    pub page: PageSetup,
    pub pages: Vec<LaidPage>,
}

#[derive(Clone, Debug)]
pub struct LaidPage {
    pub items: Vec<LaidItem>,
}

#[derive(Clone, Debug)]
pub enum LaidItem {
    FillRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Rgb,
    },
    StrokeRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        width: f32,
        color: Rgb,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        width: f32,
        color: Rgb,
    },
    Text {
        x: f32,
        y: f32, // baseline
        text: String,
        face: Face,
        size_pt: f32,
        color: Rgb,
        underline: bool,
        strike: bool,
        hyperlink: Option<String>,
        width: f32,
    },
    Image {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rel_id: String,
    },
}
