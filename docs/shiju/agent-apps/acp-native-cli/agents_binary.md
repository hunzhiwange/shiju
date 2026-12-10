# 独立发行终端验收

验证日期为 2026-12-11，物理宿主为 Darwin arm64，Intel macOS 发行用 Rosetta 验证。受管安装使用管理员授权的临时前缀和共用生命周期入口，写入 `bin/<入口>`，按审核过的正式发行选择版本。发布归档和原生可执行文件分别校验 SHA-256。外部 PATH 入口只做发现和版本探测。

## 官方来源和版本

| 规范键 | 原生产品和入口 | 版本探测与升级 | 发行与许可 |
| --- | --- | --- | --- |
| `goose` | Goose CLI，`goose` | `1.61.1` → `1.62.0`。取独立 CLI 归档中的 `goose` 成员。 | [旧版](https://github.com/aaif-goose/goose/releases/tag/v1.61.1) · [新版](https://github.com/aaif-goose/goose/releases/tag/v1.62.0) · [Apache 2.0](https://github.com/aaif-goose/goose/blob/v1.62.0/LICENSE) |
| `vtcode` | VT Code，`vtcode` | `0.188.5+7bb706338171` → `0.189.0+88e91d0d4712`。探测保留构建后缀，固定发行以版本核心排序。受管 ACP 的 `vtcode-acp` 路径独立。 | [旧版](https://github.com/vinhnx/VTCode/releases/tag/0.188.5) · [新版](https://github.com/vinhnx/VTCode/releases/tag/0.189.0) · [发行更新语义](https://github.com/vinhnx/VTCode/blob/main/docs/user-guide/commands.md) · [Apache 2.0](https://github.com/vinhnx/VTCode/blob/0.189.0/LICENSE) |
| `stakpak` | Stakpak CLI，`stakpak` | `0.3.87` → `0.3.88`。厂商安装器的独立模式将二进制放入用户 bin 目录，厂商自升级以 `current_exe()` 所在目录作为目标。受管更新在私有前缀替换同一 `bin/stakpak` 入口。 | [旧版](https://github.com/stakpak/agent/releases/tag/v0.3.87) · [新版](https://github.com/stakpak/agent/releases/tag/v0.3.88) · [安装器](https://stakpak.dev/install.sh) · [自升级源码](https://github.com/stakpak/agent/blob/v0.3.88/cli/src/commands/auto_update.rs) · [Apache 2.0](https://github.com/stakpak/agent/blob/v0.3.88/LICENSE) |
| `poolside` | Poolside 的 `pool` | `1.0.15` → `1.0.16`。归档内的 `pool-darwin-arm64` 或 `pool-darwin-amd64` 作为 `pool` 发布。两版均通过 `pool --version` 退出并读回版本。 | [旧版](https://github.com/poolsideai/pool/releases/tag/v1.0.15) · [新版](https://github.com/poolsideai/pool/releases/tag/v1.0.16) · [官方安装器](https://downloads.poolside.ai/pool/install.sh) · [使用条款](https://poolside.ai/legal/eula) |
| `junie` | JetBrains Junie CLI，`junie` | `26.11.4 (4231.3)` → `26.12.1 (4289.3)`。归档含完整 macOS 应用与 JVM。校验 JetBrains 的 Developer ID、应用标识和包内可执行文件，整体暂存后原子切换入口。 | [旧版](https://github.com/JetBrains/junie/releases/tag/4231.3) · [新版](https://github.com/JetBrains/junie/releases/tag/4289.3) · [稳定版发布清单](https://github.com/JetBrains/junie/blob/main/update-info.jsonl) · [CLI 文档](https://junie.jetbrains.com/docs/junie-cli.html) · [JetBrains AI 条款](https://www.jetbrains.com/legal/docs/terms/jetbrains-ai/) |

Junie 的厂商 shim 会在版本调用前尝试应用挂起的更新。发现厂商 shim 时从宿主用户目录解析已激活的正式二进制，用临时 Junie 配置目录直接探测。受管入口的版本探测也使用临时配置，并禁用自动更新检查。保留已激活过的应用目录供仍在运行的 JVM 使用。 [Junie 官方安装器与 shim](https://github.com/JetBrains/junie/blob/main/install.sh) · [Junie 环境变量](https://junie.jetbrains.com/docs/environment-variables.html)

## 平台

| 平台 | 配方行为 |
| --- | --- |
| macOS arm64、macOS x86_64 | 五个产品均有固定发行配方和私有前缀安装、升级入口。Intel 用 `x86_64-apple-darwin` 测试目标验证。 |
| Linux arm64、Linux x86_64 | 五个产品均发布相应目标的官方发行。ShiJu 目前开放原生入口发现和探测。已有两个 Linux 容器环境的安装与升级回归需要配备原生 Rust 工具链。 |
| Windows x86_64 | 五个产品均有对应发行，Poolside 官方将 Windows 安装标作预览。Windows 执行和验收由计划任务 14 处理。 [Poolside 安装说明](https://github.com/poolsideai/pool#install) |
| Windows arm64 | Poolside 和 Junie 此处所列正式版有相应资产。Goose、VT Code 和 Stakpak 此处所列正式版的 Windows CLI 资产为 x86_64。 |

## 本地隔离验证

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_agents_binary_ -- --skip official_native_cli_agents_binary_
python3 scripts/cargo_slot.py cargo test -j 1 --target x86_64-apple-darwin -p app-uninstall --lib native_cli_agents_binary_ -- --skip official_native_cli_agents_binary_
```

Darwin arm64 在槽位 1 的基线复现五项缺失发现入口，随后定向复跑 5 通过、0 失败。Darwin x86_64 在槽位 3 定向 5 通过、0 失败。归档夹具验证了摘要不符拒绝、真实子进程首次安装与旧版升级、同版拒绝和版本后验。Junie 的签名包夹具同时包含供应商同名根入口，覆盖应用资产与受管启动器的隔离。

## 官方发行验收

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_agents_binary_ -- --ignored --test-threads=1
python3 scripts/cargo_slot.py cargo test -j 1 --target x86_64-apple-darwin -p app-uninstall --lib official_native_cli_agents_binary_ -- --ignored --test-threads=1
```

- Darwin arm64 的槽位 4 已编译验收程序串行运行，5 通过、0 失败，退出 0。槽位 1 的最新整组运行中，四款通过，Goose 的新版下载失败。使用相同目标和槽位单独复验 `official_native_cli_agents_binary_goose`，1 通过、0 失败，退出 0。
- Darwin x86_64 使用槽位 3。早轮在 Rosetta 的旧探测时限下失败。实测 Intel Goose 首次启动约 13 秒、Stakpak 约 6 秒。延长受审制品的探测时限后串行复跑，5 通过、0 失败，退出 0。
- 两项 Cargo 缓存变量 `CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均分别使用仓库根目录下的 `target/rust-slot-1`、`target/rust-slot-3` 或 `target/rust-slot-4`。官方验收使用 HTTPS 下载、临时写前缀和宿主生命周期入口，回读安装 ID、真实路径和旧版到新版，并校验失去写授权、同版拒绝、跨应用或跨宿主 ID 以及外部入口保留。
