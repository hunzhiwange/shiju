# 独立适配器的原生 CLI 验收

使用网关共用的 `app-uninstall` 本地生命周期入口，在各执行主机的私有临时前缀内验收。归档从受审版本清单选取，下载自供应商的 GitHub Release。npm 从公共注册表查询版本。npm 包由固定包名与选定版本安装，启用 `--engine-strict`，禁用生命周期脚本。验收无需模型凭据。

| ACP 键 | 面板入口和发行 | 许可证 | 源 |
| --- | --- | --- | --- |
| `aionrs` | `aionrs`，GitHub 发行的预编译归档 | Apache-2.0 | [源码和 CLI 用法](https://github.com/iOfficeAI/aionrs/tree/v0.2.11) · [0.2.0](https://github.com/iOfficeAI/aionrs/releases/tag/v0.2.0) · [0.2.10](https://github.com/iOfficeAI/aionrs/releases/tag/v0.2.10) |
| `corust-agent` | `corust-agent-acp`，Corust 随发行提供的 ACP 可执行文件 | GPL-3.0-or-later | [发行仓库](https://github.com/rustingai/corust-agent-release) · [0.5.1](https://github.com/rustingai/corust-agent-release/releases/tag/v0.5.1) · [0.6.0](https://github.com/rustingai/corust-agent-release/releases/tag/v0.6.0) |
| `glm-acp-agent` | `glm-acp-agent`，上游维护者发布的独立 ACP CLI | Apache-2.0 | [上游项目](https://github.com/stefandevo/glm-acp-agent) · [npm 发行](https://www.npmjs.com/package/glm-acp-agent?activeTab=versions) |
| `deepagents` | `deepagents-acp`，LangChain 的 JavaScript ACP CLI | MIT | [LangChain ACP 文档](https://docs.langchain.com/oss/javascript/deepagents/acp) · [npm 发行](https://www.npmjs.com/package/deepagents-acp?activeTab=versions) |
| `dirac` | `dirac`，`dirac-cli` 提供普通命令及 `--acp` 模式 | Apache-2.0 | [Dirac CLI 文档](https://github.com/dirac-run/dirac/blob/master/cli/README.md) · [npm 发行](https://www.npmjs.com/package/dirac-cli?activeTab=versions) |

## 产品证据

- **AionRS**。官方 0.2.0 和 0.2.10 各含一个 `aionrs`，分别回读 `aionrs 0.2.0` 和 `aionrs 0.2.10`。核对了发行归档 SHA-256 和解包成员 SHA-256。该程序提供普通 CLI 和面向宿主的 `--json-stream`。ShiJu 使用独立的 `aionrs-acp` 将 JSON 流桥接为 ACP。上游 [0.2.11](https://github.com/iOfficeAI/aionrs/releases/tag/v0.2.11) 只有源码归档，当前制品配方的最高版本为 0.2.10。
- **Corust**。分别核对 0.5.1 和 0.6.0 的 `agent-{darwin-arm64,darwin-x64,linux-x64}.tar.gz`。原版成员名为 `corust-agent-acp`，macOS ARM64 的成员 SHA-256 分别以 `2ba88430` 和 `a2a644a8` 开头。无凭据的 `--version` 和 `--help` 均退出 0、stdout 为空。通过 stdin 发送单个 ACP `initialize` 时两版均报告 `corust-acp 0.1.0`。因此先用当前架构的受审成员 SHA-256 识别发行版本，再核实 ACP 身份及运行状态。ShiJu 同名 ACP 启动器的摘要不匹配，不会被当成原版执行或接管。核查[上游 22 个正式发行](https://github.com/rustingai/corust-agent-release/releases)未见 Linux ARM64 制品。
- **GLM ACP Agent**。校验 1.18.0 和 1.19.0 npm 归档后分别用官方 npm 安装到独立临时前缀。两版原始入口执行 `--version` 均退出 0、stdout 为空，ACP `initialize` 分别回读 1.18.0 和 1.19.0。公开 CLI 是 ACP stdio 入口，Node.js 要求为 `^20.19.0 || ^22.13.0 || >=24`。暂存和激活后均要求握手返回 `glm-acp-agent`，且反馈版本、包清单版本与请求版本相同。
- **DeepAgents ACP**。0.1.46 和 0.1.47 的 npm 归档均提供 `deepagents-acp` 入口，指向 `dist/cli.js`，原版实现支持 `--version`。两版依赖 JavaScript `deepagents` 1.17.2 和 1.17.3。Python 的终端产品属于独立发行。
- **Dirac**。0.6.5 和 0.6.6 的 npm 归档都将 `dirac` 指向 `dist/cli.mjs`，支持 Darwin、Linux 和 Windows 的 x64 与 arm64。两个发行的 Node.js 约束均为 `>=22.13.0 <25.0.0`。配方只使用原版 npm 入口，ACP 会话仍可使用仓库另行维护的补丁入口。

## 生命周期结果

共 19 个适用的 Unix 产品与平台组合通过正式安装及升级。此次补验覆盖 AionRS、Corust 和 GLM 的 11 个组合，另 8 个沿用 DeepAgents ACP 和 Dirac 的首轮记录。Linux x64 采用用户态模拟，未将 QEMU 系统客机上的失败计入通过。

| 产品 | 首装回读 | 升级回读 | macOS arm64 | macOS x64 | Linux arm64 | Linux x64 |
| --- | --- | --- | --- | --- | --- | --- |
| AionRS | 0.2.0 | 0.2.10 | 通过 | 通过 | 通过 | 通过 |
| Corust | 0.5.1 | 0.6.0 | 通过 | 通过 | 无官方包，只读 | 通过 |
| GLM ACP Agent | 1.18.0 | 1.19.0 | 通过 | 通过 | 通过 | 通过 |
| DeepAgents ACP | 0.1.46 | 0.1.47 | 通过 | 通过 | 通过 | 通过 |
| Dirac | 0.6.5 | 0.6.6 | 通过 | 通过 | 通过 | 通过 |

“通过”表示选取两个真实发行，首装后可发现且可升级，按原安装 ID 升级，回读新版本且 ID 不变。相同版本请求、无写授权和外部安装 ID 均不能用于更新。归档用例还把原版复制到外部目录，确认受管升级后外部入口仍是旧版，受管入口没有更高版本可选。npm 用例校验入口的真实路径、包名及版本，隔离夹具另验证错误的应用或宿主 ID、伪造包清单、错误的握手 ID、产品名和版本。Windows 验收由任务 14 负责。

AionRS 的四个 Linux GNU 成员及 Corust 的两个 Linux x64 成员均引用 `GLIBC_2.39`。宿主按运行时 glibc 版本判断，低于 2.39 或无法确认时仅发现本机入口，不提供这些归档的发行和写入动作。Ubuntu 22.04 的 glibc 2.35 曾在两个架构直接拒绝 AionRS 0.2.0。Debian 12 的 glibc 为 2.36。两款产品在其他架构上的制品不可替用。

GLM 和 Corust 由网关在独立临时 HOME 和工作目录中发送一次 ACP v1 `initialize`。清空继承环境，仅传入 HOME 与执行主机的探测 PATH，收到一行应答后关闭 stdin，不建会话。探测沿用进程组清理，限时 5 秒，stdout 上限 16 KiB，丢弃 stderr。仅在正常退出且收到匹配请求 ID 的单个 JSON-RPC 2.0 成功响应时认可身份。归档下载及解包分别校验 SHA-256，激活前后均执行探测。完整固定摘要见[配方](../../../../crates/libs/app-lifecycle/src/native_cli/agents_adapters.rs)。

## 共享探测接线后的复验

### macOS 与握手复验

macOS ARM64 使用槽位 1，Intel 使用槽位 3 和 Rosetta。两项缓存变量 `CARGO_TARGET_DIR`、`CARGO_BUILD_BUILD_DIR` 均为仓库绝对路径下对应的 `target/rust-slot-N`。Node.js 24.22.3、npm 11.19.1。Intel 在下列命令的 `--lib` 之后加 `--target x86_64-apple-darwin`，使用校验过发行摘要的 x64 Node。

```sh
python3 scripts/cargo_slot.py cargo test --locked -j 1 -p app-uninstall --lib native_cli_agents_adapters_ -- --skip official_native_cli_agents_adapters_ --test-threads=1
python3 scripts/cargo_slot.py cargo test --locked -j 1 -p app-uninstall --lib -- official_native_cli_agents_adapters_aionrs official_native_cli_agents_adapters_glm official_native_cli_agents_adapters_corust --ignored --nocapture --test-threads=1
```

- ARM64 修改前退出 101，定向 3 通过，GLM 和 Corust 两项失败。修改后定向 5 通过。首次联网补验 1 通过、1 失败，退出 101。GLM 通过，Corust 首装通过，测试误用包含外部目录的写入环境，网关拒绝升级。修正夹具时曾因命令引用生命周期不匹配编译退出 101，改用原配方的静态入口。分离外部读环境与隔离写环境后，定向 5 通过，联网 3 通过，分别退出 0，耗时 0.96 秒和 28.93 秒。
- Intel 定向 5 通过，退出 0。首轮补验联网 2 通过、1 失败，退出 101，Corust 和 GLM 通过。AionRS 首次复制到外部路径后未回读到版本。对校验过两层摘要的 0.2.0 做四次不同路径冷启动，分别耗时 2.118、2.114、2.116 和 2.095 秒，重复启动只需 0.015–0.018 秒。Intel 发现阶段改用现有 20 秒上限，与归档后验一致。修改后定向 5 通过，单独联网复跑 AionRS 1 通过，分别耗时 2.03 秒和 20.53 秒，均退出 0。
- Linux x64 首轮 Corust 握手偶发丢失响应。原版 0.5.1、0.6.0 各做 70 次断网探测，0.5.1 有一次退出 0 且没有输出。延迟响应的真实子进程夹具在立即关闭 stdin 时稳定失败，单项筛选退出 101。改为收到响应行后再关闭输入，仍要求在同一时限内成功退出。macOS 两个架构再次运行上面的定向筛选，联网筛选只保留 Corust 和 GLM。ARM64 为本地 5 通过、联网 2 通过，分别耗时 1.46 秒、22.73 秒。Intel 为本地 5 通过、联网 2 通过，分别耗时 2.75 秒、42.63 秒。均退出 0。

共享入口附加回归（macOS ARM64，槽位 1）采用以下筛选。归档摘要、旧包保留、回滚、符号链接 4 项通过，退出 0。第二条命令编译时遇到既有的 `app-discovery/src/read_tests.rs:31` Codex 用例调用 `cli_entries` 缺少第四个参数，退出 101，未运行用例。

```sh
python3 scripts/cargo_slot.py cargo test --locked -j 1 -p app-uninstall --lib -- native_cli_reviewed_archive_ native_cli_preserves_existing_package_ native_cli_restores_previous_entry_ native_cli_refuses_unavailable_prefix_ --test-threads=1
python3 scripts/cargo_slot.py cargo test --locked -j 1 -p app-discovery --lib -- version_tests:: read::tests:: --test-threads=1
```

### Linux 运行库与正式验收

以 `9b1afcc6e8` 和本次任务的 Rust 文件构建，首次构建之后调整的 Intel macOS 冷启动时限只在该平台生效。原生 ARM64 Debian 12 容器使用 Rust 1.100.0，`python3 scripts/cargo_slot.py` 在槽位 1 依次运行以下命令。两项缓存路径均为 `/workspace/target/rust-slot-1`，挂载到仓库对应目录。第二条使用 `x86_64-linux-gnu-gcc` 交叉链接。

```sh
cargo test --locked -j 1 -p app-uninstall --lib --target aarch64-unknown-linux-gnu --no-run --message-format=json-render-diagnostics
cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-unknown-linux-gnu --no-run --message-format=json-render-diagnostics
```

运行时使用 Ubuntu 24.04.5 LTS 官方双架构镜像（清单 SHA-256 `168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391`），LinuxKit 7.0.14，glibc 2.39。ARM64 原生，x64 为 amd64 用户态模拟。以普通用户运行，丢弃全部额外容器能力，禁止提权，只读挂载已核验的测试程序、系统 CA 与官方 Node.js 24.22.3、npm 11.19.1。另在 Ubuntu 22.04（glibc 2.35）断网复跑本地筛选，确认旧宿主没有不兼容的写入动作。以下 `$test` 为 Cargo 返回的相应架构测试程序，第二条用于 ARM64，第三条用于 x64。

```sh
"$test" native_cli_agents_adapters_ --skip official_native_cli_agents_adapters_ --test-threads=1
"$test" official_native_cli_agents_adapters_aionrs official_native_cli_agents_adapters_glm --ignored --nocapture --test-threads=1
"$test" official_native_cli_agents_adapters_aionrs official_native_cli_agents_adapters_corust official_native_cli_agents_adapters_glm --ignored --nocapture --test-threads=1
```

- ARM64 构建退出 0，耗时 4 分 30 秒。测试程序 SHA-256 `67985ee99b019e784c4b424d7a23a65aa7399479bce7ec6516170c7862ae6566`。Ubuntu 24.04 本地 5 通过，联网 2 通过，分别耗时 0.46 秒和 22.17 秒。Ubuntu 22.04 本地 5 通过，耗时 0.40 秒。均退出 0。
- x64 构建退出 0，耗时 4 分 07 秒。测试程序 SHA-256 `7e251257bee56fcd523c561ae4243fc368842f68b031bc4ed5441f6bd264d66e`。Ubuntu 24.04 本地 5 通过，耗时 2.29 秒，退出 0。联网 2 通过，Corust 升级握手失败，耗时 48.41 秒，退出 101。Ubuntu 22.04 本地 5 通过，耗时 1.85 秒，退出 0。

修复 ACP 应答时序后在同一槽位按 x64、ARM64 的次序重新构建，沿用上述命令。复验环境及各目标筛选不变。

- x64 构建耗时 2 分 24 秒，测试程序 SHA-256 `59040f22c6ee8032c68eb7cc11e7058433d327497cb76014faf6a4ed5dd5955a`。Ubuntu 24.04 本地 5 通过、联网 3 通过，分别耗时 3.05 秒和 53.02 秒。Corust 成功回读 0.5.1 和 0.6.0，外部副本仍为 0.5.1。Ubuntu 22.04 本地 5 通过，耗时 1.86 秒。均退出 0。
- ARM64 构建耗时 2 分 37 秒，测试程序 SHA-256 `aaf5060359139d0c6502e912a0ae388290131a34250f0200d974d27d61178e21`。Ubuntu 24.04 本地 5 通过、联网 2 通过，分别耗时 0.46 秒和 21.92 秒。Ubuntu 22.04 本地 5 通过，耗时 0.39 秒。均退出 0。

同一构建槽位再执行 `cargo test --locked -j 1 -p app-discovery --lib --target aarch64-unknown-linux-gnu version_tests:: -- --test-threads=1`。Linux ARM64 共享探测 6 项通过，退出 0，覆盖超时、输出限制、后代进程清理、缺失入口、权限、退出状态和普通版本解析。

## 首轮验收记录

以下记录保留接线前的失败及已通过的 DeepAgents ACP、Dirac 验收。最终范围见上表。

使用槽位 4，`CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 均为仓库根目录下的 `target/rust-slot-4`。基线测试有 5 项失败，均因规范键未投影入口。实现后 5 项通过，其中 Corust 和 GLM 用例只覆盖只读行为。npm 夹具另验证跨应用与执行主机 ID 拒绝、外部入口保留和包清单身份失配拒绝。真实联网组退出 101，共 3 项通过、2 项失败。Corust 在预览报 `requested release has no reviewed archive`，GLM 在查询报 `NoSuitableRelease`。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib native_cli_agents_adapters_ -- --skip official_native_cli_agents_adapters_
python3 scripts/cargo_slot.py cargo test -j 1 -p app-uninstall --lib official_native_cli_agents_adapters_ -- --ignored --nocapture --test-threads=1
```

### Intel macOS

通过 Rosetta 运行 `x86_64-apple-darwin` 测试程序，使用按 Node.js 官方摘要校验的 x64 Node.js 24.22.3 和 npm 11.19.1。两项 Cargo 缓存路径均为本仓库的 `target/rust-slot-3`。本地筛选退出 0，5 项通过。当时的官方筛选排除 Corust 和 GLM，退出 0，3 项通过，用时 138.03 秒。AionRS `0.2.0 → 0.2.10`、DeepAgents ACP `0.1.46 → 0.1.47` 与 Dirac `0.6.5 → 0.6.6` 均回读旧版和升级后版本、保留安装 ID，并拒绝同版本请求。

```sh
python3 scripts/cargo_slot.py cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-apple-darwin native_cli_agents_adapters_ -- --skip official_native_cli_agents_adapters_
python3 scripts/cargo_slot.py cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-apple-darwin official_native_cli_agents_adapters_ -- --ignored --skip official_native_cli_agents_adapters_corust --skip official_native_cli_agents_adapters_glm --nocapture --test-threads=1
```

### Linux ARM64

构建使用原生 ARM64 Debian 12 容器，Rust 1.100.0，槽位 2。`CARGO_TARGET_DIR` 与 `CARGO_BUILD_BUILD_DIR` 均为容器内 `/workspace/target/rust-slot-2`，挂载到本仓库的同名槽位。沿用任务 12 的隔离环境。执行主机的内核为 `7.0.14-linuxkit`，glibc 2.36，普通用户运行，使用官方 Node.js 24.22.3 和 npm 11.19.1。[ACP Linux 双架构验收环境](../../../dev/acp/linux-acceptance-environment.md)

- `cargo test --locked -j 1 -p app-uninstall --lib --target aarch64-unknown-linux-gnu --no-run` 退出 0，用时 12 分 57 秒。
- 执行构建出的测试程序并传入 `native_cli_agents_adapters_ --skip official_native_cli_agents_adapters_`，退出 0，5 项通过。当时 AionRS、Corust 和 GLM 只验证只读门控。
- 同一程序执行 `official_native_cli_agents_adapters_ --ignored --skip official_native_cli_agents_adapters_corust --skip official_native_cli_agents_adapters_glm --nocapture --test-threads=1`，退出 0，2 项通过，用时 154.08 秒。DeepAgents ACP 从官方 npm 的 0.1.46 升至 0.1.47，Dirac 从 0.6.5 升至 0.6.6。两个产品均保持安装 ID，复验同版本拒绝、撤去授权后的只读状态以及外部入口拒写。

### Linux x64

使用同一 ARM64 构建容器和槽位 2，串行执行 `cargo test --locked -j 1 -p app-uninstall --lib --target x86_64-unknown-linux-gnu --no-run`，退出 0，用时 5 分 36 秒。

同一测试程序在独立 Ubuntu 22.04 QEMU 系统客机执行。客机为 x86_64 内核 `5.15.0-203-generic`、glibc 2.35，普通用户运行，经校验的 Node.js 24.22.3 和 npm 11.19.1 位于私有目录。客机读回的测试程序 SHA-256 与构建机一致。使用 ARM64 段落的本地筛选，退出 0，5 项通过，用时 2.53 秒。

QEMU 中 DeepAgents ACP 和 Dirac 均在首次 npm 安装后的版本验证阶段失败，报 `requested native CLI version was not installed`。官方组退出 101，2 项失败，用时 252.21 秒，客机未触发 OOM。用同一 x64 测试程序在 Ubuntu 22.04 amd64 用户态容器逐项重试。DeepAgents ACP 执行 `official_native_cli_agents_adapters_deepagents --ignored --nocapture --test-threads=1`。容器使用 LinuxKit 内核 `7.0.14-linuxkit`、glibc 2.35 和相同的 x64 Node.js/npm。退出 0，1 项通过，用时 62.16 秒。官方安装读回 0.1.46，升级读回 0.1.47，安装 ID 保持，同版本请求和外部入口写入均被拒绝。

Dirac 在同一用户态环境运行 `official_native_cli_agents_adapters_dirac --ignored --nocapture --test-threads=1`，退出 0，1 项通过，用时 88.87 秒。官方安装读回 0.6.5，升级读回 0.6.6，安装 ID 保持，同版本请求和外部入口写入均被拒绝。QEMU 系统客机上的首装版本回读仍待定位。
