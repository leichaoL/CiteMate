//! 引文高亮 DOCX 输出：把识别到的文内引文在**新** DOCX 中按状态分色，绝不修改原稿。
//!
//! 原理：重新解析 `word/document.xml`、`word/footnotes.xml`、`word/endnotes.xml`，
//! 用与提取阶段完全相同的遍历规则生成
//! “可见文本 → run 片段”映射，按引文在段落可见文本中的字节范围定位到 run；
//! 对需要部分高亮的纯文本 run 做拆分（前缀/高亮/后缀三段，复制 rPr），
//! 对整体高亮的 run 直接在 rPr 中插入与 UI 调色板一致的自定义底色；
//! 最后自写 XML 序列化器重建这些被高亮的 XML 部件，并把原 DOCX 的其余部件
//! （样式、关系、媒体等）原样复制到输出 ZIP。
//!
//! 只读原则：源 DOCX 只读，输出路径与输入路径相同会直接报错。

mod comments;
mod refresh;
use crate::output::HIGHLIGHT;
use anyhow::{Context, Result};
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

use crate::docx::flow::{visit_xml_parts, Notes, ParagraphNode};
use crate::docx::traversal::{visible_segments, SegmentKind as SegKind, TextSegment as Seg};
use crate::docx::xml::{
    direct_child, escape_attr, is_named, is_word_element, is_xml_marker, local_name, word_binding,
};
use crate::model::{Citation, CitationStatus, ReferenceEntry, RevisionView};

/// 高亮输出路径的默认规则：与 Word 文稿同目录、带时间戳，绝不覆盖原稿。
pub fn default_highlight_path(input: &Path) -> PathBuf {
    HIGHLIGHT.default_path(input)
}

/// 高亮输出的汇总统计。
#[derive(Debug, Clone)]
pub struct HighlightSummary {
    pub comments: usize,
    pub comments_skipped: usize,
    /// 成功定位并高亮的引文数。
    pub highlighted: usize,
    /// 未能高亮的引文数（缺少位置信息、run 含复杂内容或 XML 部件缺失等）。
    pub skipped: usize,
    /// 被标红的“未被引用”参考文献条目数。
    pub red_references: usize,
    /// 实际写入的高亮 DOCX 路径。
    pub output_path: PathBuf,
}

/// 高亮 DOCX 使用的三种语义色。
///
/// 颜色以 RGB 字节保存，便于直接写入 Word 的 `w:shd/@w:fill`。GUI 会把当前
/// 主题的状态色传入；CLI 等没有主题上下文的调用使用 `Default`（亮色主题色）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightPalette {
    pub success: [u8; 3],
    pub warning: [u8; 3],
    pub error: [u8; 3],
}

impl HighlightPalette {
    pub const fn new(success: [u8; 3], warning: [u8; 3], error: [u8; 3]) -> Self {
        Self {
            success,
            warning,
            error,
        }
    }

    fn color(self, semantic: &str) -> [u8; 3] {
        match semantic {
            "green" => self.success,
            "red" => self.error,
            _ => self.warning,
        }
    }
}

impl Default for HighlightPalette {
    fn default() -> Self {
        // 与 GUI 亮色主题的 success/warning/error 完全一致。
        Self::new([63, 143, 107], [168, 121, 46], [182, 92, 92])
    }
}

/// run 拆分后的一个输出片：一个 run 副本中的单个元素。
#[derive(Debug, Clone)]
struct RunPiece<'a, 'input> {
    node: Node<'a, 'input>,
    text: Option<String>,
    color: Option<&'static str>,
}

/// 序列化计划：按 run 节点 id 索引，整 run 高亮（带颜色）或拆分高亮。
#[derive(Debug, Default)]
struct SerializePlan<'a, 'input> {
    whole: HashMap<usize, &'static str>,
    splits: HashMap<usize, Vec<RunPiece<'a, 'input>>>,
}

/// run 内高亮区间（字节范围 + 颜色）。
type ColoredRange = (usize, usize, &'static str);

/// 引文高亮颜色：已匹配绿；能模糊匹配上（近似/歧义/有候选提示）黄；
/// 模糊匹配都找不到（缺失且无候选）才红。
pub fn citation_color(citation: &Citation) -> &'static str {
    if citation.format_issue {
        return "red";
    }
    match citation.status {
        CitationStatus::Matched => "green",
        CitationStatus::Missing => {
            // 候选提示（年份±1、et al. 人数差异、第二作者近似等）说明能模糊
            // 匹配到疑似条目，标黄待人工核对；完全没有候选才标红。
            if citation.candidate_reference_ids.is_empty() {
                "red"
            } else {
                "yellow"
            }
        }
        CitationStatus::Approximate
        | CitationStatus::Ambiguous
        | CitationStatus::Unmatched
        | CitationStatus::Unparseable => "yellow",
    }
}

/// 把识别到的引文高亮写入新 DOCX。`citations` 应来自同一文档的 `check_document` 结果
/// （其中 `span` 基于提取阶段的段落可见文本），`view` 须与核查时的修订视图一致，
/// 否则偏移会错位。源 DOCX 只读；输出路径已存在或与输入相同会报错。
pub fn write_highlighted_docx(
    source: &Path,
    output: &Path,
    citations: &[Citation],
    references: &[ReferenceEntry],
    view: RevisionView,
) -> Result<HighlightSummary> {
    write_highlighted_docx_with_palette_and_overwrite(
        source,
        output,
        citations,
        references,
        view,
        HighlightPalette::default(),
        false,
    )
}

