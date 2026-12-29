//! 全文与标记共用一份折行结果，标记变化不触发正文重排。
use super::*;
use citemate::Paragraph;
use egui::{vec2, Color32, FontId, Galley, Rect, Sense, Stroke};
use std::sync::Arc;

const INSET: f32 = 14.;
const GAP: f32 = 12.;

fn source_height(p: &Paragraph) -> f32 {
    if p.story == "正文" {
        0.
    } else {
        21.
    }
}

fn layout(ui: &egui::Ui, p: &Paragraph, width: f32, reading: u8) -> Arc<Galley> {
    let size = reading as f32
        + if p.outline_level.is_some_and(|n| n < 3) {
            2.
        } else {
            0.
        };
    let mut job = egui::text::LayoutJob::simple(
        p.text.clone(),
        FontId::proportional(size),
        palette(ui).text,
        width,
    );
    job.sections[0].format.line_height = Some((size * 1.65).round());
    ui.painter().layout_job(job)
}

mod blocks;

/// 每个字形对应一个 Unicode 字符。用原文字节边界定位，换行符单独计入。
fn fragments(galley: &Galley, marks: &[Mark], mut visit: impl FnMut(usize, usize, Rect)) {
    if marks.is_empty() {
        return;
    }
    let text = galley.text();
    let bytes: Vec<_> = text
        .char_indices()
        .map(|(b, _)| b)
        .chain([text.len()])
        .collect();
    let mut start = 0;
    let mut first = 0;
    for (line, row) in galley.rows.iter().enumerate() {
        let end = start + row.glyphs.len();
        let edges = &bytes[start..=end];
        start = end + usize::from(row.ends_with_newline);
        while first < marks.len() && marks[first].span.1 <= edges[0] {
            first += 1;
        }
        for (i, mark) in marks.iter().enumerate().skip(first) {
            if mark.span.0 >= bytes[end] {
                break;
            }
            let left = edges.partition_point(|&b| b < mark.span.0);
            let right = edges
                .partition_point(|&b| b < mark.span.1)
                .min(row.glyphs.len());
            if left < right {
                let rect = row
                    .rect()
                    .with_min_x(row.pos.x + row.glyphs[left].pos.x)
                    .with_max_x(row.pos.x + row.glyphs[right - 1].max_x());
                visit(i, line, rect);
            }
        }
    }
}

fn paint(ui: &egui::Ui, rect: Rect, kind: Kind, selected: bool, hovered: bool) {
    let p = palette(ui);
    let orange = if ui.visuals().dark_mode {
        Color32::from_rgb(255, 173, 96)
    } else {
        Color32::from_rgb(180, 83, 9)
    };
    let fill = match kind {
        Kind::Matched => p.success_soft,
        Kind::Pending => p.warning_soft,
        Kind::Missing => p.error_soft,
        Kind::Suspect(_) => orange.gamma_multiply(0.11),
        Kind::Year => p.accent_soft,
        Kind::Search => p.mark,
        Kind::Excluded => p.mark.gamma_multiply(0.5),
    };
    let paint = ui.painter();
    let band = rect.shrink2(vec2(0., 2.));
    paint.rect_filled(band, 3., fill);
    if matches!(kind, Kind::Suspect(_)) {
        paint.extend(egui::Shape::dashed_line(
            &[band.left_bottom(), band.right_bottom()],
            Stroke::new(1.7_f32, orange),
            4.,
            2.5,
        ));
    }
    if selected || hovered {
        let stroke = if selected {
            Stroke::new(1.7_f32, p.accent)
        } else {
            Stroke::new(1.0_f32, p.accent.gamma_multiply(0.6))
        };
        paint.rect_stroke(band.expand(1.5), 4., stroke, egui::StrokeKind::Outside);
    }
}

