//! 用户点击定位时可只读打开核查原稿，反查仅访问已选中的文字。
use super::{verify_version, Target, TEXT_FRAME_STORY};
use crate::job::DocumentVersion;
use anyhow::{ensure, Context, Result};
use std::time::{Duration, Instant};
use windows::{
    core::{w, Interface, Type, BSTR, GUID, PCWSTR, VARIANT},
    Win32::{
        Foundation::{
            BOOL, DISP_E_MEMBERNOTFOUND, DISP_E_PARAMNOTFOUND, DISP_E_UNKNOWNNAME, E_ACCESSDENIED,
            E_NOINTERFACE, HWND, LPARAM, MK_E_UNAVAILABLE, REGDB_E_CLASSNOTREG,
            RPC_E_CALL_REJECTED, RPC_E_SERVERCALL_RETRYLATER,
        },
        Globalization::{CompareStringOrdinal, CSTR_EQUAL, LOCALE_USER_DEFAULT},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, CLSCTX_LOCAL_SERVER,
                COINIT_APARTMENTTHREADED, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET,
                DISPATCH_PROPERTYPUT, DISPPARAMS,
            },
            Ole::{GetActiveObject, DISPID_PROPERTYPUT},
            Variant::{VT_DISPATCH, VT_ERROR},
        },
        UI::{
            Accessibility::AccessibleObjectFromWindow,
            WindowsAndMessaging::{
                EnumChildWindows, FindWindowExW, GetClassNameW, GetWindowThreadProcessId,
                OBJID_NATIVEOM,
            },
        },
    },
};

const WORD: GUID = GUID::from_u128(0x000209ff_0000_0000_c000_000000000046);
const FORCE_DISABLE_MACROS: i32 = 3;
const WORD_WAIT: Duration = Duration::from_secs(3);

struct Apartment;