/// 使用指定语义色把识别到的文内引文高亮写入新 DOCX。
///
/// `palette` 通常应来自 GUI 当前主题，以保证高亮文档与界面图例使用相同的 RGB 色值。
pub fn write_highlighted_docx_with_palette(
    source: &Path,
    output: &Path,
    citations: &[Citation],
    references: &[ReferenceEntry],
    view: RevisionView,
    palette: HighlightPalette,
) -> Result<HighlightSummary> {
    write_highlighted_docx_with_palette_and_overwrite(
        source, output, citations, references, view, palette, false,
    )
}

/// 在高亮写入前预检输出路径。`overwrite` 只允许覆盖已有输出文件，始终禁止
/// 覆盖输入 DOCX；GUI 用此函数在后台核查开始前尽早提示路径冲突。
pub fn preflight_highlight_path(output: &Path, input: &Path, overwrite: bool) -> Result<()> {
    HIGHLIGHT.preflight(output, input, overwrite)
}

/// 使用指定语义色把引文写入高亮 DOCX，并按显式开关决定是否允许覆盖已有输出文件。
///
/// 既有的 `write_highlighted_docx` 与 `write_highlighted_docx_with_palette` 保持默认
/// 不覆盖行为；只有 GUI 等明确提供覆盖确认的调用方才应传入 `overwrite = true`。
pub fn write_highlighted_docx_with_palette_and_overwrite(
    source: &Path,
    output: &Path,
    citations: &[Citation],
    references: &[ReferenceEntry],
    view: RevisionView,
    palette: HighlightPalette,
    overwrite: bool,
) -> Result<HighlightSummary> {
    write_docx(
        source,
        output,
        (citations, references),
        view,
        palette,
        overwrite,
        None,
    )
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CommentScope {
    #[default]
    Off,
    All,
    Links,
    Format,
}

#[derive(Debug, Default, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct ReviewOptions {
    pub issues_only: bool,
    pub comments: CommentScope,
}

impl From<bool> for ReviewOptions {
    fn from(enabled: bool) -> Self {
        Self {
            issues_only: false,
            comments: if enabled {
                CommentScope::All
            } else {
                CommentScope::Off
            },
        }
    }
}

pub fn write_review_docx(
    source: &Path,
    output: &Path,
    result: &crate::CheckResult,
    view: RevisionView,
    palette: HighlightPalette,
    overwrite: bool,
    options: impl Into<ReviewOptions>,
) -> Result<HighlightSummary> {
    write_docx(
        source,
        output,
        (&result.citations, &result.references),
        view,
        palette,
        overwrite,
        Some((result.rows.as_slice(), options.into())),
    )
}

fn write_docx(
    source: &Path,
    output: &Path,
    (citations, references): (&[Citation], &[ReferenceEntry]),
    view: RevisionView,
    palette: HighlightPalette,
    overwrite: bool,
    review: Option<(&[crate::AuditRow], ReviewOptions)>,
) -> Result<HighlightSummary> {
    let destination = HIGHLIGHT.prepare(output, source, overwrite)?;
    let mut archive = crate::docx::open_archive(source)?;
    let mut replacements = Parts::new();
    let mut input = refresh::prepare(&mut archive, &mut replacements, citations, references)?;
    let issues_only = review.is_some_and(|(_, o)| o.issues_only);
    let include =
        |c: &&Citation| !issues_only || c.status != CitationStatus::Matched || c.format_issue;
    let mut summary = HighlightSummary {
        comments: 0,
        comments_skipped: 0,
        highlighted: 0,
        skipped: citations.iter().filter(include).count(),
        red_references: 0,
        output_path: output.to_path_buf(),
    };
    let notes = if citations
        .iter()
        .any(|citation| citation.paragraph.note_type.is_some())
    {
        Notes::Available
    } else {
        Notes::Exclude
    };
    visit_xml_parts(
        |name| Ok(input.remove(name)),
        view,
        notes,
        |part, document, paragraphs| {
            let targets = citations
                .iter()
                .filter(include)
                .filter(|citation| citation.paragraph.note_type.as_deref() == part.note_type);
            let entries = if part.note_type.is_none() {
                references
            } else {
                &[]
            };
            let (plan, counts) = build_plan(&paragraphs, targets, entries, view);
            if !plan.whole.is_empty() || !plan.splits.is_empty() {
                replacements.insert(part.name, serialize_document(document, &plan, palette));
            }
            summary.highlighted += counts.highlighted;
            summary.skipped -= counts.highlighted;
            summary.red_references += counts.red_references;
        },
    )?;
    if let Some((rows, options)) = review.filter(|(_, o)| o.comments != CommentScope::Off) {
        (summary.comments, summary.comments_skipped) = comments::annotate(
            &mut archive,
            &mut replacements,
            citations,
            references,
            rows,
            view,
            options.comments,
        )?;
    }
    destination.write(|file| rewrite_zip(archive, file, &replacements))?;
    Ok(summary)
}

/// 排序并合并**重叠**的带色区间（相邻不重叠的区间保留各自颜色，避免同 run
/// 内不同状态的引文被合并成一个颜色）。重叠部分取更严重的颜色。
fn merge_ranges_colored(ranges: &mut Vec<ColoredRange>) -> Vec<ColoredRange> {
    ranges.sort_unstable_by_key(|(start, _, _)| *start);
    let mut merged: Vec<(usize, usize, &'static str)> = Vec::new();
    for (start, end, color) in ranges.drain(..) {
        if let Some(last) = merged.last_mut() {
            if start < last.1 {
                last.1 = last.1.max(end);
                last.2 = worse_color(last.2, color);
                continue;
            }
        }
        merged.push((start, end, color));
    }
    merged
}

/// 保留不属于 Word 的片段，跨越这些片段的引文需要整处跳过。
struct RunSpan<'s, 'a, 'input> {
    node: Node<'a, 'input>,
    segments: &'s [Seg<'a, 'input>],
    writable: bool,
}

