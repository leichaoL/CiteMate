//! GUI 应用模块：状态、启动入口以及各子模块的共享类型。

use crate::job::{CheckedDocument, JobMessage};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::{mpsc::Receiver, Arc};

use citemate::{
    AuditKind, AuditRow, CheckOptions, CheckResult, CitationStatus, CitationStyle, CslMode,
    NumericDelimiter, ReferenceStatus, RevisionView, RowCategory, APP_NAME, CSL_PRESETS,
};

mod about;
mod app;
#[cfg(windows)]
mod backdrop;
#[cfg(windows)]
mod caption;
#[cfg(debug_assertions)]
mod capture;
mod check_form;
mod corrections;
mod display;
mod editing;
mod export;
mod glass;
mod icons;
mod library;
mod lookup;
mod perf;
mod preferences;
mod review;
mod session;
mod settings;
mod setup;
#[cfg(windows)]
mod style_updates;
mod system;
mod theme;
mod view_cache;
mod views;
mod widgets;
mod word;
mod zotero;

#[cfg(test)]
mod layout_checks;
#[cfg(test)]
mod tests;

use check_form::CheckForm;
use display::WindowAppearance;
pub(super) use icons::{IconCache, IconId};
use library::StylePicker;
pub(super) use perf::{PerfTracker, ResultViewMetrics};
use session::DocumentSession;
pub(super) use theme::{apply_style, palette_ctx, resolved_theme};
pub(super) use view_cache::{match_rate_text, ResultViewCache};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum AppScreen {
    #[default]
    Setup,
    Results,
}

/// 结果明细筛选状态。默认只展示需要人工核对的记录，查看通过项必须显式选择“全部”。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum DetailFilter {
    #[default]
    NeedsAttention,
    All,
    Matched,
    Pending,
    Missing,
    Uncited,
    Tips,
}

impl DetailFilter {
    const VALUES: [Self; 7] = [
        Self::NeedsAttention,
        Self::All,
        Self::Matched,
        Self::Pending,
        Self::Missing,
        Self::Uncited,
        Self::Tips,
    ];
    fn matches(self, row: &AuditRow) -> bool {
        match self {
            Self::NeedsAttention => row.needs_review(),
            Self::All => true,
            Self::Matched => row.kind() == Some(AuditKind::Citation(CitationStatus::Matched)),
            Self::Pending => row.pending_confirmation(),
            Self::Missing => row.kind() == Some(AuditKind::Citation(CitationStatus::Missing)),
            Self::Uncited => row.kind() == Some(AuditKind::Reference(ReferenceStatus::Uncited)),
            Self::Tips => row.category() == Some(RowCategory::Diagnostic),
        }
    }
}

struct ResultPage {
    zotero: zotero::Panel,
    document: Arc<CheckedDocument>,
    cache: ResultViewCache,
    doi: settings::DoiSummary,
}

impl ResultPage {
    fn new(document: Arc<CheckedDocument>) -> Self {
        let cache = ResultViewCache::from_result(&document.result);
        let doi = settings::DoiSummary::new(&document);
        Self {
            zotero: Default::default(),
            document,
            cache,
            doi,
        }
    }
}

struct ReferenceCheckerApp {
    display: WindowAppearance,
    session: DocumentSession,
    optics: Option<glass::Optics>,
    preference_path: Option<PathBuf>,
    preference_writes_paused: bool,
    correction_store: corrections::Store,
    preference_error: Option<String>,
    zotero_enabled: bool,
    history: Option<Vec<PathBuf>>,
    recent_styles: Vec<String>,
    reading: u8,
    target_mode: editing::TargetMode,
    append_doi_for: std::collections::BTreeSet<String>,
    app_settings: bool,
    #[cfg(windows)]
    updates: style_updates::Panel,
    edits: editing::Session,
    export: export::Panel,
    #[cfg(windows)]
    window_blur: Option<backdrop::Window>,
    #[cfg(windows)]
    caption: Option<caption::Caption>,
    form: CheckForm,
    style_picker: Option<StylePicker>,
    desk: review::Desk,
    /// WRC_AUTO_START 已触发过标记，避免重复启动。
    auto_started: bool,
    /// 是否显示帮助弹窗。
    show_help: bool,
    about: Option<about::About>,
    settings_open: bool,
    /// SVG 图标纹理缓存。
    icon_cache: IconCache,
    /// 开发期性能计时器，默认关闭。
    perf: PerfTracker,
    /// 是否已将背景版 64px 图标设置为 Windows 任务栏大图标。
    #[cfg(windows)]
    taskbar_icon_set: bool,
}

