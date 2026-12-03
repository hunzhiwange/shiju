# KiloCode Linux 模型连接实施记录

2026-12-03。GNU x64 与 ARM64 的受管 Chat 入口、配置和启动接线已写齐，状态为待统一回归。未运行 Cargo、单元测试或原生验收，实际执行测试数为 0；下表是已组装并校验的固定制品，不是运行回执。

| 原生 Rust host | 固定 npm 包 | v4 补丁 ELF SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `@kilocode/cli-linux-x64-baseline@7.8.18` | `7e50abdaab8036d7c4d1e7c481a2f436a00f73e5e062b1fbcd1f984ffb81b484` |
| `aarch64-unknown-linux-gnu` | `@kilocode/cli-linux-arm64@7.8.18` | `11951de171521c47ebe4d40e37b5d64eb863cefbc76252c1ac02e9724ab51e37` |

## 正式入口与边界

安装路径为 `config/acp-runtime/kilocode-7.8.18-model-source-linux-v4/reviewed/kilocode`，公开参数仍是 `acp --pure`。注册表现在提供受审入口发现，Linux 平台驱动核对安装身份及非 setuid 的可信 `/usr/bin/bwrap`。配置仍通过共有 KiloCode Provider 导入锁定主模型和辅助模型；Linux 只把实际模型请求的逻辑 origin 改成 `http://127.0.0.1:1/v1`。供应商凭据留在网关，私有 `0600` 配置只包含会话中继令牌。

启动始终经过 Linux 专用监督器，包括具有完全访问授权的会话；缺监督器的受管配置直接拒绝。Bubblewrap 保持独立网络、PID 和用户命名空间，只挂载空只读工作区、会话私有状态、只读配置和请求私有 Unix socket。独立 PID 命名空间中的 procfs 让 Bun 找到自己的受审 ELF，不挂载宿主 procfs。配置和缓存使用每次启动的临时目录，持久状态按租户、项目和会话派生。原生工具权限设为全部拒绝，不把宿主工作区或 Git、shell 暴露给模型。

v4 入口在加载供应商惰性模块之前载入宿主内嵌、逐字节复核的 `bootstrap.mjs`。它使用 Bun 的内建 FFI 对可信系统 libc 调用与共享 `lock_restricted_stdio_exec` 等价的检查和 TSYNC seccomp：确认 no_new_privs 与既有过滤器、校验 ABI、拒绝 `execve`/`execveat`，任一步失败都在读取配置或初始化 ACP 前退出。Bun FFI 的可用性以及实际 seccomp 同步仍需双架构原生回归；没有旁路。 [FFI 接口](https://bun.com/docs/runtime/ffi)

ACP 内部 SDK 使用该固定版本已有的 `Server.Default().app.fetch` 进程内 handler，免去内部 TCP 监听。外部 fetch 仅允许 `POST /v1/chat/completions` 到逻辑 origin，保留原请求、认证头、流和取消信号，经挂载的 Unix socket 转发到既有正式授权中继，禁止重定向。中继租约随客户端持有，退出按已有进程组与阶段租约回收；profile 退出撤销原中继能力。选模/取消/撤权继续使用生产网关规则。

- **绑定 API key / Chat**：双架构夹具已改为真实 ACP 两轮文本回复、取消与撤权后零新增推理请求的正向预期。未执行。
- **ChatGPT GPT-6.1 Sol**：保留原生 Responses 与本适配器 Chat 合同之间的明确协议拒绝，预期选模阶段拒绝、上游零请求。未执行。
- **Skill、MCP、宿主工具**：本切片不发布这些能力。Linux Skill/MCP 门控保持关闭，ELF 对受管模式中的任意 MCP 挂载也直接拒绝。后续工具调用 ID/结果回放需要独立受审切片，不能用文本场景冒充工具验收。
- **`cli_local`**：不带宿主私有 argv 标记时，保留上游 ACP 启动路径与自身配置。v4 不包含 v3 的候选 Skill 扫描扩展，不应把旧候选共存探针作为 v4 成功证据。

实现位置：[Linux 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/linux/kilocode.rs) · [监督器](../../../../../crates/libs/acp-client/src/client/kilocode_linux.rs) · [固定制品合同](../../../../../patches/acp-model-source/kilocode/linux.json) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/kilocode.json)

## 已制备制品

macOS 上仅下载固定 npm 包、核对 SRI/原 ELF/嵌入入口摘要、应用精确补丁并校验输出摘要，没有执行 GNU ELF。正式安装器在新的目录分别组装成功，退出码均为 0。第一次复用已有输出目录时安装器按既有规则以 `FileExistsError` 拒绝；改用独立 `final-*` 目录后成功，未放宽覆盖规则。

- x64 验收根：`/tmp/shiju-kilocode-linux-bound/final-x64`
- ARM64 验收根：`/tmp/shiju-kilocode-linux-bound/final-arm64`
- 无凭据制备记录：`/tmp/shiju-kilocode-linux-bound/provenance.json`
- 原始固定归档：同目录的 `x64.tgz`、`arm64.tgz`。复制到原生目标机后仍须按合同重新核验摘要。

## 统一回归

在对应非 root GNU 原生机核对 `rustc -vV`，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向对应 `final-*` 树（搬运后使用当地路径），检查 ELF `--version`。以下命令均尚未执行；绑定入口每架构应精确命中 1 项，内含 Chat 正向和 ChatGPT 拒绝两个隔离场景。

```sh
node --test patches/acp-model-source/kilocode/linux-bound.test.mjs patches/acp-model-source/kilocode/linux-mcp.test.mjs
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_kilocode_
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-client --lib acp_linux_kilocode_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_kilocode_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_kilocode -- --ignored --exact --nocapture
```

静态检查仅运行新文件 rustfmt、JavaScript 语法解析与 Git 空白检查。原生回归须记录实际 host、源修订、摘要、命令退出码、有效测试数、协议、脱敏认证布尔值、续轮与状态恢复、取消/撤权和进程清理；真实账户另行使用获授权环境，不与回环结果混记。