impl RunSpan<'_, '_, '_> {
    fn has_word_text(&self) -> bool {
        self.writable && self.segments.iter().any(|s| s.kind == SegKind::Text)
    }

    fn start(&self) -> usize {
        self.segments[0].start
    }

    fn end(&self) -> usize {
        self.segments.last().unwrap().end
    }
}

fn paragraph_runs<'s, 'a, 'input>(
    paragraph: Node<'a, 'input>,
    segments: &'s [Seg<'a, 'input>],
) -> Vec<RunSpan<'s, 'a, 'input>> {
    let mut runs: Vec<RunSpan<'_, '_, '_>> = Vec::new();
    let mut seen = HashMap::new();
    let word = is_word_element(paragraph);
    for group in segments.chunk_by(|a, b| a.node.parent() == b.node.parent()) {
        let node = group[0].node.parent_element().unwrap();
        let run_in_paragraph = word
            && is_named(node, "r")
            && is_word_element(node)
            && node.ancestors().find(|p| is_named(*p, "p")) == Some(paragraph);
        let mut writable = run_in_paragraph && group.iter().all(|s| is_word_element(s.node));
        if run_in_paragraph {
            // 同一 run 的文字被图形文字隔开，不能把其中一段当作完整 run 改写。
            if let Some(previous) = seen.insert(node.id(), runs.len()) {
                runs[previous].writable = false;
                writable = false;
            }
        }
        runs.push(RunSpan {
            node,
            segments: group,
            writable,
        });
    }
    runs
}

fn covered_runs(
    runs: &[RunSpan<'_, '_, '_>],
    start: usize,
    end: usize,
) -> Option<std::ops::Range<usize>> {
    let first = runs.partition_point(|run| run.end() <= start);
    let after = runs.partition_point(|run| run.start() < end);
    (first < after && runs[first..after].iter().all(|run| run.writable)).then_some(first..after)
}

/// run 是否可以拆分（除 rPr、文本元素与无语义的分页标记外无其他内容；含图片、
/// 脚注引用等有语义内容的 run 不可拆，以免拆分破坏文档结构）。
fn run_splittable(run: Node<'_, '_>, segments: &[Seg<'_, '_>], start: usize, end: usize) -> bool {
    // 仅当确实切进文字元素时，才会打断其中的 XML 注释或处理指令。
    for segment in segments {
        let inside = |at: usize| segment.start < at && at < segment.end;
        if (inside(start) || inside(end)) && segment.node.children().any(is_xml_marker) {
            return false;
        }
    }
    run.children().filter(Node::is_element).all(|child| {
        if child.tag_name().namespace() != run.tag_name().namespace() {
            return false;
        }
        match local_name(child) {
            "rPr" => !child.descendants().any(is_xml_marker),
            "t" | "delText" | "tab" | "br" | "cr" | "noBreakHyphen" | "lastRenderedPageBreak" => {
                true
            }
            _ => false,
        }
    })
}

/// 颜色区间相对于 run，文字切片始终使用段落中的完整可见文本。
fn build_pieces<'a, 'input>(
    segs: &[Seg<'a, 'input>],
    ranges: &[ColoredRange],
    paragraph: &str,
) -> Vec<RunPiece<'a, 'input>> {
    let mut pieces = Vec::new();
    let base = segs[0].start;
    for seg in segs {
        let start = seg.start - base;
        let end = seg.end - base;
        let mut push = |from, to, color| {
            let split = seg.kind == SegKind::Text && (from != start || to != end);
            pieces.push(RunPiece {
                node: seg.node,
                text: split.then(|| paragraph[base + from..base + to].to_owned()),
                color,
            });
        };
        let mut cursor = start;
        for &(left, right, color) in ranges {
            if right <= cursor {
                continue;
            }
            if left >= end {
                break;
            }
            if left > cursor {
                push(cursor, left, None);
                cursor = left;
            }
            let stop = right.min(end);
            push(cursor, stop, Some(color));
            cursor = stop;
        }
        if cursor < end {
            push(cursor, end, None);
        }
    }
    pieces
}

/// 引文高亮颜色的严重程度排序：红（缺失）> 黄（不确定）> 绿（已匹配）。
/// 同一 span/run 被多条不同状态引文覆盖时，取最严重的颜色。
fn worse_color(current: &'static str, candidate: &'static str) -> &'static str {
    let rank = |color: &str| match color {
        "red" => 2,
        "yellow" => 1,
        _ => 0,
    };
    if rank(candidate) > rank(current) {
        candidate
    } else {
        current
    }
}

