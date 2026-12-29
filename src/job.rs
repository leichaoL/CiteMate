//! GUI 和 CLI 共用的本地核查任务。桌面端按需导出已核查的结果。
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::{Instant, SystemTime};

use anyhow::{bail, ensure, Context, Result};
use citemate::{
    check_with_corrections, corrections::Corrections, preflight_highlight_path, write_review_docx,
    CheckOptions, CheckResult, CheckTiming, HighlightPalette, HighlightSummary, ReportTarget,
    ReviewOptions,
};
use sha2::{Digest, Sha256};

#[derive(Default)]
pub(crate) struct Destination {
    pub path: PathBuf,
    pub overwrite: bool,
}

#[derive(Default)]
pub(crate) struct Outputs<R = Destination> {
    pub highlight: Option<Destination>,
    pub report: Option<R>,
    pub palette: HighlightPalette,
    pub review: ReviewOptions,
}

#[derive(Clone)]
pub(crate) struct CheckedDocument {
    pub input: PathBuf,
    pub options: CheckOptions,
    pub result: CheckResult,
    pub version: DocumentVersion,
}

pub(crate) struct Job {
    pub input: PathBuf,
    pub options: CheckOptions,
}

pub(crate) struct JobTiming {
    pub check: CheckTiming,
    pub highlight_ms: f64,
    pub report_ms: f64,
    pub total_ms: f64,
}

#[derive(Default)]
pub(crate) struct ReviewData {
    pub suspects: Vec<citemate::MissingCitation>,
    pub corrections: Corrections,
}

pub(crate) enum JobMessage {
    Checked(Arc<CheckedDocument>, Box<ReviewData>),
    Highlighted(Result<HighlightSummary>),
    Reported(Result<PathBuf>),
    Completed(JobTiming),
    Failed(anyhow::Error),
}

/// 同样的文件长度和修改时间也可能对应不同的文献列表。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DocumentVersion {
    pub len: u64,
    pub modified: SystemTime,
    digest: [u8; 32],
}

impl DocumentVersion {
    #[cfg(test)]
    pub const FIXTURE: Self = Self {
        len: 0,
        modified: std::time::UNIX_EPOCH,
        digest: [0; 32],
    };

    pub fn matches_bytes(self, bytes: &[u8]) -> bool {
        self.digest == <[u8; 32]>::from(Sha256::digest(bytes))
    }
}

pub(crate) fn version(path: &Path) -> Result<DocumentVersion> {
    let mut file =
        std::fs::File::open(path).with_context(|| format!("无法打开文稿：{}", path.display()))?;
    let metadata = file.metadata()?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash)
        .with_context(|| format!("无法读取文稿：{}", path.display()))?;
    Ok(DocumentVersion {
        len: metadata.len(),
        modified: metadata.modified()?,
        digest: hash.finalize().into(),
    })
}

impl Job {
    fn prepare(&self, outputs: Outputs) -> Result<Outputs<ReportTarget>> {
        let input = &self.input;
        if !input.is_file() {
            bail!("找不到输入文件：{}", input.display());
        }
        let Outputs {
            highlight,
            report,
            palette,
            review,
        } = outputs;
        if let Some(target) = &highlight {
            preflight_highlight_path(&target.path, input, target.overwrite)?;
        }
        let report = report
            .map(|target| ReportTarget::prepare(&target.path, input, target.overwrite))
            .transpose()?;
        Ok(Outputs {
            highlight,
            report,
            palette,
            review,
        })
    }

    pub fn start(self, outputs: Outputs) -> Result<mpsc::Receiver<JobMessage>> {
        self.spawn(outputs, None)
    }

    pub fn start_review(
        self,
        edits: Corrections,
        expected: Option<DocumentVersion>,
    ) -> Result<mpsc::Receiver<JobMessage>> {
        self.spawn(Outputs::default(), Some((edits, expected)))
    }

