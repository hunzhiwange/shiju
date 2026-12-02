# CodeBuddy Linux 模型连接静态记录

源码核对基线为 `bc0d7b2712`，Linux 深度接入任务 11 的最近接线为 `7a328303e6`。本轮未执行 Cargo 检查、编译、红绿灯、单测、原生运行或账户验收，实际执行用例数为 0。两架构的原生 Rust host、实际制品版本和摘要、退出码、请求协议及脱敏认证布尔值均待采集。

| 目标 | 固定制品与依赖 | 原生状态 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `@tencent-ai/codebuddy-code@2.179.3`、x64 Sandbox CLI 和 node-pty 及同架构 Node | 安装、协议回环与真实账户待验 |
| `aarch64-unknown-linux-gnu` | 同一 npm 包、arm64 Sandbox CLI 和 node-pty 及同架构 Node | 安装、协议回环与真实账户待验 |

正式安装树为 `config/acp-runtime/codebuddy-2.179.3-model-source-v2`。两架构共用 npm 包内 `node_modules/@tencent-ai/codebuddy-code/bin/codebuddy`，合约中的入口 SHA-256 为 `c8f736a33584a55d9d4c4cf5ac9785f582c5025e384034c73fb4a840901f2907`，启动参数为 `--acp`。正式发现校验补丁后入口、npm 锁文件和当前架构的原生依赖。夹具通过任务 8 已登记的 `acp_bound_linux_codebuddy` 使用正式安装发现。 [固定运行时](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/codebuddy.rs) · [入口合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [Linux 制品清单](../../../../../patches/acp-model-source/codebuddy/linux-artifacts.json)

共享提交 `5fe52fb082` 移除了旧聊天链路对绑定连接的统一拦截。当前选模先检查平台的 `session_model` 能力，再核对绑定连接协议。CodeBuddy 的生产驱动声明 Chat，已审驱动使用私有回环 `/v1`、隔离配置和会话中继令牌，并覆盖快速、推理及子代理模型变量。驱动还要求模型支持温度并设置输出上限。Linux 缺少此驱动的已审 `session_model` 平台入口，目前只公布 `cli_local`。任务 11 的回环探针也保持此门控，原生工具仍要求当前全访问授权。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议与平台分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [CodeBuddy 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy.rs) · [Linux 深度接入](../../mcp-acceptance/linux/codebuddy.md)

两架构夹具从正式网关创建并选择合成连接，分别提交原生 Chat API key 和 ChatGPT GPT-6.1 Sol 的选模请求。两条分支当前都预期在选模阶段报平台不可用，回环上游推理请求为零。ChatGPT 使用 Responses 上游，当前绑定准入缺少 Chat 到 Responses 的转换合同。平台门控先触发，协议拒绝需要在有已审 Linux 绑定入口后独立复验。Linux 单测另锁定两种上游配置下的静态客户端协议均为 Chat。 [绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/codebuddy.json) · [Linux 驱动单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy_linux_tests.rs)

## 统一回归

在非 root 的两种原生 GNU 主机分别用 `rustc -vV` 核对宿主，依任务 11 的正式安装入口准备对应架构的 v2 安装树，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的专用目录。留存 Node 架构和版本、启动器版本及摘要、源码提交、命令、退出码、有效测试数和脱敏的 `acp-bound-runtime`、`acp-bound-result`。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_codebuddy_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_codebuddy -- --ignored --exact --nocapture
```

每架构预计分别命中 3 项驱动单测和 1 项绑定集成测试。用任务 11 的独立私有配置对照 `cli_local` 的 Chat 上游、续轮、取消后续轮和重启恢复。已授权绑定的两轮回复、辅助请求、模型选项、同一工具 ID 和结果回放、取消及撤权后零新增请求，均等待已审 Linux 绑定入口和原生回环。真实账户回执在获授权的私有环境单独采集。