/// 构建序列化计划：引文按状态分色高亮（绿/红/黄），未被引用的参考文献段落标红。
fn build_plan<'a, 'input, 'citation, I>(
    paragraphs: &[ParagraphNode<'a, 'input>],
    citations: I,
    references: &[ReferenceEntry],
    view: RevisionView,
) -> (SerializePlan<'a, 'input>, HighlightSummary)
where
    I: IntoIterator<Item = &'citation Citation>,
{
    let mut plan = SerializePlan::default();
    let mut highlighted = 0usize;
    let mut skipped = 0usize;

    // 块序号在每个部件内递增，直接按序号索引，位置不依赖展示文字。
    let mut by_paragraph: HashMap<usize, Vec<&Citation>> = HashMap::new();
    for citation in citations {
        by_paragraph
            .entry(citation.paragraph.block_index)
            .or_default()
            .push(citation);
    }
    for paragraph_node in paragraphs {
        let Some(targets) = by_paragraph.remove(&paragraph_node.block_index) else {
            continue;
        };
        let (text, segments) = visible_segments(paragraph_node.node, view);
        let mut spans = Vec::new();
        for citation in targets {
            let Some((start, end)) = citation.span else {
                skipped += 1;
                continue;
            };
            if citation.paragraph.root_order != Some(paragraph_node.root_order)
                || citation.paragraph.text != text
                || start >= end
                || text.get(start..end).is_none()
            {
                skipped += 1;
                continue;
            }
            spans.push((start, end, citation_color(citation)));
        }
        // 同一 span 的多条引文（如 `[2, 4]` 展开）颜色可能不同，取最严重者。
        let mut span_colors: HashMap<(usize, usize), &'static str> = HashMap::new();
        for &(start, end, color) in &spans {
            span_colors
                .entry((start, end))
                .and_modify(|existing| *existing = worse_color(existing, color))
                .or_insert(color);
        }
        for (start, end, color) in &mut spans {
            *color = span_colors[&(*start, *end)];
        }

        let runs = paragraph_runs(paragraph_node.node, &segments);
        let mut run_ranges = vec![Vec::new(); runs.len()];
        for (start, end, color) in spans {
            let Some(range) = covered_runs(&runs, start, end) else {
                skipped += 1;
                continue;
            };
            let covered = &runs[range.clone()];
            if covered.iter().any(|run| {
                let partial = start > run.start() || end < run.end();
                partial && !run_splittable(run.node, run.segments, start, end)
            }) {
                skipped += 1;
                continue;
            }
            for (ranges, run) in run_ranges[range].iter_mut().zip(covered) {
                ranges.push((
                    start.saturating_sub(run.start()),
                    end.min(run.end()) - run.start(),
                    color,
                ));
            }
            highlighted += 1;
        }

        for (run, mut ranges) in runs.into_iter().zip(run_ranges) {
            if ranges.is_empty() {
                continue;
            }
            let run_len = run.end() - run.start();
            let merged = merge_ranges_colored(&mut ranges);
            let id = run.node.id().get_usize();
            if merged.len() == 1 && merged[0].0 == 0 && merged[0].1 == run_len {
                plan.whole.insert(id, merged[0].2);
            } else {
                plan.splits
                    .insert(id, build_pieces(run.segments, &merged, &text));
            }
        }
    }

    skipped += by_paragraph.values().map(Vec::len).sum::<usize>();
    let top_level: HashMap<_, _> = paragraphs
        .iter()
        .filter(|p| p.is_top_level)
        .map(|p| (p.paragraph_id(), p))
        .collect();
    let mut red_references = 0usize;
    for reference in references.iter().filter(|entry| entry.used_by.is_empty()) {
        let mut marked = false;
        for paragraph_id in &reference.paragraph_ids {
            if let Some(paragraph_node) = top_level.get(paragraph_id) {
                let (_, segments) = visible_segments(paragraph_node.node, view);
                for run in paragraph_runs(paragraph_node.node, &segments) {
                    if run.has_word_text() {
                        plan.whole.insert(run.node.id().get_usize(), "red");
                        marked = true;
                    }
                }
            }
        }
        if marked {
            red_references += 1;
        }
    }

    let summary = HighlightSummary {
        comments: 0,
        comments_skipped: 0,
        highlighted,
        skipped,
        red_references,
        output_path: PathBuf::new(),
    };
    (plan, summary)
}

/// 重建 document.xml：输出 XML 声明 + 递归序列化树，遇计划中的 run 做拆分/高亮。
fn serialize_document<'a, 'input>(
    document: &Document<'input>,
    plan: &SerializePlan<'a, 'input>,
    palette: HighlightPalette,
) -> String {
    let mut out = String::new();
    out.push_str(xml_declaration(document));
    serialize_node(document.root_element(), plan, palette, &mut out);
    out
}

/// 原样保留文档开头的 XML 声明（Word 标准为 UTF-8 + standalone）。
fn xml_declaration<'input>(document: &Document<'input>) -> &'input str {
    let input = document.input_text();
    if input.starts_with("<?xml") {
        if let Some(end) = input.find("?>") {
            return &input[..end + 2];
        }
    }
    ""
}

fn serialize_node<'a, 'input>(
    node: Node<'_, 'input>,
    plan: &SerializePlan<'a, 'input>,
    palette: HighlightPalette,
    out: &mut String,
) {
    if !node.is_element() {
        write_non_element(node, out);
        return;
    }
    if local_name(node) == "r" {
        if let Some(pieces) = plan.splits.get(&node.id().get_usize()) {
            write_split_run(node, pieces, palette, out);
            return;
        }
        if let Some(color) = plan.whole.get(&node.id().get_usize()) {
            write_whole_run(node, color, plan, palette, out);
            return;
        }
    }
    if !node.has_children() {
        write_self_closing(node, out);
        return;
    }
    write_start_tag(node, out);
    for child in node.children() {
        serialize_node(child, plan, palette, out);
    }
    write_end_tag(node, out);
}

/// 输出任意节点（元素递归、非元素按类型）。供“原样复制”路径使用，不参与高亮计划。
fn write_node_raw(node: Node<'_, '_>, out: &mut String) {
    if node.is_element() {
        if !node.has_children() {
            write_self_closing(node, out);
            return;
        }
        write_start_tag(node, out);
        for child in node.children() {
            write_node_raw(child, out);
        }
        write_end_tag(node, out);
    } else {
        write_non_element(node, out);
    }
}

/// 输出非元素节点：文本（转义）、注释、处理指令。
/// （roxmltree 0.20 不区分 CDATA，其内容已并入文本节点，转义输出语义等价。）
fn write_non_element(node: Node<'_, '_>, out: &mut String) {
    if node.is_comment() {
        out.push_str("<!--");
        out.push_str(node.text().unwrap_or_default());
        out.push_str("-->");
    } else if node.is_pi() {
        out.push_str(&node.document().input_text()[node.range()]);
    } else {
        // 文本节点：& < > 必须转义，其余（含制表符/换行）按原样保留。
        out.push_str(&escape_text(node.text().unwrap_or_default()));
    }
}