impl Apartment {
    fn enter() -> Result<Self> {
        // 每次请求使用新的工作线程，最后一个 COM 对象释放后再退出 STA。
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct Object(IDispatch);

// Word 通过 VT_ERROR / DISP_E_PARAMNOTFOUND 识别被跳过的可选参数。
fn omitted_argument() -> VARIANT {
    let mut raw = *VARIANT::new().as_raw();
    raw.Anonymous.Anonymous.vt = VT_ERROR.0;
    raw.Anonymous.Anonymous.Anonymous.scode = DISP_E_PARAMNOTFOUND.0;
    unsafe { VARIANT::from_raw(raw) }
}

fn word_busy(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<windows::core::Error>()
        .is_some_and(|e| matches!(e.code(), RPC_E_CALL_REJECTED | RPC_E_SERVERCALL_RETRYLATER))
}

fn activation_error(error: windows::core::Error) -> anyhow::Error {
    let hint = match error.code() {
        REGDB_E_CLASSNOTREG => {
            "未找到已注册的桌面 Word。请安装或修复 Microsoft Word，或复制原文手动查找。"
        }
        E_ACCESSDENIED => "Windows 拒绝启动 Word。请以相同权限运行两个程序。",
        _ => "无法启动桌面 Word。请先手动打开原稿后重试。",
    };
    anyhow::Error::new(error).context(hint)
}

// 连接已有窗口失败时尚未取得 Application，无法读取版本。
fn connection_error(error: anyhow::Error) -> anyhow::Error {
    navigation_error(error, || None)
}

// 只在实际调用缺少所需接口时读取当前实例的版本。版本和位数都不作为启动条件。
fn navigation_error(
    error: anyhow::Error,
    version: impl FnOnce() -> Option<String>,
) -> anyhow::Error {
    match error
        .downcast_ref::<windows::core::Error>()
        .map(|e| e.code())
    {
        Some(DISP_E_UNKNOWNNAME | DISP_E_MEMBERNOTFOUND | E_NOINTERFACE) => {
            let client = match version() {
                Some(value) => format!("Word {value}"),
                None => "当前 Word 实例".into(),
            };
            error.context(format!(
                "{client} 缺少所需的自动化接口。建议使用 Windows 桌面版 Word 2016 或更高版本。"
            ))
        }
        Some(E_ACCESSDENIED) => error.context("无法访问 Word。请以相同权限运行两个程序。"),
        _ => error,
    }
}

// 仅重试读取状态，不重放打开、选中或激活操作。
fn wait_for_word<T>(
    timeout: Duration,
    mut connect: impl FnMut() -> Result<Option<T>>,
) -> Result<Option<T>> {
    let deadline = Instant::now() + timeout;
    loop {
        match connect() {
            Ok(Some(ready)) => return Ok(Some(ready)),
            Ok(None) if Instant::now() >= deadline => return Ok(None),
            Ok(None) => {}
            Err(e) if word_busy(&e) => ensure!(
                Instant::now() < deadline,
                "Word 正忙，请等文稿加载完成或关闭 Word 对话框后重试。"
            ),
            Err(e) => return Err(e),
        }
        let left = deadline.saturating_duration_since(Instant::now());
        std::thread::sleep(left.min(Duration::from_millis(100)));
    }
}

// Word 可能在首次失去焦点后才登记到 ROT。此时可向现有文稿窗格请求 Word.Window。
fn word_pane(frame: HWND) -> Option<HWND> {
    unsafe extern "system" fn find_pane(hwnd: HWND, data: LPARAM) -> BOOL {
        let mut class = [0_u16; 16];
        let len = unsafe { GetClassNameW(hwnd, &mut class) } as usize;
        if class[..len].iter().copied().eq("_WwG".encode_utf16()) {
            // EnumChildWindows 同步回调，data 指向下方尚未离开作用域的 pane。
            unsafe { *(data.0 as *mut HWND) = hwnd };
            return BOOL(0);
        }
        BOOL(1)
    }

    let mut pane = HWND::default();
    unsafe {
        let _ = EnumChildWindows(frame, Some(find_pane), LPARAM((&raw mut pane) as isize));
    }
    (!pane.is_invalid()).then_some(pane)
}

// 按窗口从前到后的顺序，每个 Word 进程只取一个可访问文稿集合的窗格。
fn word_panes() -> Vec<HWND> {
    let mut panes = Vec::new();
    let mut processes = std::collections::HashSet::new();
    let mut frame = HWND::default();
    while let Ok(next) = unsafe { FindWindowExW(None, frame, w!("OpusApp"), None) } {
        frame = next;
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(frame, Some(&mut pid)) };
        if processes.contains(&pid) {
            continue;
        }
        if let Some(pane) = word_pane(frame) {
            processes.insert(pid);
            panes.push(pane);
        }
    }
    panes
}

impl Object {
    fn from_pane(hwnd: HWND) -> Result<Self> {
        let mut raw = std::ptr::null_mut();
        // OBJID_NATIVEOM 返回的 IDispatch 引用交给 windows-rs 管理。
        let window = unsafe {
            AccessibleObjectFromWindow(hwnd, OBJID_NATIVEOM.0 as u32, &IDispatch::IID, &mut raw)
                .context("无法连接已打开的 Word 文稿窗口")?;
            Self(IDispatch::from_abi(raw)?)
        };
        window.object("Application")
    }

    fn word(panes: &[HWND]) -> Result<Option<Self>> {
        // 多个实例共用同一个类标识，此时 GetActiveObject 未必返回最前面的 Word。
        if let [front, _, ..] = panes {
            return Self::from_pane(*front).map(Some);
        }
        let mut running = None;
        match unsafe { GetActiveObject(&WORD, None, &mut running) } {
            Ok(()) => Ok(Some(Self(running.context("找不到运行中的 Word")?.cast()?))),
            Err(e) if e.code() == MK_E_UNAVAILABLE => {
                panes.first().copied().map(Self::from_pane).transpose()
            }
            Err(e) => Err(e.into()),
        }
    }

