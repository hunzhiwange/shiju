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

## 2026-12-03 ARM64 原生构建与 Worker 首错

- 在 ARM64 Jammy 物理槽 1，以固定归档、锁文件、Rust 1.99.1 和 `--locked -j 1` 编译 v6。Cargo 用时 12m40s，构建退出 0。实际运行 `harn-native --version` 得到 Harn 0.10.201。引擎是 AArch64 ELF64 PIE，SHA-256 为 `554fe45bc77ac41d19d394741349a1e80b01a7327997bb597bc004fcaee557b7`。核对动态库闭包、加载器、GLIBC 版本、无 RPATH/RUNPATH、GNU RELRO、不可执行栈、文件权限及硬链接数。候选目录及完整 build/readelf 日志保存在 ARM64 客户机 `~/acp-acceptance/harn-task25.QhI1wV`。该摘要对应修复前补丁。 [原生回执](harn-arm64-native-review.json)
- 独立 Rust 验收目标 `harn_linux_worker` 编译退出 0。确认两组构建进程退出、物理槽锁消失后，于北京时间 20:50:25 回报槽 1 已释放。随后直接运行验收二进制，经生产使用的 `Worker`、Bubblewrap 和私有 Unix relay，模型端仅用本地合成 Chat，宿主回调仅批准指定的合成文件读取。正式网关、供应商账户、AMD64 Cargo 与 QEMU 均未运行。
- 实测 ACP initialize、受限能力声明、新会话和固定模型选择均到达。非空 MCP 与恢复请求被拒绝。内核确认原生子进程处于独立 PID 命名空间，`NoNewPrivs=1`、`Seccomp=2`、`Seccomp_filters=2`。正式探针及三次定位运行均各命中 1 项、退出 101。首个模型调度落盘，实际 Chat 请求为 0。连接跟踪在第一条 Unix connect 前停住，stderr 捕获 reqwest 客户端初始化 panic，符号栈显示运行时随后阻塞在 stdin 读取线程的收尾。核对全部本任务验收进程组退出。只读结果、续轮、取消和撤权效果未到达。
- reqwest 0.13.5 默认在建客户端时初始化平台证书验证器，当前隔离路径没有挂载系统证书库。补丁改为给固定 Unix HTTP 客户端配置空的显式 TLS 根集合，继续拒绝 TLS 信任、代理、重定向及其他 origin，无需挂载证书或改 sandbox。修复后的补丁摘要 `4bae5e54437d452256aba642aeff6c11816e02822986a0b3060a283a17129e37`。ARM64 用修复后配方重新 `--prepare-only` 退出 0，收据 SHA-256 `cf9e1a6c2564325d27d00cca4d4e78b5375e02008c1dee25f5a7fffb2f2bb89b`，实际生成的改动模块通过只读语法解析。Python 定向 6 项通过。新配方尚未编译，旧引擎不能作为修复后制品使用。

下次分配 ARM64 槽位后，用本页固定归档命令构建新候选并重录 ELF 与收据。独立 Worker 二进制可复用，测试时使用新 ELF 及独立计量的摘要。

```sh
python3 scripts/cargo_slot.py cargo test --locked -j 1 -p acp-host-io --test harn_linux_worker --no-run
SHIJU_HARN_TEST_ELF="${HARN_V6_ENGINE:?}" SHIJU_HARN_TEST_SHA256="${HARN_V6_ENGINE_SHA256:?}" \
  "${HARN_WORKER_TEST_BIN:?}" --ignored --exact harn_v6_native_readonly_worker --nocapture
```

独立引擎、安装和模型隔离审查表仍为空。待修复后 ARM64 正向实测、独立摘要审查、正式网关以及 AMD64 同架构回归。批准写入、MCP 和恢复保持原门控。

## 2026-12-03 ARM64 TLS 修复复验

- 使用 `c4b4cac935` 的固定配方与已核实的 ARM64 源码及 Cargo 下载缓存，离线串行构建 Harn CLI，退出 0，Cargo 用时 12m26s。旧编译中间目录已被上轮构建器清理，本轮保留专属增量目录。复制后复核 Harn 0.10.201、AArch64 ELF64 PIE、加载器、动态库与权限。引擎 SHA-256 为 `e4a6a3cadc0a2f5911fa908271fc685cf39598b2b51fe7a1de1682e7dc18cb25`。动态闭包原始输出 SHA-256 为 `cb8c8d8eb07903bcf795b550e55505b399aac102018be93d1eb4e636ae1a0c4d`，闭包各文件另有独立摘要。北京时间 22:24:53 已核对 Cargo、rustc、链接器和物理槽 1 锁全部退出。资产在 ARM64 客户机 `~/acp-acceptance/harn-task25.QhI1wV/tls-fixed`。 [修复后收据](harn-arm64-worker-tls-fixed.json)
- 原探针在同一 ELF 上取得 4 次模型请求与 3 次模型响应，包含首轮读取和按原 ID 回传。此前的证书初始化 panic 已消失。第二轮无工具答复触发 Harn 完成确认，原夹具欠最后一次响应并最终超时。新增确认分支要求看到原生提示，再补回应。同架构只增量重编目标 `harn_linux_worker`，用时 3.75s。北京时间 22:27:13 再次确认槽 1 和全部构建进程已退出。
- 更新后的探针直接运行，11.04s，退出 0，有效测试 1/1。通过真实受限 Worker 完成两个流式会话轮次，5 次合成 Chat 请求均通过认证。其中首轮读取通过 `call_harn_native_fixture_read` 原 ID 回传，第二轮读取首轮历史并完成确认，取消轮在真实模型 HTTP 流建立后中止。检查 MCP 和 load 均拒绝，原生进程处于独立 PID 命名空间，`NoNewPrivs=1`、`Seccomp=2`、`Seccomp_filters=2`。取消后回收原生及沙箱进程组，私有 relay 已删除。
- 本次只验证 ARM64 受限 Worker。未运行 AMD64 Cargo、QEMU、正式网关安装与真实供应商账户。独立生产审查表、写入、MCP 和恢复门控保持原样。

## AMD64 v6 构建前准备

联网 Rosetta 容器 `shiju-aionrs-amd64-build-9ff` 的普通用户 UID 为 10001，实测 `x86_64`、glibc 2.35。固定 Harn 源码为 0.10.201，`rust-toolchain.toml` 要求 1.99.1。现有工具链实测 host 为 `x86_64-unknown-linux-gnu`、release 为 1.99.1。实际核验了 Cargo 和 rustc 文件摘要，未执行 Cargo。已用 `c4b4cac935` 的固定归档、补丁和锁文件完成 `--prepare-only`，退出 0。修复补丁 SHA-256 为 `4bae5e54437d452256aba642aeff6c11816e02822986a0b3060a283a17129e37`，准备收据 SHA-256 为 `cf9e1a6c2564325d27d00cca4d4e78b5375e02008c1dee25f5a7fffb2f2bb89b`，收据标明 `compiled=false`。

`/home/acceptance/harn-v6-preflight/c4b4cac935` 的源码、许可、审查和空 Cargo home 目录均为 0700。审核目录保存输入及工具链 SHA。没有继承 AionRS 的已编译文件。构建脚本用同一 `/work` 根获取物理槽 1，采用独立编译目录。入口和固定 Cargo 转接脚本通过 shell 语法检查。后者解决了此环境没有 Rustup Cargo shim 的差异，只转发固定版本。AMD64 的 ELF、闭包、版本和本地回执仍待构建。Rosetta 只承担构建，隔离与网关必须在另行分配的完整 x86_64 内核环境验收。

获分配统一 Rust 时段后，从宿主运行：

```sh
/tmp/shiju-acp-lima-rosetta-amd64/ssh-builder sudo -n nerdctl exec \
  --user 10001:10001 shiju-aionrs-amd64-build-9ff \
  /home/acceptance/harn-v6-preflight/c4b4cac935/build.sh
```

当前任务 1 占用统一 Rust 时段，QEMU 分配给任务 6。未运行上述命令、任何 Cargo、QEMU 或网关。后续审查的三个独立验收边界记录在任务 25。

## 2026-12-04 正式网关闭门回归

ARM64 复用 `df2b8ed2a0` 三件套，AMD64 在 Rosetta 复用 `2207df1a21` 三件套。两边均先校验伙伴二进制摘要，再启动私有正式网关。旧探针对已创建会话使用 PUT，先遇到 `changing a session model requires a new session`，无法测到 Harn 的模型能力门控。探针改走桌面使用的草稿选模预检 POST，继续读回持久会话状态，并严格检查两种来源的 UnsupportedCli 拒绝。

