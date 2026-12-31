# 桌面版如何更新 CSL 样式

[在程序里安装或回退](../README.md#按期刊检查格式) · [重新构建内置资源](../assets/csl/README.md#重建内置资源)

## 下载范围

| 选择 | 下载内容 | 安装后的变化 |
| --- | --- | --- |
| 单个期刊 | 样式原文及其父样式 | 只更新所选期刊，须为可核查样式 |
| 中文库或国际库 | GitHub 上该库新版本的 ZIP | 替换整库，包括单独安装的期刊 |
| 全部检查 | 只下载有变化的库 | 一起确认，任一请求失败都保留原版本 |

单刊默认按 GitHub 提交获取原文。下载失败时，依次尝试 [GitHub 文件接口](https://docs.github.com/en/rest/repos/contents#get-repository-content)和 [jsDelivr](https://github.com/jsdelivr/jsdelivr#github)。手选渠道只用指定来源。jsDelivr 的分支缓存可能落后于[中文库](https://github.com/zotero-chinese/styles/tree/main)或[国际库](https://github.com/citation-style-language/styles/tree/master)。

## 预览与安装

[下载模块](../src/csl/update/network.rs)根据固定的仓库和样式键生成地址。[编译器](../src/csl/compiler.rs)在内存中核对样式标识、许可和从属关系。整库预览显示新增、受影响和移除的期刊数。关闭预览即放弃安装。

确认安装后，[存储模块](../src/csl/update/store.rs)把目录和原文写入 `CitMateData\csl\upstream`，核对预览版本、回读文件，再替换 `state.json`。安装、回退和恢复内置库都在重启后生效。排版引擎和语言文件随程序更新。

## 验证

在[开发环境](../README.md#开发)中运行下列测试。它们使用模拟请求、本机回环和临时目录。

```powershell
cargo test --locked --lib csl::update::
cargo test --locked --bin citemate csl_settings_route_updates
cargo test --locked --bin citemate style_updates::
```

需要连接上游时再运行下列两项。`live_upstreams` 在 `verification/live-进程号/` 隔离安装和回退。将待测 EXE 放进该目录，与 `CitMateData` 同级，用[命令行](../README.md#命令行)核对重启后的样式。`live_cdn` 检查 jsDelivr 分支下载。

```powershell
cargo test --locked --lib csl::update::tests::live_upstreams -- --ignored --exact --nocapture
cargo test --locked --lib csl::update::tests::live_cdn -- --ignored --exact --nocapture
```