    fn word_with_active_source(source: &str) -> Result<Option<Self>> {
        let Some(app) = Self::word(&word_panes()).map_err(connection_error)? else {
            return Ok(None);
        };
        let active = app.for_navigation(|| {
            if app.object("Documents")?.int("Count")? == 0 {
                return Ok(false);
            }
            app.object("ActiveDocument")?.verify_doc(source)?;
            Ok(true)
        })?;
        Ok(active.then_some(app))
    }

    fn for_navigation<T>(&self, action: impl FnOnce() -> Result<T>) -> Result<T> {
        action().map_err(|error| navigation_error(error, || self.string("Version").ok()))
    }

    fn find_document(&self, source: &str) -> Result<Option<Self>> {
        let docs = self.object("Documents")?;
        for index in 1..=docs.int("Count")? {
            let doc = docs.item(index)?;
            if doc.is_source(source)? {
                doc.verify_saved()?;
                return Ok(Some(doc));
            }
        }
        Ok(None)
    }

    fn open_read_only(&self, source: &str) -> Result<Self> {
        let docs = self.object("Documents")?;
        let previous = self.int("AutomationSecurity")?;
        self.put("AutomationSecurity", FORCE_DISABLE_MACROS.into())?;
        // Open(FileName, ConfirmConversions, ReadOnly, AddToRecentFiles, …, Revert)。
        // Revert=false 保留打开期间用户可能已在 Word 中作出的修改。
        let opened = docs.call(
            "Open",
            DISPATCH_METHOD,
            &mut [
                source.into(),
                false.into(),
                true.into(),
                false.into(),
                omitted_argument(),
                omitted_argument(),
                false.into(),
            ],
        );
        self.put("AutomationSecurity", previous.into())
            .context("恢复 Word 自动化安全设置失败")?;
        let value = opened.context("Word 无法打开本次原稿，请在桌面 Word 中检查该文件")?;
        Ok(Self(IDispatch::try_from(&value)?))
    }

    fn call(
        &self,
        member: &'static str,
        flags: DISPATCH_FLAGS,
        args: &mut [VARIANT],
    ) -> Result<VARIANT> {
        let name: Vec<_> = member.encode_utf16().chain([0]).collect();
        let mut id = 0;
        let mut result = VARIANT::new();
        // IDispatch 逆序接收参数。名称、参数和返回值的内存覆盖整个同步调用。
        args.reverse();
        let mut property = DISPID_PROPERTYPUT;
        let mut params = DISPPARAMS {
            rgvarg: args.as_mut_ptr(),
            cArgs: args.len() as u32,
            ..Default::default()
        };
        if flags == DISPATCH_PROPERTYPUT {
            params.cNamedArgs = 1;
            params.rgdispidNamedArgs = &mut property;
        }
        unsafe {
            self.0
                .GetIDsOfNames(
                    &GUID::zeroed(),
                    &PCWSTR(name.as_ptr()),
                    1,
                    LOCALE_USER_DEFAULT,
                    &mut id,
                )
                .with_context(|| format!("无法访问 Word 的 {member}"))?;
            self.0
                .Invoke(
                    id,
                    &GUID::zeroed(),
                    LOCALE_USER_DEFAULT,
                    flags,
                    &params,
                    Some(&mut result),
                    None,
                    None,
                )
                .with_context(|| format!("调用 Word 的 {member} 失败"))?;
        }
        Ok(result)
    }