两架构各执行 12 项断言、12 次网关请求、3 次预期拒绝。未审安装和两种来源均被拒，正式发现与会话读回没有发布 Harn 受管入口或选中模型，网关清理通过。两份公共报告整体退出 1，原因是仍缺正向安装和会话证据。AMD64 本轮只覆盖用户态 HTTP 拒绝，没有运行 Harn 沙箱或 QEMU。Python 定向回归 7 项通过。 [闭门网关回执](harn-gateway-closed-gates.json)

独立复量生产摘要前须统一构建路径。实际在已有 ARM64 v6 ELF 中找到源码根与 Cargo registry 根的原始字符串。审查还缺在不同私有目录下重建后的同摘要对照，现有单份制品摘要只用于识别候选。

## 2026-12-04 AMD64 固定 v6 候选

在已登记的 Jammy Rosetta 容器，以 UID 10001 占用共享 `/work` 物理槽 1，使用固定 Rust 1.99.1、源码归档和锁文件串行构建 `harn-cli`。Cargo 35m23s，退出 0。运行候选 `harn-native --version` 实得 0.10.201。独立核对 x86-64 ELF64 PIE、加载器、最高要求 GLIBC 2.34、四个动态库闭包成员及其文件摘要、无 RPATH/RUNPATH、GNU RELRO、不可执行栈、归档成员及权限、所有者和链接数。候选引擎 SHA-256 为 `3f04ee57c80c10badf71ff7367f829eb824003b33be56dbb8050343ba24177a5`，闭包原始报告 SHA-256 为 `445ba5ec688648fb6d164f16854baa1768397a50cf6134a11dbf260654c8c39b`。 [AMD64 制品回执](harn-amd64-fixed-v6.json)

AMD64 候选的 ELF 实际包含随机源码构建根和私有 Cargo registry 根，ARM64 同样含构建路径。两套制品供各自的候选验收。生产固定摘要仍需去除私有路径差异，并用独立构建证实字节一致。正式冷安装、正向网关绑定、AMD64 独立内核以及真实账号均未验，三项生产审查表保持为空。

AMD64 `harn_linux_worker` 已在同一物理槽通过 `--no-run` 编译，用时 3m55s。实际运行 `--list` 登记了 1 项测试，未执行测试体。引擎和探针分别在北京时间 10:17:19、10:21:32 确认槽锁消失。最终没有活跃 Cargo、rustc 或链接器，容器 PID 1 下仍有一条已退出的构建子进程记录。引擎及探针分别保存在 Rosetta 私有目录的 `runtime/harn-native` 和 `review/harn-linux-worker`。

QEMU 获配后，先传入并按回执核验两个二进制的 SHA-256，再以非 root 用户在完整 AMD64 GNU 内核运行。保留标准隔离，实际验证 PID 命名空间、双层 seccomp、两轮流式、原工具 ID、取消及进程与 relay 清理。

```sh
SHIJU_HARN_TEST_ELF="${HARN_V6_ENGINE:?}" \
SHIJU_HARN_TEST_SHA256=3f04ee57c80c10badf71ff7367f829eb824003b33be56dbb8050343ba24177a5 \
  "${HARN_WORKER_TEST_BIN:?}" --ignored --exact harn_v6_native_readonly_worker --nocapture
```

## 2026-12-04 可复现预构建安装

ARM64 冷候选构建用时 746 秒，超过公开安装 POST 的 310 秒预算。旧 ARM64 和 AMD64 资产保留作对照，两份 ELF 均实读到私有构建路径。公开安装现在从配置目录的 `acp-runtime/candidates/harn-0.10.201-model-source-v6-linux` 读取预构建制品，校验全部七个文件和私有目录后，在同文件系统原子发布到 `acp-runtime/harn-0.10.201-model-source-v6-linux`。重复安装复验当前已安装制品。文件校验使用内置摘要，收据和双许可使用同架构独立复量的 `reviewed_prebuilt_files`。独立原生引擎摘要、宿主安装和只读模型隔离三项审查仍须各自具备。当前审查表为空。

构建配方 `harn-v6-remapped-1` 使用固定 Rust 1.99.1，清理继承的 Cargo 配置、环境及编译状态。Rust 与 C/C++ 将私有构建根映射为 `/build/shiju-harn`，产物仍含真实构建根时停止。构建器将可执行文件设为 0700，其余五项设为 0600。指定的源码归档、锁文件和补丁摘要未变。

Harn 定向 Python 回归 12 项通过，包含默认 `umask 0002` 下的包装、跨块私有路径检测、旧配方与候选差异拒绝。ARM64 Jammy 实际在该 umask 下完成 `--prepare-only`，用固定 Rust `rustc -vV` 核对 1.99.1 和 `aarch64-unknown-linux-gnu`。`/tmp/harn-review-recipe.4G8N1Y/prepared/prepare-receipt.json` 的 SHA-256 为 `48203e8021b2cd5cc83e2edf201f8ccf50aff7b4300b87f4f9f8324b2dcb9a44`，收据记录 `compiled=false`。本轮未运行 Cargo、Rust 用例、QEMU 或正式网关。生产制品的字节一致性和新的正式正向验收仍待实测。

### 独立复现命令

获配 Rust 物理槽位后，在各自 GNU 宿主使用同一固定归档。`HARN_FIRST_ROOT` 和 `HARN_SECOND_ROOT` 分别指向不同的私有构建环境中的输出父目录。两次使用各自的干净 Cargo home 和编译目录，记录源码、工具链和系统 C/C++ 工具的实际摘要、构建日志、版本及退出码。AMD64 可用已登记 Rosetta 容器构建，完整内核验证另取 QEMU 时段。两份候选汇集到同一审查宿主后执行对比。

```bash
python3 scripts/cargo_slot.py python3 patches/acp-model-source/harn/build_linux.py \
  "${HARN_FIRST_ROOT:?}/bundle" --source-archive "${HARN_SOURCE_ARCHIVE:?}"
python3 scripts/cargo_slot.py python3 patches/acp-model-source/harn/build_linux.py \
  "${HARN_SECOND_ROOT:?}/bundle" --source-archive "$HARN_SOURCE_ARCHIVE"
python3 patches/acp-model-source/harn/review_linux_candidates.py \
  --first "$HARN_FIRST_ROOT/bundle" --second "$HARN_SECOND_ROOT/bundle"
```

独立对比相同才记录两张摘要表的候选值。分别实测 ELF 架构、解释器、动态库闭包、系统库最低版本、权限及链接数，并复查原始路径未泄露。对比命令只能生成拟审摘要。宿主安装和只读模型审查另存实际回执。

### 正式网关正向命令

在每架构专用非 root 验收宿主，用该架构审查用网关二进制和私有配置启动正式网关。该二进制在隔离验收构建中固定独立核验的制品摘要及验收范围内的审查输入。`HARN_GATEWAY_URL` 用现有验收 helper 返回的 loopback 地址，含 `/v1`。冷安装使用空的 `VIBEWINDOW_CONFIG_DIR`，网关和下列命令使用同一配置目录及用户。先将制品放入候选目录，再执行真实 POST 与幂等重试。

```bash
set -euo pipefail
runtime="${VIBEWINDOW_CONFIG_DIR:?}/acp-runtime"
revision=harn-0.10.201-model-source-v6-linux
cache="$runtime/candidates"
test ! -e "$runtime/$revision"
test ! -L "$runtime/$revision"
test ! -e "$cache/$revision"
test ! -L "$cache/$revision"
install -d -m 0700 "$runtime" "$cache"
staged=$(mktemp -d "$cache/.harn-copy.XXXXXX")
cp -pR "${HARN_REVIEWED_BUNDLE:?}" "$staged/bundle"
mv -T "$staged/bundle" "$cache/$revision"
rmdir "$staged"

harn_http() {
  curl --noproxy '*' --max-time 310 -fsS \
    -H 'X-Platform-ID: 10000' -H 'X-Company-ID: 100000000' "$@"
}
api="${HARN_GATEWAY_URL:?}"
route="$api/desktop/acp-install/harn"
harn_http "$route" | python3 -c 'import json, sys; assert json.load(sys.stdin)["supported"] is True'
time harn_http -X POST "$route?report=true" \
  | python3 -c 'import json, sys; assert json.load(sys.stdin)["success"] is True'
test ! -e "$cache/$revision"
harn_http -X POST "$route?report=true" \
  | python3 -c 'import json, sys; assert json.load(sys.stdin)["success"] is True'
harn_http "$api/global/config/acp/installed" \
  | python3 -c 'import json, sys; assert json.load(sys.stdin)["harn"] is True'
harn_http "$api/global/config/acp/defaults" \
  | python3 -c 'import json, sys; actual = json.load(sys.stdin)["harn"]; assert (actual["command"], actual["args"]) == (sys.argv[1], [])' \
  "$(realpath "$runtime/$revision/harn")"
(cd "$runtime/$revision" && sha256sum *)
```

