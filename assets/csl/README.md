# 内置 CSL 样式

编译和使用引文助手时直接读取仓库中的资源包。要在程序里更新某本期刊，见[使用手册](../../docs/guide.md#单独更新样式库)。以下说明供维护内置样式时查阅。

## 双库离线目录

[`catalog.zip`](catalog.zip) 记录样式的刊名、简称、ISSN、署名、父样式和核查规则。下表链接指向构建时使用的上游提交。

| 来源 | 收录 | 可核查文内引文 | 仅供检索 |
| --- | ---: | ---: | ---: |
| [Zotero 中文社区](https://github.com/zotero-chinese/styles/tree/5296c389844ff7486c0ab7d206852333f7a04a31) | 365 | 309 | 56 |
| [Citation Style Language](https://github.com/citation-style-language/styles/tree/01ac3bc2cc2f068fdd0c746fcea4ed8cbe937d0f) | 10,881 | 10,116 | 765 |
| 合计 | 11,246 | 10,425 | 821 |

其中 10,423 个样式可读取文末布局。构建目录时提取中英文布局，解析从属关系，合并相同的规则，并记录仅供检索的原因。原样式、改编的目录和期刊样例按 [CC BY-SA 3.0](LICENSE-CC-BY-SA-3.0.txt) 分发。每份样式的作者、贡献者和原文链接可在期刊窗口用「复制来源与署名」查看，也可用 [`--list-csl`](../../docs/guide.md#查找和选用样式) 导出。

## 文献写法的离线资源

- [`styles.zip`](styles.zip) 收录 2,595 份独立样式原文。`styles.json` 记录各样式所在的压缩块、偏移和长度。从属样式复用父样式，指定的语言见 `languages.json`。
- [`processor.zip`](processor.zip) 包含 [citeproc-js 2.4.63](https://github.com/Juris-M/citeproc-js/tree/73bc1b44bc7d54d0bfec4e070fd27f5efe024ff9)（© 2009–2019 Frank Bennett）原始代码、包信息、双许可声明及 CPAL 1.0、AGPL 3.0 全文。CiteMate 选用 [CPAL 1.0](LICENSE-citeproc-js.txt)。包内的 [63 份 CSL 语言文件](https://github.com/citation-style-language/locales/tree/3d449eb4123edceeb380795f1e6137e6026801da) 沿用 CC BY-SA 3.0。

## 开发时更新

先按[开发说明](../../README.md#开发)完成一次构建。在项目根目录的开发者 PowerShell 中运行[同步脚本](../../scripts/sync-csl.ps1)。脚本下载两份固定版本的存档，核对 SHA-256，再用 [Rust 工具](../../examples/build_csl.rs)生成目录。两份存档都在 `target/csl-catalog/` 时可加 `-Offline`。

```powershell
.\scripts\sync-csl.ps1
```

重建排版资源时，按以下文件名把三个文件放入 `target/csl-catalog/`。

- [citeproc-2.4.63.tgz](https://registry.npmjs.org/citeproc/-/citeproc-2.4.63.tgz)
- [locales-3d449eb4123edceeb380795f1e6137e6026801da.zip](https://codeload.github.com/citation-style-language/locales/zip/3d449eb4123edceeb380795f1e6137e6026801da)
- [AGPL-3.0-only.txt](https://raw.githubusercontent.com/spdx/license-list-data/main/text/AGPL-3.0-only.txt)

```powershell
python -m pip install zstandard
python scripts/bundle-csl.py
```

[打包脚本](../../scripts/bundle-csl.py)校验排版器、语言存档和仓库内的 CPAL 文本，并逐一回读样式和语言映射。升级排版器时，按 npm 发布记录的 `gitHead` 核对[对应提交的 CPAL](https://github.com/Juris-M/citeproc-js/blob/73bc1b44bc7d54d0bfec4e070fd27f5efe024ff9/CPAL)、附录署名和校验值。

复建同一版本时，目录应与仓库一致。下面的测试对照 365 份中文原始样式，并用 Word 样稿逐个核查 10,425 个可用样式。

```powershell
git diff --exit-code -- assets/csl/catalog.zip
$env:CSL_DOMESTIC = (Get-Item -LiteralPath '.\target\csl-catalog\zotero-chinese-5296c389844ff7486c0ab7d206852333f7a04a31.zip').FullName
cargo test --locked --test fixture library_ -- --ignored
```

更换上游版本时，同步更新脚本里的提交和校验值、本页链接及数量断言，核对新增的仅供检索样式。

## 中文期刊专项样例

[生成脚本](../../scripts/render-journals.py)列出《金融研究》《管理世界》等 24 种期刊。脚本读取缓存的中文存档，用 Pandoc 排版虚构文章，将样例和原样式的 CRC32 写入 [`journals.json`](journals.json)。自定义样式据此判断能否使用对应样例。复建时使用 Python 3.10 或更新版本和 Pandoc 3.8.3。

```powershell
python scripts/render-journals.py
.\scripts\sync-csl.ps1 -Offline
cargo test --locked --test fixture zh::
```

要检查实际程序，先在项目根目录准备本次构建的 `引文助手.exe`，再运行 `python scripts/verify-journals.py`。脚本生成 24 组共 48 份 DOCX，检查对应关系、文末格式提示、原稿哈希和修改时间，结果保存在 `verification/`。

## 回归样式

以下文件取自上表中的 CSL 官方库，保留上游原文。完整署名及贡献者见各文件头。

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

安装 Pandoc 后，在项目根目录运行 `.\scripts\verify-csl.ps1 -CheckStyle`。脚本默认调用 `引文助手.exe`，为前三种样式各生成 400 条虚构文献，并检查作者消歧、年份后缀、叙述式与编号合并等样例。`-CheckStyle` 还会核对格式规则及其余五种样式，样稿与报告保存在 `verification/`。
