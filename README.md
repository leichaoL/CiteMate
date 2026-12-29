# 引文助手 · CiteMate

引文助手是一款 Windows 桌面工具。拖入 Word 文稿后，作者可以逐处检查正文引文对应哪条参考文献，也可以从文末反查每条文献在哪里被引用。

**版本 0.22.4**　[使用手册](docs/guide.md) · [命令行](docs/guide.md#命令行用法) · [开发](#开发) · [许可与署名](#许可与署名)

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

调试版位于 `target\debug\citemate.exe`。默认测试使用随源码提供的例子和运行时生成的文稿。部分标记为 `ignored` 的测试需要额外的实机环境、样稿或外部脚本。锁定依赖已缓存时，可在构建和测试命令中加 `--offline`。

```powershell
.\scripts\build-release.ps1
.\scripts\publish-release.ps1 -VerifyOnly -CheckBuildPaths
```

[发布构建](scripts/build-release.ps1)生成 `target\release\citemate.exe` 并检查本机路径。[发布脚本](scripts/publish-release.ps1)带 `-VerifyOnly` 时只检查暂存副本。去掉该选项后会备份已有的根目录程序，并将新程序复制为 `引文助手.exe`。

样式和排版资源随源码提供。更新资源时参阅[复建说明](assets/csl/README.md)和[样式更新](docs/csl-publishing.md)。安装 Pandoc 后可用 `.\scripts\verify-csl.ps1 -CheckStyle` 和 `python scripts/verify-journals.py` 验证根目录的中文名程序。

## 许可与署名

CiteMate 的原创代码、文档和应用图标采用 [MIT + NO CLAUDE 1.0（MITNC-1.0）](LICENSE)。这是一份源码可用许可。第 2 条排除 Anthropic 等特定对象，保留独立用户为自身目的选择工具的权利。复制和再分发时请保留版权声明、许可声明和排除条款。

在 **更多 → 关于引文助手 → 许可与致谢** 中可以离线查阅项目许可和第三方声明。选中 citeproc-js 可查看作者、用途及 CSL 官网链接。第三方作品保留各自的许可。

- [Citation Style Language（CSL）项目](https://citationstyles.org/) 和 Zotero 中文社区的样式、语言文件、改编的目录及期刊样例按 [CC BY-SA 3.0](assets/csl/LICENSE-CC-BY-SA-3.0.txt) 分发。[资源说明](assets/csl/README.md)列出版本、作者和改编内容，样式来源及署名也可通过 `--list-csl` 查看。
- citeproc-js 2.4.63（© 2009–2019 Frank Bennett）选用 [CPAL 1.0](assets/csl/LICENSE-citeproc-js.txt)。当前图形版仅在「许可与致谢」中显示署名，未满足第 14 条及附录 B 要求的每次启动展示条件。对外分发前须恢复启动署名或取得允许其他展示方式的授权。解压 [processor.zip](assets/csl/processor.zip) 可取得未经改动的 `citeproc_commonjs.js`、原始双许可声明和包信息，亦可下载[上游源码包](https://registry.npmjs.org/citeproc/-/citeproc-2.4.63.tgz)。
- [组件声明](assets/licenses.json)随程序内嵌。更新 [Cargo.lock](Cargo.lock) 并完成构建后，在 Windows 上用 Python 3.11 或更高版本运行 `python scripts/collect-licenses.py` 复建。加上 `--check` 可只检查一致性。分发前请核对新增组件、字体及原生库的授权。