    fn spawn(
        self,
        outputs: Outputs,
        review: Option<(Corrections, Option<DocumentVersion>)>,
    ) -> Result<mpsc::Receiver<JobMessage>> {
        let outputs = self.prepare(outputs)?;
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            if let Err(error) = self.run(outputs, review, &sender) {
                let _ = sender.send(JobMessage::Failed(error));
            }
        });
        Ok(receiver)
    }

    fn run(
        self,
        outputs: Outputs<ReportTarget>,
        review: Option<(Corrections, Option<DocumentVersion>)>,
        sender: &mpsc::Sender<JobMessage>,
    ) -> Result<()> {
        let start = Instant::now();
        let Self { input, options } = self;
        let before = version(&input)?;
        let scan_missing = review.is_some();
        let (mut corrections, expected) = review.unwrap_or_default();
        ensure!(
            expected.is_none_or(|v| v == before),
            "原稿已变化。请按 F5 重新核查后再纠错。"
        );
        let (result, check) = check_with_corrections(&input, &options, &mut corrections)?;
        let suspects = if scan_missing {
            corrections.suspects(&result)
        } else {
            Vec::new()
        };
        ensure!(
            version(&input)? == before,
            "核查期间文稿已变化，请重新核查。"
        );
        let document = Arc::new(CheckedDocument {
            input,
            options,
            result,
            version: before,
        });
        let _ = sender.send(JobMessage::Checked(
            Arc::clone(&document),
            Box::new(ReviewData {
                suspects,
                corrections,
            }),
        ));

        let mut report_ms = 0.0;
        let highlight_ms = std::thread::scope(|scope| {
            if let Some(dest) = outputs.report {
                let document = &document;
                let elapsed = &mut report_ms;
                scope.spawn(move || {
                    let start = Instant::now();
                    let result = dest.write(&document.result.rows);
                    let _ = sender.send(JobMessage::Reported(result));
                    *elapsed = start.elapsed().as_secs_f64() * 1000.0;
                });
            }
            outputs.highlight.map_or(0.0, |dest| {
                let start = Instant::now();
                let _ = sender.send(JobMessage::Highlighted(document.highlight(
                    &dest,
                    outputs.palette,
                    outputs.review,
                )));
                start.elapsed().as_secs_f64() * 1000.0
            })
        });
        let _ = sender.send(JobMessage::Completed(JobTiming {
            check,
            highlight_ms,
            report_ms,
            total_ms: start.elapsed().as_secs_f64() * 1000.0,
        }));
        Ok(())
    }
}

