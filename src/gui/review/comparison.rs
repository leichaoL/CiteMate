//! 原文和排版结果按字符比对。复制只包含期刊写法，排除界面上的差异底色。
use super::*;
use citemate::{BibliographicRecord, FormattedReference};
use similar::{ChangeTag, TextDiff};
use std::ops::Range;
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
struct Difference {
    before: Vec<Range<usize>>,
    after: Vec<Range<usize>>,
}

impl Difference {
    fn between(raw: &str, text: &str) -> Self {
        let mut diff = Self::default();
        let mut a = 0;
        let mut b = 0;
        for change in TextDiff::configure()
            .timeout(Duration::from_millis(50))
            .diff_chars(raw, text)
            .iter_all_changes()
        {
            let n = change.value().len();
            match change.tag() {
                ChangeTag::Equal => {
                    a += n;
                    b += n;
                }
                ChangeTag::Delete => {
                    diff.before.push(a..a + n);
                    a += n;
                }
                ChangeTag::Insert => {
                    diff.after.push(b..b + n);
                    b += n;
                }
            }
        }
        diff
    }
}

fn parts<'a>(text: &'a str, ranges: &[&[Range<usize>]]) -> Vec<(usize, &'a str)> {
    let mut offsets = vec![0, text.len()];
    for range in ranges.iter().flat_map(|r| r.iter()) {
        offsets.extend([range.start, range.end]);
    }
    offsets.sort_unstable();
    offsets.dedup();
    offsets
        .windows(2)
        .map(|w| (w[0], &text[w[0]..w[1]]))
        .collect()
}

fn contains(ranges: &[Range<usize>], start: usize) -> bool {
    let i = ranges.partition_point(|r| r.end <= start);
    ranges.get(i).is_some_and(|r| r.contains(&start))
}

fn marked(ui: &mut egui::Ui, raw: &str, entry: &FormattedReference, after: bool) {
    let id = egui::Id::unique(("reference_diff", raw, &entry.text));
    let diff = ui.data_mut(|data| {
        data.get_temp_mut_or_insert_with(id, || Difference::between(raw, &entry.text))
            .clone()
    });
    let p = palette(ui);
    let (text, changes, fill, ink) = if after {
        (entry.text.as_str(), diff.after, p.success_soft, p.success)
    } else {
        (raw, diff.before, p.warning_soft, p.warning)
    };
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    let mut ranges = vec![changes.as_slice()];
    if after {
        ranges.extend([entry.italics.as_slice(), entry.bold.as_slice()]);
    }
    for (index, part) in parts(text, &ranges) {
        let changed = contains(&changes, index);
        job.append(
            part,
            0.,
            egui::TextFormat {
                font_id: font.clone(),
                line_height: Some((font.size * 1.55).round()),
                color: p.text,
                italics: after && contains(&entry.italics, index),
                background: if changed {
                    fill
                } else {
                    egui::Color32::TRANSPARENT
                },
                underline: if changed {
                    egui::Stroke::new(1.5_f32, ink)
                } else {
                    egui::Stroke::NONE
                },
                ..Default::default()
            },
        );
    }
    ui.add(egui::Label::new(job).wrap());
}

#[cfg(windows)]
fn clipboard_html(entry: &FormattedReference) -> String {
    let mut html = String::new();
    for (index, part) in parts(&entry.text, &[&entry.italics, &entry.bold]) {
        let italic = contains(&entry.italics, index);
        let bold = contains(&entry.bold, index);
        if italic {
            html.push_str("<i>");
        }
        if bold {
            html.push_str("<b>");
        }
        html.push_str(
            &part
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;"),
        );
        if bold {
            html.push_str("</b>");
        }
        if italic {
            html.push_str("</i>");
        }
    }
    html
}

fn copy(ctx: &egui::Context, entry: &FormattedReference) -> Result<(), String> {
    #[cfg(windows)]
    if !entry.italics.is_empty() || !entry.bold.is_empty() {
        use clipboard_win::{formats::Html, options::NoClear, raw, Clipboard};
        let html = Html::new().ok_or("无法注册剪贴板格式")?;
        let _clipboard = Clipboard::new_attempts(10).map_err(|_| "剪贴板被占用，请重试")?;
        raw::set_string(&entry.text).map_err(|_| "无法写入剪贴板")?;
        return raw::set_html_with(html.code(), &clipboard_html(entry), NoClear)
            .map_err(|_| "已复制纯文本，未能保留字体格式".into());
    }
    ctx.copy_text(entry.text.clone());
    Ok(())
}

fn copy_button(ui: &mut egui::Ui, id: usize, entry: &FormattedReference, hint: &str) {
    let id = ui.make_persistent_id(("copy_formatted", id, &entry.text));
    let feedback = ui.data_mut(|d| d.get_temp::<(Instant, String)>(id));
    if ui
        .add(widgets::button("复制建议写法"))
        .on_hover_text(hint)
        .clicked()
    {
        let message = copy(ui.ctx(), entry).map_or_else(|s| s, |_| "已复制".into());
        ui.data_mut(|d| d.insert_temp(id, (Instant::now(), message)));
        ui.ctx().request_repaint();
    }
    if let Some((when, message)) = feedback {
        if let Some(left) = Duration::from_secs(2).checked_sub(when.elapsed()) {
            ui.small(message);
            ui.ctx().request_repaint_after(left);
        }
    }
}

