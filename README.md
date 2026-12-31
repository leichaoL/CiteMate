# 引文助手 · CiteMate

引文助手核对 Word 正文引文和文末参考文献，找出漏列、未引用或对应不明的条目。支持作者—年份制和数字编号制。选中一条问题，就能对照原句和候选文献。

**版本 0.22.11** · Windows x64 · [图文手册](docs/guide.md) · [命令行](docs/guide.md#命令行用法) · [版本日志](CHANGELOG.md) · [从源码构建](#开发)

![问题清单选中了「年份不同」。下方显示正文和候选文献，差异年份分别为 2019 和 2020。](assets/guide/review.png)

图中正文写的是「林远，2019」，文末只有一条林远 2020 年的文献。选中「年份不同」，就能对照原句和候选条目。核实出处后再改稿。

## 第一次核查

1. 将 `CiteMate-0.22.11-windows-x64.zip` 解压到可写的文件夹，双击 `引文助手.exe`。
2. 拖入 `.docx` 文稿，点「开始核查」。只核对引文和文献时，保留默认选项即可。
3. 选中问题，在 Word 中改好并保存。回到引文助手按 **F5**，点「查看变化」核实修改结果。
4. 按 **Ctrl+S** [导出副本或 CSV 明细](docs/guide.md#导出核查结果)。想在 Word 里逐条看原因，勾选「添加问题批注」。

核查和导出不会改动原稿。[替换文献写法](docs/guide.md#确认并替换建议)需要另行确认，默认写入修订副本。

想试一遍图中的例子，可以用[练习文本](tests/fixture/author-review.txt)跟着手册[做两次复查](docs/guide.md#练习两次复查)。在程序里按 **F1** 可查看操作提示和快捷键。

## 运行环境

基本核查在本机完成，无需安装 Word 或 Zotero。界面从系统字体目录加载 Segoe UI、微软雅黑等字体。请确保 Windows 已安装简体中文字体。

- [定位到 Word 和查找选区](docs/guide.md#定位到-word)需要桌面版 Word，建议使用 Word 2016 或更新版本，包括 Microsoft 365。
- [核验 Zotero 个人库](docs/guide.md#zotero-文献库核验)建议使用 Zotero 7 或更新版本。请先在 Zotero 中开启本地 API。

## 常用功能

| 要做的事 | 操作 |
| --- | --- |
| 补录一处引文 | 在[全文查漏](docs/guide.md#引文纠错)里拖选原文，点「设为引文」 |
| 拆分误合并的文献 | 在[文献纠错](docs/guide.md#文献纠错)里选「拆分条目」 |
| 查一篇文献被引用了几次 | 在[文献与引用](docs/guide.md#查看和标记问题)里查看次数和原句 |
| 按投稿要求检查格式 | 打开[期刊格式](docs/guide.md#选用-csl-引文规范)，搜索刊名或 ISSN |

桌面版可在不同文稿间[沿用纠错](docs/guide.md#换稿后的纠错记忆)。程序旁的 [`CitMateData`](docs/guide.md#便携数据) 保存设置和纠错记录，可能包含原文和文件路径。**升级时保留这个目录，分享程序时请勿附带。**

## 开发

安装 [rustup](https://rustup.rs/)、Visual Studio 2022 Build Tools 的「使用 C++ 的桌面开发」组件和 Windows SDK。用 PowerShell 7.3 或更新版本加载 x64 开发者环境，进入项目根目录。首次构建需要联网下载依赖。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.97.1-x86_64-pc-windows-msvc'
rustup toolchain install $env:RUSTUP_TOOLCHAIN --profile minimal --component rustfmt,clippy --no-self-update
cargo build --locked
```

调试版位于 `target\debug\citemate.exe`。样式和排版引擎已随源码提供。测试使用公开样例和临时生成的文稿。

```powershell
cargo fmt --all -- --check
cargo test --locked
cargo test --locked --test fixture accuracy::holdout -- --ignored --exact
cargo clippy --locked --all-targets -- -D warnings
```

以下命令生成 `target\release\citemate.exe`，检查本机路径、版本信息和权限清单。

```powershell
.\scripts\build-release.ps1
.\scripts\publish-release.ps1 -VerifyOnly -CheckBuildPaths
```

`-VerifyOnly` 只校验暂存副本。去掉它后，[发布脚本](scripts/publish-release.ps1)会备份已有程序，再更新根目录的 `引文助手.exe`。

维护期刊样式时，参阅[内置资源重建](assets/csl/README.md)和[样式库更新](docs/csl-publishing.md)。

## GitHub 自动构建与发布

向 `main` 推送代码、向该分支提交拉取请求或手动运行 [Windows 工作流](.github/workflows/windows.yml)，都会触发构建、测试和打包检查。只有推送版本标签才会发布。

1. 同步更新 `Cargo.toml`、`Cargo.lock`、本页版本号和[版本日志](CHANGELOG.md)。日志首项用 `## 0.22.11` 这样的标题，正文将作为 Release 说明。
2. 暂存改动，用 Python 3.11 或更新版本运行 `python scripts/release.py`。公开前另行检查提交历史、作者邮箱、文稿片段、图片和新增资源。分享源码时用 `git archive` 导出已检查的提交。
3. 将提交合入 `main`，再推送对应的版本标签，例如 `v0.22.11`。验证通过后，工作流自动发布便携 ZIP 和 `SHA256SUMS`。建议限制 `main` 分支和 `v*` 标签的写入权限。

下载后可用 `Get-FileHash -Algorithm SHA256 .\CiteMate-0.22.11-windows-x64.zip` 与 `SHA256SUMS` 核对。

本机打包需要干净的 Git 工作树。完成发布构建和校验后运行 `python scripts/release.py --pack`，输出到新建的 `target/distribution/`。再次打包前先移走上次的输出。ZIP 只含 `引文助手.exe` 和 `LICENSE`。

## 许可与署名

原创代码、文档和应用图标采用 [MIT + NO CLAUDE 1.0（MITNC-1.0）](LICENSE)。这份源码可用许可的第 2 条列明了对 Anthropic 等特定对象的限制。复制和再分发时请保留版权声明、许可声明和排除条款。

- [CSL 样式、语言文件及改编数据](assets/csl/README.md)采用 [CC BY-SA 3.0](assets/csl/LICENSE-CC-BY-SA-3.0.txt)。用 `--list-csl` 可查看各样式的来源和署名。
- citeproc-js 2.4.63（© 2009–2019 Frank Bennett）选用 [CPAL 1.0](assets/csl/LICENSE-citeproc-js.txt)。[processor.zip](assets/csl/processor.zip) 包含原始源码及许可，也可下载[上游源码包](https://registry.npmjs.org/citeproc/-/citeproc-2.4.63.tgz)。

在「更多 → 关于引文助手 → 许可与致谢」可离线查阅[第三方声明](assets/licenses.json)。更新依赖并构建后，在 Windows 上用 Python 3.11 或更新版本运行 `python scripts/collect-licenses.py` 重新生成声明，加 `--check` 可只核对内容。
