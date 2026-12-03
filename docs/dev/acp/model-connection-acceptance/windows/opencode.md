# OpenCode Windows 模型连接静态记录

| 原生 Rust host | OpenCode 1.19.5 制品 | 合约中的 `opencode.exe` SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `opencode-windows-x64-baseline` | `6f15c8f241f3df22375f174753193a71c488f6c0a6bbbae3f9fa34d112673b7b` |
| `aarch64-pc-windows-msvc` | `opencode-windows-arm64` | `83ced6c9fe84f287768a04bf0abc522489373ebc2f0bfb1de48bb692fb5833ea` |

生产安装合约固定官方 ZIP 和参数 `acp --hostname 127.0.0.1 --port 0 --no-mdns`。发现入口检查受管根 DACL、重解析点、安装树摘要及 PE 架构。任务 46 的制品记录提供静态依据，实际主机、版本输出和签名信任链待原生核验。 [Windows 安装合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/opencode.json) · [任务 46 记录](../../windows/opencode.md)

## 当前拒绝与正向待验

旧 `stream_inner` 统一拒绝 ACP 使用所选连接。共享修复 `5fe52fb082` 改按已审适配器及模型合同检验。Windows 生产合约目前对 `session_model` 和 `cli_local` 均关闭，选模先返回 `UnsupportedCli`。静态复查定位到三处生产启动缺口。启动进程尚未为 OpenCode 注入一次性内部 HTTP 密码，Windows 私有启动 profile 仍未接受 OpenCode；提交 `04f51baa74` 已补 Windows 完整监听参数与私有状态 DACL 校验，管理员策略仍在非 Unix 上明确拒绝。Windows Job Object 用于进程回收，OpenCode 的内部监听和原生子工具还需通过受审执行边界验证。 [选模顺序](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [私有启动目录](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [生产进程入口](../../../../../crates/libs/acp-client/src/client/process.rs) · [OpenCode 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/opencode.rs)

| 场景 | 两架构静态预期 | 预期上游推理请求数 |
| --- | --- | --- |
| 原生供应商 API key，GPT-5.5，Responses → Responses | 供应商连接独立建立并选中，ACP 选模拒绝。 | 0 |
| 原生供应商 API key，Chat → Chat | 对照连接独立建立并选中，ACP 选模拒绝。 | 0 |
| ChatGPT，GPT-6.1 Sol，Responses → Responses | Windows 本机授权尚未开放，连接阶段返回 `unsupported model connection method`。任务 6 开放后仍需验证 OpenCode 启动。 | 0 |
| `cli_local` | 生产启动门槛关闭，后续以 OpenCode 自有配置和当前完全访问授权单独验收。 | 待验 |

OpenCode 按选定模型分派协议。共享驱动为 Responses 选用 `@ai-sdk/openai`，为 Chat 选用 `@ai-sdk/openai-compatible`，主模型与辅助代理共用会话私有中继。Responses 组合当前缺 Windows 启动条件。具体模型或协议若违反连接合同，须在平台门槛移除后验证对应阶段拒绝且上游零请求。 [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [连接合同](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [ChatGPT 生产门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

任务 46 的 Windows 探针已对齐正式选模路由的当前中文提示。回归用例要求两个模型来源返回该提示，并拒绝旧英文提示和同为 400 的其他错误。 [Windows 探针](../../../../../scripts/acp_windows/opencode.py) · [探针覆盖](../../../../../scripts/tests/test_opencode_windows_probe.py)

## 统一回归

双架构夹具接入已登记的 `acp_bound_windows_opencode`，包含表中的三项连接场景。独立 Windows 用例覆盖按模型选择 Responses 或 Chat，以及两个模型来源的能力与启动门槛。旧暂存 DACL 阻塞已由任务 136 的提交 `20f8c0ed88` 消除：`copy_runtime` 对隔离树内的 `config/acp-runtime/windows` 使用现有 `create_or_verify`，再复制受审制品。此处仅静态核对，不声称原生发现已通过。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/opencode.json) · [Windows 用例](../../../../../crates/libs/llm-runtime/tests/acp_opencode_windows.rs) · [公用夹具](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [正式发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs)

在两种原生 Windows MSVC 主机分别准备所对应的无凭据安装树，将其根目录设为 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，核对 CLI 版本与 PE 摘要后执行。

```powershell
rustc -vV
py -3 -m unittest discover -s scripts/tests -p test_opencode_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_opencode_
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --test acp_opencode_windows
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_opencode -- --ignored --exact --nocapture
```

每架构预期命中 5 项 Windows 驱动用例、2 项独立用例和 1 项网关用例。记录 OS、Rust host、源码版本、制品版本与摘要、退出码、实际命中数及脱敏结果。拒绝场景记录阶段与上游计数，上游协议及认证布尔值在零请求时不适用。

生产隔离接通后，从正式聊天入口独立验收原生供应商 Responses。核对主请求与标题请求、两轮原生工具调用与同一调用 ID 的结果回放、XDG 与私有历史、取消后上游流关闭、错误来源及撤权后上游零新增请求。Chat 作为协议对照。ChatGPT 回环和获授权真实账户等任务 6 具备对应条件后分别留存回执。 [Responses 对照夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/opencode.json)

既有用例已编写，本轮只做静态核对。Cargo、红绿灯、单元测试、Windows 安装与回环、真实账户请求均未执行，实际测试数为 0。

## 2026-12-03 接续结论

现有双架构夹具已包含原生 Responses、Chat 的选模拒绝和 ChatGPT 的连接拒绝；两项独立用例及前序新增的五项驱动用例已覆盖当前可执行边界，无需重复编写。三项连接拒绝、参数限制和私有历史保护可独立进入统一回归，不等待 ChatGPT 正向开放。受审原版安装树仍需按各自主机准备，夹具暂存 DACL 不再列为实施阻塞。

真实对话正向实施仍缺前序 Windows 任务 53 提供的受审执行边界及生产接线：支持内部回环服务、原生工具和子进程回收的隔离合同；最终子进程环境中的一次性 HTTP 认证；OpenCode 私有 XDG profile；Windows 管理员配置优先级与冲突拒绝。当前通用 Job Object 仅证明回收机制，不能替代工具权限边界，Darwin Seatbelt 也不是 Windows 等价路径。本卡不修改公共计划归属的共享生产入口，保留两个来源的关闭状态。

任务 6 的 Windows 授权适配与隔离单测已编写，状态为待回归；生产 `available_locally` 仍限制 Unix。ChatGPT 正向分支另需双架构、异用户与获授权浏览器回执，再由所属任务开放入口，不再将其描述为完全缺少授权实现。原生 API key 拒绝分支独立于此条件。

本卡维持 `已阻塞`，仅针对尚无受审 Windows 执行边界的正向实施；上述已写齐分支待统一回归。恢复输入为任务 53 的受审边界与接线交付，以及 x64/ARM64 原生主机和对应安装树；ChatGPT 分支另消费任务 6 的生产开放和授权回执。本次未运行 Cargo、测试或实机验收，实际执行测试数仍为 0。