pub(super) fn citation(
    ui: &mut egui::Ui,
    raw: &str,
    text: &str,
    id: usize,
    choice: &mut editing::Choice,
) {
    let entry = FormattedReference {
        text: text.to_owned(),
        ..Default::default()
    };
    let p = palette(ui);
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("引文原文").color(p.text_dim).size(14.));
        marked(ui, raw, &entry, false);
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("建议写法").color(p.accent).size(14.));
        marked(ui, raw, &entry, true);
        copy_button(ui, id, &entry, "仅复制当前引文的建议写法");
        choice.button(ui, editing::Item::Citation(id));
    });
}

pub(super) fn for_issue<'a>(res: &'a CheckResult, r: &Issue) -> Option<&'a BibliographicRecord> {
    if r.evidence.kind != Some(AuditKind::CslBibliography) {
        return None;
    }
    let id = res.rows[r.row_index].single_reference_id().unwrap();
    let b = &res.bibliography[id - 1];
    b.suggestion.as_ref().map(|_| b)
}

pub(super) fn original(ui: &mut egui::Ui, b: &BibliographicRecord) {
    ui.label(
        egui::RichText::new("文末原文")
            .color(palette(ui).text_dim)
            .size(13.),
    );
    if let Some(Ok(entry)) = &b.suggestion {
        marked(ui, &b.raw, entry, false);
    } else {
        ui.label(&b.raw);
    }
}

pub(super) fn suggestion(
    ui: &mut egui::Ui,
    b: &BibliographicRecord,
    journal: &str,
    choice: &mut editing::Choice,
) {
    let Some(result) = &b.suggestion else { return };
    let p = palette(ui);
    ui.add_space(4.);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(format!("建议写法　{journal}"))
                .color(p.accent)
                .size(14.),
        );
        if let Ok(entry) = result {
            if b.doi.is_some() {
                let label = if b.doi_required == Some(true) {
                    "期刊要求 DOI"
                } else if entry.has_doi() {
                    "已补上原稿 DOI"
                } else {
                    "按期刊样式省略 DOI"
                };
                ui.small(label);
            }
            copy_button(ui, b.id, entry, "复制此条期刊写法，保留斜体和粗体");
            if b.raw != entry.text {
                choice.button(ui, editing::Item::Reference(b.id));
            }
        }
    });
    match result {
        Ok(entry) => {
            marked(ui, &b.raw, entry, true);
            if let Some(label) = &entry.automatic_label {
                ui.small(format!(
                    "期刊排序编号为 {label}，复制时保留 Word 自动编号。"
                ));
            } else if b.automatic_number {
                ui.small("原文有 Word 自动编号，请核对期刊是否要求保留。");
            }
            if b.raw == entry.text {
                ui.small("文字与原文一致");
            }
            if b.kind == citemate::ReferenceKind::Journal {
                let missing: Vec<_> = [("卷", &b.volume), ("期", &b.issue), ("页码", &b.pages)]
                    .into_iter()
                    .filter_map(|(name, v)| v.is_none().then_some(name))
                    .collect();
                if !missing.is_empty() {
                    ui.small(format!(
                        "原文未识别{}，请按期刊要求核实。",
                        missing.join("、")
                    ));
                }
            }
        }
        Err(message) => {
            ui.label(message);
        }
    }
}

pub(in crate::gui) fn compare_edit(ui: &mut egui::Ui, edit: &citemate::Replacement) {
    ui.label(
        egui::RichText::new(format!("{}　{}", edit.story, edit.paragraph_id))
            .color(palette(ui).text_dim),
    );
    ui.horizontal_wrapped(|ui| {
        ui.label("原文");
        marked(ui, &edit.original, &edit.suggested, false);
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("建议").color(palette(ui).accent));
        marked(ui, &edit.original, &edit.suggested, true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_only_changed_characters_in_both_lines() {
        let a = "林远, 周宁. 研究";
        let b = "林远、周宁：《研究》";
        let diff = Difference::between(a, b);
        let selected = |text: &str, ranges: Vec<Range<usize>>| {
            ranges.into_iter().map(|r| &text[r]).collect::<String>()
        };
        assert_eq!(selected(a, diff.before), ", . ");
        assert_eq!(selected(b, diff.after), "、：《》");
    }

    #[test]
    #[cfg(windows)]
    fn copy_preserves_journal_markup_and_escapes_article_text() {
        let entry = FormattedReference {
            text: "A < B. Risk & Finance".into(),
            italics: std::iter::once(7..21).collect(),
            bold: Vec::new(),
            automatic_label: None,
        };
        assert_eq!(
            clipboard_html(&entry),
            "A &lt; B. <i>Risk &amp; Finance</i>"
        );
        let mut formatted = FormattedReference {
            text: "张三，2024：《甲 & 乙》".into(),
            ..Default::default()
        };
        let start = formatted.text.find('《').unwrap();
        let bold = formatted.text.find('甲').unwrap();
        formatted.italics.push(start..formatted.text.len());
        formatted.bold.push(bold..bold + '甲'.len_utf8());
        assert_eq!(
            clipboard_html(&formatted),
            "张三，2024：<i>《</i><i><b>甲</b></i><i> &amp; 乙》</i>"
        );
    }
}
