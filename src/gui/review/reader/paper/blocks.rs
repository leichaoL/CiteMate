//! 阅读布局以段落下标回指核查结果。折叠只改变占用高度，原文和命中位置始终保留。
use super::*;
use std::collections::BTreeSet;
use std::ops::Range;

const PAD: f32 = 7.;
const HEAD: f32 = widgets::CONTROL_HEIGHT + 6.;

struct Row {
    range: Range<usize>,
    top: f32,
    bottom: f32,
}

struct Table {
    number: usize,
    cols: usize,
    rows: Vec<Row>,
    col_width: f32,
    cells: Vec<Rect>,
}

struct Block {
    range: Range<usize>,
    top: f32,
    bottom: f32,
    table: Option<Table>,
}

struct Page {
    blocks: Vec<Block>,
    height: f32,
}

fn table(body: &[Paragraph], i: usize) -> Option<usize> {
    body[i].table_cell.map(|c| c.table)
}

impl Table {
    fn measure(
        ui: &Ui,
        body: &[Paragraph],
        range: Range<usize>,
        width: f32,
        reading: u8,
        open: bool,
    ) -> (Self, f32) {
        let first = body[range.start].table_cell.unwrap();
        let col_width = (width / first.columns as f32).max(6. * reading as f32 + 2. * PAD);
        let mut grid = Self {
            number: first.table,
            cols: first.columns,
            rows: vec![],
            col_width,
            cells: vec![],
        };
        let mut y = 0.;
        let mut start = range.start;
        for row in
            body[range].chunk_by(|a, b| a.table_cell.unwrap().row == b.table_cell.unwrap().row)
        {
            let mut bottom = y;
            if open {
                let mut col = 0;
                let mut line = y;
                for p in row {
                    let c = p.table_cell.unwrap();
                    if c.column != col {
                        col = c.column;
                        line = y + PAD;
                    }
                    let w = col_width * c.span as f32 - 2. * PAD;
                    let h = layout(ui, p, w, reading).size().y;
                    let pos = egui::pos2((col - 1) as f32 * col_width + PAD, line);
                    grid.cells.push(Rect::from_min_size(pos, vec2(w, h)));
                    line += h + 3.;
                    bottom = bottom.max(line - 3. + PAD);
                }
            }
            grid.rows.push(Row {
                range: start..start + row.len(),
                top: y,
                bottom,
            });
            y = bottom;
            start += row.len();
        }
        let extra = if open && grid.width() > width + 0.5 {
            ui.spacing().scroll.bar_width + PAD
        } else {
            0.
        };
        (
            grid,
            if open {
                HEAD + y + extra
            } else {
                widgets::CONTROL_HEIGHT
            },
        )
    }

    fn width(&self) -> f32 {
        self.col_width * self.cols as f32
    }

    fn header(&self, ui: &mut Ui, marks: &[Vec<Mark>], area: Rect) -> bool {
        let mut n = 0;
        let mut suspects = 0;
        for mark in marks.iter().flatten() {
            match mark.kind {
                Kind::Suspect(_) => suspects += 1,
                Kind::Matched | Kind::Pending | Kind::Missing => n += 1,
                _ => {}
            }
        }
        let p = palette(ui);
        let action = if self.cells.is_empty() {
            "展开"
        } else {
            "收起"
        };
        let mut bar = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("header")
                .max_rect(area)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let clicked = bar
            .add(widgets::button(format!("{action}表格 {}", self.number)))
            .clicked();
        bar.colored_label(
            p.text_dim,
            format!("{} 行有文字 · {} 列", self.rows.len(), self.cols),
        );
        if n != 0 {
            bar.colored_label(p.text_dim, format!("引文 {n} 处"));
        }
        if suspects != 0 {
            bar.colored_label(p.status_ink(p.warning), format!("疑点 {suspects} 处"));
        }
        clicked
    }

