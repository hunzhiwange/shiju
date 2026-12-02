# Poolside Linux 模型连接静态记录

| 原生 Rust host | Poolside 1.0.16 安装入口的固定 SHA-256 | 原生状态 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `db70340b41c8bd76dbe2b5926a6e46cda804789b9774b3d4cfba3591f0de02f2` | 选模拒绝、回环和真实账户均待验 |
| `aarch64-unknown-linux-gnu` | `0c06c4f5a20f092193b9968172dc6c19fd90c1b2e22f53adebaeb97d6ac550d2` | 选模拒绝、回环和真实账户均待验 |

正式安装用上游归档，发现入口为 `config/acp-runtime/poolside-1.0.16-linux-cli-v1/pool`，参数为 `acp`，只公开 `cli_local`。任务 38 的候选为 `poolside-1.0.16-model-source-v4`，拟使用 `acp --sandbox required` 和固定的同架构 Docker 镜像。候选的技能发现及 stdio MCP 仍调用 Darwin Seatbelt，两种 GNU 架构均缺正式启动隔离、写回和审批归属及容器回收的原生证明。Linux 驱动表没有 Poolside 槽，配置入口也明确拒绝 Linux 托管启动。 [制品清单](../../../../../patches/acp-model-source/poolside/linux.json) · [Linux 安装](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/poolside.rs) · [驱动表](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Poolside 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/poolside.rs) · [前序记录](../../mcp-acceptance/linux/poolside.md)

旧版聊天流统一拦截 ACP 的绑定连接。共享提交 `5fe52fb082` 按受审启动和所选连接协议准入。Poolside 生产协议分派返回 Chat，Linux 私有配置探针按流式 `POST /v1/chat/completions` 编写。Linux 单测覆盖上游元数据为 Responses 时客户端协议仍为 Chat。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Linux 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/poolside_linux_tests.rs)

- API key 的 Chat → Chat 在协议层匹配。当前两种架构预期在正式网关选模阶段以 `UnsupportedCli` 拒绝，回环上游零推理请求。具备正式托管启动条件后，再补两轮回复、同一工具 ID 和结果回放、取消以及连接撤权后的零新增请求。
- ChatGPT GPT-6.1 Sol 的 Chat → Responses 不适用当前绑定准入合同，准入以空转换表选择路由。此夹具预期先触发平台门控。正式启动条件具备后，再以协议拒绝和零推理请求验证合同。 [双架构绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/poolside.json)
- `cli_local` 对照使用现有 Linux 探针和会话全访问授权，在私有环境用合成令牌配置原生回环，覆盖所选模型、流式回复、同会话多轮、取消后续轮和重启恢复。真实供应商登录与付费推理另行取证。 [Linux 私有配置探针](../../../../../scripts/acp_skill_coexistence/poolside_linux_acceptance.py)

## 统一回归

分别在两种原生 GNU 主机用 `rustc -vV` 确认宿主，核对 `pool --version` 和实际 SHA-256。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向只含对应正式制品的无凭据安装树。每架构预期命中 1 项集成测试，内含 2 个选模拒绝场景。运行后记录源码版本、命令、退出码、命中数和脱敏的运行结果。原生私有配置对照沿用前序记录中的网关探针命令。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_poolside_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_poolside -- --ignored --exact --nocapture
```

本轮未执行 Cargo、单测、红灯、绿灯或实机验收，实际命中 0 项。两种架构的原生退出码、请求协议、认证布尔值、回环成功与真实账户成功均无本轮回执。