同架构另用空配置跑篡改文件、错架构、链接、失败重试及一次原子发布观察。对照独立摘要和宿主回执，安装后目录应只有已审成员。`verify_acp_linux_backend.py --agent harn --offline-only` 现有正式网关分支用于此前的闭门负向断言。

正向选模预检使用同一验收网关、真实合成 Chat 账户绑定与私有工作区。`HARN_MODEL_ID` 为合成 fixture 的完整 `provider/model` 标识。沿用上述变量和 `harn_http`。

```bash
source_route="$api/acp-model-source/harn"
harn_http "$source_route" \
  | python3 -c 'import json, sys; rows = json.load(sys.stdin)["model_source_capabilities"]; assert any(r["source"] == "session_model" and r["status"] == "supported" for r in rows)'
query=$(python3 -c 'from urllib.parse import urlencode; import sys; print(urlencode({"directory": sys.argv[1]}))' "${HARN_WORKSPACE:?}")
selection=$(python3 -c 'import json, sys; print(json.dumps({"source": "session_model", "model": sys.argv[1]}))' "${HARN_MODEL_ID:?}")
harn_http -H 'Content-Type: application/json' --data-binary "$selection" "$source_route?$query" \
  | python3 -c 'import json, sys; selected = json.load(sys.stdin)["selected_model"]; assert selected["source"] == "session_model" and selected["model"] == sys.argv[1]' "$HARN_MODEL_ID"
```

预检只核对能力和模型选择。正式模型回执须从启用独立审查的 `acp_bound_linux_harn` 正向 fixture 进入真实网关流，观察合成 Chat 请求、原工具 ID、取消、撤权和进程清理。当前任务 60 的该用例用于未审拒绝，正向用例和 AMD64 独立内核实测仍待接续。批准写入、MCP、恢复与供应商帐户保留既有门控。

## 2026-12-04 AMD64 QEMU 短窗口预检

北京时间 11:04–11:05，宿主连续两次观测 `kern.memorystatus_vm_pressure_level=2`（WARN），物理内存 48 GiB，交换使用 7805.31 MiB，总量 9216 MiB。未观察到运行中的 `qemu-system`，现有虚拟磁盘仍有系统虚拟化进程的文件引用。立即让出窗口，未启动 QEMU 或 Cargo，未传输二进制。AMD64 Worker 实测 0 项。

宿主压力恢复正常且确认独占后，可用上文固定 AMD64 v6 ELF 和 Worker 探针在完整 x86_64 内核复验。核对两份 SHA-256 后，以非 root 执行精确过滤的单项用例，沿用探针内部 120 秒上限及外层有界清理，退出后确认任务进程回收并交还窗口。该用例的取证范围是旧 v6 受限 Worker 的内核边界。新配方制品和正式正向网关继续排队。

## 2026-12-04 AMD64 QEMU Worker 对照

宿主内存压力恢复正常，CPU 空闲 75.32%。在完整 x86_64 Linux `5.15.0-203-generic`、glibc 2.35、Bubblewrap 0.6.1 下以 UID 1000 核对两份 ELF 的原始 SHA-256、0700 权限和单硬链接。只取回先前编译的引擎和探针，取件用 Rosetta 实例随即恢复停止状态。 [双文件与运行回执](harn-amd64-worker-qemu.json)

首轮命中 1 项，退出 101。共享验收根为 0775，`Worker::spawn` 正确拒绝该祖先路径，未启动 Bubblewrap。将相同制品和临时根移到用户主目录直属的 0700 目录。期间外层脚本对 `/tmp` 扫描过宽导致预检退出，该次启动 0 项。收窄为观察本用户的 Harn relay 后，正式复测单项命中 1 项，47.27 秒，0 项通过，退出 101。首条错误为 `Harn worker disconnected`。外层有界运行 145 秒，未触发超时。既有 Worker 丢弃子进程 stderr，本次未定位断开的精确原因。 [原始回执摘要](harn-amd64-worker-qemu.json)

独立观察记录两个 Bubblewrap PID，子进程处于两层 PID 命名空间且 `NoNewPrivs=1`。没有观测到 Harn 原生子进程或双层 seccomp。认证请求数未计量，两轮流、原工具 ID 和取消无通过回执。观察到一个私有 relay，最终剩余 0；探针和两个 Bubblewrap 身份均已退出。北京时间 12:09:42 已交回 QEMU，保留共享客户机供下一任务。未运行 Cargo、正式网关或真实账号。新可复现制品、AMD64 成功内核回执及正式正向验收仍待完成。下一次先在可信私有根保留受限启动的诊断证据。 [进程与回收记录](harn-amd64-worker-qemu.json)

### 退出 101 的离线判读与复验命令

