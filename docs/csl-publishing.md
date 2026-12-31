# CSL 样式更新机制

桌面版从 [Zotero 中文社区](https://github.com/zotero-chinese/styles/tree/main)和 [CSL 官方库](https://github.com/citation-style-language/styles/tree/master)下载样式。安装入口见[期刊格式](../README.md#zotero-和期刊格式)。排版引擎和语言文件随程序发布，维护方法见[内置资源](../assets/csl/README.md)。

## 更新范围

| 操作 | 下载内容 | 安装结果 |
| --- | --- | --- |
| 检查此样式更新 | 所选期刊的 CSL 及其父样式 | 只更新该期刊，限可核查的样式 |
| 中文库或国际库 | 选定版本的整库 ZIP | 替换该库，覆盖此前单独更新的期刊 |
| 全部检查 | 只下载有更新的库 | 一次确认。任一库检查失败，保留原版本 |

单刊自动下载优先使用 GitHub 指定提交的原文，再尝试 [GitHub 文件接口](https://docs.github.com/en/rest/repos/contents#get-repository-content)和 [jsDelivr](https://github.com/jsdelivr/jsdelivr#github)。查不到提交时，改用 jsDelivr 分支缓存，内容可能稍旧。手动选定渠道后只用该渠道。

## 安装与回退

[下载模块](../src/csl/update/network.rs)按固定仓库和样式键生成地址。[编译器](../src/csl/compiler.rs)在内存中核对标识、许可和从属关系。关闭预览即可放弃本次更新。

确认安装后，[存储模块](../src/csl/update/store.rs)在 `CitMateData\csl\upstream` 写入目录和原文，核实版本并回读文件，最后切换 `state.json`。安装、回退和恢复内置库都在重启后生效。

## 测试

在[开发环境](../README.md#开发)中运行。下面三项使用模拟请求、本机回环和临时目录。

```powershell
cargo test --locked --lib csl::update::
cargo test --locked --bin citemate csl_settings_route_updates
cargo test --locked --bin citemate style_updates::
```

验证上游下载时，再运行两项联网测试。

```powershell
cargo test --locked --lib csl::update::tests::live_upstreams -- --ignored --exact --nocapture
cargo test --locked --lib csl::update::tests::live_cdn -- --ignored --exact --nocapture
```

`live_upstreams` 在 `verification/live-进程号/` 中安装和回退。将待测 EXE 放在该目录的 `CitMateData` 旁，用[命令行](../README.md#命令行)查询更新后的样式。`live_cdn` 单独检查 jsDelivr 分支下载。
