# Harn 0.10.201 Linux GNU 验收

本轮完成固定源码候选构建、公共验收入口和门控单元测试的编写。Cargo、单元测试及实机验证留待统一回归。历史 macOS 结果见 [Harn 动态挂载验收](../harn.md)。

| 架构 | 生产安装与发现 | 模型、会话及挂载 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 安装门控关闭。缺同架构源码构建摘要、固定入口发现及冷安装和失败重试记录 | 两个模型来源及显式挂载维持拒绝。缺正式网关的流式请求、续轮、恢复、取消、审批、撤权和清理记录 |
| `aarch64-unknown-linux-gnu` | 安装门控关闭。缺同架构源码构建摘要、固定入口发现及冷安装和失败重试记录 | 两个模型来源及显式挂载维持拒绝。缺正式网关的流式请求、续轮、恢复、取消、审批、撤权和清理记录 |

## 候选与证据

- 构建器校验固定源码归档和两个补丁的 SHA-256，使用契约指定的 Rust 工具链、锁文件和 GNU 目标。写入私有构建目录，核对 launcher、pipeline 与 stdio helper 摘要后发布候选目录。候选入口为 `harn`，固定参数为空。原生引擎由 launcher 以 `serve acp --session-environment isolated` 启动。构建收据中的引擎 SHA-256 是同架构构建记录，缺独立受审的引擎摘要与正式发布记录。[Linux 制品契约](../../../../../patches/acp-model-source/harn/linux.json)
- 公共验收检查网关安装指引及安装拒绝、默认入口和实际发现状态。创建会话后，核对两种来源的能力、选择拒绝和未持久化的选择。候选具备后，验收先复制到私有目录并核验收据、文件摘要和 ELF 架构，再运行原生版本探针。
- 候选直连回环 Chat 上游，覆盖固定模型选择、私有凭据绑定、流式续轮、引擎退出后加载与回放、取消后续轮。验证原生 Skill 与选中 Skill 的只读访问、未选及移除后不可见、非空 STDIO MCP 拒绝且服务未启动、原生文件写入的一次批准和一次拒绝。按原调用 ID 检查模型续轮收到结果，退出后检查 launcher 和引擎所属系统会话无进程残留。候选断言不构成正式网关支持。HTTP/SSE 与动态 STDIO 缺受审隔离实现，生产继续拒绝。
- 原生账号登录、付费模型、正式网关重启恢复与跨租户权限验证单列待补。当前两种架构均无实测收据、通过计数或登录结果。统一回归先分别验收候选，再依据同架构证据推进安装、模型与挂载门控。

## 复跑

在两种架构的非 root Linux GNU 主机上分别执行。构建工具链和 Rust 目标按制品契约准备，保留候选目录中的 `build-receipt.json`。公共驱动运行时应继续运行网关拒绝检查，即使对应架构的候选目录缺失。

```sh
python3 patches/acp-model-source/harn/build_linux.py "target/acp-linux-evidence/$(uname -m)/harn-runtime"
python3 -m unittest discover -s scripts/tests -p test_harn_linux_acceptance.py
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_harn_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent harn --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/harn.json"'
```

## 2026-12-03 前序接续

