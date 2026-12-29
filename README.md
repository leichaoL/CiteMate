# 引文助手 · CitMate

引文助手是一款 Windows 桌面工具。拖入 Word 文稿后，作者可以逐处检查正文引文对应哪条参考文献，也可以从文末反查每条文献在哪里被引用。

**版本 0.22.4**　[使用手册](docs/guide.md) · [命令行](docs/guide.md#命令行用法) · [开发](#开发) · [第三方资源](THIRD_PARTY.md)

## 第一次核查

1. 按下方说明构建程序，或在可写文件夹中打开已编译的 `引文助手.exe`。
2. 拖入一份 `.docx`，保留「不限定期刊」，点击 **开始核查**。也可以把[练习文本](tests/fixture/author-review.txt)粘贴到空白 Word 文档，按[两次复查练习](docs/guide.md#练习两次复查)试用。
3. 在问题清单中对照原句与文末条目。年份不同或存在多个候选时，请核对原文。候选不计入严格匹配。
4. 在 Word 中修改并保存，按 **F5** 复查。可以单独导出 CSV 和带批注的高亮副本。

核查和导出保持原稿不变。文献写法替换需要单独发起，默认写入新副本。

## 运行环境

在 Windows x64 上，核查 `.docx`、手动纠错和导出都可以独立运行，无需安装 Word 或 Zotero。

| 功能 | 运行条件 |
| --- | --- |
| 中文界面 | 自动从 Windows 系统字体目录加载 Segoe UI、微软雅黑等可用字体。缺少雅黑细体时，按钮使用常规字重。请确保系统已安装简体中文字体。 |
| 定位到 Word、查找 Word 选区 | 建议使用 Windows 桌面版 Microsoft Word 2016 或更新版本，包括 Microsoft 365。通过[跨进程 COM](https://learn.microsoft.com/en-us/windows/win32/winprog64/process-interoperability) 连接，兼容目标包括 32 位和 64 位 Word。 |
| 核验 Zotero 个人库 | 建议使用 Zotero 7 或更新版本，开启[本地 API v3](https://www.zotero.org/support/dev/web_api/v3/local_api)。此功能默认关闭。 |

以上版本为建议范围，实际能否连接取决于客户端提供的接口。程序无需配置 Word 或 Zotero 的安装路径。

## 常用功能

| 想做什么 | 从哪里开始 |
| --- | --- |
| 补录漏掉的引文、排除误识别 | [全文查漏与引文纠错](docs/guide.md#引文纠错) |
| 拆分或合并文献、修正作者与年份 | [文献纠错](docs/guide.md#文献纠错) |
| 对照期刊要求核查引文和文献写法 | [选择 CSL 样式](docs/guide.md#选用-csl-引文规范) |
| 与本机个人文献库核验 | [连接 Zotero](docs/guide.md#zotero-文献库核验) |

程序在本机读取文稿。桌面端在 EXE 旁的 [`CitMateData`](docs/guide.md#便携数据) 中保存设置和纠错记忆，记录可能含选区原文。分享程序时请保留自己的数据目录。命令行核查独立使用内置识别规则。

## 开发

在 Windows x64 上安装 Rust 的 MSVC 工具链、Visual Studio 2022 Build Tools 的 C++ 桌面开发组件和 Windows SDK。在开发者 PowerShell 7.3 或更高版本中进入项目根目录。

```powershell
cargo build --locked
cargo test --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
```

调试版位于 `target\debug\citmate.exe`。默认测试使用随源码提供的例子和运行时生成的文稿。部分标记为 `ignored` 的测试需要额外的实机环境、样稿或外部脚本。锁定依赖已缓存时，可在构建和测试命令中加 `--offline`。

```powershell
.\scripts\build-release.ps1
.\scripts\publish-release.ps1 -VerifyOnly -CheckBuildPaths
```

[发布构建](scripts/build-release.ps1)生成 `target\release\citmate.exe` 并检查本机路径。[发布脚本](scripts/publish-release.ps1)带 `-VerifyOnly` 时只检查暂存副本。去掉该选项后会备份已有的根目录程序，并将新程序复制为 `引文助手.exe`。

样式和排版资源随源码提供。更新资源时参阅[复建说明](assets/csl/README.md)和[样式更新](docs/csl-publishing.md)。安装 Pandoc 后可用 `.\scripts\verify-csl.ps1 -CheckStyle` 和 `python scripts/verify-journals.py` 验证根目录的中文名程序。

## 许可与署名

CitMate 的原创代码、文档和应用图标采用 [MIT + NO CLAUDE 1.0（MITNC-1.0）](LICENSE)。这是一份源码可用许可。第 2 条排除 Anthropic 等特定对象，保留独立用户为自身目的选择工具的权利。复制和再分发时请保留版权声明、许可声明和排除条款。

引文助手使用 [Citation Style Language（CSL）项目](https://citationstyles.org/) 的样式和语言文件，并通过 citeproc-js 排版。第三方资源与依赖各自沿用原许可，适用范围、署名与源码位置见[第三方说明](THIRD_PARTY.md)。
