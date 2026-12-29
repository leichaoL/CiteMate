use super::{AuditRow, DetailFilter};
use citemate::{CheckResult, RowCategory, SummaryStats};
use eframe::egui;

/// Precomputed text used by the results-page table and search box.
pub struct AuditDisplayRow {
    pub source_index: usize,
    pub search_text: String,
    pub detail: String,
    pub tooltip: String,
    pub raw_text: String,
    pub expanded_detail: String,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct LayoutKey {
    generation: u64,
    width: f32,
    reading: f32,
    pixels_per_point: f32,
}

#[derive(Default)]
struct TableLayout {
    key: LayoutKey,
    row_heights: Vec<f32>,
    base_heights: Vec<f32>,
    row_offsets: Vec<f32>,
}

#[derive(PartialEq, Eq)]
struct Search {
    query: String,
    category: Option<RowCategory>,
}

impl Search {
    fn new(query: &str, category: Option<RowCategory>) -> Self {
        Self {
            query: query.trim().to_lowercase(),
            category,
        }
    }

    fn matches(&self, display: &AuditDisplayRow, row: &AuditRow) -> bool {
        (self.category.is_none() || row.category() == self.category)
            && (self.query.is_empty() || display.search_text.contains(&self.query))
    }
}

pub struct ResultViewCache {
    pub rows: Vec<AuditDisplayRow>,
    pub drawn_rows: usize,
    pub reading: f32,
    pub visible_indices: Vec<usize>,
    pub stats: SummaryStats,
    pub csl_summary: Option<String>,
    filters: Option<(Search, DetailFilter)>,
    count_search: Option<Search>,
    filter_counts: [usize; 7],
    filter_generation: u64,
    layout: TableLayout,
    previous_layout: TableLayout,
    pub(super) scroll_y: Option<f32>,
    pub expanded: std::collections::HashSet<usize>,
    pub copied: Option<(usize, std::time::Instant)>,
}

impl ResultViewCache {
    pub(super) fn from_result(result: &CheckResult) -> Self {
        let paragraphs: std::collections::HashMap<_, _> = result
            .citations
            .iter()
            .map(|citation| {
                let p = &citation.paragraph;
                (
                    (
                        p.story.as_str(),
                        p.location.as_str(),
                        p.paragraph_id.as_str(),
                    ),
                    p.text.as_str(),
                )
            })
            .collect();
        let rows = result
            .rows
            .iter()
            .enumerate()
            .map(|(source_index, row)| {
                let detail = super::widgets::audit_detail(row);
                let tooltip = super::widgets::audit_detail_tooltip(row);
                let concise = row.concise_message();
                let context = paragraphs
                    .get(&(
                        row.story.as_str(),
                        row.location.as_str(),
                        row.paragraph_id.as_str(),
                    ))
                    .copied();
                let expanded_detail = super::widgets::audit_expanded_detail(row, context);
                let search_text = [
                    row.status.as_str(),
                    row.raw_text.as_str(),
                    row.message.as_str(),
                    concise.as_str(),
                    row.location.as_str(),
                    row.category.as_str(),
                    detail.as_str(),
                    tooltip.as_str(),
                    expanded_detail.as_str(),
                ]
                .join(" ")
                .to_lowercase();
                AuditDisplayRow {
                    source_index,
                    search_text,
                    detail,
                    tooltip,
                    raw_text: row.raw_text.clone(),
                    expanded_detail,
                }
            })
            .collect();

        let mut cache = Self {
            rows,
            drawn_rows: 0,
            reading: 14.,
            visible_indices: Vec::new(),
            stats: result.stats(),
            csl_summary: result.csl_summary().map(str::to_owned),
            filters: None,
            count_search: None,
            filter_counts: [0; 7],
            filter_generation: 0,
            layout: TableLayout::default(),
            previous_layout: TableLayout::default(),
            scroll_y: None,
            expanded: Default::default(),
            copied: None,
        };
        cache.sync_filters(&result.rows, "", DetailFilter::NeedsAttention, None);
        cache
    }

    /// Recompute visible row indices only when one of the filter values changes.
    /// Returns true when a recomputation occurred.
    pub(super) fn sync_filters(
        &mut self,
        rows: &[AuditRow],
        search_query: &str,
        status_filter: DetailFilter,
        category_filter: Option<RowCategory>,
    ) -> bool {
        let search = Search::new(search_query, category_filter);
        if self
            .filters
            .as_ref()
            .is_some_and(|(prev, status)| *prev == search && *status == status_filter)
        {
            return false;
        }

        self.visible_indices = self
            .rows
            .iter()
            .filter(|display| {
                let row = &rows[display.source_index];
                status_filter.matches(row) && search.matches(display, row)
            })
            .map(|display| display.source_index)
            .collect();
        self.filters = Some((search, status_filter));
        self.scroll_y = None;
        self.filter_generation = self.filter_generation.wrapping_add(1);
        true
    }

    /// 宽度、字号或缩放改变时，将顶部一行的阅读进度映射到新行高。
    pub(super) fn reflow_table(&mut self, ui: &egui::Ui, width: f32) -> Option<f32> {
        let old = self.layout.key;
        self.ensure_table_layout(ui, width);
        // 新筛选第一次显示时清掉旧表的滚动位置。展开或收起一行仍留在原处。
        let Some(y) = self.scroll_y else {
            return Some(0.);
        };
        if old == self.layout.key || old.generation != self.filter_generation || y == 0. {
            return None;
        }
        let from = &self.previous_layout.row_offsets;
        let to = &self.layout.row_offsets;
        let row = from
            .partition_point(|offset| *offset <= y)
            .saturating_sub(1)
            .min(self.visible_indices.len() - 1);
        Some(egui::remap_clamp(
            y,
            from[row]..=from[row + 1],
            to[row]..=to[row + 1],
        ))
    }

