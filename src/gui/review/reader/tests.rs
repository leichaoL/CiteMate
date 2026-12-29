use super::*;

#[test]
fn fullwidth_years_in_the_reader_exclude_long_numbers() {
    let text = "年份 １７３９、20２０、２０２１。长数字 2020５、５2020、２０２０５。";
    let spans: Vec<_> = year_spans(text)
        .map(|m| &text[m.span.0..m.span.1])
        .collect();
    assert_eq!(spans, ["１７３９", "20２０", "２０２１"]);
}

#[test]
fn fifth_occurrence_is_reviewed_independently_and_can_be_undone() {
    let path=test_frame::manuscript("<w:p><w:r><w:t>已有论证（林远，2021）。林远（2021）也给出证明。</w:t></w:r></w:p><w:p><w:r><w:t>另外两处（林远，2021；林远，2021）。</w:t></w:r></w:p><w:p><w:r><w:t>详见林远〔2021：17–19〕。</w:t></w:r></w:p><w:p><w:r><w:t>时间为 2023 年 3 月。</w:t></w:r></w:p><w:p><w:r><w:t>参考文献</w:t></w:r></w:p><w:p><w:r><w:t>林远，2021，《虚构题名》，《示例学报》第1期。</w:t></w:r></w:p>");
    let res = citemate::check_document(&path, &Default::default()).unwrap();
    let stats = res.stats();
    let mut reader = Reader::default();
    reader.update(res.missing_citations(), false);
    reader.prepare(&res);
    assert_eq!(reader.decisions, [None]);
    assert_eq!(reader.selected, Some((2, 0)));
    reader.decide(0, Decision::Missed);
    reader.decide(0, Decision::Other);
    assert_eq!(reader.decisions, [Some(Decision::Other)]);
    reader.undo();
    assert_eq!(reader.decisions, [Some(Decision::Missed)]);
    reader.undo();
    assert_eq!(reader.decisions, [None]);
    reader.find("林远".into());
    reader.prepare(&res);
    assert_eq!(reader.hits.len(), 5);
    reader.find("2023".into());
    reader.prepare(&res);
    assert_eq!(reader.selected, Some((3, 0)));
    reader.find(String::new());
    reader.years = true;
    reader.prepare(&res);
    assert_eq!(reader.marks[3][0].kind, Kind::Year);
    assert_eq!(reader.marks[2][0].kind, Kind::Suspect(0));
    assert_eq!(res.stats(), stats);
    assert_eq!(res.references[0].used_by.len(), 4);
}
