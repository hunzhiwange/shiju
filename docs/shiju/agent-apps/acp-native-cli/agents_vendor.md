# 工具链与桥接产品的原生 CLI 验收

2026-12-11，macOS 27.0（26A428）arm64。使用独立临时 HOME、安装前缀及配置，执行厂商 CLI 的版本读取。当前宿主可运行真实发行。macOS x64、Linux x64/arm64 及 Windows 未取得本组实机证据，Windows 执行矩阵由任务 14 验收。

## MiMo Code

- ACP 键为 `mimo-code`，终端入口为 `mimo`。配方使用小米 GitHub Release 的 macOS arm64 ZIP，校验 ZIP 和其中的 `mimo` 文件摘要。MIT 许可。薄 npm 启动器与仓库专用 ACP 构建均有独立来源。 [官方发行](https://github.com/XiaomiMiMo/MiMo-Code/releases) · [许可](https://github.com/XiaomiMiMo/MiMo-Code/blob/main/LICENSE)
- 两个 ZIP 的 GitHub SHA-256 与本地 SHA-256 一致。提取单个成员，`env -i HOME=<临时目录> PATH=/usr/bin:/bin <mimo> --version` 分别输出 `0.1.17` 与 `0.1.18`。官方另有 macOS x64、Linux 及 Windows 的发布资产，本组只注册已审查的 macOS arm64 归档。
- 本地拒绝用例覆盖未审版本、伪造二进制以及外部实例 ID。受管身份依赖固定可执行摘要和已注册发行。

## Cortex Code

- ACP 键为 `cortex-code`，普通终端入口为 `cortex`。Snowflake 官方文档支持 macOS 和 Linux 的 x64/arm64，以及 Windows x64 或 WSL。使用条款随 Snowflake 产品。 [官方安装](https://docs.snowflake.com/en/user-guide/cortex-code/cortex-code-cli) · [更新参考](https://docs.snowflake.com/en/user-guide/cortex-code/cli-reference)
- 下载 Snowflake macOS arm64 归档 `1.2.46+175654.6f8561fd271f` 和稳定清单指向的 `1.2.64+221048.986e7698b1a7`。完整解包后，隔离执行 `cortex --version` 分别得到 `Cortex Code v1.2.46` 和 `Cortex Code v1.2.64`。仅提取 `cortex` 会因缺少同目录的 `fs-native-extensions` 启动失败。现有通用归档只发布单个成员，网关配方未接入。
- 正式归档 SHA-256 分别为 `76a37a37b432fa0b684d67efdaba0b2753b40d34924836a445f6597b24e665ee` 和 `774d5f37c0d0bb7f44c1cef80518afdc62eb0afcd1f50247bf1ac28ca46edd8b`。仓库 ACP 启动器将发行入口改名并应用桥接补丁，以上原生版本从未打补丁的官方归档取得。
- 在独立 HOME 下按供应商目录布局从完整归档准备 `1.2.46`。运行 `cortex update`，稳定渠道完成更新，同一 `cortex` 入口回读 `1.2.64`。这一手工检查独立于网关生命周期。

## Kilo

- ACP 键为 `kilocode`，配方使用 `@kilocode/cli` 7.x，MIT 许可。官方 npm manifest 的 `kilo`、`kilocode` 指向同一启动器。发行同时列出 macOS、Linux 与 Windows 目标的可选依赖。 [Kilo 安装页](https://kilo.ai/install) · [npm 登记](https://registry.npmjs.org/@kilocode%2Fcli/latest)
- 独立 npm 前缀执行 `npm install --global @kilocode/cli@7.8.38 --registry=https://registry.npmjs.org --engine-strict --include=optional --ignore-scripts=true`。安装了 `@kilocode/cli-darwin-arm64`，两个入口都输出 `7.8.38`。共用激活器以 `kilo` 为唯一受管入口，npm 的第二个链接留在 staging。
- 本地用例覆盖包和平台依赖生效、从 7.8.38 升级到 7.8.40、同版拒绝、错误宿主和应用 ID、外部入口及错误的包身份。

## Mistral Vibe

- ACP 键为 `vibe`，PyPI 包为 `mistral-vibe`，Apache-2.0 许可。普通入口为 `vibe`。PyPI 包还提供 `vibe-acp` 和 `vibe-app-server`。受管配方使用独立的 uv 工具环境和 Python 3.14，检查已有入口指向该配方的私有环境后才能更新。其他入口存在外部冲突时拒绝写入。 [官方安装](https://docs.mistral.ai/vibe/code/cli/) · [PyPI 发行](https://pypi.org/project/mistral-vibe/#history) · [许可](https://github.com/mistralai/mistral-vibe/blob/main/LICENSE)
- 隔离手工验证先用 `uv tool install --python 3.14 mistral-vibe==3.2.1` 安装。普通 `uv tool upgrade mistral-vibe` 保留精确 pin，`uv tool install --python 3.14 --managed-python --default-index https://pypi.org/simple mistral-vibe@latest` 将同一工具环境升级到 `vibe 3.2.2`。正式入口按原位更新模式接入，发行选择由 uv 处理。
- 写操作要求网关进程的 `PATH` 含可执行的 `uv`，验收使用 uv 0.13.7。缺少 uv 时关闭写操作。当前共用原位模式把同版更新作为无新版错误返回，没有暴露 PyPI 版本列表。
- 本地用例验证宿主拒绝、外部伴随入口不被覆盖、写后版本，以及同版不能报告为升级。官方主要支持 macOS 和 Linux，并提供 Windows 的 uv 安装方法。

## Amp

- ACP 键为 `amp-acp`，原生产品为 Amp CLI，命令为 `amp`。当前官方 npm 包为 `@ampcode/cli`，单平台包由其可选依赖提供，许可见平台包内 `LICENSE.md`。厂商安装脚本支持 macOS、Linux 和 Windows 分发。仓库的 ACP 桥以及旧 `@sourcegraph/amp` 本地 ThreadWorker 有各自的生命周期。 [Amp CLI 安装](https://ampcode.com/docs/cli) · [包名迁移](https://ampcode.com/news/npm-package-changes) · [平台包](https://registry.npmjs.org/@ampcode%2Fcli-darwin-arm64/latest)
- 在临时 HOME 运行从 Amp 官方 CDN 获取的两个 macOS arm64 原生二进制，`amp --version` 回读 `0.0.1796904055-gcbf9ab` 与 `0.0.1796918443-g16645f`。平台 npm 归档中的独立可执行成员为 `package/amp`。
- CDN 下载与供应商的 SHA-256 文件一致，平台 npm 归档也与 npm 的 SHA-512 完整性字段一致。隔离执行 `amp update` 后，新版写入私有 HOME 的 `.amp/bin/amp`，其 `--version` 为 `0.0.1796918443-g16645f`。预先独立放置在 `.local/bin/amp` 的旧二进制仍回读旧版，不能把升级命令的成功消息作为原入口已更新的证据。
- 两个发布版使用厂商固定的提交后缀。共用受审归档版本校验当前只接收无后缀的稳定版，网关配方未接入。

## 定向验证

`python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_agents_vendor_ -- --skip official_native_cli_agents_vendor_`。

- 改动前槽位 4，0 通过、5 失败。对应产品均缺少原生入口。Cargo 退出 101，沙箱拒绝槽位清理时的 `ps` 查询，入口退出 1。后续在允许读取进程状态的环境完成运行及槽位清理。
- 最终槽位 3，退出 0，3 通过、0 失败、2 忽略。
- MiMo、Kilo 与 Vibe 覆盖已接入行为。Cortex 和 Amp 保留预期支持的断言，待配方接入后启用。
- 两次分别将 `CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 设为仓库中 `target/rust-slot-4` 和 `target/rust-slot-3` 的绝对路径。

## 官方发行验收

`python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_agents_vendor_ -- --ignored`。

槽位 3，两个缓存路径均为仓库 `target/rust-slot-3` 的绝对路径。退出 101，3 通过、2 失败。失败均为 `native_cli_releases` 返回 `Unsupported`，Cortex 和 Amp 未进入受管安装。以下版本回读使用真实发行和共用生命周期。

| ACP 键 | 初装和升级 | 无写授权、同版与终态 |
| --- | --- | --- |
| `mimo-code` | 首装 0.1.17，升至 0.1.18 | 同版拒绝，撤销写权限后只读，升级后保留实例 ID 并关闭无新版的升级动作 |
| `kilocode` | 首装 7.8.38，升至 7.8.40 | 同版拒绝，撤销写权限后只读，外部入口拒绝升级，升级后同一实例 ID 回读新版本 |
| `vibe` | 冷安装读取 3.2.2，另准备官方旧轮包 3.2.1 并通过共用入口升至 3.2.2 | 同版返回无更新，撤销写权限后只读，升级后同一实例 ID 回读新版本 |