    fn get(&self, field: &'static str) -> Result<VARIANT> {
        self.call(field, DISPATCH_PROPERTYGET, &mut [])
    }
    fn put(&self, field: &'static str, value: VARIANT) -> Result<()> {
        self.call(field, DISPATCH_PROPERTYPUT, &mut [value])?;
        Ok(())
    }
    fn object(&self, field: &'static str) -> Result<Self> {
        Ok(Self(IDispatch::try_from(&self.get(field)?)?))
    }
    fn item(&self, i: i32) -> Result<Self> {
        let v = self.call(
            "Item",
            DISPATCH_METHOD | DISPATCH_PROPERTYGET,
            &mut [i.into()],
        )?;
        Ok(Self(IDispatch::try_from(&v)?))
    }
    fn int(&self, field: &'static str) -> Result<i32> {
        Ok(i32::try_from(&self.get(field)?)?)
    }
    fn string(&self, field: &'static str) -> Result<String> {
        let value = BSTR::try_from(&self.get(field)?)?;
        Ok(String::from_utf16(value.as_wide())?)
    }
    fn set_range(&self, start: i32, end: i32) -> Result<()> {
        self.call("SetRange", DISPATCH_METHOD, &mut [start.into(), end.into()])?;
        Ok(())
    }
    fn is_source(&self, source: &str) -> Result<bool> {
        let full_name = self.string("FullName")?;
        let from_word: Vec<_> = full_name.encode_utf16().collect();
        let checked: Vec<_> = source.encode_utf16().collect();
        Ok(unsafe { CompareStringOrdinal(&from_word, &checked, true) } == CSTR_EQUAL)
    }
    fn verify_doc(&self, source: &str) -> Result<()> {
        ensure!(self.is_source(source)?, "请在 Word 中激活本次核查的原稿。");
        self.verify_saved()
    }
    fn verify_saved(&self) -> Result<()> {
        ensure!(
            bool::try_from(&self.get("Saved")?)?,
            "原稿有未保存的修改，请先保存并按 F5 复查。"
        );
        Ok(())
    }
}

fn literal(text: &str) -> String {
    // Word 查找字符串有长度限制，^ 是控制符。候选位置始终用完整原文核对。
    text.chars()
        .take(55)
        .collect::<String>()
        .replace('^', "^^")
        .replace('\n', "^l")
        .replace('\t', "^t")
}

// 与 docx::traversal::visible_segments 对齐。注释编号、段尾和单元格末尾不是可读原文。
fn visible_text(text: &str) -> String {
    text.trim_end_matches(['\r', '\u{7}'])
        .chars()
        .filter_map(|c| match c {
            '\u{2}' => None,
            '\u{b}' => Some('\n'),
            '\u{1e}' => Some('-'),
            _ => Some(c),
        })
        .collect()
}

fn matching_range(doc: &Object, t: &Target) -> Result<Object> {
    let mut story = doc.object("StoryRanges")?.item(t.story)?;
    let mut found = None;
    loop {
        scan_range(&story, t, &mut found, false)?;
        if t.story != TEXT_FRAME_STORY {
            break;
        }
        // 每组链接文本框各有一个 Story。最后一组的 NextStoryRange 为 Nothing。
        let next = story.get("NextStoryRange")?;
        let raw = unsafe { &next.as_raw().Anonymous.Anonymous };
        if next.is_empty()
            || (raw.vt == VT_DISPATCH.0 && unsafe { raw.Anonymous.pdispVal.is_null() })
        {
            break;
        }
        story = Object(IDispatch::try_from(&next)?);
    }
    found.context("未定位到相同文字。请检查修订视图或保存后按 F5 复查。")
}

fn scan_range(range: &Object, t: &Target, found: &mut Option<Object>, in_cell: bool) -> Result<()> {
    let end = range.int("End")?;
    let scan = range.object("Duplicate")?;
    let needle = literal(&t.text);
    let len = i32::try_from(t.text.encode_utf16().count())?;
    let mut offset = scan.int("Start")?;
    while offset < end {
        let finder = scan.object("Find")?;
        finder.call("ClearFormatting", DISPATCH_METHOD, &mut [])?;
        // 区分大小写、字面查找、向前且到末尾停止，无替换参数。
        let ok = finder.call(
            "Execute",
            DISPATCH_METHOD,
            &mut [
                needle.as_str().into(),
                true.into(),
                false.into(),
                false.into(),
                false.into(),
                false.into(),
                true.into(),
                0i32.into(),
                false.into(),
            ],
        )?;
        if !bool::try_from(&ok)? {
            break;
        }
        let start = scan.int("Start")?;
        ensure!(
            start >= offset && start < end,
            "Word 返回的位置超出当前查找范围。"
        );
        // 从单元格内部跨过结束符继续 Find 会跳回本行首个匹配。
        // 命中表格后按段落检索，排除各自的结束符，再从表后继续。
        if !in_cell {
            let tables = scan.object("Tables")?;
            if tables.int("Count")? > 0 {
                let table = tables.item(1)?.object("Range")?;
                let paragraphs = table.object("Paragraphs")?;
                for i in 1..=paragraphs.int("Count")? {
                    let p = paragraphs.item(i)?.object("Range")?;
                    if visible_text(&p.string("Text")?).contains(&t.text) {
                        p.set_range(p.int("Start")?, p.int("End")? - 1)?;
                        scan_range(&p, t, found, true)?;
                    }
                }
                offset = table.int("End")?;
                scan.set_range(offset, end)?;
                continue;
            }
        }
        let candidate = scan.object("Duplicate")?;
        candidate.set_range(start, start.saturating_add(len).min(end))?;
        if visible_text(&candidate.string("Text")?) == t.text
            && context_matches(&candidate, t, start)?
        {
            ensure!(
                found.is_none(),
                "有多处相同文字，无法唯一定位。请复制原文在 Word 中查找。"
            );
            *found = Some(candidate);
        }
        offset = start + 1;
        scan.set_range(offset, end)?;
    }
    Ok(())
}

fn context_matches(range: &Object, t: &Target, start: i32) -> Result<bool> {
    if t.context.is_empty() {
        return Ok(true);
    }
    let paragraph = range.object("Paragraphs")?.item(1)?.object("Range")?;
    if visible_text(&paragraph.string("Text")?) != t.context {
        return Ok(false);
    }
    let begin = paragraph.int("Start")?;
    if begin == start {
        return Ok(t.offset == 0);
    }
    paragraph.set_range(begin, start)?;
    Ok(visible_text(&paragraph.string("Text")?)
        .encode_utf16()
        .count()
        == t.offset)
}

const SELECTION_HINT: &str = "请先在 Word 原稿中选中要查找的文字（最多 500 字）。";

fn selected_text(text: &str) -> Result<String> {
    let visible = visible_text(text);
    let value = visible.trim();
    ensure!(
        !value.is_empty() && value.encode_utf16().count() <= 500,
        SELECTION_HINT
    );
    Ok(value.to_owned())
}

fn locate_application(source: &str, probe: bool) -> Result<(Object, Option<Object>)> {
    let running = wait_for_word(WORD_WAIT, || {
        let panes = word_panes();
        let Some(app) = Object::word(&panes).map_err(connection_error)? else {
            return Ok(None);
        };
        if let Some(doc) = app.for_navigation(|| app.find_document(source))? {
            return Ok(Some((app, Some(doc))));
        }
        for pane in panes.into_iter().skip(1) {
            let other = Object::from_pane(pane).map_err(connection_error)?;
            if let Some(doc) = other.for_navigation(|| other.find_document(source))? {
                return Ok(Some((other, Some(doc))));
            }
        }
        Ok(Some((app, None)))
    })?;
    if let Some(found) = running {
        return Ok(found);
    }
    ensure!(!probe, "未连接到测试用 Word 实例");
    let app =
        unsafe { CoCreateInstance(&WORD, None, CLSCTX_LOCAL_SERVER) }.map_err(activation_error)?;
    Ok((Object(app), None))
}

fn locate_document(
    app: &Object,
    existing: Option<Object>,
    source: &str,
    stamp: DocumentVersion,
    probe: bool,
) -> Result<Object> {
    if !probe && !bool::try_from(&app.get("Visible")?)? {
        app.put("Visible", true.into())?;
    }
    let doc = match existing {
        Some(doc) => doc,
        None => {
            // 等待和启动 Word 期间，磁盘上的原稿可能已经被替换。
            verify_version(source.as_ref(), stamp)?;
            let doc = app.open_read_only(source)?;
            doc.verify_doc(source)?;
            doc
        }
    };
    doc.call("Activate", DISPATCH_METHOD, &mut [])?;
    Ok(doc)
}

// 复用定位时的精确路径与 Saved 校验，不启动 Word，也不改变选区。
pub(super) fn before_save(source: &str, updating: bool) -> Result<()> {
    let _sta = Apartment::enter()?;
    let panes = word_panes();
    let Some(app) = Object::word(&panes)? else {
        return Ok(());
    };
    let check = |app: Object| -> Result<()> {
        if app.find_document(source)?.is_some() {
            ensure!(
                !updating,
                "目标文稿正在 Word 中打开，请保存并关闭后再替换。"
            );
        }
        Ok(())
    };
    check(app)?;
    for pane in panes.into_iter().skip(1) {
        check(Object::from_pane(pane)?)?;
    }
    Ok(())
}

pub(super) fn navigate(
    source: &str,
    stamp: DocumentVersion,
    t: &Target,
    probe: bool,
) -> Result<String> {
    let _sta = Apartment::enter()?;
    if t.text.is_empty() {
        let app = wait_for_word(WORD_WAIT, || Object::word_with_active_source(source))?
            .context("请在桌面 Word 中打开本次核查的原稿并选中文字。")?;
        return app.for_navigation(|| {
            verify_version(source.as_ref(), stamp)?;
            let selection = app.object("Selection")?.object("Range")?;
            selection.object("Document")?.verify_doc(source)?;
            ensure!(
                (1..=500).contains(&(selection.int("End")? - selection.int("Start")?)),
                SELECTION_HINT
            );
            selected_text(&selection.string("Text")?)
        });
    }
    let (app, existing) = locate_application(source, probe)?;
    app.for_navigation(|| {
        let doc = locate_document(&app, existing, source, stamp, probe)?;
        let target = matching_range(&doc, t)?;
        // 搜索期间用户可能切换文档。只在原稿仍处于活动状态时选中。
        verify_version(source.as_ref(), stamp)?;
        app.object("ActiveDocument")?.verify_doc(source)?;
        target.call("Select", DISPATCH_METHOD, &mut [])?;
        if !probe {
            app.call("Activate", DISPATCH_METHOD, &mut [])?;
        }
        Ok(String::new())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_compatibility_distinguishes_activation_and_optional_interfaces() {
        use windows::core::Error;
        let absent = activation_error(Error::from_hresult(REGDB_E_CLASSNOTREG));
        assert!(absent.to_string().contains("安装或修复"));
        let blocked = activation_error(Error::from_hresult(E_ACCESSDENIED));
        assert!(blocked.to_string().contains("权限"));
        let denied = anyhow::Error::new(Error::from_hresult(E_ACCESSDENIED)).context("连接窗口");
        let message = connection_error(denied);
        assert!(message.to_string().contains("相同权限"));
        assert!(format!("{message:#}").contains("连接窗口"));
        assert!(word_busy(&connection_error(
            Error::from_hresult(RPC_E_CALL_REJECTED).into()
        )));
        for code in [DISP_E_UNKNOWNNAME, DISP_E_MEMBERNOTFOUND, E_NOINTERFACE] {
            let err =
                anyhow::Error::new(Error::from_hresult(code)).context("无法访问 Word 的 Selection");
            let message = navigation_error(err, || Some("16.0".into()));
            assert!(message.to_string().contains("Word 16.0"));
            assert!(format!("{message:#}").contains("Selection"));
        }
        let err = anyhow::Error::new(Error::from_hresult(DISP_E_UNKNOWNNAME)).context("Documents");
        let message = navigation_error(err, || None);
        assert!(format!("{message:#}").contains("Documents"));
        assert!(!message.to_string().contains("Version"));
        for err in [
            anyhow::anyhow!("原稿有未保存的修改"),
            Error::from_hresult(RPC_E_CALL_REJECTED).into(),
        ] {
            let expected = err.to_string();
            assert_eq!(
                navigation_error(err, || panic!("不应探测版本")).to_string(),
                expected
            );
        }
    }

    #[test]
    #[ignore = "通过 scripts/verify-word.ps1 启动，需桌面 Word"]
    fn word_pane_exposes_the_checked_document_without_rot_lookup() {
        let _sta = Apartment::enter().unwrap();
        let source = std::env::var("WRC_WORD_TEST").unwrap();
        let pane = word_panes()
            .into_iter()
            .next()
            .expect("未找到 Word 文稿窗格");
        let app = Object::from_pane(pane).unwrap();
        let doc = app.object("ActiveDocument").unwrap();
        doc.verify_doc(&source).unwrap();
        assert!(doc
            .verify_doc("另一份原稿.docx")
            .unwrap_err()
            .to_string()
            .contains("激活"));
    }

    #[test]
    fn late_word_start_waits_for_registration_and_document_readiness() {
        let mut steps = [
            Ok(None),
            Err(
                anyhow::Error::new(windows::core::Error::from_hresult(RPC_E_CALL_REJECTED))
                    .context("无法访问 Word 的 Documents"),
            ),
            Err(windows::core::Error::from_hresult(RPC_E_SERVERCALL_RETRYLATER).into()),
            Ok(Some("原稿")),
        ]
        .into_iter();
        let doc = wait_for_word(Duration::from_secs(3), || steps.next().unwrap()).unwrap();
        assert_eq!(doc, Some("原稿"));
    }

    #[test]
    fn waiting_stops_on_wrong_document_or_timeout() {
        let mut calls = 0;
        let err = wait_for_word::<()>(Duration::from_secs(3), || {
            calls += 1;
            anyhow::bail!("原稿不符")
        })
        .unwrap_err();
        assert_eq!(calls, 1);
        assert_eq!(err.to_string(), "原稿不符");
        assert!(wait_for_word::<()>(Duration::ZERO, || Ok(None))
            .unwrap()
            .is_none());
        let busy = wait_for_word::<()>(Duration::ZERO, || {
            Err(windows::core::Error::from_hresult(RPC_E_CALL_REJECTED).into())
        })
        .unwrap_err();
        assert!(busy.to_string().contains("Word 正忙"));
    }

    #[test]
    fn literal_word_search_keeps_unicode_and_escapes_controls() {
        assert_eq!(literal("中文^p^?"), "中文^^p^^?");
        assert_eq!(literal(&"𠮷".repeat(70)).encode_utf16().count(), 110);
        assert!(literal(&"^".repeat(200)).len() <= 110);
    }
    #[test]
    fn reverse_search_accepts_only_short_nonblank_selections() {
        assert_eq!(selected_text(" 张三，2021\r").unwrap(), "张三，2021");
        assert!(selected_text("\r\n").is_err());
        assert!(selected_text(&"𠮷".repeat(251)).is_err());
        assert_eq!(selected_text(&"甲".repeat(500)).unwrap().len(), 1500);
    }

    #[test]
    fn word_controls_match_the_visible_paragraph_and_selection() {
        assert_eq!(visible_text("单元格\r\u{7}"), "单元格");
        assert_eq!(visible_text("\u{2}\t脚注\u{b}下行\r"), "\t脚注\n下行");
        assert_eq!(visible_text("脚注\u{2}后𠮷").encode_utf16().count(), 5);
        assert_eq!(selected_text("\u{2} 甲\u{1e}乙\r\u{7}").unwrap(), "甲-乙");
        assert!(selected_text("\u{2}\r\u{7}").is_err());
    }
}