fn write_start_tag(node: Node<'_, '_>, out: &mut String) {
    write_open_prefix(node, out);
    out.push('>');
}

/// 写出来源元素的名称及本层声明，拆分生成的新片段也需要这些绑定。
fn write_name_and_namespaces(node: Node<'_, '_>, out: &mut String) {
    let tag = node.tag_name();
    out.push('<');
    write_qualified_name(tag.namespace(), tag.name(), node, out);
    write_namespaces(node, out);
}

fn write_open_prefix(node: Node<'_, '_>, out: &mut String) {
    write_name_and_namespaces(node, out);
    for attribute in node.attributes() {
        out.push(' ');
        out.push_str(&node.document().input_text()[attribute.range_qname()]);
        out.push_str("=\"");
        out.push_str(&escape_attr(attribute.value()));
        out.push('"');
    }
}

// 相同作用域下无需重写继承的声明。前缀重绑定时仍逐项核对前缀和 URI。
fn write_namespaces(node: Node<'_, '_>, out: &mut String) {
    if node
        .parent()
        .is_some_and(|parent| node.namespaces().eq(parent.namespaces()))
    {
        return;
    }
    for namespace in node.namespaces() {
        let inherited = node.parent().is_some_and(|parent| {
            parent.namespaces().any(|existing| {
                existing.name() == namespace.name() && existing.uri() == namespace.uri()
            })
        });
        if inherited {
            continue;
        }
        out.push(' ');
        match namespace.name() {
            Some(prefix) => {
                out.push_str("xmlns:");
                out.push_str(prefix);
            }
            None => out.push_str("xmlns"),
        }
        out.push_str("=\"");
        out.push_str(&escape_attr(namespace.uri()));
        out.push('"');
    }
}

/// 输出自闭合标签 `<标签 属性.../>`。
fn write_self_closing(node: Node<'_, '_>, out: &mut String) {
    write_open_prefix(node, out);
    out.push_str("/>");
}

/// 输出“前缀:本地名”。roxmltree 只给 URI 与本地名，前缀按当前节点作用域查找；
/// 无前缀（默认命名空间或未绑定）时只输出本地名。
fn write_qualified_name(namespace: Option<&str>, name: &str, node: Node<'_, '_>, out: &mut String) {
    if let Some(uri) = namespace {
        if let Some(prefix) = node.lookup_prefix(uri) {
            out.push_str(prefix);
            out.push(':');
        }
    }
    out.push_str(name);
}

fn write_end_tag(node: Node<'_, '_>, out: &mut String) {
    let tag = node.tag_name();
    out.push_str("</");
    write_qualified_name(tag.namespace(), tag.name(), node, out);
    out.push('>');
}

fn run_properties<'a, 'input>(run: Node<'a, 'input>) -> Option<Node<'a, 'input>> {
    run.children().find(|child| {
        is_named(*child, "rPr") && child.tag_name().namespace() == run.tag_name().namespace()
    })
}

fn write_run_start(
    run: Node<'_, '_>,
    properties: Option<Node<'_, '_>>,
    color: Option<&str>,
    palette: HighlightPalette,
    out: &mut String,
) {
    write_name_and_namespaces(run, out);
    out.push('>');
    if let Some(color) = color {
        write_shaded_properties(run, properties, color, palette, out);
    } else if let Some(rpr) = properties {
        write_node_raw(rpr, out);
    }
}

fn write_shaded_properties(
    run: Node<'_, '_>,
    properties: Option<Node<'_, '_>>,
    color: &str,
    palette: HighlightPalette,
    out: &mut String,
) {
    let binding = word_binding(properties.unwrap_or(run));
    let mut original = None;
    let shade_binding = if let Some(rpr) = properties {
        write_start_tag(rpr, out);
        for child in rpr.children() {
            if is_word_element(child) && is_named(child, "shd") {
                original = Some(child);
            } else {
                write_node_raw(child, out);
            }
        }
        binding.as_str()
    } else {
        out.push_str("<w:rPr");
        out.push_str(&binding);
        out.push('>');
        ""
    };
    let [red, green, blue] = palette.color(color);
    let fill = format!("{red:02X}{green:02X}{blue:02X}");
    let mark = refresh::shade_mark(&fill, original);
    out.push_str(&format!(
        r#"<w:shd{shade_binding} w:val="clear" w:color="auto" w:fill="{fill}"{mark}/>"#
    ));
    if let Some(rpr) = properties {
        write_end_tag(rpr, out);
    } else {
        out.push_str("</w:rPr>");
    }
}

fn write_whole_run<'a, 'input>(
    node: Node<'_, 'input>,
    color: &str,
    plan: &SerializePlan<'a, 'input>,
    palette: HighlightPalette,
    out: &mut String,
) {
    let properties = run_properties(node);
    write_name_and_namespaces(node, out);
    out.push('>');
    if properties.is_none() {
        write_shaded_properties(node, None, color, palette, out);
    }
    for child in node.children() {
        if Some(child) == properties {
            write_shaded_properties(node, properties, color, palette, out);
        } else {
            // 内嵌文本框有自己的段落和配色。
            serialize_node(child, plan, palette, out);
        }
    }
    write_end_tag(node, out);
}

