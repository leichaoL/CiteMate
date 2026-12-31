# 内置 CSL 资源

普通构建直接使用仓库中的三个 ZIP。要更新桌面版的期刊样式，参见[期刊格式](../../README.md#zotero-和期刊格式)。下面的命令用于从上游存档重建内置资源。

## 来源与许可

[`catalog.zip`](catalog.zip) 收录样式名称、作者、从属关系和核查规则。下表链接指向生成目录的上游版本。

| 来源 | 收录 | 可核查文内引文 | 仅供检索 |
| --- | ---: | ---: | ---: |
| [Zotero 中文社区](https://github.com/zotero-chinese/styles/tree/5296c389844ff7486c0ab7d206852333f7a04a31) | 365 | 309 | 56 |
| [Citation Style Language](https://github.com/citation-style-language/styles/tree/01ac3bc2cc2f068fdd0c746fcea4ed8cbe937d0f) | 10,881 | 10,116 | 765 |
| 合计 | 11,246 | 10,425 | 821 |

[`styles.zip`](styles.zip) 含 2,595 份独立样式原文，从属样式复用父样式。可核查文内引文的样式中，10,423 个支持读取文末布局。

样式、改编目录和期刊样例按 [CC BY-SA 3.0](LICENSE-CC-BY-SA-3.0.txt) 分发。在期刊窗口点「复制来源与署名」可查看单刊信息。用 [`--list-csl`](../../README.md#命令行) 导出全库署名。

[`processor.zip`](processor.zip) 包含 [citeproc-js 2.4.63](https://github.com/Juris-M/citeproc-js/tree/73bc1b44bc7d54d0bfec4e070fd27f5efe024ff9)（© 2009–2019 Frank Bennett）原始代码、包信息、双许可声明及 CPAL 1.0、AGPL 3.0 全文。CiteMate 选用 [CPAL 1.0](LICENSE-citeproc-js.txt)。包内的 [63 份 CSL 语言文件](https://github.com/citation-style-language/locales/tree/3d449eb4123edceeb380795f1e6137e6026801da) 沿用 CC BY-SA 3.0。

## 重建内置资源

先按[开发说明](../../README.md#开发)构建一次，下载 Rust 依赖。以下命令均在仓库根目录运行。

### 样式目录

```powershell
.\scripts\sync-csl.ps1
git diff --exit-code -- assets/csl/catalog.zip
```

[同步脚本](../../scripts/sync-csl.ps1)下载上表的两份存档，校验 SHA-256，再离线运行[目录生成器](../../examples/build_csl.rs)。同版本重建应无差异。存档已在 `target/csl-catalog/` 时可加 `-Offline`。

### 样式原文和排版引擎

保留上一步的两份存档，再把以下文件按链接中的文件名保存到 `target/csl-catalog/`。

- [citeproc-2.4.63.tgz](https://registry.npmjs.org/citeproc/-/citeproc-2.4.63.tgz)
- [locales-3d449eb4123edceeb380795f1e6137e6026801da.zip](https://codeload.github.com/citation-style-language/locales/zip/3d449eb4123edceeb380795f1e6137e6026801da)
- [AGPL-3.0-only.txt](https://raw.githubusercontent.com/spdx/license-list-data/main/text/AGPL-3.0-only.txt)

```powershell
python -m pip install zstandard
python scripts/bundle-csl.py
```

[打包脚本](../../scripts/bundle-csl.py)生成 `styles.zip` 和 `processor.zip`。升级样式库时，同步更新脚本中的提交和校验值、本页链接与测试计数。升级排版引擎时，按 npm 的 `gitHead` 核对[上游 CPAL](https://github.com/Juris-M/citeproc-js/blob/73bc1b44bc7d54d0bfec4e070fd27f5efe024ff9/CPAL)、附录和校验值。

## 核验

用中文原文比对 365 个样式，再用同一份虚构稿逐一核查 10,425 个可用样式。

```powershell
$env:CSL_DOMESTIC = (Get-Item -LiteralPath '.\target\csl-catalog\zotero-chinese-5296c389844ff7486c0ab7d206852333f7a04a31.zip').FullName
cargo test --locked --test fixture library_ -- --ignored
```

### 中文期刊

[生成脚本](../../scripts/render-journals.py)用 Pandoc 3.8.3 和中文库存档生成 24 种期刊的样例，连同原样式的 CRC32 写入 [`journals.json`](journals.json)。

```powershell
python scripts/render-journals.py
.\scripts\sync-csl.ps1 -Offline
cargo test --locked --test fixture zh::
```

要核对实际输出，把待测程序以 `引文助手.exe` 为名放在仓库根目录，运行 `python scripts/verify-journals.py`。脚本在 `verification/` 下生成 48 份测试稿，检查引文对应、文末提示和原稿完整性。

### 其他样式

以下样式取自上表的 CSL 官方库。完整署名和贡献者见各文件头。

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

安装 Pandoc 后运行 `.\scripts\verify-csl.ps1 -Exe .\target\release\citemate.exe -CheckStyle`。脚本为前三种样式各生成 400 条虚构文献，核查作者消歧、年份后缀和编号合并等写法。`-CheckStyle` 还会核对格式规则和其余五个样式。
