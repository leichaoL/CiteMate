//! 确定的局部标点可复制建议。作者和年份只对照，不推断事实。
use super::*;
use citemate::FormatRule;
use identity::InitialIssue;

fn final_period(r: &Issue) -> Option<String> {
    if r.evidence.kind == Some(AuditKind::CslBibliography)
        && r.evidence.rules == [FormatRule::FinalPunctuation('.')]
    {
        return r.raw.strip_suffix('。').map(|text| format!("{text}."));
    }
    None
}

fn highlighted(ui: &mut egui::Ui, text: &str, token: &str) {
    let span = if token.is_empty() {
        None
    } else {
        text.find(token).map(|i| (i, i + token.len()))
    };
    passage(ui, text, span);
}

fn passage(ui: &mut egui::Ui, text: &str, span: Option<(usize, usize)>) {
    let (a, b) = span.unwrap_or((0, 0));
    let p = palette(ui);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    let glass = glass::enabled(ui.ctx()) && a < b;
    let fill = if glass {
        p.mark.gamma_multiply(0.74)
    } else {
        p.mark
    };
    let underline = egui::Stroke::new(2.0_f32, p.accent);
    for (part, marked) in [
        (&text[..a], false),
        (&text[a..b], true),
        (&text[b..], false),
    ] {
        if part.is_empty() {
            continue;
        }
        job.append(
            part,
            0.,
            egui::TextFormat {
                font_id: font.clone(),
                line_height: Some((font.size * 1.55).round()),
                color: p.text,
                background: if marked && !glass {
                    fill
                } else {
                    egui::Color32::TRANSPARENT
                },
                underline: if marked {
                    underline
                } else {
                    egui::Stroke::NONE
                },
                ..Default::default()
            },
        );
    }
    if glass {
        let first = text[..a].chars().count();
        let last = first + text[a..b].chars().count();
        mark_passage(ui, job, fill, first..last);
    } else {
        ui.label(job);
    }
}

/// 复用标签的排版结果，底标只覆盖每一行里实际命中的字形。
fn mark_passage(
    ui: &mut egui::Ui,
    mut job: egui::text::LayoutJob,
    fill: egui::Color32,
    span: std::ops::Range<usize>,
) {
    job.wrap.max_width = ui.available_width();
    let galley = ui.painter().layout_job(job);
    let slot = ui.painter().add(egui::Shape::Noop);
    let label = ui.label(galley.clone());
    let mut marks = Vec::new();
    let mut start = 0;
    for row in &galley.rows {
        let first = span.start.saturating_sub(start);
        let end = span.end.saturating_sub(start).min(row.glyphs.len());
        start += row.glyphs.len() + usize::from(row.ends_with_newline);
        if first >= end {
            continue;
        }
        let rect = row
            .rect()
            .with_min_x(row.pos.x + row.glyphs[first].pos.x - 1.)
            .with_max_x(row.pos.x + row.glyphs[end - 1].max_x() + 1.)
            .shrink2(egui::vec2(0., 1.))
            .translate(label.rect.min.to_vec2());
        marks.push(egui::Shape::rect_filled(rect, 4., fill));
    }
    ui.painter().set(slot, egui::Shape::Vec(marks));
}

// 短摘录没有段落位置。同一姓名出现多次时不猜位置，保留原始大小写。
fn unique_token<'a>(text: &'a str, token: &str) -> &'a str {
    let lower = text.to_ascii_lowercase();
    let mut positions = lower.match_indices(token);
    match (positions.next(), positions.next()) {
        (Some((i, _)), None) => &text[i..i + token.len()],
        _ => "",
    }
}

