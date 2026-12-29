use crate::job::JobTiming;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default)]
pub struct ResultViewMetrics {
    pub result_view_ms: f64,
    pub filter_ms: f64,
    pub table_ms: f64,
    pub total_rows: usize,
    pub visible_rows: usize,
}

/// Optional, disabled-by-default GUI performance logger.
#[derive(Default)]
pub struct PerfTracker {
    enabled: bool,
    writer: Option<csv::Writer<File>>,
    frame_index: u64,
    last_screen: &'static str,
}

impl PerfTracker {
    pub(super) fn from_environment(dir: &Path) -> std::io::Result<Self> {
        let enabled = std::env::var("WRC_PERF").ok().as_deref() == Some("1");
        if !enabled {
            return Ok(Self::default());
        }

        let path = std::env::var_os("WRC_PERF_LOG")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join(format!("citemate-perf-{}.csv", std::process::id())));
        let existed = path.is_file();
        let writer = OpenOptions::new().create(true).append(true).open(&path)?;
        let mut tracker = Self {
            enabled,
            writer: Some(csv::Writer::from_writer(writer)),
            ..Self::default()
        };
        if !existed {
            tracker.write_record([
                "kind",
                "index",
                "screen",
                "frame_ms",
                "result_view_ms",
                "filter_ms",
                "table_ms",
                "total_rows",
                "visible_rows",
                "extraction_ms",
                "parsing_ms",
                "matching_ms",
                "assembly_ms",
                "check_ms",
                "highlight_ms",
                "report_ms",
                "total_ms",
            ]);
        }
        Ok(tracker)
    }

    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(super) fn record_frame(
        &mut self,
        screen: &'static str,
        frame_start: Instant,
        result_metrics: Option<ResultViewMetrics>,
    ) {
        if !self.enabled {
            return;
        }
        let metrics = result_metrics.unwrap_or_default();
        self.frame_index += 1;
        self.write_record([
            "frame",
            self.frame_index.to_string().as_str(),
            screen,
            format_ms(frame_start.elapsed().as_secs_f64() * 1000.0).as_str(),
            format_ms(metrics.result_view_ms).as_str(),
            format_ms(metrics.filter_ms).as_str(),
            format_ms(metrics.table_ms).as_str(),
            metrics.total_rows.to_string().as_str(),
            metrics.visible_rows.to_string().as_str(),
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
        ]);
        // 测量脚本在程序运行期间等目标页面的首帧，连续重绘仍缓冲。
        if self.last_screen != screen {
            self.last_screen = screen;
            self.flush();
        }
    }

    pub(super) fn record_engine(&mut self, timing: JobTiming) {
        if !self.enabled {
            return;
        }
        self.write_record([
            "engine",
            self.frame_index.to_string().as_str(),
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            format_ms(timing.check.extraction_ms).as_str(),
            format_ms(timing.check.parsing_ms).as_str(),
            format_ms(timing.check.matching_ms).as_str(),
            format_ms(timing.check.assembly_ms).as_str(),
            format_ms(timing.check.total_ms).as_str(),
            format_ms(timing.highlight_ms).as_str(),
            format_ms(timing.report_ms).as_str(),
            format_ms(timing.total_ms).as_str(),
        ]);
    }

    fn write_record<'a, I>(&mut self, fields: I)
    where
        I: IntoIterator<Item = &'a str>,
    {
        if let Some(writer) = &mut self.writer {
            let _ = writer.write_record(fields);
        }
    }

    fn flush(&mut self) {
        if let Some(writer) = &mut self.writer {
            if let Err(error) = writer.flush() {
                eprintln!("刷新性能记录失败：{error}");
            }
        }
    }
}

impl Drop for PerfTracker {
    fn drop(&mut self) {
        self.flush();
    }
}

fn format_ms(value: f64) -> String {
    format!("{value:.3}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_frame_of_each_page_is_readable_while_running() -> std::io::Result<()> {
        let file = tempfile::NamedTempFile::new()?;
        let mut perf = PerfTracker {
            enabled: true,
            writer: Some(csv::Writer::from_writer(file.reopen()?)),
            ..PerfTracker::default()
        };
        for (index, screen) in [(1, "setup"), (2, "results"), (3, "setup")] {
            perf.record_frame(screen, Instant::now(), None);
            let log = std::fs::read_to_string(file.path())?;
            assert!(log.contains(&format!("frame,{index},{screen},")));
        }
        Ok(())
    }
}
