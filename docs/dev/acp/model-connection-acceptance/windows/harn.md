# Harn Windows 模型连接静态记录

| 原生 Rust host | 固定候选 | 生产启动前置条件 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | Harn 0.10.201 官方 ZIP。归档 SHA-256 `65b7023f20d2280e45d34cc0b7fd630fcc2c873e831694753ff000e4d7fa0fff`，内含 `harn.exe`，SHA-256 `38e60ca9329962fb491e4ce8229bf62d9913a81ff2120fa0658d09991d3f97a8` | 合约为 `pending`，缺受审启动器、补丁引擎和会话隔离接线 |
| `aarch64-pc-windows-msvc` | 对照源码 `4914194ae9f56b0046210ca90ef6f927988e727e`，前序记录缺原生发行制品 | 合约为 `pending`，缺受审 ARM64 PE、启动器和会话隔离接线 |

前序 Windows 任务 18 记录了 x64 ZIP 的静态身份和上游入口 `harn.exe serve acp --session-environment isolated`。两架构在生产安装、发现及内置启动规格上维持现有门控，`session_model` 与 `cli_local` 均不受支持。共同缺口包括带 DACL 和重解析点检查的 Harn 私有目录、受审进程隔离，以及经宿主转发的会话私有中继。 [前序记录](../../windows/harn.md) · [Windows 制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/harn.json)

共享提交 `5fe52fb082` 将受管 ACP 对绑定连接的统一拒绝改为按受审驱动和真实线协议准入。现有 Harn 驱动的线协议为 Chat。已受审平台的配置将 Provider、pipeline 和状态目录绑定到私有启动，向 `/v1/chat/completions` 发送请求，子进程只取得会话中继令牌。Windows 的正式分派先校验受管启动资格，Harn 驱动也在写入 Provider、pipeline 和状态前拒绝 Windows。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Harn 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/harn.rs)

| 独立分支 | 两架构预期阶段 | 推理断言 |
| --- | --- | --- |
| API key，Chat → Chat | 网关建立并选中连接后，`session_model` 选模以 `UnsupportedCli` 拒绝 | 回环上游推理请求为零 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前 Windows 生产网关关闭 `chatgpt-token-sharing`，建立连接时拒绝 | 回环上游推理请求为零 |

任务 6 的 Windows 登录证据仅影响 ChatGPT 分支。取得本机授权回执后，ChatGPT 仍需先经过 Harn 的 Windows 受管能力检查。若后续具备受审启动条件，当前绑定选模校验传入空的协议转换列表，因此 Harn Chat 对 ChatGPT Responses 预期在协议检查中被拒绝。实际拒绝阶段仍须通过正式网关复验。 [ChatGPT 门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [绑定选模校验](../../../../../crates/libs/llm-runtime/src/prompt.rs)

## 统一回归

预登记的 `acp_bound_windows_harn` 读取双架构夹具。两架构都缺生产可发现的受审制品，所以夹具省略 `runtime`。2026-12-03 接续核查确认，共有提交 `20f8c0ed88` 已消除原先的 `missing reviewed runtime metadata` 阻塞：`parse_card` 通过 `validate_prelaunch_rejections` 接受非数字员工的连接/选模拒绝，启动及正向用例仍要求受审制品。执行入口仅在存在 `runtime` 时要求并暂存 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，无制品分支保留隔离的子进程和真实网关，记录 `artifact=unavailable`。这些是静态实现依据，尚无运行回执。 [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/harn.json) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

拒绝分支的实现及用例已写齐，待统一回归，分别在两种 Windows 原生架构运行以下命令。集成过滤预期每架构命中 1 项，含两个独立拒绝场景，不要求 Harn 受审制品；API key 分支独立于任务 6。现有 Harn 驱动单测另覆盖拒绝时不落盘、不设置中继令牌，本轮不重复添加测试。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_harn_rejects_managed_launch_before_writing_private_state
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_harn -- --ignored --exact --nocapture
```

正向分支仍缺实施所需的前序生产交付。前序提交 `621f710288` 已提供固定源码的 Windows 原生引擎候选构建入口及 5 个待回归测试方法，ARM64 因而已有源码替代路径；该入口仅产生候选，不产生受审启动器、不接通中继，也不改变双架构 `pending` 合约。当前私有 launch profile 仍只允许 GLM，Harn 驱动仍在写配置前拒绝 Windows。所缺输入为任务 18/53 的双架构受审启动器、补丁引擎、私有 stdio 宿主代理与工作目录隔离，以及已授权的原生 Windows 标准用户环境和 Rust 1.99.1/MSVC/SDK/Git。候选构建步骤沿用[前序回执](../../windows/harn.md#待回归)，本卡不重复修改前序文件。

取得双架构受审制品及私有中继后，按架构补 API key 正向回环，核对两轮回复、同一工具 ID 与结果回放、取消关闭上游流、错误来源和撤权后零新增请求。如果 `cli_local` 获得支持，用独立原生配置对照。ChatGPT 正向分支另需任务 6 的原生授权回执；真实账户回执在获授权的私有环境另行采集。任务 102 保留已阻塞，拒绝分支单独记为待回归。

本轮执行 0 项测试，红灯、绿灯及 Windows 实机验收均待回归。两架构均无实际退出码、请求协议、认证布尔值、回环成功或真实账户回执。
