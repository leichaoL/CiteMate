# CSL 样式库更新

[使用手册](guide.md#单独更新样式库)介绍怎样安装和回退更新。本页说明桌面端从哪里获取样式、怎样保存和验证。维护随程序分发的内置资源，见[内置样式重建步骤](../assets/csl/README.md#开发时更新)。

## 下载与预览

| 检查范围 | 下载内容 | 安装范围 |
| --- | --- | --- |
| 中文库或国际库 | 从 GitHub 查询最新提交，版本有变化时下载该提交的 ZIP | 替换所选库，包括单独更新过的期刊 |
| 全部检查 | 逐库比较，只下载有变化的库 | 一起确认。任一请求失败，原有版本都保留 |
| 单个样式 | 期刊样式原文及其依赖的父样式 | 只更新所选期刊，须为可核查样式 |

整库从 GitHub 下载。单刊默认先查询 GitHub 提交，再依次尝试原始文件、[文件接口](https://docs.github.com/en/rest/repos/contents#get-repository-content)和 [jsDelivr](https://github.com/jsdelivr/jsdelivr#github)。手选渠道时只用所选来源。

手选 jsDelivr，或自动模式下无法取得 GitHub 版本时，程序可读取分支缓存。中文库用 [main](https://github.com/zotero-chinese/styles/tree/main)，国际库用 [master](https://github.com/citation-style-language/styles/tree/master)。缓存可能滞后，预览有差异也可能拿到较旧的文件。

文件在内存中编译，成功后才显示变更和下载量。整库比较期刊信息、从属样式指定的语言和排版原文。多个期刊可能共用同一个父样式，所以改动一个文件就可能影响多本期刊。关闭预览会放弃安装。

## 本机保存

1. [网络请求](../src/csl/update/native.rs)使用 WinHTTP 验证 HTTPS 证书，关闭自动重定向、身份验证和 Cookie。[固定仓库和样式键](../src/csl/update/network.rs)决定下载地址，父样式链接只提供键名。
2. [目录编译器](../src/csl/compiler.rs)核对版本目录、文件名、XML 样式标识、许可和从属关系。ZIP 中只读 CSL 文件。单文件上限 1 MiB，整库下载上限 64 MiB，样式解压总量上限 128 MiB。排版引擎和语言文件仍用内置版本。
3. 确认安装后，[存储模块](../src/csl/update/store.rs)将目录和原文保存在 `CitMateData\csl\upstream`，用 SHA-256 校验缓存。写入时加锁，核对预览时的版本，回读后原子替换 `state.json`。下载渠道单独保存在 `channel.json`。

安装、回退和恢复内置库都在重启后生效。缓存损坏时，程序会使用内置库并提示恢复。

## 后台验收

按[开发说明](../README.md#开发)准备环境，在项目根目录运行。以下测试使用模拟请求、本机回环和临时目录。

```powershell
cargo test --locked --lib csl::update::
cargo test --locked --bin citemate csl_settings_route_updates
cargo test --locked --bin citemate style_updates::
```

需要实测上游时再运行下面两项联网测试。

```powershell
cargo test --locked --lib csl::update::tests::live_upstreams -- --ignored --exact --nocapture
cargo test --locked --lib csl::update::tests::live_cdn -- --ignored --exact --nocapture
```

`live_upstreams` 使用 `verification/live-进程号/` 作为独立目录，有整库更新时会安装并检查回退。把待测 EXE 复制到该目录，与 `CitMateData` 同级，用 [`--list-csl`、`--search-csl` 和 `--check`](guide.md#命令行用法)核对重启后的目录与样式。`live_cdn` 单独检查 jsDelivr 的分支下载。
