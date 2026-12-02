# TRAE CLI · Linux 模型连接静态记录

2026-12-02，任务 93。已核对仓库中的固定制品清单、安装发现、驱动、正式网关选模入口与夹具接线。Cargo 检查、编译、单测、红绿灯、原生回环与真实账户验收均未运行，实际执行用例数为 0。

正式托管入口为 `config/acp-runtime/trae-0.121.3-linux-native-v1/traecli acp serve`，安装器从各架构归档提取原版 ELF，核对归档和可执行文件摘要及 ELF machine。清单固定 0.121.3，构建提交为 `72fe00ff52f56b0eb11a37bd561d4f10a4a44354`。以下为清单预期，两架构的主机、版本及安装结果待原生回归。 [固定制品清单](../../../../../patches/acp-model-source/trae/linux.json) · [前序 Linux 安装与诊断](../../mcp-acceptance/linux/trae.md)

| 原生 Rust host | ELF machine | 入口 SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 62 | `9045da1f00a8387084510f7e63b088049da996236065b8352c6783339a3db16f` |
| `aarch64-unknown-linux-gnu` | 183 | `2865b8330eb545f2132a4e5e49a75d54fb0e41d377269ec4ffc6dc78881e5abf` |

## 连接分支

共享修复前，`stream_inner` 对带绑定连接的 ACP 请求统一拒绝。当前网关先检查 `session_model` 能力，再校验所选模型和经认证的直接路由。TRAE 的生产协议分派为 Chat Completions。私有配置驱动要求模型支持工具调用和温度，并显式拒绝 Linux。两架构当前仅有原版入口，缺少受审核的私有入口，以及把出站限制到本次绑定回环端口的隔离。继续保持正式网关的 `session_model` 门控。 [选模校验](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议和能力分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [TRAE 私有配置驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/trae.rs)

| 场景 | 静态预期及待验范围 |
| --- | --- |
| 工具可用的 Chat API key | 协议对应 Chat。两个宿主当前预期在正式选模阶段返回 `UnsupportedCli`，上游推理请求为零。正向回环、同一工具 ID 与结果回放、取消和连接撤权等待受审 Linux 入口及隔离。 |
| ChatGPT GPT-6.1 Sol | 当前预期同样先命中 `UnsupportedCli`。现有绑定选模要求直接同协议，ChatGPT 登录连接只提供 Responses，该组合按协议合同当前不可用。平台准入后的协议拒绝回执待补。 |
| TRAE `cli_local` | 原版可选原生来源。固定版的私有用户配置文件名为 `.trae/trae_cli.yaml`。已有原版历史记录在提示前命中供应商账号中间件。Linux 两架构应使用单独获授权的供应商账号与私有配置核对模型权益、两轮及工具 ID 回放、取消和失效。正式工具会话另需当前全访问授权，并验证授权撤销后的拒绝。 |

双架构夹具经已登记的 `acp_bound_linux_trae` 从网关选模入口检查 Chat API key 与 ChatGPT 来源拒绝，并断言上游零推理请求。预期两个分支均停在选模，推理协议和认证布尔值均不适用。驱动单测另行覆盖 Chat 线协议、来源能力、原版启动门控、全访问授权、技能与会话 MCP 门控。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/trae.json) · [Linux 驱动单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/trae_linux_tests.rs) · [原版账号约束历史](../../ACP验收.md#trae-cli-验收)

## 统一回归

在两个非 root GNU 原生宿主分别执行 `rustc -vV`。按前序记录通过正式网关安装并核对原版 CLI 版本及构建提交，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向含上述入口的专用无凭据安装树。预期各宿主命中 3 项驱动单测及 1 项端到端用例，端到端用例包含两种绑定来源对照。 [前序探针与命令](../../mcp-acceptance/linux/trae.md)

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_trae_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_trae -- --ignored --exact --nocapture
```

按架构记录实际 OS、Rust host、CLI 版本与制品摘要、源码版本、命令、退出码和有效用例数，留存脱敏的 `acp-bound-runtime`、`acp-bound-result`。只有实际发出推理请求时才记录线协议与认证布尔值。供应商真实账户回执另行取证。