pub(super) fn palette(ui: &egui::Ui) -> &'static theme::ThemeColors {
    palette_ctx(ui.ctx())
}

impl Default for ReferenceCheckerApp {
    fn default() -> Self {
        // WRC_PREFILL_DOCX：环境变量预填 Word 文稿路径，便于批处理脚本与无障碍测试。
        let prefill = std::env::var("WRC_PREFILL_DOCX").ok();
        let document_path = prefill.unwrap_or_default();
        Self {
            display: WindowAppearance::default(),
            session: DocumentSession {
                path: document_path,
                ..Default::default()
            },
            optics: None,
            preference_path: None,
            preference_writes_paused: false,
            correction_store: Default::default(),
            preference_error: None,
            zotero_enabled: false,
            history: None,
            recent_styles: vec![],
            reading: preferences::initial_reading(),
            target_mode: Default::default(),
            append_doi_for: Default::default(),
            app_settings: false,
            #[cfg(windows)]
            updates: Default::default(),
            edits: Default::default(),
            export: Default::default(),
            #[cfg(windows)]
            window_blur: None,
            #[cfg(windows)]
            caption: None,
            form: CheckForm::default(),
            style_picker: None,
            desk: Default::default(),
            auto_started: false,
            show_help: false,
            about: None,
            settings_open: false,
            icon_cache: IconCache::default(),
            perf: PerfTracker::default(),
            #[cfg(windows)]
            taskbar_icon_set: false,
        }
    }
}

pub(super) fn window_icon() -> Option<egui::viewport::IconData> {
    let png = include_bytes!(
        "../../assets/app_icon/no-background/docx-reference-checker-no-background-32.png"
    );
    let image = image::load_from_memory(png).ok()?;
    let rgba = image.to_rgba8();
    Some(egui::viewport::IconData {
        rgba: rgba.into_raw(),
        width: 32,
        height: 32,
    })
}

/// eframe 用 window_icon 设置系统小图标，这里只覆盖任务栏大图标。
#[cfg(windows)]
pub(super) fn set_taskbar_icon() -> bool {
    use winapi::um::winuser;

    let window_handle = unsafe { winuser::GetActiveWindow() };
    if window_handle.is_null() {
        return false;
    }

    let png = include_bytes!("../../assets/app_icon/background/docx-reference-checker-64.png");
    let icon = unsafe {
        winuser::CreateIconFromResourceEx(
            png.as_ptr() as *mut u8,
            png.len() as u32,
            1,
            0x0003_0000,
            64,
            64,
            winuser::LR_DEFAULTCOLOR,
        )
    };
    if icon.is_null() {
        return false;
    }

    unsafe {
        winuser::SendMessageW(
            window_handle,
            winuser::WM_SETICON,
            winuser::ICON_BIG as usize,
            icon as isize,
        );
    }
    true
}