已补 Linux 构建输入准备、原生 Unix 模型客户端、原生启动 exec 锁，以及保持审查门控的安装/发现实现；ARM64 VM 已实际准备固定源码，未编译或运行引擎。候选只读 Worker 复用共享受限启动与私有 Unix relay，控制转换在宿主进行，写入、恢复及 MCP 明确拒绝。随后 da8819c2eb 将只读 Worker 接入正式模型驱动和 ACP actor。此接线仍待原生验收，生产能力门控继续关闭。细节、摘要、实际路径及后续门槛见 [模型连接记录](../../model-connection-acceptance/linux/harn.md#扩展前序实施2026-12-03)。

## 2026-12-03 双架构回归准备

本轮只做轻量检查。macOS 上 `python3 -m unittest discover -s scripts/tests -p 'test_harn_linux*.py' -v` 退出 0，准备和验收模块各 3 项通过。ARM64 现有 Jammy 客户机上，4 个实际准备树中的 Unix 转发及启动模块文件通过非修改性 Rust 语法解析。Rust 单测、原生引擎构建、网关与工具实机执行均为 0 项。

### 可复用输入与宿主

| 目标 | 已核对的输入 | 排队使用的宿主 |
| --- | --- | --- |
| ARM64 GNU | 任务 60 的 `/tmp/shiju-harn-task60-prepared/source-v6/prepare-receipt.json` 实读 SHA-256 为 `4ff4bfb8e1fdfa484b484e48eb32d3890f4bd67fbff746ec5e6cb1f6ad67c795`。收据明确 `prepared_only=true`、`compiled=false`、`production_supported=false`，旁有固定源码归档和锁文件，实读均匹配契约。 | `/tmp/shiju-acp-lima-arm64/ssh-arm64 bash -s`，`acp-arm64-jammy`，aarch64、glibc 2.35、UID 502。供应商 Rust 1.99.1 和 ShiJu Rust 1.100.1 的 host 都已核实。Bubblewrap 0.6.1、Python 3.10.12、patch、C 工具、pkg-config、cmake 与 clang 均在。 |
| AMD64 GNU | 宿主任务 60 缓存和历史固定归档的 SHA-256 都匹配 `26aca7b48967035e57924268ba86fce9b0adc8b687d006346deb755d662f7d2f`，可拷入本任务私有目录。现有持久归档可复用，未见 x86 v6 引擎或其收据。 | 构建可排独立 VZ/Rosetta `/tmp/shiju-acp-lima-rosetta-amd64/ssh-builder`，按已登记的 x86 1.99.1 构建环境复查。内核隔离回归使用完整 x86_64 客户机 `/tmp/shiju-acp-amd64.U9nv63u8/ssh-amd64`。本轮未连接或启动 AMD64 环境。 |

ARM64 准备树与两份归档都可用于供应商源码准备。引擎必须用 GNU 目标和 v6 固定补丁各新编一次，再做独立摘要审查。历史工作区中的 `harn-native` 实读为 Darwin ARM64 Mach-O。现成 ShiJu 三件套的源码版本 ARM64 `df2b8ed2a0`、`ed76be5454`，AMD64 `2207df1a21` 均包含正式 actor 接线 `da8819c2eb`。核对实际来源、版本及 SHA 后，可优先复用于当前闭门的负向网关诊断。单测目标及含更新审查表或后续源码改动的正式网关必须用对应源码编译。

### 获配资源后的最短命令

每个 GNU 目标在任务 1 已有的同架构工作目录与缓存运行。预计复用热 slot 1，由调度确认，实际槽位按 runner 输出记录。供应商 Cargo 的 target 在候选构建器自己的临时目录，槽位用于串行资源和进程生命周期管理。AMD64 构建及 QEMU 运行各自排队。

供应商候选构建。ARM64 的 `HARN_SOURCE_ARCHIVE` 可直接指向 `/tmp/shiju-harn-task60-prepared/source.tar.gz`。AMD64 先把已核验归档传至其私有目录，设置同名变量。构建输出路径应为空。

```sh
python3 scripts/cargo_slot.py python3 patches/acp-model-source/harn/build_linux.py \
  "target/acp-linux-evidence/$(uname -m)/harn-runtime" --source-archive "${HARN_SOURCE_ARCHIVE:?}"
```

对任务 60 的固定准备树使用同一架构下的准备路径 `HARN_PREPARED_SOURCE`（含 `Cargo.toml`）。以下两个供应商过滤预计匹配 3 项，复用同一个槽位目录：

```sh
python3 scripts/cargo_slot.py sh -ec '
  cd "${HARN_PREPARED_SOURCE:?}"
  cargo +1.99.1 test --locked -j 1 -p harn-cli --bin harn shiju_managed::tests::
  cargo +1.99.1 test --locked -j 1 -p harn-vm --lib shiju_unix::tests::
'
```

一次槽位执行四个定向过滤和任务 60 的预登记负向集成测试。当前源码静态匹配 22 个 Harn Linux 单元用例（4、8、3、7），集成过滤匹配 1 项，执行时以实际命中数为准。

```sh
python3 scripts/cargo_slot.py sh -ec '
  cargo test --locked -j 1 -p acp-agent-registry --lib linux_harn_
  cargo test --locked -j 1 -p acp-host-io --lib isolated_stdio::harn::
  cargo test --locked -j 1 -p acp-client --lib client::harn_linux::tests::
  cargo test --locked -j 1 -p llm-runtime --lib acp_linux_harn_
  cargo test --locked -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_harn -- --ignored --exact --nocapture
'
```

公开 HTTP 负向诊断可免 Cargo，从已核验三件套路径运行。ARM64 的 `ACP_ENVIRONMENT_KIND` 填 `native_host`（ARM64 原生 ISA 客户机），完整 AMD64 QEMU 填 `system_emulation`。只比较门控时使用无 `harn-runtime` 的源码快照，避免触发旧 launcher 直连分支。

```sh
python3 scripts/verify_acp_linux_backend.py --agent harn --offline-only \
  --environment-kind "${ACP_ENVIRONMENT_KIND:?}" \
  --gateway-bin "${ACP_BIN_DIR:?}/shiju" --acp-bin "$ACP_BIN_DIR/acp" \
  --aionrs-bin "$ACP_BIN_DIR/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/harn.json"
```

### 生产门控与待补回执

- `reviewed_engine_sha256`、`reviewed_install_targets` 和 `reviewed_model_targets` 均为空。安装门控与独立摘要、模型隔离审查共同生效。候选自身的构建收据不能启用生产安装或选模。
- 正式会话代码已连到请求绑定的 Unix relay、只读工作区与 ACP actor。还缺每架构真实 Worker 原生回执，包括实际沙箱进程、双 seccomp、拒绝脱离 Unix 转发、该会话批准读取的原调用 ID、两轮流式、取消、撤权及回收。旧 launcher 直连探针只作协议对照。先在原生隔离路径取证，再审核安装与模型门控。
- 宿主桥拒绝写入、直接原生权限 RPC、非空 MCP、恢复和分叉，亦压低 initialize 广告。批准写入需补当前权限核验、原 ID 审批及写回，MCP 需受审的逐会话隔离和撤权，恢复需受审的私有状态持久化与重新授权。以上维持关闭。冷安装、失败重试、正式网关正向绑定及真实账号本轮均无回执。
