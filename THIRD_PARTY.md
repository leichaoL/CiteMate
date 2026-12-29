# 第三方资源与依赖

本记录列出本次 Windows x64 构建实际解析到的依赖和内置资源，便于核对来源。项目本身的许可证和各组件的分发条件需在对外提供前确认。

- [Windows 构建依赖](DEPENDENCIES.tsv)按包名、版本、清单许可字段和 Cargo.lock 校验值列出。仓库没有捆绑这些 Rust 包的源代码。依赖中还包括 QuickJS、压缩库和默认字体等资源，具体声明应结合各包内文件核对。完整锁定关系见 [Cargo.lock](Cargo.lock)。
- [样式和语言文件来源](assets/csl/README.md)记录固定版本与作者信息。保留样式头、目录元数据和 [CC BY-SA 3.0 文本](assets/csl/LICENSE-CC-BY-SA-3.0.txt)。样式库中的署名、联系邮箱、示例和链接属于相应上游资料。
- [排版资源](assets/csl/processor.zip)内有 citeproc-js 2.4.63，© 2009–2019 Frank Bennett。保留原始包信息、LICENSE、CPAL-1.0.txt、AGPL-3.0-only.txt 和 63 个 CSL 语言文件。原始 package.json 的许可字段为 CPAL-1.0 OR AGPL-1.0，LICENSE 和脚本头列出的 AGPL 版本为第 3 版或更高版本。保留原文，分发时的选择和适用条件待核对。