// 按原节点顺序消费片段。分页标记、注释及处理指令各保留一次。
fn write_split_run<'a, 'input>(
    node: Node<'a, 'input>,
    pieces: &[RunPiece<'a, 'input>],
    palette: HighlightPalette,
    out: &mut String,
) {
    let properties = run_properties(node);
    let mut remaining = pieces.iter().peekable();
    for child in node.children() {
        if !child.is_element() {
            write_non_element(child, out);
            continue;
        }
        if Some(child) == properties {
            continue;
        }
        if remaining.peek().is_none_or(|piece| piece.node != child) {
            write_run_start(node, properties, None, palette, out);
            write_node_raw(child, out);
            write_end_tag(node, out);
            continue;
        }
        while let Some(piece) = remaining.next_if(|piece| piece.node == child) {
            write_run_start(node, properties, piece.color, palette, out);
            if let Some(text) = &piece.text {
                write_name_and_namespaces(child, out);
                if needs_preserve(text) {
                    out.push_str(" xml:space=\"preserve\"");
                }
                out.push('>');
                out.push_str(&escape_text(text));
                write_end_tag(child, out);
            } else {
                write_node_raw(child, out);
            }
            write_end_tag(node, out);
        }
    }
    debug_assert!(remaining.next().is_none());
}

/// 切割后的文本以空白开头/结尾时需要 `xml:space="preserve"`，否则 Word 会折叠空白。
fn needs_preserve(text: &str) -> bool {
    text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace)
}

fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

type Parts = BTreeMap<&'static str, String>;