fn signal<'a>(res: &'a CheckResult, row: &'a AuditRow, issue: &'a Issue) -> &'a str {
    let rules = &issue.evidence.rules;
    if rules
        .iter()
        .any(|r| matches!(r, FormatRule::YearDelimiter(_)))
    {
        return if row.raw_text.contains(',') {
            ","
        } else {
            "，"
        };
    }
    if rules
        .iter()
        .any(|r| matches!(r, FormatRule::FinalPunctuation(_)))
    {
        return row
            .raw_text
            .char_indices()
            .last()
            .map_or("", |(i, _)| &row.raw_text[i..]);
    }
    if let Some(id) = row.citation_id {
        let c = &res.citations[id - 1];
        let year = c.year.as_deref().unwrap_or("");
        if issue.evidence.year_differs() {
            return year;
        }
        if let Some(name) = issue.evidence.differing_author() {
            // 键已折叠重音和连字符。排除同键的其他作者和更长姓名中的片段。
            let single = c.authors.iter().filter(|s| *s == name).count() == 1;
            let whole = issue
                .raw
                .split([' ', ',', '，', '、', '和', '与', '&', '(', '（', ')', '）'])
                .any(|s| s.eq_ignore_ascii_case(name));
            if !single || !whole {
                return "";
            }
            return unique_token(&issue.raw, name);
        }
        if issue.evidence.author_count_differs() {
            if !c.et_al {
                return "";
            }
            let byline = issue
                .raw
                .split(year)
                .next()
                .unwrap()
                .trim_end_matches([' ', ',', '(']);
            for mark in ["等人", "等", "et al.", "et al"] {
                if byline.to_ascii_lowercase().ends_with(mark) {
                    return unique_token(&issue.raw, mark);
                }
            }
            return "";
        }
        return match issue.evidence.initial_issue() {
            Some(InitialIssue::Conflict(token)) => {
                unique_token(&issue.raw, &token.to_ascii_lowercase())
            }
            Some(InitialIssue::Unconfirmed) => "",
            None => year,
        };
    }
    if let Some(id) = row.single_reference_id() {
        let Some(item) = id.checked_sub(1).and_then(|i| res.references.get(i)) else {
            return "";
        };
        let pages = rules.iter().any(|r| {
            matches!(
                r,
                FormatRule::PageRange(_)
                    | FormatRule::MissingPages
                    | FormatRule::SpaceBeforePages(_)
            )
        });
        let year = rules.iter().any(|r| {
            matches!(
                r,
                FormatRule::YearBeforeTitle(_)
                    | FormatRule::YearOrder { .. }
                    | FormatRule::YearAsciiParentheses
                    | FormatRule::YearWideParentheses
                    | FormatRule::YearWithoutParentheses
            )
        });
        if pages && !year {
            return res.bibliography[id - 1].pages.as_deref().unwrap_or("");
        }
        return item.year.as_deref().unwrap_or("");
    }
    ""
}

fn sentence(text: &str, (a, b): (usize, usize)) -> (&str, (usize, usize)) {
    let stops = ['。', '？', '！', '\n'];
    let start = text[..a]
        .rmatch_indices(stops)
        .next()
        .map_or(0, |(i, c)| i + c.len());
    let end = text[b..]
        .match_indices(stops)
        .next()
        .map_or(text.len(), |(i, c)| b + i + c.len());
    (&text[start..end], (a - start, b - start))
}

// 数字组展开后仍共用原范围。只标出完整、唯一且确实写出的编号。
fn number_span(text: &str, number: i32) -> Option<(usize, usize)> {
    use std::sync::LazyLock;
    use unicode_normalization::UnicodeNormalization;
    static DIGITS: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"[0-9０-９]+").unwrap());
    let n = number.to_string();
    let mut hits = DIGITS
        .find_iter(text)
        .filter(|m| m.as_str().nfkc().eq(n.chars()));
    let hit = hits.next()?;
    hits.next().is_none().then_some((hit.start(), hit.end()))
}

fn excerpt_mark(
    res: &CheckResult,
    r: &Issue,
    cite: &citemate::Citation,
    range: (usize, usize),
) -> Option<(usize, usize)> {
    if !matches!(r.evidence.kind, Some(AuditKind::Citation(_))) {
        return Some(range);
    }
    let (a, b) = range;
    let text = &cite.paragraph.text[a..b];
    if let Some(n) = cite.number {
        return number_span(text, n).map(|(i, j)| (a + i, a + j));
    }
    match r.evidence.initial_issue() {
        Some(InitialIssue::Conflict(token)) => return cite.initial_span(token),
        Some(InitialIssue::Unconfirmed) => return None,
        None => {}
    }
    if cite.candidate_reference_ids.len() != 1
        || !(r.evidence.year_differs()
            || r.evidence.differing_author().is_some()
            || r.evidence.author_count_differs())
    {
        return Some(range);
    }
    let token = signal(res, &res.rows[r.row_index], r);
    let hit = unique_token(text, &token.to_ascii_lowercase());
    if hit.is_empty() {
        return None;
    }
    let start = a + text.find(hit).unwrap();
    Some((start, start + hit.len()))
}