pub(super) fn draw(
    ui: &mut egui::Ui,
    body: &[Paragraph],
    marks: &[Vec<Mark>],
    selected: Option<(usize, usize)>,
    reveal: Option<(usize, Mark)>,
    reading: u8,
    selection: &mut Option<Site>,
) -> Option<(usize, usize)> {
    let mut clicked = None;
    blocks::draw(ui, body, marks, reveal, reading, |ui, i, pos, width| {
        let p = &body[i];
        if p.story != "正文" && p.table_cell.is_none() {
            ui.painter().text(
                pos - vec2(0., source_height(p)),
                egui::Align2::LEFT_TOP,
                &p.location,
                FontId::proportional(13.),
                palette(ui).text_dim,
            );
        }
        let galley = layout(ui, p, width, reading);
        let area = Rect::from_min_size(pos, galley.size());
        let drag = ui
            .interact(area, ui.make_persistent_id(("select", i)), Sense::drag())
            .on_hover_cursor(egui::CursorIcon::Text);
        if drag.dragged_by(egui::PointerButton::Primary)
            || drag.drag_stopped_by(egui::PointerButton::Primary)
        {
            if let Some((start, end)) =
                ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()))
            {
                let offset = |point: egui::Pos2| {
                    let index = galley.cursor_from_pos(point - pos).index;
                    p.text
                        .char_indices()
                        .nth(index.into())
                        .map_or(p.text.len(), |(a, _)| a)
                };
                let (a, b) = (offset(start), offset(end));
                let range = &p.text[a.min(b)..a.max(b)];
                let left = a.max(b) - range.trim_start().len();
                let right = a.min(b) + range.trim_end().len();
                *selection = (left < right).then_some(Site {
                    block: p.block_index,
                    span: (left, right),
                });
            }
        }
        let mut previous = None;
        fragments(&galley, &marks[i], |j, line, rect| {
            let rect = rect.translate(pos.to_vec2());
            if !ui.is_rect_visible(rect) {
                return;
            }
            let mark = &marks[i][j];
            let active = selection.is_none() && selected == Some((i, j));
            let first_line = previous.replace(j) != Some(j);
            let sense = if first_line {
                Sense::click()
            } else {
                Sense::CLICK
            };
            let id = ui.make_persistent_id(("paper_mark", i, j, line));
            let r = ui
                .interact(rect, id, sense)
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if first_line {
                r.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::Button,
                        ui.is_enabled(),
                        active,
                        &p.text[mark.span.0..mark.span.1],
                    )
                });
            }
            if r.clicked() {
                clicked = Some((i, j));
            }
            paint(ui, rect, mark.kind, active, r.hovered());
            if r.has_focus() {
                glass::focus_ring(ui, rect, 4.);
            }
        });
        if let Some(site) = selection.filter(|s| s.block == p.block_index) {
            fragments(
                &galley,
                &[Mark {
                    span: site.span,
                    kind: Kind::Search,
                }],
                |_, _, r| {
                    paint(ui, r.translate(pos.to_vec2()), Kind::Search, true, false);
                },
            );
        }
        ui.place(area, egui::Label::new(galley).selectable(false));
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::test_frame;
    use egui::{Event, Pos2, RawInput};

    fn paragraph(text: &str) -> Paragraph {
        Paragraph {
            text: text.into(),
            outline_level: None,
            ..crate::gui::tests::test_result_with_rows(vec![]).reference_heading
        }
    }

    #[test]
    fn fragments_follow_utf8_boundaries_and_soft_and_hard_line_breaks() {
        let p = paragraph("前文🙂林远（2021）\n\nSmith, Brown and Lee, 2024 年后。");
        let start = p.text.find('林').unwrap();
        let stop = p.text.find(" 年后").unwrap();
        let marks = [Mark {
            span: (start, stop),
            kind: Kind::Suspect(0),
        }];
        test_frame::ui(egui::Context::default(), Default::default(), |ui| {
            let g = layout(ui, &p, 84., 16);
            let mut got = String::new();
            let mut lines = 0;
            fragments(&g, &marks, |_, line, rect| {
                lines += 1;
                let row = &g.rows[line];
                for glyph in &row.glyphs {
                    let center = row.pos.x + glyph.pos.x + glyph.advance_width * 0.5;
                    if rect.x_range().contains(center) {
                        got.push(glyph.chr);
                    }
                }
            });
            assert!(lines >= 3);
            assert_eq!(got, p.text[start..stop].replace('\n', ""));
        });
    }

    #[test]
    fn reveal_centers_a_distant_hit_and_clicking_its_second_line_returns_one_mark() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut body = vec![paragraph("无标记的普通段落。"); 130];
        let mut marks = vec![vec![]; body.len()];
        let target = "林远（2021）\nSmith, 2023";
        let p = &mut body[90];
        p.story = "脚注".into();
        p.location = "脚注 7".into();
        p.text = format!("{}{}", "备注段落。\n".repeat(30), target);
        marks[90].push(Mark {
            span: (p.text.len() - target.len(), p.text.len()),
            kind: Kind::Matched,
        });
        let frame = |events, reveal: bool| {
            let mut hit = None;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(520., 260.))),
                events,
                ..Default::default()
            };
            let out = test_frame::ui(ctx.clone(), input, |ui| {
                hit = draw(
                    ui,
                    &body,
                    &marks,
                    Some((90, 0)),
                    reveal.then_some((90, marks[90][0])),
                    16,
                    &mut None,
                );
            });
            let bands: Vec<_> = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r) if r.fill == palette_ctx(&ctx).success_soft => {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .collect();
            (bands, hit)
        };
        assert!(frame(vec![], false).0.is_empty());
        let bands = frame(vec![], true).0;
        assert_eq!(bands.len(), 2);
        assert!((bands[0].center().y - 104.).abs() < 3.);
        let pos = bands[1].center();
        frame(vec![Event::PointerMoved(pos)], false);
        let click = |pressed| {
            frame(
                vec![Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                false,
            )
            .1
        };
        assert_eq!(click(true), None);
        assert_eq!(click(false), Some((90, 0)));
    }
}