/// 重写 ZIP：其余部件原样复制，指定的 XML 部件替换为高亮版本。
fn rewrite_zip(
    mut archive: ZipArchive<impl Read + std::io::Seek>,
    out_file: &mut File,
    replacements: &Parts,
) -> Result<()> {
    let mut writer = zip::ZipWriter::new(out_file);
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .with_context(|| format!("无法读取 DOCX 部件索引 {index}"))?;
        let name = entry.name()?.into_owned();
        let Some(replacement) = replacements.get(name.as_str()) else {
            writer
                .raw_copy_file(entry)
                .with_context(|| format!("无法复制部件 {name}"))?;
            continue;
        };
        // 保留原压缩方法；压缩级别仅对 Deflated 有效（Stored 条目设置级别会报错）。
        let mut options =
            zip::write::SimpleFileOptions::default().compression_method(entry.compression());
        if entry.compression() == zip::CompressionMethod::Deflated {
            options = options.compression_level(Some(6));
        }
        writer
            .start_file(&name, options)
            .with_context(|| format!("无法写入部件 {name}"))?;
        writer
            .write_all(replacement.as_bytes())
            .with_context(|| format!("无法写入高亮后的 DOCX 部件 {name}"))?;
    }
    for (name, xml) in replacements
        .iter()
        .filter(|(name, _)| archive.index_for_name(name).is_none())
    {
        writer.start_file(*name, zip::write::SimpleFileOptions::default())?;
        writer.write_all(xml.as_bytes())?;
    }
    writer.finish().context("无法完成 DOCX 压缩写入")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docx::flow::collect_paragraph_nodes;
    use crate::model::Paragraph;

    fn parse(xml: &'static str) -> Document<'static> {
        Document::parse(xml).expect("测试 XML 应可解析")
    }

    fn test_paragraph(text: &str, block_index: usize, root_order: Option<usize>) -> Paragraph {
        Paragraph {
            text: text.to_owned(),
            story: "正文".to_owned(),
            location: format!("正文段落 {}", root_order.unwrap_or(0) + 1),
            block_index,
            root_order,
            is_top_level: true,
            style_id: None,
            outline_level: None,
            auto_number: None,
            paragraph_id: String::new(),
            note_type: None,
            superscript_spans: Vec::new(),
            table_cell: None,
            field_codes: Vec::new(),
            section: String::new(),
        }
    }

    #[test]
    fn serialization_preserves_namespaces_prefixes_and_escapes() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<w:p><w:r><w:t xml:space="preserve">A &amp; B &lt;x&gt;</w:t></w:r></w:p>
</w:document>"#;
        let document = parse(xml);
        let plan = SerializePlan::default();
        let out = serialize_document(&document, &plan, HighlightPalette::default());

        assert!(out.starts_with("<?xml version=\"1.0\""));
        assert!(out
            .contains("xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\""));
        assert!(out.contains(
            "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\""
        ));
        assert!(out.contains(
            "<w:p><w:r><w:t xml:space=\"preserve\">A &amp; B &lt;x&gt;</w:t></w:r></w:p>"
        ));
        // 重建结果必须仍是合法 XML
        Document::parse(&out).expect("重建的 XML 应可解析");
    }

    #[test]
    fn namespace_changes_preserve_bindings_and_attributes() {
        let xml = concat!(
            r#"<root xmlns="urn:base" xmlns:m="urn:old" xmlns:r="urn:rel">"#,
            r#"<m:before r:id="1"/>"#,
            r#"<section xmlns:m="urn:new&amp;x" m:title="A &amp; B">"#,
            r#"<m:inner xmlns:m="urn:new&amp;x" r:id="2"/>"#,
            r#"<clear xmlns=""><child/></clear>"#,
            r#"<more xmlns:alias="urn:rel" alias:id="3"/>"#,
            r#"</section><m:after r:id="4"/></root>"#,
        );
        let out = serialize_document(
            &parse(xml),
            &SerializePlan::default(),
            HighlightPalette::default(),
        );
        assert_eq!(
            out,
            xml.replace(r#"<m:inner xmlns:m="urn:new&amp;x""#, "<m:inner")
        );
        let read = Document::parse(&out).unwrap();
        let find = |name: &str| read.descendants().find(|n| n.has_tag_name(name)).unwrap();
        assert_eq!(find("inner").tag_name().namespace(), Some("urn:new&x"));
        assert_eq!(
            find("section").attribute(("urn:new&x", "title")),
            Some("A & B")
        );
        assert_eq!(find("child").lookup_namespace_uri(None), Some(""));
        assert_eq!(find("more").tag_name().namespace(), Some("urn:base"));
        assert_eq!(find("more").attribute(("urn:rel", "id")), Some("3"));
        assert_eq!(find("after").tag_name().namespace(), Some("urn:old"));
    }

    #[test]
    fn namespace_changes_survive_a_split_run() {
        let start = concat!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:x="urn:one">"#,
            r#"<w:body><w:p xmlns:x="urn:two" x:id="1">"#,
        );
        let end = r#"</w:p><w:p x:id="2"/></w:body></w:document>"#;
        let xml = format!(r#"{start}<w:r><w:rPr><x:mark/></w:rPr><w:t>[1]文</w:t></w:r>{end}"#);
        let doc = Document::parse(&xml).unwrap();
        let paragraph = doc.descendants().find(|n| is_named(*n, "p")).unwrap();
        let (text, segments) = visible_segments(paragraph, RevisionView::Final);
        let run = segments[0].node.parent().unwrap();
        let pieces = build_pieces(&segments, &[(0, 3, "green")], &text);
        let plan = SerializePlan {
            splits: HashMap::from([(run.id().get_usize(), pieces)]),
            ..SerializePlan::default()
        };
        let out = serialize_document(&doc, &plan, HighlightPalette::default());
        let first = format!(
            r#"<w:r><w:rPr><x:mark/><w:shd w:val="clear" w:color="auto" w:fill="3F8F6B"{}/></w:rPr><w:t>[1]</w:t></w:r>"#,
            refresh::shade_mark("3F8F6B", None)
        );
        let last = "<w:r><w:rPr><x:mark/></w:rPr><w:t>文</w:t></w:r>";
        assert_eq!(out, format!("{start}{first}{last}{end}"));
        let read = Document::parse(&out).unwrap();
        assert_eq!(
            read.descendants()
                .filter(|n| n.has_tag_name(("urn:two", "mark")))
                .count(),
            2
        );
        assert!(read
            .descendants()
            .any(|n| n.attribute(("urn:one", "id")) == Some("2")));
    }

    #[test]
    fn whole_run_highlight_adds_ui_color_shading() {
        let xml = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>abc</w:t></w:r></w:p></w:body></w:document>"#;
        let document = parse(xml);
        let run = document
            .descendants()
            .find(|node| is_named(*node, "r"))
            .expect("应找到 run");
        let plan = SerializePlan {
            whole: HashMap::from([(run.id().get_usize(), "yellow")]),
            ..SerializePlan::default()
        };
        let palette = HighlightPalette::new([1, 2, 3], [4, 5, 6], [7, 8, 9]);
        let out = serialize_document(&document, &plan, palette);
        assert!(out.contains(&format!(
            "<w:r><w:rPr><w:b/><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"040506\"{}/></w:rPr><w:t>abc</w:t></w:r>",refresh::shade_mark("040506",None))
        ));
        // 无 rPr 的 run 也能整体高亮
        let xml2 = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>x</w:t></w:r></w:p></w:body></w:document>"#;
        let document2 = parse(xml2);
        let run2 = document2
            .descendants()
            .find(|node| is_named(*node, "r"))
            .expect("应找到 run");
        let plan2 = SerializePlan {
            whole: HashMap::from([(run2.id().get_usize(), "yellow")]),
            ..SerializePlan::default()
        };
        let out2 = serialize_document(&document2, &plan2, palette);
        assert!(
            out2.contains(&format!("<w:r><w:rPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"040506\"{}/></w:rPr><w:t>x</w:t></w:r>",refresh::shade_mark("040506",None)))
        );
    }

    #[test]
    fn partial_run_split_keeps_text_and_marks_highlight() {
        let xml = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Smith (2020) said</w:t></w:r></w:p></w:body></w:document>"#;
        let document = parse(xml);
        let paragraph_node = document
            .descendants()
            .find(|node| is_named(*node, "p"))
            .expect("应找到段落");
        let (text, segments) = visible_segments(paragraph_node, RevisionView::Final);
        assert_eq!(text, "Smith (2020) said");
        let run = segments[0].node.parent().expect("文字片段节点缺少父元素");
        // 高亮 "Smith (2020)"（12 字节：5 字母 + 空格 + 括号 + 4 数字 + 括号）
        let ranges = vec![(0, 12, "green")];
        let pieces = build_pieces(&segments, &ranges, &text);
        assert_eq!(pieces.len(), 2, "应切成高亮 + 未高亮两片");
        assert_eq!(pieces[0].color, Some("green"));
        assert_eq!(pieces[0].text.as_deref(), Some("Smith (2020)"));
        assert_eq!(pieces[1].color, None);
        assert_eq!(pieces[1].text.as_deref(), Some(" said"));

        let plan = SerializePlan {
            splits: HashMap::from([(run.id().get_usize(), pieces)]),
            ..SerializePlan::default()
        };
        let out = serialize_document(&document, &plan, HighlightPalette::default());
        assert!(out.contains("<w:t>Smith (2020)</w:t>"));
        assert!(out.contains(&format!(
            "<w:r><w:rPr><w:b/><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"3F8F6B\"{}/></w:rPr><w:t>Smith (2020)</w:t></w:r>",refresh::shade_mark("3F8F6B",None))
        ));
        // 后缀 " said" 以空格开头，切割后必须保留 xml:space="preserve"。
        assert!(
            out.contains("<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\"> said</w:t></w:r>")
        );
        Document::parse(&out).expect("拆分后的 XML 应可解析");
    }

    #[test]
    fn split_piece_adds_space_preserve_for_trimmed_text() {
        let xml = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>ab cd</w:t></w:r></w:p></w:body></w:document>"#;
        let document = parse(xml);
        let paragraph_node = document
            .descendants()
            .find(|node| is_named(*node, "p"))
            .expect("应找到段落");
        let (text, segments) = visible_segments(paragraph_node, RevisionView::Final);
        assert_eq!(text, "ab cd");
        let run = segments[0].node.parent().expect("文字片段节点缺少父元素");
        // 高亮 "b "（字节 1..=2，以空格结尾）：切割出的中间片必须以空格结尾，
        // 需要 xml:space="preserve" 防止 Word 折叠尾部空白。
        let ranges = vec![(1, 3, "yellow")];
        let pieces = build_pieces(&segments, &ranges, &text);
        assert_eq!(pieces.len(), 3);
        assert_eq!(pieces[0].text.as_deref(), Some("a"));
        assert_eq!(pieces[1].text.as_deref(), Some("b "));
        assert_eq!(pieces[1].color, Some("yellow"));
        assert_eq!(pieces[2].text.as_deref(), Some("cd"));
        let plan = SerializePlan {
            splits: HashMap::from([(run.id().get_usize(), pieces)]),
            ..SerializePlan::default()
        };
        let out = serialize_document(&document, &plan, HighlightPalette::default());
        assert!(
            out.contains("<w:t xml:space=\"preserve\">b </w:t>"),
            "切割后首尾空白的文本必须保留空白"
        );
        // 中间空格（"b c" 的中间空格）不需要 preserve。
        let ranges_mid = vec![(1, 4, "yellow")];
        let pieces_mid = build_pieces(&segments, &ranges_mid, &text);
        let plan_mid = SerializePlan {
            splits: HashMap::from([(run.id().get_usize(), pieces_mid)]),
            ..SerializePlan::default()
        };
        let out_mid = serialize_document(&document, &plan_mid, HighlightPalette::default());
        assert!(
            out_mid.contains("<w:t>b c</w:t>"),
            "中间空格不需要 xml:space=\"preserve\""
        );
        assert!(!out_mid.contains("xml:space=\"preserve\""));
        Document::parse(&out).expect("拆分后的 XML 应可解析");
    }

    #[test]
    fn merge_ranges_merges_overlaps_and_keeps_order() {
        // 重叠区间合并（颜色取更严重），相邻不重叠区间保留各自颜色。
        let mut ranges = vec![
            (10, 15, "green"),
            (0, 5, "red"),
            (5, 12, "yellow"),
            (20, 22, "red"),
        ];
        let merged = merge_ranges_colored(&mut ranges);
        assert_eq!(
            merged,
            vec![(0, 5, "red"), (5, 15, "yellow"), (20, 22, "red")]
        );
    }

    #[test]
    fn paragraph_walk_order_matches_extractor_block_index() {
        // 正文段落(块1) + 表格(块2,3) + 文本框段落(块4)：块序号与 DocxExtractor 一致。
        let xml = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:r><w:t>first</w:t></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>cell1</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p><w:r><w:t>cell2</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:r><w:t>outer</w:t></w:r><w:r><w:rPr><w:rStyle w:val="a"/></w:rPr><w:pict><v:shape xmlns:v="urn:schemas-microsoft-com:vml"><v:textbox><w:txbxContent><w:p><w:r><w:t>boxed</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>
</w:body></w:document>"#;
        let document = parse(xml);
        let body = direct_child(document.root_element(), "body").expect("应找到 body");
        let nodes = collect_paragraph_nodes(body, RevisionView::Final);
        let summaries: Vec<(usize, usize, String)> = nodes
            .iter()
            .map(|item| {
                let text = visible_segments(item.node, RevisionView::Final).0;
                (item.root_order, item.block_index, text)
            })
            .collect();
        assert_eq!(
            summaries,
            vec![
                (0, 1, "first".to_owned()),
                (1, 2, "cell1".to_owned()),
                (1, 3, "cell2".to_owned()),
                (2, 4, "outer".to_owned()),
                (2, 5, "boxed".to_owned()),
            ]
        );
    }

    #[test]
    fn highlight_summary_counts_spans_and_missing_locations() {
        // 构造段落文本 + 有效 span；无 span 与定位不到的段落应计入 skipped。
        let mut citation = Citation {
            citation_id: 1,
            raw: "（张三，2020）".to_owned(),
            paragraph: test_paragraph("（张三，2020）的结论。", 1, Some(0)).into(),
            kind: "括号式".to_owned(),
            source_format: crate::CitationFormat::AuthorYear,
            initials: Vec::new(),
            alternative_first: None,
            authors: vec!["张三".to_owned()],
            year: Some("2020".to_owned()),
            et_al: false,
            number: None,
            status: crate::model::CitationStatus::Unmatched,
            matched_reference_ids: Vec::new(),
            candidate_reference_ids: Vec::new(),
            message: String::new(),
            // “张三，2020”在文本中的字节范围（须落在字符边界）。
            span: Some((3, 16)),
            evidence: None,
            format_issue: false,
        };
        let xml = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>（张三，2020）的结论。</w:t></w:r></w:p></w:body></w:document>"#;
        let document = parse(xml);
        let body = direct_child(document.root_element(), "body").expect("应找到 body");
        let paragraphs = collect_paragraph_nodes(body, RevisionView::Final);
        let (plan, summary) = build_plan(
            &paragraphs,
            std::slice::from_ref(&citation),
            &[],
            RevisionView::Final,
        );
        assert_eq!(summary.highlighted, 1);
        assert_eq!(summary.skipped, 0);
        assert_eq!(plan.whole.len() + plan.splits.len(), 1);

        // 无 span 的引文计入 skipped
        citation.span = None;
        let (_, summary) = build_plan(
            &paragraphs,
            std::slice::from_ref(&citation),
            &[],
            RevisionView::Final,
        );
        assert_eq!(summary.highlighted, 0);
        assert_eq!(summary.skipped, 1);
    }
}
