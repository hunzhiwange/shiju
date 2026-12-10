# 独立适配器的原生 CLI 验收

首轮执行主机为 macOS arm64，Node.js 24.22.3，npm 11.19.1。安装及升级验收使用网关共用的 `app-uninstall` 本地生命周期入口和临时前缀。版本查询访问供应商的 GitHub 发行或 npm 公共注册表。npm 包由固定包名与选定版本安装，启用 `--engine-strict`，禁用生命周期脚本。验收无需模型凭据。

| ACP 键 | 面板入口和发行 | 许可证 | 源 |
| --- | --- | --- | --- |
| `aionrs` | `aionrs`，GitHub 发行的预编译归档 | Apache-2.0 | [源码和 CLI 用法](https://github.com/iOfficeAI/aionrs/tree/v0.2.11) · [0.2.0](https://github.com/iOfficeAI/aionrs/releases/tag/v0.2.0) · [0.2.10](https://github.com/iOfficeAI/aionrs/releases/tag/v0.2.10) |
| `corust-agent` | `corust-agent-acp`，Corust 随发行提供的 ACP 可执行文件 | GPL-3.0-or-later | [发行仓库](https://github.com/rustingai/corust-agent-release) · [0.5.1](https://github.com/rustingai/corust-agent-release/releases/tag/v0.5.1) · [0.6.0](https://github.com/rustingai/corust-agent-release/releases/tag/v0.6.0) |
| `glm-acp-agent` | `glm-acp-agent`，上游维护者发布的独立 ACP CLI | Apache-2.0 | [上游项目](https://github.com/stefandevo/glm-acp-agent) · [npm 发行](https://www.npmjs.com/package/glm-acp-agent?activeTab=versions) |
| `deepagents` | `deepagents-acp`，LangChain 的 JavaScript ACP CLI | MIT | [LangChain ACP 文档](https://docs.langchain.com/oss/javascript/deepagents/acp) · [npm 发行](https://www.npmjs.com/package/deepagents-acp?activeTab=versions) |
| `dirac` | `dirac`，`dirac-cli` 提供普通命令及 `--acp` 模式 | Apache-2.0 | [Dirac CLI 文档](https://github.com/dirac-run/dirac/blob/master/cli/README.md) · [npm 发行](https://www.npmjs.com/package/dirac-cli?activeTab=versions) |

## 产品证据

- **AionRS**。官方 0.2.0 和 0.2.10 各含一个 `aionrs`，分别回读 `aionrs 0.2.0` 和 `aionrs 0.2.10`。核对了发行归档 SHA-256 和解包成员 SHA-256。该程序提供普通 CLI 和面向宿主的 `--json-stream`。ShiJu 使用独立的 `aionrs-acp` 将 JSON 流桥接为 ACP。上游 [0.2.11](https://github.com/iOfficeAI/aionrs/releases/tag/v0.2.11) 只有源码归档，当前制品配方的最高版本为 0.2.10。
- **Corust**。分别下载并校验 0.5.1 和 0.6.0 的 `agent-darwin-arm64.tar.gz`。两个原始文件名都是 `corust-agent-acp`，但其成员 SHA-256 分别以 `2ba88430` 和 `a2a644a8` 开头。无凭据的 `--version` 和 `--help` 均退出 0、stdout 为空。通过 stdin 发送单个 ACP `initialize` 时两版均报告 `corust-acp 0.1.0`。发行版本可以从已审查的二进制摘要区分。ShiJu 的 ACP 受管启动器会调用独立的原版二进制。当前面板仅发现实际入口，版本未解析。
- **GLM ACP Agent**。校验 1.18.0 和 1.19.0 npm 归档后分别用官方 npm 安装到独立临时前缀。两版原始入口执行 `--version` 均退出 0、stdout 为空，ACP `initialize` 分别回读 1.18.0 和 1.19.0。公开 CLI 是 ACP stdio 入口，Node.js 要求为 `^20.19.0 || ^22.13.0 || >=24`。当前面板仅发现实际入口，版本未解析。
- **DeepAgents ACP**。0.1.46 和 0.1.47 的 npm 归档均提供 `deepagents-acp` 入口，指向 `dist/cli.js`，原版实现支持 `--version`。两版依赖 JavaScript `deepagents` 1.17.2 和 1.17.3。Python 的终端产品属于独立发行。
- **Dirac**。0.6.5 和 0.6.6 的 npm 归档都将 `dirac` 指向 `dist/cli.mjs`，支持 Darwin、Linux 和 Windows 的 x64 与 arm64。两个发行的 Node.js 约束均为 `>=22.13.0 <25.0.0`。配方只使用原版 npm 入口，ACP 会话仍可使用仓库另行维护的补丁入口。

## 平台矩阵

| 产品 | macOS arm64 | macOS x64 | Linux x64 | Linux arm64 | Windows |
| --- | --- | --- | --- | --- | --- |
| AionRS | 两版归档安装升级通过 | 两版归档安装升级通过 | 归档要求 glibc 2.39，当前只读 | 归档要求 glibc 2.39，当前只读 | 两个架构有官方归档，交任务 14 |
| Corust | 已探测两个原版二进制，当前只读 | 有官方归档，当前只读 | 有官方归档，当前只读 | 0.6.0 无官方归档，发现限已有本机入口 | x64 有官方归档，交任务 14 |
| GLM ACP Agent | 已隔离验证原版 ACP 握手，当前只读 | 依赖兼容 Node，当前只读 | 依赖兼容 Node，当前只读 | 依赖兼容 Node，当前只读 | 依赖兼容 Node，交任务 14 |
| DeepAgents ACP | npm 管理 | npm 安装升级通过 | Ubuntu 用户态容器 npm 安装升级通过 | npm 安装升级通过 | 交任务 14 |
| Dirac | npm 管理 | npm 安装升级通过 | Ubuntu 用户态容器 npm 安装升级通过 | npm 安装升级通过 | 两个架构有正式 npm 支持，交任务 14 |

AionRS 的0.2.0 和 0.2.10 GNU 归档在 arm64 和 x64 均引用 `GLIBC_2.39`。Ubuntu 22.04 和 Debian 12 的部署基线分别只有 glibc 2.35 和 2.36。对官方 0.2.0 执行隔离版本探测时，Linux 两个架构均被动态加载器拒绝。现有归档通道按系统及架构选择，缺少 libc 门控，所以 Linux 保留只读发现。

## 生命周期结果

| 产品 | 首次安装回读 | 升级回读 | 同版本请求 | 授权和外部路径 |
| --- | --- | --- | --- | --- |
| AionRS | 0.2.0 | 0.2.10，安装 ID 保持 | 拒绝 | 无写授权时关闭升级，隔离夹具验证外部路径保留及归档摘要不符时拒绝写入 |
| Corust | 未执行写入，预览拒绝缺少可验证回读的发行 | 无 | 未到达 | 只读入口夹具验证外部路径保留；两个官方归档已单独鉴别 |
| GLM ACP Agent | 官方 npm 独立安装及 ACP 握手读到 1.18.0，共用安装入口未到达 | 共用升级未到达，独立 1.19.0 安装及握手已验证 | 未到达 | 只读入口夹具验证外部路径保留 |
| DeepAgents ACP | 0.1.46 | 0.1.47，安装 ID 保持 | 拒绝 | 无写授权时关闭升级，外部入口可发现且其安装 ID 无法用于托管升级 |
| Dirac | 0.6.5 | 0.6.6，安装 ID 保持 | 拒绝 | 无写授权时关闭升级，外部入口可发现且其安装 ID 无法用于托管升级 |

使用槽位 4，`CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均为仓库根目录下的 `target/rust-slot-4`。基线测试有 5 项失败，均因规范键未投影入口。实现后 5 项通过，其中 Corust 和 GLM 用例只覆盖只读行为。npm 夹具另验证跨应用与执行主机 ID 拒绝、外部入口保留和包清单身份失配拒绝。真实联网组退出 101，共 3 项通过、2 项失败。Corust 在预览报 `requested release has no reviewed archive`，GLM 在查询报 `NoSuitableRelease`。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_agents_adapters_ -- --skip official_native_cli_agents_adapters_
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_agents_adapters_ -- --ignored --nocapture --test-threads=1
```

现有共用执行器要求安装前后的 `--version` 与发行版本一致。Corust 需从固定归档的可执行摘要确定发行版本，GLM 需以有界 ACP 握手验证发布版本。两者的共享探测接线完成后才能执行对应官方升级用例。

## Intel macOS 补验

通过 Rosetta 运行 `x86_64-apple-darwin` 测试程序，使用按 Node.js 官方摘要校验的 x64 Node.js 24.22.3 和 npm 11.19.1。两项 Cargo 缓存路径均为本仓库的 `target/rust-slot-3`。本地筛选退出 0，5 项通过。官方筛选排除待共享探测接线的 Corust 和 GLM，退出 0，3 项通过，用时 138.03 秒。AionRS `0.2.0 → 0.2.10`、DeepAgents ACP `0.1.46 → 0.1.47` 与 Dirac `0.6.5 → 0.6.6` 均回读旧版和升级后版本、保留安装 ID，并拒绝同版本请求。

```sh
python3 scripts/cargo_slot.py cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-apple-darwin native_cli_agents_adapters_ -- --skip official_native_cli_agents_adapters_
python3 scripts/cargo_slot.py cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-apple-darwin official_native_cli_agents_adapters_ -- --ignored --skip official_native_cli_agents_adapters_corust --skip official_native_cli_agents_adapters_glm --nocapture --test-threads=1
```

## Linux ARM64 补验

构建使用原生 ARM64 Debian 12 容器，Rust 1.100.0，槽位 2。`CARGO_TARGET_DIR` 与 `CARGO_BUILD_BUILD_DIR` 均为容器内 `/workspace/target/rust-slot-2`，挂载到本仓库的同名槽位。沿用任务 12 的隔离环境。执行主机的内核为 `7.0.14-linuxkit`，glibc 2.36，普通用户运行，使用官方 Node.js 24.22.3 和 npm 11.19.1。[ACP Linux 双架构验收环境](../../../dev/acp/linux-acceptance-environment.md)

- `cargo test --locked -j 1 -p app-uninstall --lib --target aarch64-unknown-linux-gnu --no-run` 退出 0，用时 12 分 57 秒。
- 执行构建出的测试程序并传入 `native_cli_agents_adapters_ --skip official_native_cli_agents_adapters_`，退出 0，5 项通过。AionRS、Corust 和 GLM 仍验证只读门控。
- 同一程序执行 `official_native_cli_agents_adapters_ --ignored --skip official_native_cli_agents_adapters_corust --skip official_native_cli_agents_adapters_glm --nocapture --test-threads=1`，退出 0，2 项通过，用时 154.08 秒。DeepAgents ACP 从官方 npm 的 0.1.46 升至 0.1.47，Dirac 从 0.6.5 升至 0.6.6。两个产品均保持安装 ID，复验同版本拒绝、撤去授权后的只读状态以及外部入口拒写。

## Linux x64 补验

使用同一 ARM64 构建容器和槽位 2，串行执行 `cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-unknown-linux-gnu --no-run`，退出 0，用时 5 分 36 秒。

同一测试程序在独立 Ubuntu 22.04 QEMU 系统客机执行。客机为 x86_64 内核 `5.15.0-203-generic`、glibc 2.35，普通用户运行，经校验的 Node.js 24.22.3 和 npm 11.19.1 位于私有目录。客机读回的测试程序 SHA-256 与构建机一致。使用 ARM64 段落的本地筛选，退出 0，5 项通过，用时 2.53 秒。

QEMU 中 DeepAgents ACP 和 Dirac 均在首次 npm 安装后的版本验证阶段失败，报 `requested native CLI version was not installed`。官方组退出 101，2 项失败，用时 252.21 秒，客机未触发 OOM。用同一 x64 测试程序在 Ubuntu 22.04 amd64 用户态容器逐项重试。DeepAgents ACP 执行 `official_native_cli_agents_adapters_deepagents --ignored --nocapture --test-threads=1`。容器使用 LinuxKit 内核 `7.0.14-linuxkit`、glibc 2.35 和相同的 x64 Node.js/npm。退出 0，1 项通过，用时 62.16 秒。官方安装读回 0.1.46，升级读回 0.1.47，安装 ID 保持，同版本请求和外部入口写入均被拒绝。

Dirac 在同一用户态环境运行 `official_native_cli_agents_adapters_dirac --ignored --nocapture --test-threads=1`，退出 0，1 项通过，用时 88.87 秒。官方安装读回 0.6.5，升级读回 0.6.6，安装 ID 保持，同版本请求和外部入口写入均被拒绝。QEMU 系统客机上的首装版本回读仍待定位。
