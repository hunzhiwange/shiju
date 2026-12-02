# OpenClaw Linux 模型连接静态记录

2026-12-02 核对正式安装、选模和会话配置。本轮实际执行测试数为 0。Cargo、单元测试、红绿灯、原生回环与真实账户验收均留待统一回归。

| 原生 Rust host | 固定制品 | 原生回执 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `openclaw@2026.10.10`，GNU x64 原生依赖 | 待采集 |
| `aarch64-unknown-linux-gnu` | `openclaw@2026.10.10`，GNU arm64 原生依赖 | 待采集 |

两种架构的正式发现均指向 `config/acp-runtime/openclaw-2026.10.10-linux-cli-v1/node_modules/.bin/openclaw`，固定参数为 `acp`。入口链接目标 `openclaw.mjs` 的合同 SHA-256 为 `469e60c9f60b615ff71c985a54238ee532a8f949866d76aebe7d6e4bc7219902`。注册表另核对 npm 锁、补丁文件和三项原生 ELF 的目标架构与摘要。Linux 安装发现可用，受管模型发现槽位 `discover_host` 为空。双架构夹具通过 `installed` 核对正式发现的入口及摘要。 [Linux 安装与发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/openclaw.rs) · [发行合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [Linux 制品清单](../../../../../patches/acp-model-source/openclaw/linux.json) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/openclaw.json)

## 选模与会话

旧聊天入口对 ACP 绑定连接统一拒绝。共享修复 `5fe52fb082` 改为按平台能力、当前驱动和选定连接的授权路由准入。OpenClaw Linux 尚无经过原生验证的受限绑定启动路径，正式选模预期在创建私有中继和启动 ACP 前按 `UnsupportedCli` 拒绝。操作系统级工作区、文件、网络和进程隔离及逐次审批仍待取证。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [前序 Linux 任务 35](../../mcp-acceptance/linux/openclaw.md)

- **原生 API key**。OpenClaw 的 ACP stdio 进程桥接自有的回环 Gateway。共有会话配置使用 `openai-completions` 向私有中继发起 Chat 请求，主模型、图像模型和辅助代理指向会话别名，备用模型为空。私有 Gateway 与中继各使用自己的短期令牌。驱动单测核对 Chat 路由、精确请求路径与 Bearer 认证。双架构夹具通过正式聊天入口选择绑定的 Chat 模型，预期选模拒绝且推理零请求。待隔离路径具备后验证两轮回复、同一工具调用 ID 与结果回放、取消断流、私有 Gateway 和桥接进程退出，以及撤权后拒绝且零新增请求。 [会话配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw.rs) · [驱动用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw_linux_tests.rs)
- **ChatGPT GPT-6.1 Sol**。ChatGPT 授权上游为 Responses。OpenClaw 的 Chat 客户端与当前原生绑定合同不匹配，路由单测预期 `ConversionUnavailable`。正式网关夹具先断言平台拒绝及推理零请求。Linux 绑定门控满足后再另行采集正式入口的协议拒绝回执。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/openclaw.json)
- **本机配置 `cli_local`**。复用前序任务 35 的隔离原生配置、独立前台 Gateway 和合成凭据，验证两轮、取消及重启续接。空选集、挂载与撤除及工具 ID 回放属于前序独立 Gateway 诊断，正式会话挂载仍受门控。两个原生架构的回环与获授权的真实账户分别待验。 [前序 Linux 任务 35](../../mcp-acceptance/linux/openclaw.md)

## 统一回归

在两个非 root GNU 原生目标上分别记录 `rustc -vV`、OpenClaw 版本及摘要，并核对 Node 24.22.3。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向对应架构的无凭据暂存树，保留完整受管 npm 目录、树内相对链接与执行权限。绑定入口预期每架构命中 1 项，内含两个独立拒绝场景。驱动过滤预期命中 3 项。前序本机来源和候选对照沿用任务 35 的命令。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_openclaw -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_openclaw_
```

按架构保存实际 OS、Rust host、源码版本、制品版本与摘要、命令及退出码、命中数和脱敏分支结果。零推理请求场景的请求协议和认证布尔值记为不适用。合同拒绝、运行条件缺失、绑定回环与获授权真实账户结果分别留证。
