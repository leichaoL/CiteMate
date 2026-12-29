# CSL 双库与单刊更新

用户在应用设置中选择检查范围，在期刊窗口中检查单个样式。程序直接下载 [CSL 官方库](https://github.com/citation-style-language/styles)及 [Zotero 中文社区](https://github.com/zotero-chinese/styles)的样式数据。维护者更新随程序提供的内置基线时仍按[双库复建说明](../assets/csl/README.md#开发时更新)操作。旧版独立签名发布流程已停用。

## 下载与预览

| 入口 | 获取内容 | 安装范围 |
| --- | --- | --- |
| 检查中文库、检查国际库 | 通过 GitHub API 获取最新提交，版本变化时从 codeload 下载该提交的 ZIP | 指定来源，包含其中已单独更新的期刊 |
| 全部检查 | 逐库比较版本，下载变更的库 | 两库一起确认。任一请求失败都保留原状态 |
| 检查此样式更新、按样式键检查 | 期刊原文，必要时另取其父样式 | 只更新选定期刊 |

单刊渠道保存在本机。默认自动选择，先查询 GitHub 提交，再依次尝试 Raw、[GitHub 文件接口](https://docs.github.com/en/rest/repos/contents#get-repository-content)和 [jsDelivr](https://github.com/jsdelivr/jsdelivr#github)。界面显示实际取到文件的地址。手选 GitHub 只使用 GitHub。手选 jsDelivr 时独立访问其分支缓存。自动模式无法取得 GitHub 版本时也可通过分支缓存取单刊。中文仓库使用 `main`，国际仓库使用 `master`。分支缓存可能滞后，差异只表示内容不同。jsDelivr 首选 `cdn.jsdelivr.net`，Fastly、Gcore 是[测试端点](https://github.com/jsdelivr/jsdelivr/issues/18656)，仅作备用。整库下载始终需要 GitHub。

检查期间将文件读入内存，编译成功后显示变更和下载量。整库比较期刊元数据、从属语言和可核查的排版原文。父样式变化可能影响多种从属期刊，因此受影响项数可以大于改动的源文件数。原来仅供检索的期刊可能缺少可比较的内置原文。单项更新只接受可核查样式。普通本机 `.csl` 仍可用「其他样式 → 导入 CSL…」打开。

## 本机保存

- [系统请求](../src/csl/update/native.rs)使用 WinHTTP 验证 HTTPS 证书，关闭自动重定向、身份验证和 Cookie。下载位置由[固定仓库和样式键](../src/csl/update/network.rs)确定。父样式链接只提供键名。文稿与核查内容留在本机。
- [目录编译器](../src/csl/compiler.rs)核对版本目录、文件名、XML 样式标识、许可与从属关系。只读 ZIP 内的 CSL，单文件上限 1 MiB，整库下载上限 64 MiB，样式解压总量上限 128 MiB。客户端使用内置排版引擎与语言文件。
- 确认安装后，[存储模块](../src/csl/update/store.rs)在程序旁的 `CitMateData\csl\upstream` 保存压缩目录和原文。SHA-256 用于核对本机缓存完整性。写入时持锁复核预览所依据的版本，回读后原子切换 `state.json`。下载渠道保存在 `channel.json`。旧版目录保留在原处。
- 安装、回退和恢复内置库在重启后生效。缓存损坏时使用内置库并提示恢复。关闭预览会放弃本次更改。

## 后台验收

在 x64 开发者 PowerShell 7 中运行。常规测试使用内存样式、模拟请求、WinHTTP 本机回环和独立临时目录。

```powershell
cargo test --locked --lib csl::update::
cargo test --locked --bin citemate csl_settings_route_updates
cargo test --locked --bin citemate style_updates::
```

另行联网验收时，下面的测试只读公开仓库，安装到当前工作树的 `verification/live-进程号/CitMateData/csl/upstream`。分别核对再检查、父样式、中文路径与回退。将候选 EXE 复制到对应的 `verification/live-进程号/`，与 `CitMateData` 同级。用该副本的 `--list-csl`、`--search-csl`、`--check` 检查重启后的目录与期刊核查。保持真实用户的缓存和偏好不变。

```powershell
cargo test --locked --lib csl::update::tests::live_upstreams -- --ignored --exact --nocapture
cargo test --locked --lib csl::update::tests::live_cdn -- --ignored --exact --nocapture
```

更新内置目录后复跑[全库核查](../assets/csl/README.md#开发时更新)、[中文期刊与排版回归](../README.md#开发)。