impl CheckedDocument {
    pub(crate) fn highlight(
        &self,
        dest: &Destination,
        palette: HighlightPalette,
        review: ReviewOptions,
    ) -> Result<HighlightSummary> {
        if version(&self.input)? != self.version {
            bail!("文稿自核查后已变化，请重新核查后生成高亮稿。");
        }
        write_review_docx(
            &self.input,
            &dest.path,
            &self.result,
            self.options.revision_view,
            palette,
            dest.overwrite,
            review,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use citemate::RevisionView;
    use std::fs::{self, File};
    use std::io::Write;

    fn sample(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let input = std::env::temp_dir().join(format!("wrc-{name}-{stamp}.docx"));
        let mut zip = zip::ZipWriter::new(File::create_new(&input).unwrap());
        zip.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        let xml = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
          <w:p><w:del><w:r><w:delText>原稿[1]</w:delText></w:r></w:del><w:ins><w:r><w:t>修订稿</w:t></w:r></w:ins></w:p>
          <w:p><w:r><w:t>参考文献</w:t></w:r></w:p><w:p><w:r><w:t>[1] 示例</w:t></w:r></w:p>
        </w:body></w:document>"#;
        zip.write_all(xml.as_bytes()).unwrap();
        zip.finish().unwrap();
        input
    }

    #[test]
    fn only_requested_outputs_use_original_revision_and_protect_changed_sources() {
        let input = sample("revision");
        let original = fs::read(&input).unwrap();
        let job = || Job {
            input: input.clone(),
            options: CheckOptions {
                revision_view: RevisionView::Original,
                ..CheckOptions::default()
            },
        };
        let outputs = Outputs {
            report: Some(Destination {
                path: input.with_extension("csv"),
                overwrite: false,
            }),
            ..Outputs::default()
        };
        let checked_only: Vec<_> = job()
            .start(Outputs::default())
            .unwrap()
            .into_iter()
            .collect();
        assert!(matches!(
            checked_only.as_slice(),
            [JobMessage::Checked(..), JobMessage::Completed(_)]
        ));
        assert!(!input.with_extension("csv").exists());
        let mut events = job().start(outputs).unwrap().into_iter();
        let JobMessage::Checked(document, _) = events.next().unwrap() else {
            panic!("应先返回核查结果")
        };
        assert_eq!(document.result.stats().matched, 1);
        assert!(matches!(events.next(), Some(JobMessage::Reported(Ok(_)))));
        assert!(matches!(events.next(), Some(JobMessage::Completed(_))));
        assert!(events.next().is_none());

        let dest = |suffix: &str| Destination {
            path: input.with_extension(suffix),
            overwrite: false,
        };
        let events: Vec<_> = job()
            .start(Outputs {
                highlight: Some(dest("original.docx")),
                ..Default::default()
            })
            .unwrap()
            .into_iter()
            .collect();
        assert!(matches!(events.as_slice(), [
            JobMessage::Checked(..),JobMessage::Highlighted(Ok(summary)), JobMessage::Completed(_)
        ] if (summary.highlighted, summary.skipped) == (1, 0)));

        let mut document = Arc::into_inner(document).unwrap();
        document.version.len += 1;
        let stale = document.highlight(&dest("stale.docx"), Default::default(), Default::default());
        assert!(matches!(stale,Err(e) if e.to_string().contains("重新核查")));
        assert!(!input.with_extension("stale.docx").exists());
        assert_eq!(fs::read(input).unwrap(), original);
    }

    #[test]
    fn edits_between_preflight_and_export_keep_both_the_newer_report_and_the_word_copy() {
        for initially_present in [false, true] {
            let input = sample("preflight-report");
            let original = fs::read(&input).unwrap();
            let report = input.with_extension("csv");
            let copy = input.with_extension("review.docx");
            if initially_present {
                fs::write(&report, b"old").unwrap();
            }
            let job = Job {
                input: input.clone(),
                options: CheckOptions::default(),
            };
            let outputs = job
                .prepare(Outputs {
                    report: Some(Destination {
                        path: report.clone(),
                        overwrite: true,
                    }),
                    highlight: Some(Destination {
                        path: copy.clone(),
                        overwrite: false,
                    }),
                    ..Default::default()
                })
                .unwrap();
            fs::write(&report, b"newer report").unwrap();
            let (tx, rx) = mpsc::channel();
            job.run(outputs, None, &tx).unwrap();
            let events = rx.try_iter().collect::<Vec<_>>();
            assert!(matches!(events.first(), Some(JobMessage::Checked(..))));
            assert!(matches!(events.last(), Some(JobMessage::Completed(_))));
            assert_eq!(events.len(), 4);
            assert!(events
                .iter()
                .any(|e| matches!(e, JobMessage::Highlighted(Ok(_)))));
            assert!(copy.is_file());
            assert_eq!(fs::read(&input).unwrap(), original);
            assert_eq!(fs::read(report).unwrap(), b"newer report");
            assert!(events
                .iter()
                .any(|e| matches!(e, JobMessage::Reported(Err(_)))));
        }
    }

    #[test]
    fn late_word_conflict_keeps_the_existing_copy_and_saves_the_report() {
        let input = sample("preflight-highlight");
        let original = fs::read(&input).unwrap();
        let report = input.with_extension("csv");
        let copy = input.with_extension("review.docx");
        fs::write(&report, b"old").unwrap();
        let job = Job {
            input: input.clone(),
            options: CheckOptions::default(),
        };
        let outputs = job
            .prepare(Outputs {
                report: Some(Destination {
                    path: report.clone(),
                    overwrite: true,
                }),
                highlight: Some(Destination {
                    path: copy.clone(),
                    overwrite: false,
                }),
                ..Default::default()
            })
            .unwrap();
        fs::write(&copy, b"someone else's copy").unwrap();
        let (tx, rx) = mpsc::channel();
        job.run(outputs, None, &tx).unwrap();
        let events = rx.try_iter().collect::<Vec<_>>();
        assert!(events
            .iter()
            .any(|e| matches!(e, JobMessage::Highlighted(Err(_)))));
        assert!(events
            .iter()
            .any(|e| matches!(e, JobMessage::Reported(Ok(p)) if p == &report)));
        assert_eq!(fs::read(copy).unwrap(), b"someone else's copy");
        assert!(fs::read(report).unwrap().starts_with(&[0xEF, 0xBB, 0xBF]));
        assert_eq!(fs::read(input).unwrap(), original);
    }

    #[test]
    fn cli_preflights_both_destinations_before_replacing_report() {
        let input = sample("preflight");
        let report = input.with_extension("csv");
        fs::write(&report, b"existing report").unwrap();
        let args = [
            "wrc",
            "--check",
            input.to_str().unwrap(),
            "--report",
            report.to_str().unwrap(),
            "--highlight-docx",
            input.to_str().unwrap(),
        ]
        .map(str::to_owned);
        assert!(crate::cli::run_cli(&args)
            .unwrap_err()
            .contains("不能与输入"));
        assert_eq!(fs::read(report).unwrap(), b"existing report");
    }
}
