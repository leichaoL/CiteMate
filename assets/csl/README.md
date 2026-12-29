# 本地 CSL 样式

## 双库离线目录

`catalog.zip` 从两份固定版本的上游存档提取标题、简称、ISSN、作者和贡献者、从属关系及可核对的文内规则。中文来源为 [Zotero 中文社区](https://github.com/zotero-chinese/styles/tree/5296c389844ff7486c0ab7d206852333f7a04a31)，国际来源为 [Citation Style Language](https://github.com/citation-style-language/styles/tree/01ac3bc2cc2f068fdd0c746fcea4ed8cbe937d0f)。每份样式保留相对路径和原作者信息，可在界面选中样式后复制来源与署名，或通过 `--list-csl` 查看。

原样式和由其改编的目录数据均按 [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/) 分发，参见[许可全文](LICENSE-CC-BY-SA-3.0.txt)。改编内容包括提取中英文布局和直接可用的文内规则、解析从属关系、合并等价规则、标记尚未支持的样式。

## 文献写法的离线资源

`styles.zip` 收录上述两库中可核查的 2,595 份独立样式原文。按来源、引文格式与宏序列排序，以 1 MiB 为未压缩上限分块，分别用 Zstandard 19 级压缩。`styles.json` 存放样式键到块号、偏移与长度的映射。排版时只解压目标所在块。打包后逐一核对原文及语言映射。选用从属期刊时，根据目录定位父样式，并从 `languages.json` 读取从属样式指定的语言。缺少文末布局时，界面提示人工复核。

`processor.zip` 含 [citeproc-js](https://github.com/Juris-M/citeproc-js/tree/73bc1b44bc7d54d0bfec4e070fd27f5efe024ff9) 2.4.63（© 2009–2019 Frank Bennett）的原始 `citeproc_commonjs.js`、包信息、LICENSE 和 CPAL 1.0、AGPL 3.0 两份许可文本。CiteMate 选用 [CPAL 1.0](LICENSE-citeproc-js.txt)，署名可在「关于引文助手 → 许可与致谢 → citeproc-js」中查阅。启动展示要求见[项目许可说明](../../README.md#许可与署名)。另含 [Citation Style Language 项目](https://citationstyles.org/)的 [63 份语言文件](https://github.com/citation-style-language/locales/tree/3d449eb4123edceeb380795f1e6137e6026801da)，沿用 CC BY-SA 3.0。应用在本机通过 QuickJS 加载这些资源，用户无需安装排版工具。

## 开发时更新

在已安装锁定依赖的 VS 开发者 PowerShell 中从项目根目录运行 `./scripts/sync-csl.ps1`。脚本按固定提交下载存档并核对 SHA-256，通过 [Rust 工具](../../examples/build_csl.rs)生成目录。已有两份存档时加上 `-Offline` 可完全离线复建。更新源版本时同步修改脚本的提交和校验值、本页链接和目录规模断言，复查不支持的原因及样例。普通编译、启动、查稿和排版均使用本地资源。Windows 端仅在用户主动检查更新时从上游下载样式并在本机编译。见[双库与单刊更新验收](../../docs/csl-publishing.md)。

同步目录后，先安装 Python 的 `zstandard` 模块，再运行 `python scripts/bundle-csl.py` 复建两个排版资源包。脚本复用两库源存档，另需将以下文件放在 `target/csl-catalog/`。打包时会核对排版器的 SHA-512 和语言存档的 SHA-256。

- [citeproc-2.4.63.tgz](https://registry.npmjs.org/citeproc/-/citeproc-2.4.63.tgz)
- [locales-3d449eb4123edceeb380795f1e6137e6026801da.zip](https://codeload.github.com/citation-style-language/locales/zip/3d449eb4123edceeb380795f1e6137e6026801da)
- [AGPL-3.0-only.txt](https://raw.githubusercontent.com/spdx/license-list-data/main/text/AGPL-3.0-only.txt)

打包脚本直接读取仓库中的 `LICENSE-citeproc-js.txt` 并校验 SHA-256。更新排版器时，请按 npm 发布记录中的 `gitHead` 取得[对应提交的 CPAL](https://github.com/Juris-M/citeproc-js/blob/73bc1b44bc7d54d0bfec4e070fd27f5efe024ff9/CPAL)，核对附录中的署名内容并同步更新校验值。

使用 PowerShell 7 验证固定版本的目录和原始样式。首次同步运行 `./scripts/sync-csl.ps1`，后续可复用缓存。

```powershell
./scripts/sync-csl.ps1 -Offline
git diff --exit-code -- assets/csl/catalog.zip
$env:CSL_DOMESTIC = (Get-Item -LiteralPath '.\target\csl-catalog\zotero-chinese-5296c389844ff7486c0ab7d206852333f7a04a31.zip').FullName
cargo test --locked --test fixture library_ -- --ignored
```

专项测试对照 365 份中文原始样式的导入结果和目录结果，并逐一运行 10,425 个可核查条目，检查 Word 夹具的对应关系。后者验证目录可用性。期刊的具体格式差异另由下列中文期刊专项样例和排版回归覆盖。

## 中文期刊专项样例

[中文样例生成工具](../../scripts/render-journals.py)使用同一中文社区存档，按中文布局渲染一篇虚构期刊文章。开发机上使用 Python 3.10+ 与 Pandoc 3.8.3，运行 `python scripts/render-journals.py` 后再执行 `./scripts/sync-csl.ps1 -Offline`。生成器按原样式中的中文或通用 `page-range-delimiter` 复核页码连接符。程序本身只用内置数据。原始样式不变，分支处理文件留在 `target/csl-catalog/probes/`。经排版得到的 [journals.json](journals.json) 保留各样例和用于区别本机自定义样式的 CRC32，按上方相同许可分发，原作者和源码见目录对应条目。更新时用 `cargo test --locked --test fixture zh::` 验证，测试会把换过作者、篇名、刊名、年份和页码的 24 份样例与程序生成的建议逐字比较。

首批八种为《金融研究》、《管理世界》、《经济研究》、《会计研究》、《经济学（季刊）》、《中国工业经济》、《世界经济》、《财经研究》。另有《中国农村经济》、《中国行政管理》、《产业经济研究》、《人口研究》、《农业技术经济》、《南开经济研究》、《国际金融研究》、《管理评论》、《经济理论与经济管理》、《经济管理》、《财贸经济》、《金融评论》、《社会学研究》、《生态学报》、《计算机学报》、《心理科学进展》。每种样式用更换作者、年份、题名、刊名和页码的样稿测试，再人为修改题名标点验证提示。前八种另做两两交叉和候选排名验证。

运行 `python scripts/verify-journals.py`，用 Pandoc 生成 48 份 DOCX，由根目录的中文名发布程序逐一核查。脚本检查引文与条目的对应关系、文末提示数、源文件哈希和修改时间，按期刊汇总到 `verification/` 下的独立目录。正文标点和多文献类型另由 `tests/zh/` 下的测试覆盖。

## 回归样式

下列文件来自 [Citation Style Language 官方样式仓库的固定版本](https://github.com/citation-style-language/styles/tree/01ac3bc2cc2f068fdd0c746fcea4ed8cbe937d0f)，按原样使用，署名及贡献者详见文件头。样式文件以 [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/) 发布。

| 文件 | 样式 | 作者 |
| --- | --- | --- |
| apa.csl | APA 第 7 版 | Brenton M. Wiernik、Andrew Dunning |
| china-national-standard-gb-t-7714-2015-author-date.csl | GB/T 7714-2015 著者—出版年制 | 牛耕田 |
| china-national-standard-gb-t-7714-2015-numeric.csl | GB/T 7714-2015 顺序编码制 | 牛耕田 |
| journal-of-finance.csl | Journal of Finance | Ted Moorman |
| the-quarterly-journal-of-economics.csl | The Quarterly Journal of Economics | Patrick O'Brien |
| nature.csl | Nature | Michael Berkowitz |
| science.csl | Science | Julian Onions |
| ieee.csl | IEEE | Michael Berkowitz |

在项目根目录用 PowerShell 7 执行 `./scripts/verify-csl.ps1`，使用本机 Pandoc 生成固定样例和批量样例。默认前三种样式各生成 400 条虚构文献，每篇各引用两次。另有 13 份独立样例验证作者消歧、年份后缀、叙述式与编号合并。加上 `-CheckStyle` 同时验证样式规则和其余五种期刊样式各一个样例。脚本核对引文次数、段落、实际关联篇名和源文件完整性。样稿与报告保存在 `verification/`。
