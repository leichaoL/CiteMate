# 引文助手 · CiteMate

核对 Word 文稿中的引文和参考文献。哪些引文在文末找不到出处？哪些文献列了却没引用？点开一条问题，就能对照正文原句和文末条目。支持作者—年份制和数字编号制。

**[下载 Windows x64 便携版](https://github.com/leichaoL/CiteMate/releases/download/v0.22.11/CiteMate-0.22.11-windows-x64.zip)** · **版本 0.22.11** · [版本日志](CHANGELOG.md) · [命令行](#命令行) · [从源码构建](#开发)

解压到可写的文件夹，双击 `引文助手.exe`。核查在本机完成，无需安装 Word 或 Zotero。请保留 Windows 的简体中文字体（微软雅黑）。

## 第一次核查

1. 拖入 `.docx` 文件，点右下角的「开始核查」。只检查引文和文献是否对应，保留「不限定期刊」即可。
2. 点一条问题，看下方标出的差异。图中正文写的是「林远，2019」，文末列的是林远 2020 年的文章。先核实引用的是哪一篇，再决定改正文还是改文末。
3. 在 Word 里改好并保存，回到问题清单按 **F5**，点「查看变化」。如果要把问题发给合作者，按 **Ctrl+S** [导出带批注的副本](#导出给合作者)。

![选中「年份不同」，下方同时标出正文的 2019 和文末候选的 2020。](assets/guide/review.png)

**为什么改了一个年份，少了两条问题？** 候选文献不计入匹配。改对年份后，正文找到了出处，文末那条文献也有了引用。

<details>
<summary>用图中的练习稿试一遍</summary>

把[练习文本](tests/fixture/author-review.txt)粘贴到空白 Word 文档，保留分段，保存为 `.docx`。用默认选项核查。文稿和文献均为虚构。

![选稿后的预览，底栏可选期刊和核查范围。](assets/guide/preview.png)

在正文依次做下面两处修改。每改一处，保存后回到引文助手按 **F5**。

| 练习步骤 | 引文已匹配 | 文献已引用 | 剩余问题 |
| --- | --- | --- | --- |
| 初次核查 | 1/3 | 1/3 | 3 组 4 条 |
| 把「林远，2019」改为「林远，2020」 | 2/3 | 2/3 | 2 组 2 条 |
| 把「赵嘉，2022」改为「夏岚，2022」 | 3/3 | 3/3 | 0 组 |

![第一次修改后点「查看变化」，林远的引文和文末条目都列在「不再出现」中。](assets/guide/changes.png)

</details>

### 逐条复核

- **回到原稿。** 先用桌面版 Word 打开文稿，再点「定位到 Word」就能接着编辑。未打开的文稿会以只读方式打开。建议使用 Word 2016 或更新版本，包括 Microsoft 365。
- **记录进度。** 在清单中按空格标为已复核，勾选「只看待复核」接着看。按 **Ctrl+Z** 撤销。用相同路径和核查选项重开文稿，仍能认出的同一问题会保留标记。标记只记录进度，不改变统计和导出结果。
- **反查引用。** 从「全部问题」菜单进入「文献与引用」，查看每条文献的引用次数和原句。按 **Ctrl+F** 搜索，按 **F1** 查看帮助和快捷键。

### 导出给合作者

按 **Ctrl+S**，选「高亮 Word 副本」，勾选「添加问题批注」。只想突出有问题的地方，再勾选「仅高亮问题引文」。确认目录后点「导出」，默认在原稿旁新建文件。脚注和尾注只高亮。

<details>
<summary>查看导出选项和颜色说明</summary>

![导出带问题批注的 Word 副本，只高亮问题引文。](assets/guide/export.png)

绿色表示已匹配，黄色表示需核对候选或歧义，红色表示无候选的缺失、未引用或格式问题。需要表格时选「CSV 明细」，可与 Word 副本一起导出。清单里的筛选条件不会缩小导出范围。

</details>

## 程序读错了怎么办

先检查「核查选项」。文末范围不对时，指定参考文献的起止标题。有修订或脚注时，确认读取的版本和范围。圆括号数字或纯数字上标可能被当作普通数字，可手动选「数字编号制」和对应形式。

**原文正确、识别有误时再用纠错。** 纠错会重新计算结果和引用次数，保留 Word 原文。即使清单已空，也可以在「全文查漏」里检查漏读的引文。

<details>
<summary>正文里漏了一处引文，或者把普通文字当成了引文</summary>

在「全文查漏」中点击橙色虚线，核对右侧原句后选「确认为引文」或「这不是引文」。没有虚线时，在同一段里拖选完整的作者和年份或整组编号，点「设为引文」。选多或选少了字，用「修正识别范围」。

![全文查漏中选中了带页码的引文，右侧可确认或排除。](assets/guide/confirm.png)

</details>

<details>
<summary>文末两条被读成一条，或者作者、年份、编号有误</summary>

打开「全部问题 → 文献与引用」，选中条目，点「文献纠错」。两条被读成一条时，选「拆分条目」，指定后一条从哪一段开始，再点「拆分并核查」。如果两条写在同一段，先在 Word 里分段并保存，再按 **F5**。

![文献纠错中从第 2 段拆分，把《春山》和《旧城》分成两条。](assets/guide/split.png)

一条被拆成两条时，选前一条，点「合并下条」。只读错了作者、年份或编号时，选「修正识别」。

</details>

正文和文末的纠错按内容保存。改名、另存或换一篇论文，遇到能唯一定位的相同内容时，桌面版会自动沿用。可在「更多 → 纠错记忆」查找和删除，删除后对所有文稿生效。

## 核对 Zotero 个人库

1. 启动 Zotero（建议 7 或更新版本），在「设置 → 高级」勾选「允许此计算机上的其他应用程序与 Zotero 通讯」，开启本地 API。核验期间保持 Zotero 运行。
2. 在引文助手的「更多 → 应用设置 → 文献库核验」中勾选「连接本机 Zotero」。
3. 回到「文献与引用」，点「待核对文献」，对照作者、年份、题名和 DOI。改过库内资料后点「重新核验」。

核验只读取本机个人库。库内结果供对照，不改变稿内判定。

## 按期刊检查格式

选稿后点「期刊格式（可选）」，按刊名或 ISSN 搜索，双击选定。自备的 `.csl` 文件从「其他样式 → 导入 CSL…」打开。核查后，在「格式问题」里逐处查看，在「文献写法与引用」里对照原文和建议。

**核查和导出不会改动原稿。** 要应用建议，先保存并关闭 Word 文稿，再点「替换此处」或「批量替换」，核对文件路径和改动后确认。默认写入修订副本。若在「更多 → 应用设置 → 文稿修改」中选择了直接修改原稿，程序会在写入前备份。

更新单刊可在期刊窗口点「检查此样式更新」。更新整库请到「更多 → 应用设置 → CSL 样式库」。整库更新会覆盖该库的单刊更新，可用「回退上一版」撤回。安装和回退都在重启后生效。

## 升级和换电脑

关闭程序，保留 `引文助手.exe` 旁的 `CitMateData` 文件夹，再解压新版。换电脑时把它和程序一起复制。这个文件夹保存设置、纠错、复核进度和样式库更新，可能含有原文和路径。**分享软件请直接转发下载链接。**

## 命令行

在程序目录打开 PowerShell 7，把 `文稿.docx` 换成实际文件名。命令行核查不沿用桌面版纠错，核验 Zotero 需单独运行。

```powershell
# 在文稿旁生成带时间的 CSV
.\引文助手.exe --check '文稿.docx' | Out-Host

# 同时生成带批注的高亮稿
.\引文助手.exe --check '文稿.docx' --highlight-docx '核对稿.docx' --comments | Out-Host

# 查找样式，按期刊核查
.\引文助手.exe --search-csl '金融研究' | ConvertFrom-Csv
.\引文助手.exe --check '文稿.docx' --csl 'zh:金融研究' | Out-Host

# 读取本机 Zotero 个人库
.\引文助手.exe --zotero '文稿.docx' | ConvertFrom-Json
```

高亮稿须使用新文件名。`--report` 指定的同名 CSV 会被覆盖。`--check` 的退出码为 0（无错误级问题）、1（有错误级问题）或 2（处理失败）。用 `--help` 查看完整选项，`--list-csl` 列出样式及来源。

## 开发

安装 [rustup](https://rustup.rs/)、Visual Studio 2022 Build Tools 的「使用 C++ 的桌面开发」组件和 Windows SDK。用 PowerShell 7.3 或更新版本加载 x64 开发者环境，在项目根目录运行下列命令。首次构建需联网下载依赖。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.97.1-x86_64-pc-windows-msvc'
rustup toolchain install $env:RUSTUP_TOOLCHAIN --profile minimal --component rustfmt,clippy --no-self-update
cargo build --locked
```

调试版位于 `target\debug\citemate.exe`。内置样式和排版引擎已随源码提供。

<details>
<summary>运行测试、打包和发布</summary>

使用 Python 3.11 或更新版本。以下命令生成并校验 `target\release\citemate.exe`。

```powershell
cargo fmt --all -- --check
cargo test --locked
cargo test --locked --test fixture accuracy::holdout -- --ignored --exact
cargo clippy --locked --all-targets -- -D warnings
python scripts/collect-licenses.py --check
.\scripts\build-release.ps1
.\scripts\publish-release.ps1 -VerifyOnly -CheckBuildPaths
```

发布前同步更新 `Cargo.toml`、`Cargo.lock`、本页的版本和下载链接、[版本日志](CHANGELOG.md)。暂存后运行 `python scripts/release.py` 核对公开文件和版本。要在本机打包，运行 `python scripts/release.py --pack`，输出目录 `target/distribution/` 须尚未创建。

[Windows 工作流](.github/workflows/windows.yml)只在手动运行或推送 `v*` 标签时构建。手动运行只做验证。发布时将提交合入 `main`，再推送对应的版本标签（如 `v0.22.11`）。测试和校验通过后，工作流使用日志首项作为发布说明，上传便携 ZIP 和 `SHA256SUMS`。

维护样式可参阅[内置资源重建](assets/csl/README.md)和[样式库更新](docs/csl-publishing.md)。变更依赖并构建后，运行 `python scripts/collect-licenses.py` 更新第三方声明。

</details>

## 许可与署名

原创代码、文档和应用图标采用 [MIT + NO CLAUDE 1.0（MITNC-1.0）](LICENSE)。第 2 条列明了对 Anthropic 等特定对象的限制。复制或再分发时请保留版权声明、许可声明和排除条款。

- [CSL 样式、语言文件及改编数据](assets/csl/README.md)采用 [CC BY-SA 3.0](assets/csl/LICENSE-CC-BY-SA-3.0.txt)。
- citeproc-js 2.4.63（© 2009–2019 Frank Bennett）选用 [CPAL 1.0](assets/csl/LICENSE-citeproc-js.txt)。[内置资源](assets/csl/processor.zip)含原始源码及许可，也可下载[上游源码包](https://registry.npmjs.org/citeproc/-/citeproc-2.4.63.tgz)。

在「更多 → 关于引文助手 → 许可与致谢」可离线查阅[第三方声明](assets/licenses.json)。