// 清单先给下一步，完整理由仍在“依据与上下文”。候选仅作对照。
pub(super) fn guidance(res: &CheckResult, r: &Issue, paired: bool) -> Option<String> {
    use citemate::{CandidateEvidence, CandidateHint};
    let row = &res.rows[r.row_index];
    let action = match row.kind()? {
        AuditKind::Reference(ReferenceStatus::Uncited) if paired => {
            "这条文献仍是候选，请和同组引文核对出处。".into()
        }
        AuditKind::Reference(ReferenceStatus::Uncited) => {
            "未找到严格对应的引文。请在全文查找作者、题名或编号，确认是否引用。".into()
        }
        AuditKind::PossibleMiss => r.reason.clone(),
        AuditKind::Citation(status) => {
            let cite = &res.citations[row.citation_id? - 1];
            match (cite.number, cite.candidate_reference_ids.as_slice()) {
                (Some(n), _) if status == CitationStatus::Ambiguous => {
                    format!("文末编号 {n} 重复。请按题名核实这一处的出处，再统一编号。")
                }
                (Some(n), _) if status == CitationStatus::Missing => {
                    format!("文末没有编号 {n}。请核对正文编号与文末是否漏列。")
                }
                (_, []) if status == CitationStatus::Missing => {
                    "未找到对应条目。请核实署名和年份，确认漏列后再补入文末。".into()
                }
                (_, [id]) if r.evidence.year_differs() => {
                    let cited = cite.year.as_deref()?;
                    let found = res.references[*id - 1].year.as_deref()?;
                    format!("正文写 {cited}，候选写 {found}。请核对所引版本。")
                }
                _ if matches!(
                    row.candidate_evidence(),
                    Some(CandidateEvidence::MissingSuffix { .. })
                ) =>
                {
                    "同年有多篇文献。请按题名核对年份后的字母。".into()
                }
                (_, [_, _, ..]) => "有多条候选。请逐条核对题名和署名，确认实际出处。".into(),
                (_, [_]) if r.evidence.author_count_differs() => {
                    "作者人数不一致。请对照完整署名，核实是否省略了作者。".into()
                }
                (_, [_]) if r.evidence.initial_issue().is_some() => {
                    "请核对作者全名和首字母，区分同姓作者。".into()
                }
                (_, [_]) if r.evidence.differing_author().is_some() => {
                    "署名不同。请核对作者拼写、人数和次序。".into()
                }
                (_, [_])
                    if matches!(row.candidate_evidence(), Some(CandidateEvidence::Hints(hints))
                    if hints.iter().any(|(_, hint)| matches!(hint, CandidateHint::OrganizationAbbreviations(_)))) =>
                {
                    "正文使用机构简称。请核对机构全称和文献题名。".into()
                }
                (_, [_]) => "请对照候选核实署名、年份和题名。".into(),
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(action)
}

pub(super) enum Source {
    Single,
    Primary,
    Related,
}

pub(super) fn excerpt(ui: &mut egui::Ui, res: &CheckResult, r: &Issue, source: Source) {
    if let Some(b) = comparison::for_issue(res, r) {
        comparison::original(ui, b);
        return;
    }
    let row = &res.rows[r.row_index];
    let paired = !matches!(source, Source::Single);
    let label = if r.uncited() && paired {
        "文末候选"
    } else if row.category() == Some(RowCategory::Reference) {
        "文末原文"
    } else if row.citation_id.is_some() {
        "引文原句"
    } else {
        "原文"
    };
    let p = palette(ui);
    ui.horizontal_top(|ui| {
        ui.add_sized(
            [106., 22.],
            egui::Label::new(egui::RichText::new(label).size(13.).color(p.text_dim))
                .halign(egui::Align::Min),
        );
        ui.vertical(|ui| {
            if let Some(hint) = guidance(res, r, paired) {
                if let Some(context) = widgets::source_context(&r.section, &r.location) {
                    ui.small(context);
                }
                if !(r.uncited() && matches!(source, Source::Related)) {
                    ui.label(egui::RichText::new(hint).color(p.accent));
                }
            }
            if let Some(id) = row.citation_id {
                let cite = &res.citations[id - 1];
                if let Some(range) = cite.span {
                    let (text, span) = sentence(&cite.paragraph.text, range);
                    let offset = range.0 - span.0;
                    let mark =
                        excerpt_mark(res, r, cite, range).map(|(a, b)| (a - offset, b - offset));
                    passage(ui, text, mark);
                    return;
                }
            }
            highlighted(ui, &r.raw, signal(res, row, r));
        });
    });
}

pub(super) fn detail(ui: &mut egui::Ui, res: &CheckResult, r: &Issue, paired: bool) {
    let row = &res.rows[r.row_index];
    ui.horizontal_wrapped(|ui| {
        ui.label(&r.status);
        if let Some(context) = widgets::source_context(&r.section, &r.location) {
            ui.small(context);
        }
    });
    if let Some(id) = row.citation_id {
        let c = &res.citations[id - 1];
        if c.paragraph.text != r.raw {
            passage(ui, &c.paragraph.text, c.span);
        }
    }
    if !(paired && r.uncited()) {
        ui.label(&r.reason);
    }
}

fn annotation(
    ui: &mut egui::Ui,
    res: &CheckResult,
    r: &Issue,
    paired: bool,
    choice: &mut editing::Choice,
) {
    let p = palette(ui);
    if r.evidence.kind != Some(AuditKind::CslCitation)
        || res.rows[r.row_index].citation_suggestion.is_some()
    {
        ui.label(egui::RichText::new(&r.reason).color(p.text_dim));
    }
    if !paired {
        summary(ui, res, r, choice);
    }
}

pub(super) fn summary(
    ui: &mut egui::Ui,
    res: &CheckResult,
    r: &Issue,
    choice: &mut editing::Choice,
) {
    let p = palette(ui);
    if !r.related.is_empty() && r.raw != r.related {
        ui.label(&r.related);
    }
    if r.evidence.kind == Some(AuditKind::CslCitation) {
        let row = &res.rows[r.row_index];
        if let Some(s) = &row.citation_suggestion {
            comparison::citation(ui, &r.raw, s, r.row_index, choice);
        } else {
            ui.label(format!("需人工复核　{}", r.reason));
        }
    } else if let Some(s) = final_period(r) {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(&s).color(p.accent));
            if ui.add(widgets::button("复制建议写法")).clicked() {
                ui.ctx().copy_text(s);
            }
        });
    }
}

