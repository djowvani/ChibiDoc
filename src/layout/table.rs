//! Table layout.

use crate::fonts::FontSystem;
use crate::layout::paginate::{content_height_of_page, translate_item, LayoutEngine};
use crate::layout::{layout_document, LaidDocument, LaidItem};
use crate::model::*;

impl LayoutEngine<'_> {
    pub(super) fn layout_table(&mut self, table: &Table, x: f32, width: f32) {
        let cols = resolve_col_widths(table, width);
        let margin = table.cell_margin.max(2.0);
        self.cursor_y += 4.0;

        // Precompute vertical merge spans.
        let row_count = table.rows.len();
        let mut skip: Vec<Vec<bool>> = table
            .rows
            .iter()
            .map(|r| vec![false; r.cells.len()])
            .collect();

        for r in 0..row_count {
            let mut cidx = 0usize;
            let mut col = 0usize;
            while cidx < table.rows[r].cells.len() {
                let cell = &table.rows[r].cells[cidx];
                if cell.v_merge == VMerge::Continue {
                    skip[r][cidx] = true;
                }
                col += cell.grid_span.max(1) as usize;
                cidx += 1;
                let _ = col;
            }
        }

        for (ri, row) in table.rows.iter().enumerate() {
            // Measure row height.
            let mut col = 0usize;
            let mut row_h: f32 = row.height_pt.unwrap_or(0.0);
            let mut cell_layouts: Vec<(usize, f32, f32, LaidDocument)> = Vec::new();

            for (ci, cell) in row.cells.iter().enumerate() {
                let span = cell.grid_span.max(1) as usize;
                let mut cell_w = 0.0;
                for k in 0..span {
                    cell_w += cols.get(col + k).copied().unwrap_or(40.0);
                }
                if skip[ri][ci] {
                    col += span;
                    continue;
                }
                let inner_w = (cell_w - margin * 2.0).max(8.0);
                let nested = layout_cell_blocks(self.fonts, self.doc, &cell.blocks, inner_w);
                let mut h = nested
                    .pages
                    .first()
                    .map(|p| content_height_of_page(p, 0.0))
                    .unwrap_or(0.0);
                // If nested layout paginated, sum pages (rare in cells).
                if nested.pages.len() > 1 {
                    h = nested
                        .pages
                        .iter()
                        .map(|p| content_height_of_page(p, 0.0))
                        .sum();
                }
                h += margin * 2.0;
                row_h = row_h.max(h.max(16.0));
                cell_layouts.push((ci, cell_w, inner_w, nested));
                col += span;
            }

            // Avoid leaving a lone header row at the bottom of a page.
            let mut need = row_h;
            if ri == 0 && table.rows.len() > 1 {
                need += 16.0;
            }
            self.ensure_space(need);
            let row_top = self.cursor_y;
            let mut col = 0usize;
            let mut draw_x = x;

            for (ci, cell) in row.cells.iter().enumerate() {
                let span = cell.grid_span.max(1) as usize;
                let mut cell_w = 0.0;
                for k in 0..span {
                    cell_w += cols.get(col + k).copied().unwrap_or(40.0);
                }
                if skip[ri][ci] {
                    col += span;
                    draw_x += cell_w;
                    continue;
                }

                if let Some(color) = cell.shading {
                    self.current_items().push(LaidItem::FillRect {
                        x: draw_x,
                        y: row_top,
                        w: cell_w,
                        h: row_h,
                        color,
                    });
                }

                if let Some((_, _, _, nested)) = cell_layouts.iter().find(|(i, _, _, _)| *i == ci) {
                    let dx = draw_x + margin;
                    let dy = row_top + margin;
                    for page in &nested.pages {
                        for item in &page.items {
                            self.current_items().push(translate_item(item, dx, dy));
                        }
                    }
                }

                let first_row = ri == 0;
                let last_row = ri + 1 == table.rows.len();
                let first_col = col == 0;
                let last_col = col + span >= cols.len();
                let top = cell.borders.top.or(if first_row {
                    table.borders.top
                } else {
                    table.borders.inside_h
                });
                let bottom = cell.borders.bottom.or(if last_row {
                    table.borders.bottom
                } else {
                    table.borders.inside_h
                });
                let left = cell.borders.left.or(if first_col {
                    table.borders.left
                } else {
                    table.borders.inside_v
                });
                let right = cell.borders.right.or(if last_col {
                    table.borders.right
                } else {
                    table.borders.inside_v
                });
                let mut edge = |x1: f32, y1: f32, x2: f32, y2: f32, border: Option<Border>| {
                    let Some(border) = border else { return };
                    if border.color == Rgb::WHITE {
                        return;
                    }
                    self.current_items().push(LaidItem::Line {
                        x1,
                        y1,
                        x2,
                        y2,
                        width: border.width_pt,
                        color: border.color,
                    });
                };
                edge(draw_x, row_top, draw_x + cell_w, row_top, top);
                edge(
                    draw_x,
                    row_top + row_h,
                    draw_x + cell_w,
                    row_top + row_h,
                    bottom,
                );
                edge(draw_x, row_top, draw_x, row_top + row_h, left);
                edge(
                    draw_x + cell_w,
                    row_top,
                    draw_x + cell_w,
                    row_top + row_h,
                    right,
                );

                col += span;
                draw_x += cell_w;
            }

            self.cursor_y += row_h;
        }
        self.cursor_y += 8.0;
    }
}

pub(super) fn layout_cell_blocks(
    fonts: &FontSystem,
    doc: &Document,
    blocks: &[Block],
    width: f32,
) -> LaidDocument {
    // Layout cell content into a synthetic page with zero margins.
    let mut cell_doc = Document {
        page: PageSetup {
            width_pt: width,
            height_pt: 10_000.0,
            margin_top: 0.0,
            margin_right: 0.0,
            margin_bottom: 0.0,
            margin_left: 0.0,
            header_distance: 0.0,
            footer_distance: 0.0,
        },
        blocks: blocks.to_vec(),
        images: doc.images.clone(),
        bands: PageBands::default(),
    };
    // Avoid huge empty trailing space.
    let _ = &mut cell_doc;
    layout_document(&cell_doc, fonts)
}

pub(super) fn resolve_col_widths(table: &Table, avail: f32) -> Vec<f32> {
    if !table.col_widths.is_empty() {
        let sum: f32 = table.col_widths.iter().sum();
        if sum > 1.0 {
            let scale = if sum > avail { avail / sum } else { 1.0 };
            return table.col_widths.iter().map(|w| w * scale).collect();
        }
    }
    let cols = table
        .rows
        .iter()
        .map(|r| {
            r.cells
                .iter()
                .map(|c| c.grid_span.max(1) as usize)
                .sum::<usize>()
        })
        .max()
        .unwrap_or(1)
        .max(1);
    vec![avail / cols as f32; cols]
}
