<h1 align="center">
  <img src="assets/app_icon/background/docx-reference-checker-64.png" width="64" height="64" alt=""><br>
  CiteMate · 引文助手
</h1>

<p align="center">核对 Word 文稿中的引文和参考文献，找出缺少出处的引文和未被引用的文献。</p>

**[下载 Windows x64 版 0.22.12](https://github.com/leichaoL/CiteMate/releases/download/v0.22.12/CiteMate-x64.exe)** · [版本日志](CHANGELOG.md) · [反馈问题](https://github.com/leichaoL/CiteMate/issues) · [命令行](#命令行) · [开发](#开发)

把 `CiteMate-x64.exe` 放在可写的文件夹里，双击运行。拖入一份 `.docx`，确认文件名，点「开始核查」。程序在本机读取文稿，自动识别作者—年份制和数字编号制。核查无需安装 Word 或 Zotero，原稿保持不变。

截图和操作说明基于 **版本 0.22.13**（开发中）。

![选中「年份不同」，引文助手在原句和候选文献中分别标出 2019 和 2020。](assets/guide/review.png)

## 核对引文

上图的正文写着「林远，2019」，文末只有林远 2020 年的文章。**候选文献不计入匹配。** 这处引文缺少出处，文末那篇文章也算未被引用。清单把这两条问题放在同一行，方便对照。

1. 选中「年份不同」，查看原句和文末条目。核实引用的是哪一篇，再决定改哪一处。
2. 先用桌面版 Word（建议 2016 或更新版本）打开原稿，再点「定位到 Word」跳到原句。未打开的文稿会以只读方式打开。
3. 保存修改，回到清单按 **F5**，点「查看变化」。可分别查看「新增」「仍有」和「不再出现」的问题。「不再出现」显示上次核查的原文。

<details>
<summary>试用图中的练习稿</summary>

复制下面的文字，粘贴到空白 Word 文档，保留分段，保存为 `.docx`。用默认选项核查。

```text
青禾书屋的借阅记录
引文核查练习稿。书屋、数据、作者和文献均为虚构。
记录方法
青禾书屋每周按借出的册数统计借阅量（周宁，2021）。
读者一次借走三本书，记为三册借阅、一次到访（林远，2019）。
闭馆后投入还书箱的图书，次日开馆时登记（赵嘉，2022）。
参考文献
周宁. 按周汇总社区书屋借阅量[J]. 阅读观察, 2021, 6(2): 12-18.
林远. 图书借阅与到访人次的分别统计[J]. 馆务札记, 2020, 5(3): 21-26.
夏岚. 自助还书箱的跨日登记方法[J]. 阅读观察, 2022, 7(1): 35-39.
```

| 初次核查 | 修改后复查 |
| --- | --- |
| ![将练习稿拖进窗口，在右下角点「开始核查」。](assets/guide/preview.png) | ![林远的两条问题都列在「不再出现」中。](assets/guide/changes.png) |
| 只有周宁的引文能对上，匹配数为 **1/3**。清单把 4 条问题分成 3 组。 | 把「林远，2019」改成「林远，2020」，保存后按 F5。匹配数为 **2/3**，还剩 2 条问题。 |

再把「赵嘉，2022」改为「夏岚，2022」，保存后按 **F5**。三处引文都有了出处，文末的三条文献也都用到了。

</details>

### 逐条复核

图中「年份不同」旁的「2 条」指一处引文和一条文献。展开「逐条复核」，勾选其中一条的「已复核」，清单会显示「已复核 1/2」。点「整组标为已复核」，底栏的全稿进度就会变为 2/4。用相同路径和核查选项重开文稿，未变化的问题会保留标记。

| 常用操作 | 用法 |
| --- | --- |
| 标记进度 | 按 **空格** 标为已复核，按 **Ctrl+Z** 撤销。勾选「只看待复核」可隐藏已看过的问题。标记不改变匹配数。 |
| 反查引用 | 点「全部问题 → 文献与引用」，按 **Ctrl+F** 查找作者、年份或题名，查看引用次数和原句。 |
| 导出批注 | 按 **Ctrl+S**，勾选「高亮 Word 副本」和「添加问题批注」，点「导出」。默认在原稿旁新建文件。 |
| 更多快捷键 | 按 **F1** 打开帮助。 |

<details>
<summary>导出选项和高亮颜色</summary>

![导出窗口中勾选了「添加问题批注」和「仅高亮问题引文」。](assets/guide/export.png)

绿色表示已匹配，黄色表示有候选或存在歧义，红色表示缺失、未引用或格式问题。勾选「仅高亮问题引文」可跳过已匹配且格式正确的引文。脚注和尾注只高亮。

选「CSV 明细」可同时导出表格。清单筛选和复核标记不会缩小导出范围。导出后点文件旁的「复制路径」即可取得完整路径。

</details>

## 纠正识别结果

选稿页只预览文稿开头。核查时，默认读取全文、脚注和尾注。

整段参考文献都没读到时，回到「核查设置 → 核查选项」。例如，文献列在“参考书目”和“附录”之间，就把这两个标题分别填入「参考文献标题」和「结束标题」。圆括号编号或纯数字上标漏读时，选「数字编号制」和相应的编号形式。

改好选项，点「按新设置核查」。选「返回上次结果」可继续上次的复核，此时按 **F5** 仍沿用上次的设置。

个别引文或条目读错时，可在下列位置纠正。纠正后程序会重新核查，保留 Word 原文。

| 正文引文 | 文末条目 |
| --- | --- |
| ![全文查漏用虚线标出带页码的引文。](assets/guide/confirm.png) | ![从第 2 段起拆出《旧城》。](assets/guide/split.png) |
| 在「全文查漏」中点橙色虚线，选「确认为引文」或「这不是引文」。没有虚线时，在同一段中拖选完整引文，点「设为引文」。 | 在「全部问题 → 文献与引用」选中条目，点「文献纠错」。两条读成一条时，选「拆分条目」，指定后一条的起始段，点「拆分并核查」。 |

一条被分成两条时，选前一条，点「合并下条」。两条写在同一段时，先在 Word 里分段，保存后按 **F5**。作者、年份或编号读错时，点「修正识别」。

**纠错记忆在文稿间共享。** 改名、另存或换一篇论文，能唯一定位的相同内容仍会沿用纠错。编号按当前文稿读取。可在「更多 → 纠错记忆」中删除，删除对所有文稿生效。

## Zotero 和期刊格式

<details>
<summary>核对 Zotero 个人库</summary>

1. 启动 Zotero（建议 7 或更新版本），在「设置 → 高级」勾选「允许此计算机上的其他应用程序与 Zotero 通讯」，开启[本地 API](https://www.zotero.org/support/dev/web_api/v3/local_api)。核验期间保持 Zotero 运行。
2. 在引文助手的「更多 → 应用设置 → 文献库核验」中勾选「连接本机 Zotero」。
3. 核查后如有差异，在问题清单点「待核对文献」，对照作者、年份、题名和 DOI。改过库里的记录后点「重新核验」。

核验只读取本机个人库，不改变稿内判定。

</details>

<details>
<summary>按期刊检查格式或导入 CSL 样式</summary>

选稿后点「期刊格式（可选）」，按刊名或 ISSN 搜索，双击选定。已有 `.csl` 文件时，点「其他样式 → 导入 CSL…」。核查后在「格式问题」查看各处差异，在「文献写法与引用」对照文末原文和建议。

应用建议前先保存并关闭 Word 文稿。点「替换此处」或「批量替换」，核对文件和改动后确认。**默认写入修订副本。** 若在「更多 → 应用设置 → 文稿修改」中选了直接修改原稿，程序会先备份。

在期刊窗口点「检查此样式更新」可更新单刊。在「更多 → 应用设置 → CSL 样式库」可更新整库或回退上一版。整库更新会覆盖该库的单刊更新，重启后生效。

</details>

## 升级和换电脑

关闭旧版，把新的 `CiteMate-x64.exe` 放在原有的 `CitMateData` 文件夹旁，双击新程序。换电脑时把两者一起复制。界面使用 Windows 的[微软雅黑](https://learn.microsoft.com/en-us/typography/font-list/microsoft-yahei)字体。

`CitMateData` 保存设置、复核进度、纠错记忆和样式库更新，可能包含原文和路径。分享软件请转发下载链接。反馈识别问题时，请提供一组能复现问题的虚构引文和文末条目。

## 命令行

<details>
<summary>PowerShell 核查命令和退出码</summary>

在程序目录打开 PowerShell 7，把 `文稿.docx` 换成实际文件名。命令行不读取桌面版的纠错记忆。

```powershell
.\CiteMate-x64.exe --check '文稿.docx' | Out-Host
.\CiteMate-x64.exe --check '文稿.docx' --highlight-docx '核对稿.docx' --comments --no-csv | Out-Host
```

第一条命令在原稿旁新建 CSV。第二条只生成带批注的 Word 副本，请用新文件名。

`--check` 返回 0 表示没有错误级问题，1 表示有错误级问题，2 表示处理失败。

用 `--search-csl` 查找样式键。`--report` 指定的 CSV 如果已存在会被覆盖。`--zotero` 单独运行，需要先开启 Zotero 的本地 API。

```powershell
.\CiteMate-x64.exe --search-csl '金融研究' | ConvertFrom-Csv
.\CiteMate-x64.exe --check '文稿.docx' --csl 'zh:金融研究' --report '期刊核查.csv' | Out-Host
.\CiteMate-x64.exe --zotero '文稿.docx' | ConvertFrom-Json
.\CiteMate-x64.exe --help | Out-Host
```

</details>

## 开发

<details>
<summary>从源码构建 Windows x64 版</summary>

安装 [rustup](https://rustup.rs/)、Visual Studio 2022 Build Tools 的「使用 C++ 的桌面开发」工作负载和 Windows SDK。在 x64 开发者环境中用 PowerShell 7.3 或更新版本进入仓库根目录。

```powershell
$env:RUSTUP_TOOLCHAIN = '1.97.1-x86_64-pc-windows-msvc'
rustup toolchain install $env:RUSTUP_TOOLCHAIN --profile minimal --component rustfmt,clippy --no-self-update
cargo build --locked
```

生成的程序位于 `target\debug\citemate.exe`。首次构建需联网下载依赖。样式和排版引擎已随源码提供。

</details>

<details>
<summary>测试与发布</summary>

另需 Python 3.11 或更新版本。下列命令生成并校验 `target\release\citemate.exe`。

```powershell
cargo fmt --all -- --check
cargo test --locked
cargo test --locked --test fixture accuracy::holdout -- --ignored --exact
cargo clippy --locked --all-targets -- -D warnings
python scripts/collect-licenses.py --check
.\scripts\build-release.ps1
.\scripts\publish-release.ps1 -VerifyOnly -CheckBuildPaths
```

发布前更新 `Cargo.toml`、`Cargo.lock`、本页版本和下载链接，写好[版本日志](CHANGELOG.md)首项。暂存后运行 `python scripts/release.py` 核对公开文件和版本。加 `--pack` 可在本机生成发行文件和说明，要求 `target/distribution/` 尚不存在。

[Windows 工作流](.github/workflows/windows.yml)只在手动运行或推送 `v*` 标签时构建。手动运行仅作验证。发布时，先将提交合入 `main`，再推送对应的版本标签（如 `v0.22.12`）。验证通过后，工作流将日志首项和 SHA-256 写入发布说明，只上传 `CiteMate-x64.exe`。

变更依赖并构建后，运行 `python scripts/collect-licenses.py` 更新第三方声明。样式维护见[内置资源](assets/csl/README.md)和[样式库更新](docs/csl-publishing.md)。

</details>

## 许可与署名

原创代码、文档和图标采用 [MIT + NO CLAUDE 1.0（MITNC-1.0）](LICENSE)。第 2 条对 Anthropic 等特定对象设有限制。再分发时请保留版权声明、许可声明和排除条款。

[CSL 样式、语言文件及改编数据](assets/csl/README.md)采用 [CC BY-SA 3.0](assets/csl/LICENSE-CC-BY-SA-3.0.txt)。citeproc-js 2.4.63（© 2009–2019 Frank Bennett）选用 [CPAL 1.0](assets/csl/LICENSE-citeproc-js.txt)，源码见[内置资源](assets/csl/processor.zip)或[上游源码包](https://registry.npmjs.org/citeproc/-/citeproc-2.4.63.tgz)。

[第三方声明](assets/licenses.json)也可在「更多 → 关于引文助手 → 许可与致谢」离线查看。
