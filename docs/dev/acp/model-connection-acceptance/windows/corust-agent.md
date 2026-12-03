# Corust Agent Windows 模型连接静态记录

| 原生 Rust host | v0.6.0 制品合同 | 当前启动门禁 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 固定资产 `419147801`，入口 `config/acp-runtime/windows/corust-agent-0.6.0-x86_64/corust-agent-acp.exe`，ACP 参数为空。EXE SHA-256 为 `64888116d03e68a695726cff675facf47e26f9f4c6b94de7e3ef71f6a8524681`。 | 允许安装与发现。`session_model` 和 `cli_local` 均关闭，缺少请求私有工作区、配置投影及受审 OneRouter 转发。 |
| `aarch64-pc-windows-msvc` | 固定发行缺原生 ARM64 制品，合同状态为 `pending`。 | 安装和两种模型来源均关闭。 |

版本、入口和摘要来自已有安装合同及前序制品记录。Windows 原版 `initialize` 的 LPAC 探针已编写，结果待验。 [安装合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/corust-agent.json) · [Windows 深度接入和隔离缺口](../../windows/corust-agent.md)

- 提交 `5fe52fb082` 将旧聊天流对 ACP 绑定连接的统一拦截改为受审驱动及协议准入。正式 Corust 分派为 Chat，已审驱动以 `workspace_models` 绑定模型，OneRouter 使用 `/v1/onerouter/chat/completions`，中继对应上游 `/v1/chat/completions`。Windows 驱动在写私有配置前拒绝启动。新增定向单元用例同时锁定 Chat 分派及两种模型来源的 `UnsupportedCli` 门禁。 [正式协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/corust.rs) · [Windows 用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/corust_windows_tests.rs)
- 原生供应商分支独立保存并选择合成 API key。Chat → Chat 符合客户端协议，双架构夹具预期 `session_model` 在选模时返回 `UnsupportedCli`，上游推理请求为零。待前序任务补齐固定制品及隔离后，从正式聊天入口验证两轮、同一工具调用 ID 和结果回放、取消、撤权、零新增推理，以及用 Corust 自有配置的 `cli_local` 对照。图谱复用已审只读范围和现有审批。 [选模准入](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/corust-agent.json)
- ChatGPT GPT-6.1 Sol 使用 Responses。当前 Windows 夹具预期在连接授权阶段返回 `unsupported model connection method`，上游推理请求为零。任务 6 补齐本机登录证据后，仍需核对平台门禁与绑定连接的原生协议合同。当前合同要求协议匹配，Corust 的 Chat 无对应 ChatGPT Responses 绑定路由。真实账户验收另行留证。 [本机授权门禁](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [绑定连接准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)
- 任务 8 已登记 `acp_bound_windows_corust_agent`。2026-12-03 静态复核确认旧公共入口缺口已消除：`parse_card` 对无制品 Bound 条目调用 `validate_prelaunch_rejections`，只允许连接或选模阶段拒绝；ARM64 不再因缺少 runtime 元数据阻断整个文件，也不要求 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。x64 暂存的 `config/acp-runtime/windows` 已由 `create_or_verify` 创建私有 DACL 后复制，公共回归入口已有 `DirectoryGuard::open_private` 对照。两架构继续分别断言 API key 选模拒绝、Windows ChatGPT 连接拒绝及零上游推理。上述是源码接线结论，尚无本轮原生通过回执。 [共有夹具入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 制品发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [私有目录助手](../../../../../crates/libs/config-runtime-paths/src/windows_private_dir.rs)

## 2026-12-03 续做结论

- 生产能力仍有实施阻塞：Windows 合同的 x64 两种来源均为 `false`，ARM64 仍为 `pending`；`AcpLaunchProfile::new_for_agent` 的 Windows 私有目录仅允许 GLM，Corust 驱动在写配置前拒绝 Windows。前序任务 19 的最新记录仍缺任务 53 的受审工作区/配置投影及 OneRouter 转发契约。离线 LPAC 标准流握手不能替代模型 HTTP 转发，Darwin 启动器依赖 Seatbelt、Unix 所有权及符号链接，均无等价生产路径。
- 可独立推进的拒绝分支已写齐，状态为待统一回归：双架构夹具、Chat 协议及两种来源门禁用例、私有配置写入前拒绝用例、公共无制品拒绝及 DACL 对照均已存在，本轮不重复添加测试。x64 原版 LPAC 握手也可独立回归，但只能证明初始化及回收。
- 恢复合法连接实施所需输入：任务 53 交付适配固定 x64 Corust 的受审 Windows 工作区/配置视图、受控进程与 OneRouter 转发契约；ARM64 另需固定版本原生 PE 制品和归档/入口摘要。原生回归需对应标准用户 Windows 环境及网关产物；ChatGPT 授权回执由任务 6 另行提供，不能替代 Corust 平台接线。
- 本轮仅更新静态证据与任务卡，未修改共有入口、生产门禁或夹具；未执行 Cargo、测试或实机验收。

## 待统一回归

在两个原生架构核对 `rustc -vV`。x64 将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的固定版正式安装树，ARM64 的拒绝场景无需制品。每架构定向命令预期命中 1 项，覆盖两条连接分支。记录源码版本、原生 OS、Rust host、制品版本及摘要、退出码、实际命中数、请求协议与脱敏认证布尔值。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_corust_agent_chat_wire_does_not_enable_model_sources
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_corust_agent -- --ignored --exact --nocapture
```

本轮未执行 Cargo、单元测试、红绿灯或原生验收。实际命中、回环轮次和真实账户轮次均为 0。协议和认证布尔值待原生回执。
