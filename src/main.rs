#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod cli;
mod gui;
mod job;

fn main() -> eframe::Result {
    #[cfg(windows)]
    {
        use windows::Win32::System::LibraryLoader::{
            SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32,
        };
        // 不从文稿目录或 PATH 装载运行时系统 DLL。
        unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|e| eframe::Error::AppCreation(Box::new(e)))?;
    }
    #[cfg(windows)]
    if let Some(warning) = citemate::csl_update::initialize() {
        eprintln!("{warning}");
    }
    let arguments: Vec<String> = std::env::args().collect();
    if arguments.iter().any(|argument| {
        matches!(
            argument.as_str(),
            "--check" | "--search-csl" | "--list-csl" | "--zotero"
        )
    }) {
        let code = match cli::run_cli(&arguments[1..]) {
            Ok(code) => code,
            Err(error) => {
                eprintln!("检查未完成：{error}");
                2
            }
        };
        std::process::exit(code);
    }
    if arguments
        .iter()
        .any(|argument| argument == "--help" || argument == "-h")
    {
        println!("{}", cli::help(&arguments[0]));
        return Ok(());
    }
    gui::run()
}