    /// 复用最近两种窗口宽度的行高和偏移。返回是否重新测量了全文。
    pub(super) fn ensure_table_layout(&mut self, ui: &egui::Ui, table_width: f32) -> bool {
        let key = LayoutKey {
            generation: self.filter_generation,
            width: table_width,
            reading: self.reading,
            pixels_per_point: ui.ctx().pixels_per_point(),
        };
        if self.layout.key == key {
            return false;
        }
        std::mem::swap(&mut self.layout, &mut self.previous_layout);
        let layout = &mut self.layout;
        if layout.key == key {
            return false;
        }

        let widths = super::widgets::column_widths_for_width(table_width, 12.0);
        let detail_width = widths[3];
        let raw_width = widths[2];
        layout.row_heights.clear();
        layout.base_heights.clear();
        layout.row_offsets.clear();
        layout.row_offsets.push(0.0);

        for source_index in &self.visible_indices {
            let detail = &self.rows[*source_index].detail;
            let detail_galley = egui::WidgetText::from(super::widgets::detail_job(
                detail,
                super::palette(ui).text,
                self.reading,
            ))
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Wrap),
                detail_width,
                egui::FontSelection::Default,
            );

            let raw_galley = egui::WidgetText::from(
                egui::RichText::new(&self.rows[*source_index].raw_text).size(self.reading - 1.),
            )
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Wrap),
                raw_width,
                egui::FontSelection::Default,
            );
            let content_height = detail_galley
                .size()
                .y
                .max(raw_galley.size().y)
                .max(2. * super::widgets::CONTROL_HEIGHT + super::widgets::CONTROL_GAP);
            layout.base_heights.push(content_height);
            let expanded_height = if self.expanded.contains(source_index) {
                let galley = egui::WidgetText::from(
                    egui::RichText::new(&self.rows[*source_index].expanded_detail)
                        .size(self.reading - 1.),
                )
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Wrap),
                    table_width - 24.0,
                    egui::FontSelection::Default,
                );
                galley.size().y + 16.0 + super::lookup::HEIGHT
            } else {
                0.0
            };
            let row_height = content_height + 12.0 + expanded_height;
            layout.row_heights.push(row_height);
            let separator = 1.0;
            let next_offset =
                layout.row_offsets.last().copied().unwrap_or_default() + row_height + separator;
            layout.row_offsets.push(next_offset);
        }

        if let Some(last) = layout.row_offsets.last_mut() {
            *last = (*last - 1.0).max(0.0);
        }
        layout.key = key;
        true
    }

    pub(super) fn table_total_height(&self) -> f32 {
        self.layout.row_offsets.last().copied().unwrap_or_default()
    }

    /// Return the visible local row range for a viewport in table-content coordinates.
    pub(super) fn visible_table_range(&self, viewport: egui::Rect) -> std::ops::Range<usize> {
        let count = self.visible_indices.len();
        if count == 0 {
            return 0..0;
        }

        // 嵌套 ScrollArea 在拖到末尾或继续滚轮时，viewport 可能短暂越过内容边界。
        // 先把视口投影回有效范围，避免虚拟化表格暂时返回空行而产生闪烁。
        let total_height = self.table_total_height();
        let viewport_height = viewport.height().max(0.0);
        let max_viewport_top = (total_height - viewport_height).max(0.0);
        let viewport_top = viewport.min.y.clamp(0.0, max_viewport_top);
        let viewport_bottom = (viewport_top + viewport_height).min(total_height);

        let first = self
            .layout
            .row_offsets
            .partition_point(|offset| *offset <= viewport_top)
            .saturating_sub(1)
            .min(count.saturating_sub(1));
        let mut last = self
            .layout
            .row_offsets
            .partition_point(|offset| *offset < viewport_bottom)
            .min(count);
        if last <= first {
            last = (first + 1).min(count);
        }
        first..last
    }

    pub(super) fn toggle_expanded(&mut self, source_index: usize) {
        if !self.expanded.remove(&source_index) {
            self.expanded.insert(source_index);
        }
        self.filter_generation = self.filter_generation.wrapping_add(1);
    }

    pub(super) fn base_height(&self, local_index: usize) -> f32 {
        self.layout
            .base_heights
            .get(local_index)
            .copied()
            .unwrap_or(52.0)
    }

    pub(super) fn filter_count(
        &mut self,
        rows: &[AuditRow],
        filter: DetailFilter,
        query: &str,
        category: Option<RowCategory>,
    ) -> usize {
        let search = Search::new(query, category);
        if self.count_search.as_ref() != Some(&search) {
            self.filter_counts = [0; 7];
            for display in &self.rows {
                let row = &rows[display.source_index];
                if search.matches(display, row) {
                    for (index, value) in DetailFilter::VALUES.iter().enumerate() {
                        self.filter_counts[index] += usize::from(value.matches(row));
                    }
                }
            }
            self.count_search = Some(search);
        }
        self.filter_counts[filter as usize]
    }

    pub(super) fn row_height(&self, local_index: usize) -> f32 {
        self.layout
            .row_heights
            .get(local_index)
            .copied()
            .unwrap_or(34.0)
    }

    pub(super) fn row_offset(&self, local_index: usize) -> f32 {
        self.layout
            .row_offsets
            .get(local_index)
            .copied()
            .unwrap_or_default()
    }
}

pub fn match_rate_text(stats: SummaryStats) -> String {
    if stats.total_citations == 0 {
        return "未检测到正文引文".to_owned();
    }
    let percentage = stats.matched as f64 / stats.total_citations as f64 * 100.0;
    format!(
        "{} / {}（{percentage:.1}%）",
        stats.matched, stats.total_citations
    )
}