impl Desk {
    pub(super) fn margin_view(
        &mut self,
        ui: &mut egui::Ui,
        res: &CheckResult,
        height: f32,
        choice: &mut editing::Choice,
        library: Option<&Report>,
    ) {
        let p = palette(ui);
        let ids = self.sources();
        let paired = ids.len() > 1;
        let width = ui.available_width();
        let left = width - (width * 0.4).clamp(350., 560.);
        let seam = ui.cursor().left() + left;
        let top = ui.cursor().top();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.horizontal_top(|ui| {
                for (side, w) in [(false, left), (true, width - left)] {
                    let fill = if side {
                        glass::detail_fill(ui)
                    } else {
                        glass::sheet(ui)
                    };
                    let pad = if side { 18 } else { 24 };
                    egui::Frame::new()
                        .fill(fill)
                        .corner_radius(12.)
                        .inner_margin(egui::Margin::same(pad))
                        .show(ui, |ui| {
                            ui.set_width(w - 2. * pad as f32);
                            let h = height - 2. * pad as f32;
                            ui.set_height(h);
                            ui.spacing_mut().item_spacing.x = 9.;
                            self.reading_style(ui);
                            let key = ("passage", side, self.version, &self.now.options, &ids);
                            // 只延续左栏已滚到的末尾。新滚动区默认也算贴底，须先有正偏移。
                            let previous = egui::scroll_area::State::load(
                                ui.ctx(),
                                ui.make_persistent_id(egui::IdSalt::new(key)),
                            )
                            .map_or(0., |s| s.clamped_offset().y);
                            let follow_end = !side && previous > 0.;
                            let area = egui::ScrollArea::vertical()
                                .id_salt(key)
                                .stick_to_bottom(follow_end)
                                .max_height(h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        let mut inline = library;
                                        for &i in &ids {
                                            let r = &self.now.issues[i];
                                            let candidate = paired && r.uncited();
                                            if candidate && !side {
                                                continue;
                                            }
                                            ui.push_id(i, |ui| {
                                                let r = &self.now.issues[i];
                                                let row = &res.rows[r.row_index];
                                                if candidate {
                                                    ui.separator();
                                                    ui.label("文末候选　未被引用");
                                                    highlighted(ui, &r.raw, signal(res, row, r));
                                                    self.source_actions(ui, res, i);
                                                } else if side {
                                                    ui.label(&r.status);
                                                    if let Some(b) = comparison::for_issue(res, r) {
                                                        ui.label(&r.reason);
                                                        comparison::suggestion(
                                                            ui,
                                                            b,
                                                            &self.journal,
                                                            choice,
                                                        );
                                                    } else {
                                                        annotation(ui, res, r, paired, choice);
                                                    }
                                                    if let Some(report) = inline.take() {
                                                        self.library_evidence(
                                                            ui, res, &ids, report,
                                                        );
                                                    }
                                                    lookup::row(ui, res, row);
                                                } else {
                                                    if let Some(context) = widgets::source_context(
                                                        &r.section,
                                                        &r.location,
                                                    ) {
                                                        ui.small(context);
                                                    }
                                                    if let Some(b) = comparison::for_issue(res, r) {
                                                        comparison::original(ui, b);
                                                    } else if let Some(id) = row.citation_id {
                                                        let c = &res.citations[id - 1];
                                                        passage(ui, &c.paragraph.text, c.span);
                                                        if c.span.is_none()
                                                            && c.paragraph.text != r.raw
                                                        {
                                                            ui.label(&r.raw);
                                                        }
                                                    } else {
                                                        highlighted(
                                                            ui,
                                                            &r.raw,
                                                            signal(res, row, r),
                                                        );
                                                    }
                                                    self.source_actions(ui, res, i);
                                                }
                                                ui.add_space(12.);
                                            });
                                        }
                                    });
                                });
                            if follow_end && area.state.clamped_offset().y != previous {
                                ui.request_repaint();
                            }
                        });
                }
            });
        });
        ui.painter().vline(
            seam,
            top..=top + height,
            egui::Stroke::new(1.0_f32, p.divider),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_evidence_marks_only_a_unique_explicit_conflict() {
        let doc = super::super::behavior::check(
            &[
                "J. B. Miller (2010) reports.",
                "See (J.-B. Cole, 2011; J． Lee, 2012).",
                "A. West and A. King (2013) report.",
                "T. C. Han (2014) reports.",
                "Miller, T. Cole (2015) report.",
                "J. Jones (2016) reports.",
                "参考文献",
                "Miller, J. D. (2010). One.",
                "Cole, C. (2011). Two.",
                "Lee, A. (2012). Three.",
                "West, A., &amp; King, B. (2013). Four.",
                "Han, T. (2014). Five.",
                "Miller, J., &amp; Cole, T. (2015). Six.",
                "Jones, A. (2016). Seven.",
                "Jones (2016). Eight.",
            ],
            CslMode::Off,
        );
        let list = Snapshot::new(&doc.result, &doc.options);
        assert_eq!(doc.result.citations.len(), 7);
        assert_eq!(doc.result.citations[6].candidate_reference_ids, [7, 8]);
        for (i, text) in ["J. B.", "J.-B.", "J.", "", "", "", ""].iter().enumerate() {
            let issue = list
                .issues
                .iter()
                .find(|r| doc.result.rows[r.row_index].citation_id == Some(i + 1))
                .unwrap();
            let row = &doc.result.rows[issue.row_index];
            assert_eq!(signal(&doc.result, row, issue), *text, "{}", issue.raw);
        }
        assert_eq!(
            (doc.result.stats().matched, doc.result.stats().cited),
            (0, 0)
        );
    }

    #[test]
    fn candidate_guidance_preserves_missing_and_ambiguous_cases_and_the_full_report_title() {
        let doc = super::super::behavior::check(
            &[
                "Reports (GEC 2014; MTC 2020; Unlisted 2022).",
                "See Research Report on Island’s Ports (2021).",
                "References",
                "Global Energy Council (GEC). 2014. Renewable supply.",
                "Marine Trade Committee (MTC). 2020. Ports.",
                "Market Trends Council (MTC). 2020. Transport.",
            ],
            CslMode::Off,
        );
        let r = &doc.result;
        let mut list = Snapshot::new(r, &doc.options);
        let citation_hints: Vec<_> = list
            .issues
            .iter_mut()
            .filter(|i| r.rows[i.row_index].citation_id.is_some())
            .map(|i| {
                i.reason.clear();
                guidance(r, i, false).unwrap()
            })
            .collect();
        assert_eq!(citation_hints.len(), 3);
        assert!(citation_hints[0].contains("机构全称"));
        assert!(citation_hints[1].contains("逐条核对"));
        assert!(citation_hints[2].contains("确认漏列"));
        let report = list
            .issues
            .iter()
            .find(|i| i.evidence.kind == Some(AuditKind::PossibleMiss))
            .unwrap();
        assert_eq!(report.raw, "Research Report on Island’s Ports (2021)");
        assert_eq!(guidance(r, report, false).unwrap(), report.reason);
        assert_eq!((r.stats().matched, r.stats().cited), (0, 0));
    }

    fn painted_excerpt(
        ctx: &egui::Context,
        res: &CheckResult,
        issue: &Issue,
        original: &str,
    ) -> String {
        let output = crate::gui::test_frame::ui(ctx.clone(), egui::RawInput::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| excerpt(ui, res, issue, Source::Primary));
        });
        let job = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == original => Some(&t.galley.job),
                _ => None,
            })
            .unwrap();
        job.sections
            .iter()
            .filter(|s| s.format.underline.width > 0.)
            .map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0])
            .collect()
    }

    #[test]
    fn excerpts_choose_only_the_current_number_in_the_original_script() {
        let doc = super::super::behavior::check(
            &[
                "见[4, 44]。",
                "参见［４，４４］。",
                "另见[3–5]。",
                "参考文献",
                "[3] 甲。",
                "[5] 乙。",
            ],
            CslMode::Off,
        );
        let r = &doc.result;
        let list = Snapshot::new(r, &doc.options);
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        let mut seen = Vec::new();
        for issue in &list.issues {
            let row = &r.rows[issue.row_index];
            if row.kind() != Some(AuditKind::Citation(citemate::CitationStatus::Missing)) {
                continue;
            }
            let cite = &r.citations[row.citation_id.unwrap() - 1];
            seen.push(painted_excerpt(&ctx, r, issue, &cite.paragraph.text));
        }
        assert_eq!(seen, ["4", "44", "４", "４４", ""]);
        assert_eq!(number_span("[44, 4]", 4), Some((5, 6)));
        assert_eq!(number_span("[4, ４]", 4), None);
    }

    #[test]
    fn initial_excerpt_marks_only_the_selected_authors_original_bytes() {
        let sentence =
            "参见J．  B． Miller（2010）和 J. B. Miller (2011)，A. West and A. King (2012)。";
        let doc = super::super::behavior::check(
            &[
                sentence,
                "参考文献",
                "Miller, J. D. (2010). One.",
                "Miller, T. (2011). Two.",
                "West, A., &amp; King, T. (2012). Three.",
            ],
            CslMode::Off,
        );
        let list = Snapshot::new(&doc.result, &doc.options);
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        for (i, token) in ["J．  B．", "J. B.", ""].iter().enumerate() {
            let issue = list
                .issues
                .iter()
                .find(|r| doc.result.rows[r.row_index].citation_id == Some(i + 1))
                .unwrap();
            assert_eq!(
                painted_excerpt(&ctx, &doc.result, issue, sentence),
                *token,
                "{}",
                issue.raw
            );
        }
    }

    #[test]
    fn named_author_evidence_follows_the_actual_difference() {
        let doc = super::super::behavior::check(
            &[
                "详见（林远、周宁、程海、夏安，2010；林远、周宁等，2011；林远、周宁，2012）。",
                "See (Hayes, Cole, Jensen, and West, 2013; Hayes, Cole, et al., 2014).",
                "See (Hayes, Cole, and Hayes, 2015).",
                "See (Garcia and García, 2020).",
                "See (Fonet and F-One, 2021).",
                "参考文献",
                "林远、周宁、程海、徐风，2010，《甲》。",
                "林远、周宁，2011，《乙》。",
                "林远、周宁、程海，2012，《丙》。",
                "Hayes, J., Cole, N., Jensen, M., &amp; North, A. (2013). Sample data.",
                "Hayes, J., &amp; Cole, N. (2014). More data.",
                "Hayes, J., Cole, N., &amp; Li, K. (2015). Other data.",
                "Garcia, P., and Cole, J. (2020). Note.",
                "Fonet, P., and Cole, J. (2021). Note.",
            ],
            CslMode::Off,
        );
        let list = Snapshot::new(&doc.result, &doc.options);
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        for (i, text) in ["夏安", "等", "", "West", "et al.", "", "", ""]
            .iter()
            .enumerate()
        {
            let issue = list
                .issues
                .iter()
                .find(|r| doc.result.rows[r.row_index].citation_id == Some(i + 1))
                .unwrap();
            let row = &doc.result.rows[issue.row_index];
            let cite = &doc.result.citations[i];
            if i >= 6 {
                assert_eq!(
                    issue.evidence.differing_author(),
                    Some(cite.authors[1].as_str())
                );
            }
            assert_eq!(signal(&doc.result, row, issue), *text, "{}", issue.raw);
            assert_eq!(
                painted_excerpt(&ctx, &doc.result, issue, &cite.paragraph.text),
                *text,
                "{}",
                issue.raw
            );
        }
        assert_eq!(doc.result.stats().matched, 0);
        assert_eq!(doc.result.stats().cited, 0);
    }

    #[test]
    fn punctuation_only_copy_requires_a_single_matching_bibliography_rule() {
        let mut issue = Issue {
            raw: "参考条目。".into(),
            reason: "其他措辞".into(),
            ..Default::default()
        };
        issue.evidence.kind = Some(AuditKind::CslBibliography);
        issue.evidence.rules = vec![FormatRule::FinalPunctuation('.')];
        assert_eq!(final_period(&issue).as_deref(), Some("参考条目."));
        issue.reason = "样式。句末应为“.”。".into();
        issue.evidence.rules.push(FormatRule::HangingIndent);
        assert_eq!(final_period(&issue), None);
        issue.evidence.rules.pop();
        issue.evidence.kind = Some(AuditKind::CslCitation);
        assert_eq!(final_period(&issue), None);
        issue.evidence.kind = Some(AuditKind::CslBibliography);
        issue.raw = "参考条目？".into();
        assert_eq!(final_period(&issue), None);
    }

    #[test]
    fn glass_marks_each_wrapped_fragment_and_only_the_chosen_occurrence() {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        for mode in [egui::Theme::Light, egui::Theme::Dark] {
            ctx.set_theme(mode);
            glass::set_effects(&ctx, false, true);
            apply_style(&ctx, mode);
            for size in [14., 16., 18.] {
                for (text, token) in [
                    ("甲（2020）和乙（2020）", "2020"),
                    ("张三，2021", "，"),
                    (
                        "对照（林某、李某、钱某和郑某，2020）。",
                        "林某、李某、钱某和郑某，2020",
                    ),
                ] {
                    let start = text.rfind(token).unwrap();
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(128., 300.),
                        )),
                        ..Default::default()
                    };
                    let output = crate::gui::test_frame::ui(ctx.clone(), input, |root| {
                        egui::CentralPanel::default().show(root, |ui| {
                            ui.style_mut()
                                .text_styles
                                .insert(egui::TextStyle::Body, egui::FontId::proportional(size));
                            passage(ui, text, Some((start, start + token.len())));
                        });
                    });
                    let label = output
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.job.text == text => Some(t),
                            _ => None,
                        })
                        .unwrap();
                    assert!(label
                        .galley
                        .job
                        .sections
                        .iter()
                        .all(|s| s.format.color == palette_ctx(&ctx).text
                            && s.format.font_id == egui::FontId::proportional(size)));
                    let marks = output
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Vec(v) => Some(v),
                            _ => None,
                        })
                        .unwrap();
                    let mut matched = String::new();
                    let mut fragments = 0;
                    let mut byte = 0;
                    for row in &label.galley.rows {
                        let glyphs: Vec<_> = row
                            .glyphs
                            .iter()
                            .filter(|g| {
                                let marked = (start..start + token.len()).contains(&byte);
                                byte += g.chr.len_utf8();
                                marked
                            })
                            .collect();
                        byte += usize::from(row.ends_with_newline);
                        if glyphs.is_empty() {
                            continue;
                        }
                        matched.extend(glyphs.iter().map(|g| g.chr));
                        let egui::Shape::Rect(fill) = &marks[fragments] else {
                            panic!("缺少底标")
                        };
                        assert!((1..255).contains(&fill.fill.a()));
                        let bounds = fill
                            .rect
                            .translate(-label.pos.to_vec2() - row.pos.to_vec2());
                        assert!((bounds.left() - glyphs[0].pos.x + 1.).abs() < 0.1);
                        assert!((bounds.right() - glyphs.last().unwrap().max_x() - 1.).abs() < 0.1);
                        fragments += 1;
                    }
                    assert_eq!(matched, token);
                    assert_eq!(marks.len(), fragments);
                    assert_eq!(label.galley.job.sections[1].format.underline.width, 2.);
                    if token.chars().count() > 10 {
                        assert!(
                            fragments > 1,
                            "宽度 {}，实际排版 {:?}",
                            label.galley.job.wrap.max_width,
                            label.galley.size()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn highlighted_passages_keep_the_reading_font() {
        let ctx = egui::Context::default();
        glass::set_effects(&ctx, true, false);
        ctx.set_fonts(theme::configure_fonts(&ctx));
        let text = "林某（2020）论证了这一点。";
        for size in [14., 16., 18.] {
            let output = crate::gui::test_frame::ui(ctx.clone(), Default::default(), |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    ui.style_mut()
                        .text_styles
                        .insert(egui::TextStyle::Body, egui::FontId::proportional(size));
                    highlighted(ui, text, "2020");
                });
            });
            let job = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text == text => Some(&t.galley.job),
                    _ => None,
                })
                .unwrap();
            assert_eq!(job.sections.len(), 3);
            for section in &job.sections {
                assert_eq!(section.format.font_id, egui::FontId::proportional(size));
                assert!(section.format.line_height.unwrap() >= size * 1.5);
            }
            assert_eq!(job.sections[1].format.background, palette_ctx(&ctx).mark);
            assert_eq!(
                job.sections[1].format.underline.color,
                palette_ctx(&ctx).accent
            );
        }
    }

    #[test]
    fn excerpt_uses_the_selected_occurrence_and_preserves_utf8_boundaries() {
        let text = "甲（2020）。第二处甲（2020）！结尾";
        let token = "甲（2020）";
        let start = text.rfind(token).unwrap();
        let (part, (a, b)) = sentence(text, (start, start + token.len()));
        assert_eq!(part, "第二处甲（2020）！");
        assert_eq!(&part[a..b], token);
        let english = "Smith et al. (2022) found an effect.";
        assert_eq!(sentence(english, (0, 19)).0, english);
    }
}
