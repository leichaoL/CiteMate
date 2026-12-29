use std::process::Command;

#[test]
fn cli_finds_chinese_and_international_styles_without_a_document() {
    let exe = env!("CARGO_BIN_EXE_citemate");
    for (query, key) in [
        ("金融研究", "zh:金融研究"),
        ("0022-1082", "intl:journal-of-finance"),
    ] {
        let result = Command::new(exe)
            .args(["--search-csl", query])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let mut csv = csv::Reader::from_reader(result.stdout.as_slice());
        assert_eq!(&csv.records().next().unwrap().unwrap()[0], key);
    }
}