- 首轮明确在 `Worker::spawn` 的目录策略处结束。第二次有效运行越过了目录策略，触发了 Bubblewrap 两层 PID 命名空间。运行窗口内 QEMU 容器串口日志为 0 行，现有 Rust 错误只证明 ACP 读端遇到 EOF。`Worker` 使用管道和内存双向流，进程创建时开启独立会话，没有 PTY。Unix relay 的 socket 曾存在且已回收，只有 socket 观察，缺少模型请求数。现场 `bwrap --version` 为 PATH 上的系统包 0.6.1，受限启动另走固定位置并核验至少 0.13.1，未从现场 PID 采集到实际 `/proc/<pid>/exe`。
- 已核对的 ELF 字节保存在旧归档，离线读到解释器 `/lib64/ld-linux-x86-64.so.2`，可加载段在文件中占 364612480 字节。生产 `--ro-bind-data` 会把整个 936192272 字节文件复制到 Bubblewrap 私有根 tmpfs，再进入 seccomp 和实际执行。当前 QEMU 启动参数 `-m 1792`，内核为 tmpfs 默认使用可用物理页的一半。按 4096 字节页对齐，仅该文件就要求 `MemTotal` 至少为 `1828504 kB`，距离名义总量只余约 6.35 MiB。实际 `MemTotal` 和 Bubblewrap stderr 没有留在本轮回执，容量不足是待定假设。[Bubblewrap 复制](https://github.com/containers/bubblewrap/blob/v0.13.1/bubblewrap.c#L1445-L1472) · [Bubblewrap 根挂载](https://github.com/containers/bubblewrap/blob/v0.13.1/bubblewrap.c#L3061-L3107) · [Linux tmpfs 默认限制](https://github.com/torvalds/linux/blob/v5.15/mm/shmem.c#L116-L125)

下次获配 QEMU 后，仍用非 root 用户和主目录直属的 0700 根。现有制品位于 `/home/ubuntu/.harn-v6-worker.AyX52boI`。先读实际内存与固定 Bubblewrap 版本，再串行跑小文件与原 ELF 的装载对照。命令提供一个不存在的固定执行路径作为复制完成标记，装载的字节在两个分支中均不执行，也没有模型或 relay。保留 stderr 和实际退出码。

```bash
set -euo pipefail
umask 077
test "$(id -u)" -ne 0
root=/home/ubuntu/.harn-v6-worker.AyX52boI
engine="$root/runtime/harn-native"
bwrap=/opt/shiju/libexec/bubblewrap-0.13.1/bwrap
test "$(stat -c '%u %a' "$root")" = "$(id -u) 700"
test "$(stat -c '%u %a' "$bwrap")" = '0 755'
test "$("$bwrap" --version)" = 'bubblewrap 0.13.1'
awk '/^(MemTotal|MemAvailable|SwapFree):/ {print}' /proc/meminfo
getconf PAGE_SIZE
printf '%s  %s\n' 3f04ee57c80c10badf71ff7367f829eb824003b33be56dbb8050343ba24177a5 "$engine" \
  | timeout -k 5s 75s sha256sum -c
out=$(mktemp -d "$root/bwrap-diag.XXXXXXXX")
printf 'small control\n' > "$out/small"
stage_payload() {
  local label=$1 input=$2 status=0
  LC_ALL=C timeout -k 5s 70s "$bwrap" \
    --unshare-user --disable-userns --unshare-pid --unshare-net --unshare-ipc --unshare-uts \
    --die-with-parent --cap-drop ALL --clearenv --perms 0555 --ro-bind-data 3 /payload \
    -- /.shiju-stage-complete 3<"$input" </dev/null >"$out/$label.out" 2>"$out/$label.err" || status=$?
  printf '%s exit=%s\n' "$label" "$status"
  cat "$out/$label.err"
}
stage_payload small "$out/small"
stage_payload harn "$engine"
```

小文件应到达找不到 `/.shiju-stage-complete` 的错误。若原 ELF 在写 `/payload` 时实报 `No space left on device`，即可区分容量限制与后续执行。若两次都到达标记，再用同一私有根、两个固定 SHA 和现成 `harn-linux-worker`，以 `RUST_BACKTRACE=1` 重试原单项并保留同一有界运行和清理，定位是哪条 ACP 请求遇到 EOF。若仍需区分 Bubblewrap 执行与 Harn 启动，另取诊断窗口只跟踪 `execve` 和子进程退出状态。所有对照仅作为诊断，生产门控维持关闭。

## 2026-12-04 Harn 制品调试信息剥离

固定 Harn 源码的 dev 配方默认保留行表，dist 配方对调试信息和符号采用更彻底的 `strip = "symbols"`。本仓库 dev 配方也用 `line-tables-only`。Harn 专属候选 `harn-v6-remapped-2` 沿用现有 dev 构建和固定 Rust 1.99.1，显式设置 `CARGO_PROFILE_DEV_DEBUG=0` 与 `CARGO_PROFILE_DEV_STRIP=debuginfo`。编译后和独立制品审查时均检查 ELF 架构、节表与残留调试节。原生引擎、七项文件摘要、宿主安装与只读模型审查继续按原入口判定。

旧 AMD64 ELF 的调试节实测 332329263 字节，占 35.50%。宿主 LLVM 23.1.4 离线剥离诊断副本，892.82 MiB 降至 572.21 MiB。对照两份 ELF 的程序头、动态链接信息、GLIBC 版本集、ABI note、Build ID、运行时展开节。四个装载段扣除 ELF 节表索引头和 34 字节 GDB 元数据后，共 364612382 字节一致。固定源码重新核对双许可 SHA-256，均吻合旧回执。已保留旧 ELF、诊断副本、两份 readelf 结果及两次 QEMU 原始日志。Harn `0.10.201` 是旧原生制品的已实测版本，诊断副本与新配方的版本执行及实际库文件闭包仍待各自在 GNU 宿主读取。[离线制品与校验回执](harn-amd64-debug-strip-offline.json)

Python 定向回归 13 项通过，含错误架构、保留调试节和环境覆盖拒绝。未调用 Cargo 或重新占用 QEMU。新配方沿本页独立复现命令为每个 GNU 目标重建两次。逐次用 `readelf -WhlSdV` 保存头、段、节、动态链接与版本信息，用 `harn-native --version` 和 `ldd` 原生核对版本及解析闭包，记录库文件和七个候选成员的 SHA-256，最后对照独立审查。AMD64 另需在原生内核核对真实 tmpfs 断点及 Worker。当前没有根因确认、独立新配方摘要或生产授权。

## 2026-12-04 AMD64 tmpfs 对照与剥离 Worker

宿主两次内存压力均为正常，CPU 空闲 64.33% 和 61.99%。在同一 AMD64 QEMU 5.15 内核与固定 Bubblewrap 0.13.1 下，以非 root 在主目录直属 0700 根运行。客户机 `MemTotal` 实测 `1745904 kB`，页长为 4096 字节，默认 tmpfs 上限按可用物理页计算为 `872952 kB`。小文件对照到达预设执行标记，旧 892.82 MiB ELF 明确在只读数据复制时返回 `No space left on device`。这复现了旧 ELF 在该客户机的容量限制。 [对照回执](harn-amd64-tmpfs-control.json)

同源 572.21 MiB 诊断 ELF 在客户机复核 SHA-256 后运行原单项 Worker。观察到真实 Harn 进程存在两层 PID 命名空间，`NoNewPrivs=1`、`Seccomp=2`、`Seccomp_filters=2`。单项 0 通过，120.90 秒触发探针内部超时并退出 101，未触发外层超时。闭集结果为 `probe_deadline_elapsed`，进度日志没有细分到具体 ACP 阶段，认证 Chat 请求数无记录。六个观测进程身份全部退出，私有 relay 最终为 0。北京时间 12:26:36 已交回 QEMU，宿主压力仍正常。前两次回执保留原样。未运行 Cargo 或正式网关，诊断副本未登记为生产制品。 [Worker 与清理回执](harn-amd64-tmpfs-control.json)

## Harn Worker 分阶段定位入口

同一个 `harn_v6_native_readonly_worker` 探针在 stderr 输出 `harn_worker` 行，包含单调毫秒、固定事件名和固定请求标签。启动日志覆盖 ELF 核验、relay 就绪、Worker 启动及原生隔离确认。`AcpSending`、`AcpSent` 与 `AcpReply` 分别记录发送前、完成写入和收到相关回复，`Initialize` 与后续每条请求具有不同标签。`RelayConnected` 表示合成 Chat 监听端接受了由私有 relay 发起的 TCP 连接，`RelayRequestValidated` 需要路由、认证和请求体校验通过，`RelayReplyWritten` 表示写入了合成 HTTP 回复。日志保留批准读取的回调和回传、取消通知，以及 Worker 回收、relay 停止和清理验证。标记只包含固定标签与用时。

默认探针预算为 120 秒。宿主可以显式设置 `SHIJU_HARN_TEST_TIMEOUT_SECS`，接受 120 至 300 的整秒值。协议超时先记录 `ProbeDeadlineElapsed`，随后最多用 5 秒回收自己的 Worker 和 relay，结果仍失败。仅当全套原始协议、隔离、认证、读取、取消和清理断言在所选预算内通过时才记录 `Completed`。如清理证据未闭合，会记录 `CleanupUnverified`。旧 ELF 的 `ENOSPC` 已通过独立复制对照复现，剥离副本的旧 120 秒超时具体停在哪一条请求仍未知。Rust 格式、两段 shell 命令语法及 10 个独立预算解析边界已通过。新增集成探针未编译或实跑。

下次获配编译时段，按现有槽位入口只重编该探针，独立记录新探针 SHA-256。获配慢 VM 独占时段后，在用户直属私有目录验证新探针与所选 ELF 的固定摘要。下面以明确选用 240 秒为例，外层 255 秒留给失败清理和退出。保留 stderr、实际退出码和原生进程清理回执。

```bash
set -euo pipefail
python3 scripts/cargo_slot.py cargo test --locked -j 1 -p acp-host-io --test harn_linux_worker --no-run
```

```bash
set -euo pipefail
umask 077
test "$(realpath "${HARN_PROBE_TMPDIR:?}")" = "$HARN_PROBE_TMPDIR"
test "$(stat -c '%u %a' "$HARN_PROBE_TMPDIR")" = "$(id -u) 700"
printf '%s  %s\n' "${HARN_V6_ENGINE_SHA256:?}" "${HARN_V6_ENGINE:?}" \
  "${HARN_WORKER_TEST_SHA256:?}" "${HARN_WORKER_TEST_BIN:?}" | sha256sum -c
TMPDIR="$HARN_PROBE_TMPDIR" SHIJU_HARN_TEST_ELF="$HARN_V6_ENGINE" \
SHIJU_HARN_TEST_SHA256="$HARN_V6_ENGINE_SHA256" \
SHIJU_HARN_TEST_TIMEOUT_SECS=240 timeout -k 8s 255s "$HARN_WORKER_TEST_BIN" \
  --ignored --exact harn_v6_native_readonly_worker --nocapture 2>&1 | tee "${HARN_PROBE_LOG:?}"
```

## 2026-12-04 ARM64 新配方独立复现

在 ARM64 Linux `5.15.0-204-generic`、glibc 2.35、固定 Rust 1.99.1 下，从同一已核对归档和锁文件分别制备两份源码，各自使用全新的私有 Cargo home、编译目录和随机构建根。物理槽 1 以 `nice 10`、空闲 IO 优先级执行 `--locked -j 1`。两个正式候选构建退出 0，Cargo 分别报告 9m35s 和 9m43s。37 次构建期间宿主采样均为正常内存压力，最低 CPU 空闲为 46.27%。北京时间 14:10:30 已独立确认槽锁消失，Cargo、rustc 与链接相关进程为零并交回。 [构建和槽位回执](harn-arm64-remapped-repro.json)

两组七文件摘要与解析后的库闭包完全一致，引擎也经 `cmp` 逐字节确认。Harn `0.10.201` 原生运行通过，AArch64 ELF64 PIE 大小为 570082752 字节，SHA-256 为 `561caae0592804681ffaddc3d0c6f98f09af7cccd3670c805a8b22c87d1046d2`。解释器 `/lib/ld-linux-aarch64.so.1`，最高要求 GLIBC 2.34，保留 GNU RELRO 与不可执行栈。两份都没有 RPATH、RUNPATH 或残留调试节，构建根路径审计通过。已记录四个实际加载库的摘要和两份制品的文件权限及链接数。原始制品和证据保存在客体 `$HOME/.harn-arm64-repro-20261204.BqbxXEFd`。 [ELF 与闭包回执](harn-arm64-remapped-repro.json)

槽位退出后复用既有 ARM64 Worker 探针对新 ELF 验收。唯一命中用例在 8.60 秒通过并退出 0，实际检查原生 PID 命名空间、双 seccomp、两轮流式与 5 次认证合成 Chat、原读取调用 ID、MCP 和加载拒绝、取消。进程和私有 relay 清理通过，复核前后匹配进程和 socket 基线。分阶段新版探针未在该轮另行构建。未启动 Rosetta 或 QEMU，也未运行正式网关和供应商账号。两份制品只形成 ARM64 独立摘要与 Worker 证据，正式宿主安装和只读模型审批仍待验收。 [Worker 结果](harn-arm64-remapped-repro.json)

## ARM64 隔离网关正向准备

实验输入绑定任务 2 已独立复量的 ARM64 引擎 `561caae0…`、双许可、构建收据以及 1/1 原生 Worker 回执。`prepare` 核对固定提交的锁文件及 Harn 安装、驱动、客户端和 Worker 源文件，只在独立、无 `.git` 的归档源码树填入 ARM64 实验表。已在宿主私有目录 `~/worker/acceptance/harn-arm64-gateway-exp-20261204.X3z3aOKf` 完成整棵快照和独立 `reference` 运行器制备，私有清单 SHA-256 为 `f82eb2ead7138f904ce3e7930626d6f75001f3d5ddce09e92dad5ee3784828b2`。`reference` 保留闭门清单供复核，仓库生产清单字节一致。 [固定的实验输入](harn-arm64-gateway-experiment.json)

运行器核对指定网关 ELF 的独立 SHA 与内嵌实验清单后才启动私有 loopback 网关。安装通过正式 HTTP 路由，验证空态、缺候选、篡改许可、符号链接与硬链接拒绝，恢复候选后验证原目录 inode 原子发布、七个成员摘要、默认发现和幂等。绑定阶段通过公开接口创建并选择合成 Chat 连接，确认持久模型选择和会话绑定。首轮验证实际批准读取及原 `tool_call_id`，续轮在认证上游核对首轮历史和流式回复。观察真实 Harn 进程、挂载的引擎和 relay、独立命名空间及双 seccomp。取消与活动连接撤权均在有效合成请求到达后触发，撤权阶段检查原流失败和后续请求的上游零新增。记录网关、已观测进程及 relay 的退出。全套仍待运行。本轮定向 Python 18 项通过，未调用 Cargo、QEMU 或正式网关。

获配 ARM64 独占资源后，将本机私有产物中的 `source` 和 `reference` 目录一并传入客体的私有根，将其绝对路径设为 `HARN_EXPERIMENT_ROOT`。复用 `$HOME/.harn-arm64-repro-20261204.BqbxXEFd/run-one/bundle`。用调度给出的物理槽根和槽号在客体构建单一 `shiju`，复制后确认构建进程退出并交回槽，再运行实验。

```bash
set -euo pipefail
umask 077
experiment="${HARN_EXPERIMENT_ROOT:?}"
source="$experiment/source"
test "$(sha256sum "$source/patches/acp-model-source/harn/linux.json" | cut -d ' ' -f 1)" = \
  f82eb2ead7138f904ce3e7930626d6f75001f3d5ddce09e92dad5ee3784828b2
python3 -I - "$source" "${SHARED_SLOT_ROOT:?}" "${SHARED_SLOT:?}" "$experiment/shiju-review" <<'PY'
import sys
from pathlib import Path
source, root, slot, output = sys.argv[1:]
sys.path.insert(0, str(Path(source) / "scripts"))
from cargo_slot import run
sys.exit(run(["sh", "-ec", 'cd "$1"; cargo build --locked -j 1 -p vw-cli --bin shiju; install -m 700 "$CARGO_TARGET_DIR/debug/shiju" "$2"',
              "sh", source, output], root=Path(root), number=int(slot)))
PY
sha256sum "$experiment/shiju-review" > "$experiment/gateway.sha256"
```

```bash
set -euo pipefail
experiment="${HARN_EXPERIMENT_ROOT:?}"
timeout -k 15s 1500s python3 -B "$experiment/reference/scripts/verify_harn_linux_reviewed_gateway.py" run \
  --gateway-bin "$experiment/shiju-review" --gateway-sha256 "$(cut -d ' ' -f 1 "$experiment/gateway.sha256")" \
  --candidate "$HOME/.harn-arm64-repro-20261204.BqbxXEFd/run-one/bundle" \
  --output "$experiment/harn-arm64-experiment-result.json"
```

AMD64 沿 `harn-v6-remapped-2` 固定归档在获配的 Rosetta 构建时段独立构建两份，逐文件核对摘要、ELF、闭包和权限，再用 AMD64 分阶段 Worker 在独占完整 x86_64 内核验收。ARM64 实验表只覆盖本架构，AMD64 的剥离诊断副本和旧内核超时继续作为对照。两架构的正式安装、只读模型签核与生产门控独立排队。

## 2026-12-04 ARM64 隔离网关实跑

复量共享实验快照 `3e464a0712eb648eebc1bec6311dc47d9a8515fb` 的 ARM64 `shiju` ELF 和三份内嵌实验清单，核对七个独立受审候选文件。闭门对照使用 `931f85e1b34be302242c87b7064b14f00ea0c04d` 的既有 ARM64 网关，核实内嵌正式闭门清单。各次均使用不同的私有 HOME、配置与回环端口。闭门对照通过 9/9，覆盖七次公开请求，其中安装、两种选模共三次按预期 HTTP 400。 [网关与清单摘要](harn-arm64-gateway-experiment-result.json)

实验公开安装通过 16/16。缺候选、许可篡改、符号链接和硬链接被拒。恢复候选后，同一目录 inode 原子发布，七个成员摘要、默认发现、已安装读回与重复安装 inode 一致。首次绑定由于夹具 POST 会话时设置标题，返回 HTTP 400 `changing a session model requires a new session`。夹具改为空草稿；轻量运行器副本补齐 `crates/libs/agent-config/src/store/schema.sql` 后，同一实验二进制的绑定选模通过 2/2，选模 PUT 和读回成功。定向 Python 19/19。 [四次尝试原始摘要](harn-arm64-gateway-experiment-result.json)

修正夹具后的两次运行均停在首轮。末次 `/chat/stream` SSE 返回一次 `chat.error`，内容为 `acp: acp initialize failed: harn on Linux requires a current full access grant for native tools`。合成端点只收到一次非 Chat HTTP，请求中 Chat POST 为 0，完成对话轮数为 0。末次通过 33/34 个运行器断言，排除 91 次等待轮询。未通过的断言来自退场阶段要求曾观测到 Worker 与 relay，实际没有相应身份可核。客体独立进程与目录扫描确认实验网关、任务暂存目录均已清空。实际 Worker 的工具 ID、续轮、取消和活动撤权仍待正式路径验收。 [首错与清理证据](harn-arm64-gateway-experiment-result.json)

固定源码的 `llm-runtime/src/acp/request.rs` 在绑定桌面权限后调用 `AcpClient::ensure_desktop_native_access`，Harn 没有接入该入口的受限分派。`acp-agent-registry` 将 Harn 标记为 Linux native-only，通用 `acp-client` 入口要求全权，`launch_args` 也有通用检查。接续应在请求入口先验证宿主绑定、`ApproveReads`、固定受审制品与 relay，再显式分派到专用 Worker。普通原生启动继续要求全权，写入、MCP 与恢复保留各自门槛。生产四张审查表仍为空。AMD64 继续等待新配方独立双构建及完整内核 Worker 的分阶段复验。

复验使用上节 `run` 命令，`reference` 必须保留闭门清单与固定实验输入、当前运行器，以及系统配置夹具读取的 SQL schema。`--gateway-bin` 和 `--gateway-sha256` 使用获配的新实验制品及其独立摘要。当前网关可复现首错，新网关才可验收正式只读 Worker。原始 JSON、日志及摘要保存在 `~/worker/acceptance/harn-arm64-live-gateway-20261204.d0il4xIA`。本次未运行 Cargo、QEMU 或付费请求。

## ARM64 只读首轮复验准备

`a545026427066313d60ce8ddc3a5d9601c2621c6` 覆盖固定实跑的首错。空草稿经公开选模路由持久绑定模型后，正式 `/chat/stream` 在宿主工作区内把 `session_model`、`ApproveReads`、无全权、无技能、无 MCP 的 Harn 请求交给受限分派。创建客户端前按当前租户、项目、会话、供应商和模型核对活动 relay 租约与启动引用。模型连接按当前目录和连接修订复核，要求可调用工具的 Chat 模型。注册器检查受审安装项、原生引擎、许可和构建收据；专用 Worker 启动前再次验真，挂载只读空工作区及私有模型 socket，宿主读取必须拥有同一活动 prompt。客户端持有独立 Worker 租约并等待回收。 [原始首错回执](harn-arm64-gateway-experiment-result.json)

该提交后的路径会在生成 Harn 专用输运后加通用 `VW_ACP_CONNECTION_RELAY`，还会为未选择技能的会话加 `SHIJU_HARN_SKILL_ROOT`。转入客户端时，这两个字段与专用 Worker 仅接受 `VW_ACP_LAUNCH_REFERENCE` 的合同冲突。`c3d45446efd5dfddebe61fe13d46d13ed9a9a9b5` 在专用输运已存在时保留其原配置和私有环境，拒绝技能视图。通用启动和写入、MCP、恢复入口继续使用各自的权限检查。

复验源码和只读参考已在宿主 `~/worker/acceptance/harn-arm64-gateway-readonly-followup-20261204.cgKLOfIa` 制备。复用原 ARM64 七文件包及完全相同的 Harn 实验清单 `f82eb2ea…`，新参考从修复提交固定 20 个输入路径。`source` 只覆盖 Harn 实验清单，`reference` 和生产清单仍关闭。获配 ARM64 编译槽后，按上节的固定 `--locked -j 1 -p vw-cli --bin shiju` 槽位入口编译该 `source` 树，复制并独立复量 ARM64 ELF、实验清单和 SHA-256 后交回槽。首次只执行下列正向检查。

```bash
set -euo pipefail
umask 077
experiment="${HARN_EXPERIMENT_ROOT:?}"
timeout -k 15s 600s python3 -B "$experiment/reference/scripts/verify_harn_linux_reviewed_gateway.py" run \
  --gateway-bin "${HARN_EXPERIMENT_GATEWAY:?}" --gateway-sha256 "${HARN_EXPERIMENT_GATEWAY_SHA256:?}" \
  --candidate "$HOME/.harn-arm64-repro-20261204.BqbxXEFd/run-one/bundle" \
  --first-turn-only --output "$experiment/harn-arm64-readonly-first-turn.json"
```

正向通过要求同一空草稿和公开选模、实际 Worker 及 relay、首轮两次认证 Chat、原读取调用 ID、一次 `chat.done`、无 `chat.error`，并清理进程、relay 与暂存。首轮通过回执的 `first_turn_only` 和 `first_turn_passed` 为 `true`，`experimental_passed` 与 `production_approved` 为 `false`。再去掉 `--first-turn-only` 并使用新回执路径补两轮、取消和撤权。当前只做源码、Python 语法、Rust 解析和快照检查，新增定向用例、Cargo、VM 与 QEMU 均未运行。 [固定复验输入](harn-arm64-gateway-experiment.json)

## AMD64 双复现与完整内核验收接续

本轮离线读取到 `acp-rosetta-jammy` 为 `Stopped`，宿主数据卷约余 124 GiB，Rosetta 100 GiB 磁盘文件当前分配约 53 GiB，QEMU overlay 约 34 GiB。实际客体可用空间以获配时的 `df` 为准。配方沿 ARM64 已复现的 `dfa37fd67dc01813384c46c40a9bcdae6e227412`。宿主现存 `/tmp/shiju-harn-arm64-repro.qYhahvjH/recipe.tar` 实测 `e06ba49efd2e8cc673326159bc0433e83346e02f142e5f7c84cd9dce54df9041`，与 ARM64 回执一致。源码归档可取旧 Rosetta Harn 缓存或 ARM64 已核验副本，均须通过 `26aca7b48967035e57924268ba86fce9b0adc8b687d006346deb755d662f7d2f`。 [原配方回执](harn-arm64-remapped-repro.json)

### 获配 Rosetta 槽位后

从 `/tmp/shiju-acp-lima-rosetta-amd64/ssh-builder` 进入已有联网容器 `sudo -n nerdctl exec -it --user 10001:10001 shiju-aionrs-amd64-build-9ff bash`。在容器中的新建 0700 `HARN_ROOT` 放置 `recipe.tar`、固定 `source.tar.gz`，以及 `git show dfa37fd67d:scripts/cargo_slot.py` 导出的槽脚本。`HARN_SLOT_ROOT` 指向调度确认的共享物理锁根，槽号为 1。旧 Harn 回执用 `/work`，后续合批回执用 `/work/fixed/5e23f61fe10686bf096ab77f26e8947ee114891f/shiju`。只使用当次调度确认的根。两次独立构建可共用固定归档、Rust/Cargo 1.99.1 与系统工具；构建器自己从归档解出独立源码，创建全新 `HOME`、Cargo home、target 和临时目录，并固定路径映射与去调试配方。旧源码树、Cargo 配置、registry 缓存、`.rlib`、incremental 和旧 ELF 均不传入两次构建。工作区的离线依赖和已编译依赖仅用于随后单独的探针编译。 [既有 AMD64 回执](harn-amd64-fixed-v6.json) · [Rosetta 工具链摘要](aionrs-amd64-preflight.json)

按峰值新增 **12–18 GiB** 为两次串行构建及薄探针排期，建议容器工作卷预留 20 GiB，QEMU 用户目录预留约 2 GiB。估算参考旧工作区槽约 4.5 GiB、诊断 ELF 572.21 MiB、历史探针约 19 MiB，并为单次 Rust/C 依赖、链接临时文件和首份保留包留余量。此数为排期估计，首次新构建须采样 `df -B1` 与 `/proc/meminfo` 后校正。旧同架构构建 35m23s、旧探针 3m55s，可暂按 80–90 分钟串行时段计划，实际首轮结束后再估第二轮。取得槽后先记录宿主资源与同一客体内 `$HARN_ROOT`、`$HARN_SLOT_ROOT` 两处剩余空间和下列固定输入。

```bash
set -euo pipefail
umask 077
cd "${HARN_ROOT:?}"
test "$(uname -m):$(getconf GNU_LIBC_VERSION)" = 'x86_64:glibc 2.35'
test "$(id -u)" = 10001
account=$(getent passwd "$(id -u)" | cut -d: -f6)
tool="$account/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu/bin"
printf '%s  %s\n' \
  e06ba49efd2e8cc673326159bc0433e83346e02f142e5f7c84cd9dce54df9041 recipe.tar \
  26aca7b48967035e57924268ba86fce9b0adc8b687d006346deb755d662f7d2f source.tar.gz \
  5dc3c1cf720d2414a086c0d2b06ec152d3381c94da14bc1cc9bbd0cd3801f92f cargo_slot.py \
  a670e02cfa39ac2e53f77a2d911ca1fc9e2c479b0603ec956625be1daf24e3af "$tool/cargo" \
  b53b780f77f952062f8ca8a3b70aef2390b1e45ad91939be94afdc9543026853 "$tool/rustc" | sha256sum -c
{ "$tool/rustc" -vV; sha256sum /usr/bin/{cc,c++,ar,ld,readelf,patch}; df -B1 . "$HARN_SLOT_ROOT"; } > inputs.txt
mkdir recipe first second
tar -xf recipe.tar -C recipe
entry="$PWD/recipe/patches/acp-model-source/harn"
slot() {
  env -u CARGO_TARGET_DIR -u CARGO_BUILD_BUILD_DIR -u SHIJU_CARGO_SLOT_TOKEN PYTHONPATH="$HARN_ROOT" \
    python3 -B -c 'from cargo_slot import run; from pathlib import Path; import sys; sys.exit(run(sys.argv[2:], root=Path(sys.argv[1]), number=1))' \
    "$HARN_SLOT_ROOT" "$@"
}
for run in first second; do
  mkdir "$run/review"
  python3 -B "$entry/build_linux.py" "$PWD/$run/prepared" --source-archive "$PWD/source.tar.gz" --prepare-only \
    > "$run/review/prepare.log" 2>&1
  sha256sum "$run/prepared/prepare-receipt.json" > "$run/review/prepare.sha256"
  date -u +%FT%TZ > "$run/review/build.started"
  status=0
  slot nice -n 10 ionice -c 3 python3 -B "$entry/build_linux.py" "$PWD/$run/bundle" --source-archive "$PWD/source.tar.gz" \
    > "$run/review/build.log" 2>&1 || status=$?
  date -u +%FT%TZ > "$run/review/build.finished"
  printf '%s\n' "$status" > "$run/review/build.exit"
  test "$status" -eq 0
  engine="$run/bundle/harn-native"
  "$engine" --version > "$run/review/version.txt"
  grep -Fx 'harn 0.10.201' "$run/review/version.txt"
  readelf -WhlSdV "$engine" > "$run/review/elf.txt"
  ldd "$engine" > "$run/review/ldd.txt"
  if grep -F 'not found' "$run/review/ldd.txt"; then exit 1; fi
  awk '$3 ~ /^\// {print $3} $1 ~ /^\// {print $1}' "$run/review/ldd.txt" | sort -u | xargs -r sha256sum \
    > "$run/review/closure.sha256"
  stat -c '%a %u %h %s %n' "$run/bundle" "$run/bundle/"* > "$run/review/files.txt"
done
cmp first/bundle/harn-native second/bundle/harn-native
cmp first/review/closure.sha256 second/review/closure.sha256
python3 -B "$entry/review_linux_candidates.py" --first "$PWD/first/bundle" --second "$PWD/second/bundle" > reviewed-pins.json
```

任一次构建或验真失败即保留首错、状态和空间样本，再决定是否进入下一份。复核两份 `elf.txt` 的 AMD64 ELF64 PIE、解释器、GLIBC 上限、固定动态库、GNU RELRO、不可执行栈、无 RPATH/RUNPATH 和调试节。对比脚本逐个检查七成员、权限、链接数、收据和摘要，构建器验证无私有随机构建路径。七文件和闭包一致后，复用同一物理时段编译一次探针。`HARN_PROBE_TREE` 指向固定 `c3d45446e` 的闭门 ShiJu 快照，探针源码 SHA 为 `e8f902d070f81edffde3db4b27fd112405106a2a507276c8ac73c5fd1a18cd8e`，与 `dfa37fd67d` 一致。沿历史工作区缓存 `/work/cargo-offline` 和 `/work/toolchain/bin`，记录实际 Rust 版本。保留 Cargo JSON 产物记录，从本次 `compiler-artifact` 的 `executable` 取文件，避免用目录 glob 误取旧探针。

```bash
export CARGO_HOME=/work/cargo-offline
export PATH="/work/toolchain/bin:$PATH"
rustc -vV > probe-rustc.txt
probe_status=0
slot sh -ec 'cd "$1"; exec cargo test --offline --locked -j 1 -p acp-host-io --test harn_linux_worker --no-run --message-format=json' \
  sh "${HARN_PROBE_TREE:?}" > probe-cargo.jsonl 2> probe-build.stderr || probe_status=$?
printf '%s\n' "$probe_status" > probe-build.exit
test "$probe_status" -eq 0
probe=$(python3 -c 'import json,sys; rows=map(json.loads,sys.stdin); hits={r["executable"] for r in rows if r.get("reason")=="compiler-artifact" and r["target"]["name"]=="harn_linux_worker" and r.get("executable")}; assert len(hits)==1; print(hits.pop())' < probe-cargo.jsonl)
install -m 0700 "$probe" harn-linux-worker
sha256sum first/bundle/harn-native harn-linux-worker > qemu-inputs.sha256
test ! -e "$HARN_SLOT_ROOT/target/rust-slot-locks/slot-1.lock"
```

独立确认本任务的 Cargo、rustc、C/C++ 链接进程退出并交回槽。保留两份 bundle、两组审查文件与新探针。两次候选的编译过程互不读写对方的输出。旧 Rosetta 892.82 MiB ELF 含随机私有路径，旧配方也未消除调试节。旧 QEMU 的 `MemTotal=1745904 kB` 和 4096 字节页给出约 852.49 MiB 的默认 tmpfs 上限，旧 ELF 实际整份复制并报 `ENOSPC`。离线剥离副本能越过复制并启动原生进程，但沿用旧编译输入，缺少新配方双份审查且 120.90 秒内未完成协议。两份旧字节都保留原始对照身份。 [旧 ELF 与剥离对照](harn-amd64-tmpfs-control.json)

### 另获完整 x86_64 QEMU 后

宿主连续两次确认内存压力正常并取得 QEMU 独占。沿 `/tmp/shiju-acp-amd64.U9nv63u8/ssh-amd64`，将新双复现选定 ELF、新探针及摘要放入普通用户主目录直属 0700 `HARN_QEMU_ROOT`，保持摘要中的 `first/bundle/harn-native` 和 `harn-linux-worker` 路径。保留客体版本、内存、页长、磁盘、摘要与权限。复核固定 `/opt/shiju/libexec/bubblewrap-0.13.1/bwrap` 并记下实际运行的 `/proc/<pid>/exe`。仅运行一个精确筛选的用例，保留测试和日志管道各自的退出码。

```bash
set -euo pipefail
umask 077
cd "${HARN_QEMU_ROOT:?}"
test "$(id -u)" -ne 0
test "$(stat -c '%u %a' "$PWD")" = "$(id -u) 700"
test "$(uname -m)" = x86_64
bwrap=/opt/shiju/libexec/bubblewrap-0.13.1/bwrap
test "$(stat -c '%u %a' "$bwrap")" = '0 755'
test "$("$bwrap" --version)" = 'bubblewrap 0.13.1'
engine="$PWD/first/bundle/harn-native"
for binary in "$engine" "$PWD/harn-linux-worker"; do
  test "$(realpath "$binary")" = "$binary"
  test "$(stat -c '%u %a %h' "$binary")" = "$(id -u) 700 1"
done
{ uname -mr; getconf GNU_LIBC_VERSION; getconf PAGE_SIZE; awk '/^(MemTotal|MemAvailable|SwapFree):/' /proc/meminfo; df -B1 .; stat -c '%u %a %h %s %n' "$engine" harn-linux-worker; } > guest-preflight.txt
sha256sum -c qemu-inputs.sha256 | tee input-verify.log
ldd "$engine" > guest-ldd.txt
tmp=$(mktemp -d "$PWD/tmp.XXXXXXXX")
set +e
TMPDIR="$tmp" SHIJU_HARN_TEST_ELF="$engine" \
  SHIJU_HARN_TEST_SHA256="$(awk '$2 == "first/bundle/harn-native" {print $1}' qemu-inputs.sha256)" \
  SHIJU_HARN_TEST_TIMEOUT_SECS=240 timeout -k 8s 255s ./harn-linux-worker \
    --ignored --exact harn_v6_native_readonly_worker --nocapture 2>&1 | tee worker.log
codes=("${PIPESTATUS[@]}")
set -e
printf 'probe=%s log=%s\n' "${codes[@]}" > worker.exit
test "${codes[0]}" -eq 0
test "${codes[1]}" -eq 0
```

| 阶段 | 独立证据 |
| --- | --- |
| 预检与复制 | 新 ELF 字节、页对齐大小和当前 tmpfs 容量。只有新 ELF 在启动前失联时，才借用现有 `/payload` 到 `/.shiju-stage-complete` 的小文件和新 ELF 纯复制对照，保留 stderr 和退出码。 |
| 启动与隔离 | `ArtifactVerified`、`WorkerSpawned`、`NativeSandboxVerified`。用探针进程树记录 PID 与启动时钟、实际 bwrap 和原生 ELF、`NSpid`、`NoNewPrivs=1`、`Seccomp=2`、`Seccomp_filters=2` 及私有 relay inode。 |
| ACP 与模型 | 对齐每条 `AcpSending`、`AcpSent`、`AcpReply`，从 `Initialize` 到选模和两轮。逐条核对 `RelayConnected` 与五条 `RelayRequestValidated`，保留原读取 `call_harn_native_fixture_read` 的回传、`RelayReplyWritten`、流结果及取消，避免把连通或 socket 存在记作认证请求。 |
| 退场 | 单项命中量、实际退出码、首错和最后一个事件。通过须有 `CleanupVerified` 和 `Completed`，独立复核所有已观察 PID/启动时钟及私有 relay 与暂存目录清除。超时保留原阶段并回收，不计通过。完成即交还 QEMU。 |

本轮离线核对配方归档、回执和本机路径，未运行 Rosetta、Cargo 或 QEMU。AMD64 Worker 回执只证明内核和只读输运，后续正式网关冷装和模型审查另取回执。

## ARM64 修复版实验网关首轮实跑

复量固定快照 `206f3f2a12f90db3d38f1dd8cf34e43372da7743` 的 AArch64 网关 `0db852c5cbfd71decf76be3fb5e5508a9220df46bda3461c29fe5ee65dcf515f`、三份内嵌审批、Harn 七文件候选和闭门参考。三次 `--first-turn-only` 均使用独立 HOME、配置、回环网关与临时目录，退出码均为 1。第一轮保留原运行器输出，第二轮补 SSE，第三轮增加进程和 relay 的独立观测。末次通过 33/34 个运行器断言，排除 364 次等待轮询，其中冷安装及负向 16/16、空草稿持久选模 2/2，合计记录 22 次公开请求。缺候选、许可篡改、符号链接和硬链接均被拒。 [本轮回执](harn-arm64-gateway-readonly-runtime.json)

旧全权首错之后的入口已实测进入原生 Worker。独立观测到两层 PID 命名空间、`NoNewPrivs=1`、`Seccomp=2`、`Seccomp_filters=2` 和私有 relay inode。首轮 `/chat/stream` 收到一次 `chat.error`，内容为 `acp: acp prompt failed: error: Thrown: Harn agent did not complete: provider_error`，原生错误结构标记 `harn.acp.prompt_error.v1 / generic_throw`。合成端仅收到一次非 Chat HTTP，认证 Chat POST 为 0，完成轮数为 0。实际失败点位于原生提示进入执行后、合成上游 Chat 之前；私有 relay 的具体 HTTP 结果未观测。 [原全权首错对照](harn-arm64-gateway-experiment-result.json) · [本轮 SSE 与内核观测](harn-arm64-gateway-readonly-runtime.json)

运行器只在认证 Chat 到达后记录 Worker 身份，因而其 Worker 清理断言未满足。独立采样得到的三条进程身份和一个 relay 在退场后均消失，三次临时目录为空，任务网关进程为零。原读取 ID、两轮、在途取消和活动撤权仍待首轮通过后的完整实验。下一轮先记录 Harn 私有 relay 的方法和状态或闭集拒绝原因，核对模型身份、凭据和上游路由边界，只在有真实认证 POST 后继续正向测试。原始脱敏回执及 SHA 保存在 `~/worker/acceptance/harn-arm64-readonly-runtime-20261204.zBxJBOdT`。本轮未运行 Cargo、Rosetta、QEMU 或付费请求，生产清单继续关闭。 [清理与首错回执](harn-arm64-gateway-readonly-runtime.json)

## ARM64 私有 relay 422 与首轮通过

沿用网关 `0db852c5…` 和 Harn ELF `561caae0…`。在仅开回环的独立命名空间先用 `GET /v1/models` 的固定 204 响应校准观测，再以原非 root 账号运行验收。观测只输出 TCP 连接标记、固定方法、路径类别和状态。基线显示 Worker 经 Unix socket 转发到网关私有 TCP relay，实际 `POST /v1/chat/completions` 返回 422，合成端只有 `GET /v1/models` 200。独立 1/1 Worker 夹具直接把同一路径转给合成监听器，校验认证、模型和请求语义，中间没有正式网关的 Chat 路由和输出上限校验。 [闭集观测](harn-arm64-relay-422.json) · [独立 Worker 回执](harn-arm64-remapped-repro.json)

正式 relay 先验证请求绑定，再校验已绑定租户、项目与当前模型和连接修订，随后解析凭据并复核模型。对照实验只把合成模型声明的输出上限从 1024 改为 16384。两次实际认证 Chat 均携带高于 1024、处于 16384 内的显式正预算。私有 relay 与合成上游分别收到两次 POST 并返回 200。首轮结束，原 `call_harn_gateway_fixture_read` 关联、双 seccomp Worker 观察和清理均通过。该单变量结果与 `model_protocol::chat::prepare` 对已授权输出预算的执行一致。修正夹具复用现有 `harn.MODEL_OUTPUT_LIMIT`，Harn 宿主驱动在自己的私有 `providers.toml` 为已绑定模型配置输出预算，上限取实际有限声明和本版 Harn 默认的较小值。共享链路的凭据与限额检查保留。新 Rust 接线通过静态解析，尚无 1024 实机回执。 [单变量对照结果](harn-arm64-relay-422.json)

两个独立完整实验均完成首轮和两次认证 POST。续轮启动第二个隔离 Worker 后尝试原生 `session/resume` 与 `session/load`，均返回 `Harn candidate restore awaits session isolation review`。记录 44/44 个已执行运行器断言，流程在断言之前因续轮 SSE 提前结束而退出 1。取消和活动撤权未执行。独立扫描六条进程身份与私有 relay 均已回收，四次私有暂存为空。下轮先用更新后的网关与 1024 合成限额验证 Harn 私有配置，再对受限同一会话历史处理取证。Python 定向 20/20，未运行 Cargo、Rosetta 或 QEMU，生产审批未开启。 [完整实验首错与回收](harn-arm64-relay-422.json)

## ARM64 同一网关会话可信文本续轮

正式路径为 `/chat/stream` → `gateway-session::stream::start_chat_producer` → `llm-runtime::acp::request::do_stream_request_acp`。固定回执的两个 Worker 具有不同 PID 与启动时钟。首轮使用请求独占缓存与私有 relay，完成后关闭。续轮启动独立 Worker，但通用记录查找按租户、项目、目录和模型作用域命中上轮原生记录。客户端仅在当前 actor 拥有同一原生 ID 时才直接用它；旧 ID 在新 Worker 上先触发 `session/resume`，再触发 `session/load`，两者被 v6 Worker 控制层拒绝。 [实跑首错](harn-arm64-relay-422.json)

Harn 的普通 Linux `session_model` 续轮复用现有 AionRS 网关持久历史入口。网关在追加当前轮前读取租户、项目、目录与原网关会话相符的记录。公开请求只提供最后一条当前用户消息，伪造的客户端历史不会覆盖网关历史。已通过只读宿主和专属 Worker 检查的请求创建新原生会话，发送可信历史文本并继续使用原网关会话、当前模型与单请求绑定。旧记录只更新关闭状态并清空历史 PID。已结束的工具调用按原 ID 放入历史文本，当前工具调用仍需活动提示和当前授权。恢复、显式分叉或 workbench 原生记录不使用这条普通续轮分派，只读、MCP 和凭据规则维持现有门控。

新版固定实验网关就绪后，同一公开空草稿先验收 1024 声明上限首轮和原读取 ID，再从独立新根运行完整入口。续轮使用同一网关 ID，夹具要求历史中的原助手回复出现在文本回放段中，同时拒绝客户端伪造历史或旧工具协议帧到达上游。核对新 Worker 与新私有绑定，以及当前取消、连接活动撤权后零新增上游请求和完整清理。Rust 回归覆盖只读 Worker 选择、网关历史范围和历史 PID 不被信号触达。当前 Python 定向 20/20，Rust 仅静态解析，闭门网关和隔离实验清单仍按各自证据登记。

## ARM64 续轮实验快照与 siGit v7 合批

合批使用固定源码归档。Harn 的 `prepare` 检查源码摘要与闭门清单，再写入含完整 `experimental_snapshot_revision` 的实验清单。正式路径的实验运行器校验脚本及其本地依赖、七文件候选、独立登记的网关 SHA-256 和内嵌清单字节。旧网关内嵌清单缺少本次源码标记。历史 Worker 回执继续证明原七文件的原生隔离，生产清单保持闭门。 [实验输入](harn-arm64-gateway-experiment.json) [原生 Worker 回执](harn-arm64-remapped-repro.json)

源码 `129c3c7fc65d2bd733a8196aa779d7724324b84b` 已固定 46 个路径，分别替换旧驱动与旧验收脚本均拒绝写入实验清单。两次七文件比对和 Worker 日志摘要与原回执一致。Harn 实验清单 SHA-256 为 `d6a9be79bf021607bebe24a6462c7112497c1d523b2ae64e9f80f59109976925`，与 siGit v7 合批的制备对照通过，siGit v7 清单 SHA-256 为 `b1c04f4ece2eea7b87ac32a165e5985fbfeb2f3e2d541f5502e5241702377c00`。Python 定向 7/7，本轮网关构建与实跑均为 0。

在同一份私有闭门归档依次应用两份实验审批。`HARN_REFERENCE` 指向含新实验输入的独立闭门参考树，`HARN_SOURCE` 指向待编译归档。已经应用 Harn 实验清单的 `source` 直接从第二条命令接续。合批只加 siGit v7，保持 siGit v6 两表关闭，以便默认安装命中 v7。使用分配的物理槽按前文入口构建一个 ARM64 `shiju`，记录 ELF 与两份内嵌实验清单摘要，并将独立回读的二进制 SHA-256 交两个运行器。

```bash
python3 -B "$HARN_REFERENCE/scripts/verify_harn_linux_reviewed_gateway.py" prepare "$HARN_SOURCE"
python3 -B "$HARN_REFERENCE/scripts/verify_sigit_linux_reviewed_gateway.py" prepare "$HARN_SOURCE"
```

在 ARM64 客体用两份独立私有运行根。首轮显式声明 1024，要求真实认证 Chat、原读取 ID 与退场清理。完整验收保留此前默认 16384，另行检查可信文本续轮、在途取消、活动撤权及清理。`HARN_EXPERIMENT_ROOT` 指向客体上的私有回执目录。

```bash
set -euo pipefail
umask 077
candidate="$HOME/.harn-arm64-repro-20261204.BqbxXEFd/run-one/bundle"
runner="$HARN_REFERENCE/scripts/verify_harn_linux_reviewed_gateway.py"
first=$(mktemp -d "$HARN_EXPERIMENT_ROOT/first.XXXXXXXX")
timeout -k 15s 600s python3 -B "$runner" run \
  --gateway-bin "$HARN_EXPERIMENT_GATEWAY" --gateway-sha256 "$HARN_EXPERIMENT_GATEWAY_SHA256" \
  --candidate "$candidate" --fixture-output-limit 1024 --first-turn-only --output "$first/result.json"
full=$(mktemp -d "$HARN_EXPERIMENT_ROOT/full.XXXXXXXX")
timeout -k 15s 1200s python3 -B "$runner" run \
  --gateway-bin "$HARN_EXPERIMENT_GATEWAY" --gateway-sha256 "$HARN_EXPERIMENT_GATEWAY_SHA256" \
  --candidate "$candidate" --output "$full/result.json"
```