    fn draw(
        &self,
        ui: &mut Ui,
        body: &[Paragraph],
        area: Rect,
        offset: f32,
        focus: Option<f32>,
        show: &mut impl FnMut(&mut Ui, usize, egui::Pos2, f32),
    ) {
        let mut grid = ui.new_child(egui::UiBuilder::new().id_salt("grid").max_rect(area));
        grid.shrink_clip_rect(area);
        let mut scroll = egui::ScrollArea::horizontal()
            .id_salt("columns")
            .auto_shrink([false, false])
            .content_margin(0);
        if let Some(x) = focus {
            scroll = scroll.horizontal_scroll_offset(
                (x - area.width() * 0.5).clamp(0., (self.width() - area.width()).max(0.)),
            );
        }
        scroll.show_viewport(&mut grid, |ui, viewport| {
            let width = self.width();
            ui.set_min_width(width);
            let origin = ui.max_rect().min - vec2(0., offset);
            let p = palette(ui);
            let pen = Stroke::new(1., p.border);
            let start = self.rows.partition_point(|r| r.bottom <= offset);
            for (n, row) in self
                .rows
                .iter()
                .enumerate()
                .skip(start)
                .take_while(|(_, r)| r.top < offset + area.height())
            {
                let rect = Rect::from_min_size(
                    origin + vec2(0., row.top),
                    vec2(width, row.bottom - row.top),
                );
                if n % 2 == 0 {
                    ui.painter()
                        .rect_filled(rect, 0., p.text.gamma_multiply(0.035));
                }
                ui.painter()
                    .rect_stroke(rect, 0., pen, egui::StrokeKind::Inside);
                // 空格仍占列，跨列单元格内部不画竖线。
                let left = (viewport.left() / self.col_width) as usize + 1;
                let right = ((viewport.right() / self.col_width) as usize + 1).min(self.cols);
                let mut merged = row
                    .range
                    .clone()
                    .map(|i| body[i].table_cell.unwrap())
                    .filter(|c| c.span > 1)
                    .peekable();
                for col in left..right {
                    while merged.peek().is_some_and(|c| c.column + c.span <= col + 1) {
                        merged.next();
                    }
                    if merged.peek().is_none_or(|c| c.column > col) {
                        let x = origin.x + col as f32 * self.col_width;
                        ui.painter().vline(x, rect.y_range(), pen);
                    }
                }
                for i in row.range.clone() {
                    let cell = self.cells[i - self.rows[0].range.start].translate(origin.to_vec2());
                    if ui.is_rect_visible(cell) {
                        show(ui, i, cell.min, cell.width());
                    }
                }
            }
        });
    }
}

impl Page {
    fn measure(
        ui: &Ui,
        body: &[Paragraph],
        width: f32,
        reading: u8,
        open: &BTreeSet<usize>,
    ) -> Self {
        let mut top = INSET;
        let mut blocks = vec![];
        let mut start = 0;
        while start < body.len() {
            let mut end = start + 1;
            let (grid, h) = if let Some(number) = table(body, start) {
                while end < body.len() && table(body, end) == Some(number) {
                    end += 1;
                }
                let (grid, h) =
                    Table::measure(ui, body, start..end, width, reading, open.contains(&start));
                (Some(grid), h)
            } else {
                let p = &body[start];
                (
                    None,
                    source_height(p) + layout(ui, p, width, reading).size().y,
                )
            };
            let bottom = top + h;
            blocks.push(Block {
                range: start..end,
                top,
                bottom,
                table: grid,
            });
            top = bottom + GAP;
            start = end;
        }
        Self {
            blocks,
            height: top + INSET - GAP,
        }
    }

    fn focus(
        &self,
        ui: &Ui,
        body: &[Paragraph],
        (i, mark): (usize, Mark),
        width: f32,
        reading: u8,
    ) -> egui::Pos2 {
        let block = &self.blocks[self.blocks.partition_point(|b| b.range.end <= i)];
        let (base, w) = if let Some(grid) = &block.table {
            let cell = grid.cells[i - block.range.start];
            (cell.min + vec2(0., block.top + HEAD), cell.width())
        } else {
            (egui::pos2(0., block.top + source_height(&body[i])), width)
        };
        let g = layout(ui, &body[i], w, reading);
        let mut first = None;
        fragments(&g, std::slice::from_ref(&mark), |_, _, r| {
            first.get_or_insert(r.center());
        });
        base + first.unwrap_or_default().to_vec2()
    }
}

