use super::*;
use crate::job::Job;

#[derive(Default)]
pub(super) struct DocumentSession {
    pub screen: AppScreen,
    pub path: String,
    pub preview: Option<setup::Preview>,
    pub receiver: Option<Receiver<JobMessage>>,
    pub result: Option<ResultPage>,
    pub error_message: Option<String>,
    pub drop_notice: Option<&'static str>,
}

impl DocumentSession {
    pub(super) fn select(&mut self, path: &Path) {
        self.return_to_setup();
        self.path = path.display().to_string();
        self.result = None;
        self.error_message = None;
    }

    pub(super) fn return_to_setup(&mut self) {
        self.preview = None;
        self.drop_notice = None;
        self.screen = AppScreen::Setup;
    }

    pub(super) fn start(
        &mut self,
        options: CheckOptions,
        corrections: citemate::corrections::Corrections,
    ) {
        let input = PathBuf::from(self.path.trim());
        let job = Job { input, options };
        self.drop_notice = None;
        self.result = None;
        self.receiver = match job.start_review(corrections, None) {
            Ok(receiver) => Some(receiver),
            Err(error) => {
                self.error_message = Some(format!("{error:#}"));
                return;
            }
        };
        self.error_message = None;
    }

    // 结果先于 Completed 到达，仍需接收本次耗时。
    pub(super) fn checked(&mut self, document: Arc<CheckedDocument>) {
        self.result = Some(ResultPage::new(document));
        self.error_message = None;
        self.screen = AppScreen::Results;
    }

    pub(super) fn failed(&mut self, error: anyhow::Error) {
        self.receiver = None;
        self.result = None;
        self.screen = AppScreen::Setup;
        self.error_message = Some(format!("{error:#}"));
    }
}