/// 启动图形界面。
pub(crate) fn run() -> eframe::Result {
    #[cfg(windows)]
    let title_height = caption::HEIGHT;
    #[cfg(not(windows))]
    let title_height = 0.;
    let mut viewport = egui::ViewportBuilder::default()
        .with_transparent(true)
        .with_decorations(!cfg!(windows))
        .with_inner_size([1080.0, 840.0 + title_height])
        .with_min_inner_size([920.0, 700.0 + title_height]);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    #[cfg(windows)]
    let (wgpu_options, session) = backdrop::Session::start();
    #[cfg(windows)]
    let session = &session;
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        #[cfg(windows)]
        wgpu_options,
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |creation_context| {
            let theme = resolved_theme(&creation_context.egui_ctx);
            let optics = glass::Optics::new(creation_context)?;
            let mut app = ReferenceCheckerApp {
                display: WindowAppearance {
                    active_theme: theme,
                    ..Default::default()
                },
                optics: Some(optics),
                #[cfg(windows)]
                caption: Some(caption::Caption::new(creation_context)?),
                #[cfg(windows)]
                window_blur: Some(session.attach(creation_context)?),
                ..Default::default()
            };
            app.load_portable_settings(citemate::portable::data_dir());
            app.display.theme_choice.apply(&creation_context.egui_ctx);
            glass::set_effects(
                &creation_context.egui_ctx,
                app.display.opaque,
                app.display.blur,
            );
            apply_style(&creation_context.egui_ctx, theme);
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod test_frame {
    use eframe::egui::{Context, FullOutput, RawInput, Ui};
    #[derive(Debug)]
    pub struct TestDrop(pub std::path::PathBuf);
    impl eframe::egui::DroppedFile for TestDrop {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|error| error.to_string())
        }
    }

    pub fn journal_example() -> std::path::PathBuf {
        let mut body = Vec::new();
        let mut references = Vec::new();
        // 34 处作者连接、13 处年份分隔、1 处两者并存、1 处错误省略作者。
        for year in 1980..2014 {
            body.push(format!("（林远、陈禾，{year}）"));
            references.push(format!("林远、陈禾，{year}，《晨光》"));
        }
        for year in 2000..2013 {
            body.push(format!("（周宁, {year}）"));
            references.push(format!("周宁，{year}，《夜雨》"));
        }
        body.push("（许清、丁川, 2011）".into());
        references.push("许清、丁川，2011，《青苔》".into());
        body.push("（谷田等，2012）".into());
        references.push("谷田、丁川，2012，《沙洲》".into());
        for i in 0..27 {
            body.push(format!("（苏遥，{}）", 2012 + i % 4));
        }
        for year in 2012..2016 {
            references.push(format!("苏遥，{year}，《湖水》"));
        }
        for authors in ["江澜和秦洛", "江澜和秦洛", "白川", "余枫"] {
            body.push(format!("（{authors}，2012）"));
        }
        body.push("（夏宁，2013）".into());
        for authors in ["江澜、秦洛", "白川", "余枫", "夏宁", "孟然"] {
            references.push(format!("{authors}，2013，《溪流》"));
        }
        body.push("参考文献".into());
        body.extend(
            references
                .iter()
                .enumerate()
                .map(|(i, entry)| format!("[{}] {entry}，《示例学报》第3期，第42~58页。", i + 1)),
        );
        let xml: String = body
            .iter()
            .map(|line| format!("<w:p><w:r><w:t>{line}</w:t></w:r></w:p>"))
            .collect();
        manuscript(&xml)
    }

    pub fn journal_entry(italic: &str, split: bool) -> String {
        let journal = if split {
            "Journal of </w:t><w:t>Examples"
        } else {
            "Journal of Examples"
        };
        format!(
            r#"<w:p><w:r><w:t>(Smith 2021)</w:t></w:r></w:p>
            <w:p><w:r><w:t>References</w:t></w:r></w:p>
            <w:p><w:r><w:t xml:space="preserve">Smith, J. (2021). Alpha. </w:t></w:r>
            <w:r><w:rPr><w:i w:val="{italic}"/></w:rPr><w:t xml:space="preserve">{journal}</w:t></w:r>
            <w:r><w:t>, 14(2), 11-18. https://doi.org/10.1234/demo</w:t></w:r></w:p>"#
        )
    }

    pub fn manuscript(body: &str) -> std::path::PathBuf {
        use std::io::Write;
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("citemate-ui-{stamp}-{id}"));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("虚构稿.docx");
        let mut zip = zip::ZipWriter::new(std::fs::File::create_new(&path).unwrap());
        zip.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        write!(zip,r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#).unwrap();
        zip.finish().unwrap();
        path
    }

    // 无窗口布局测试无需向 GPU 发送字形图集。
    pub fn ui(ctx: Context, input: RawInput, f: impl FnMut(&mut Ui)) -> FullOutput {
        let mut out = ctx.run_ui(input, f);
        out.textures_delta.clear();
        out
    }
    pub fn pass(ctx: Context, input: RawInput, f: impl FnMut(&Context)) -> FullOutput {
        let mut out = ctx.run_pass(input, f);
        out.textures_delta.clear();
        out
    }
}