#[derive(Clone, Default)]
struct State {
    open: BTreeSet<usize>,
    anchor: Option<f32>,
    cache: Option<(egui::Id, Arc<Page>)>,
}

pub(super) fn draw(
    ui: &mut Ui,
    body: &[Paragraph],
    marks: &[Vec<Mark>],
    target: Option<(usize, Mark)>,
    reading: u8,
    mut show: impl FnMut(&mut Ui, usize, egui::Pos2, f32),
) {
    // 外层 ID 已区分文稿、版本及选项。仅在主动跳转时展开，手动收起后不跟随旧选中项。
    let id = ui.make_persistent_id("paper_blocks");
    let mut state = ui
        .data_mut(|d| d.remove_temp::<State>(id))
        .unwrap_or_default();
    if let Some((i, _)) = target {
        if let Some(number) = table(body, i) {
            let mut start = i;
            while start > 0 && table(body, start - 1) == Some(number) {
                start -= 1;
            }
            state.open.insert(start);
        }
    }
    let width = ui.available_width() - ui.spacing().scroll.allocated_width() - 2. * INSET;
    let key = id.with((
        width.to_bits(),
        reading,
        ui.pixels_per_point().to_bits(),
        &state.open,
    ));
    if state.cache.as_ref().is_none_or(|(old, _)| *old != key) {
        state.cache = Some((
            key,
            Arc::new(Page::measure(ui, body, width, reading, &state.open)),
        ));
    }
    let page = &state.cache.as_ref().unwrap().1;
    let focus = target.map(|hit| page.focus(ui, body, hit, width, reading));
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("paper")
        .content_margin(0)
        .auto_shrink([false, false]);
    let available = ui.available_height();
    let anchor = state.anchor.take();
    if let Some(y) = focus.map(|f| f.y - 0.4 * available).or(anchor) {
        scroll = scroll.vertical_scroll_offset(y.clamp(0., (page.height - available).max(0.)));
    }
    scroll.show_viewport(ui, |ui, viewport| {
        ui.set_height(page.height);
        let origin = ui.max_rect().min + vec2(INSET, 0.);
        let first = page.blocks.partition_point(|b| b.bottom <= viewport.top());
        for block in page
            .blocks
            .iter()
            .skip(first)
            .take_while(|b| b.top < viewport.bottom())
        {
            let i = block.range.start;
            let top = origin + vec2(0., block.top);
            let Some(grid) = &block.table else {
                show(ui, i, top + vec2(0., source_height(&body[i])), width);
                continue;
            };
            // 长表滚动中保留收起入口，横向滚动仅作用于当前表格的可见部分。
            let head = viewport
                .top()
                .max(block.top)
                .min(block.bottom - widgets::CONTROL_HEIGHT);
            let rect = Rect::from_min_size(
                origin + vec2(0., head),
                vec2(width, widgets::CONTROL_HEIGHT),
            );
            let mut pane =
                ui.new_child(egui::UiBuilder::new().id_salt(("table", i)).max_rect(rect));
            if grid.header(&mut pane, &marks[block.range.clone()], rect) {
                if !state.open.remove(&i) {
                    state.open.insert(i);
                } else if block.top < viewport.top() {
                    state.anchor = Some((block.top - INSET).max(0.));
                }
                ui.ctx().request_repaint();
            }
            let height = block.bottom.min(viewport.bottom()) - head - HEAD;
            if height > 1. {
                let area = Rect::from_min_size(rect.min + vec2(0., HEAD), vec2(width, height));
                let x = focus
                    .filter(|_| target.is_some_and(|(t, _)| block.range.contains(&t)))
                    .map(|f| f.x);
                grid.draw(&mut pane, body, area, head - block.top, x, &mut show);
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, state));
}
