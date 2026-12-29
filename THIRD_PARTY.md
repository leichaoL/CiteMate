# 第三方资源与依赖

以下第三方作品保留各自的许可。[CitMate 的 MITNC-1.0](LICENSE) 仅适用于项目原创部分。

## CSL 样式和语言文件

引文助手使用 [Citation Style Language（CSL）项目](https://citationstyles.org/) 和 Zotero 中文社区的资源。样式、语言文件、改编的目录数据和期刊样例按 [CC BY-SA 3.0](assets/csl/LICENSE-CC-BY-SA-3.0.txt) 分发。[资源说明](assets/csl/README.md)列出来源、版本和改编内容。各样式的作者和来源保留在样式文件及目录中，可用 `--list-csl` 查看。

## citeproc-js 2.4.63

© 2009–2019 Frank Bennett · citeproc-js implements the Citation Style Language · [https://citationstyles.org/](https://citationstyles.org/)

CitMate 选用 [CPAL 1.0](assets/csl/LICENSE-citeproc-js.txt) 分发该组件。解压 [processor.zip](assets/csl/processor.zip) 即可取得未经修改的 `citeproc_commonjs.js` 源码、`LICENSE` 和 `package.json`。保留[上游发行包](https://registry.npmjs.org/citeproc/-/citeproc-2.4.63.tgz)中的双许可声明。

图形界面启动时的署名要求见[该版本上游 CPAL 第 14 条和附录 B](https://github.com/Juris-M/citeproc-js/blob/73bc1b44bc7d54d0bfec4e070fd27f5efe024ff9/CPAL#L151-L195)。分发程序时请随附许可、署名和上述源码获取方式。

## Rust 依赖与程序分发

[Cargo.lock](Cargo.lock) 锁定依赖版本。[Windows x64 依赖清单](DEPENDENCIES.tsv)记录 Cargo 为此平台解析的包名、版本、许可字段和校验值，包含构建和测试相关依赖。

分发 EXE 时还需按实际随附的组件提供版权声明和许可全文，包括 QuickJS、压缩库以及界面框架内嵌的字体。依赖清单只用于核对版本和来源。
