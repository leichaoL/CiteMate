//! 构建脚本：将图标嵌入 Windows 可执行文件资源（EXE 文件图标）。
//! 窗口/任务栏图标另在 main.rs 中经 ViewportBuilder::with_icon 设置。
//!
//! 注意：embed-resource 的 MSVC 分支执行 `rc.exe /fo out.lib <文件>`，
//! rc.exe 只接受 .rc 源文件，直接传 .ico 会静默产出 32 字节空库导致 EXE 无图标。
//! 因此这里必须通过 app.rc 声明图标资源（指向 assets/app_icon 中的背景版 ICO）。

#[path = "build/glass.rs"]
mod glass;

fn main() {
    println!("cargo:rerun-if-changed=build/glass.rs");
    println!("cargo:rerun-if-changed=src/gui/glass/scene.rs");
    glass::bake(&std::path::PathBuf::from(
        std::env::var_os("OUT_DIR").unwrap(),
    ));
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    for path in [
        "app.rc",
        "app.manifest",
        "assets/app_icon/background/docx-reference-checker.ico",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let version = env!("CARGO_PKG_VERSION");
    let macros = [
        format!(
            "WRC_VERSION={},{},{},0",
            env!("CARGO_PKG_VERSION_MAJOR"),
            env!("CARGO_PKG_VERSION_MINOR"),
            env!("CARGO_PKG_VERSION_PATCH")
        ),
        format!(r#"WRC_VERSION_TEXT="{version}""#),
    ];
    embed_resource::compile("app.rc", &macros)
        .manifest_required()
        .expect("无法嵌入 Windows 图标、版本信息和普通用户权限清单");
}
