# MiMo Code Linux 绑定连接静态记录

| 原生 Rust host | 0.1.17 安装归档 | 合约中的入口 SHA-256 | 运行状态 |
| --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `mimocode-linux-x64.tar.gz` | `b896793575de00328f636440bfc06c5c8067bdd713410afca8c3de165e3dd3e4` | 回环和真实账户均待验 |
| `aarch64-unknown-linux-gnu` | `mimocode-linux-arm64.tar.gz` | `f8cc140548b486f7eaa99ce5705df18c0676a458b08862582bf58817f51220c1` | 回环和真实账户均待验 |

正式安装入口为 `config/acp-runtime/mimo-code-0.1.17-linux-cli-v1/mimo`，参数为 `acp`，用于 `cli_local`。前序任务 32 的补丁候选固定源码 `3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564` 与 Bun 1.3.14，以 `acp --pure` 启动。候选由独立探针持有，正式注册表发现的是上表中的上游制品。Linux 仍缺生产托管进程和 MCP 的隔离启动，驱动未注册 Linux `session_model` 槽，公共配置入口也明确拒绝 Linux。 [制品合约](../../../../../patches/acp-model-source/mimo-code/linux.json) · [Linux 安装](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/mimo_code.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [MiMo 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mimo_code.rs) · [前序记录](../../mcp-acceptance/linux/mimo-code.md)

共享修复 `5fe52fb082` 用受审启动与连接协议准入替换了旧聊天入口的统一拦截。现有配置使用 `@ai-sdk/openai-compatible`，前序 Linux 回环探针按 `/v1/chat/completions` 编写。Linux 单测锁定 Responses 模型元数据传入时 MiMo 客户端协议仍取 Chat，此轮没有采集 Linux wire。 [选模准入](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定协议](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Linux 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mimo_code_linux_tests.rs)

- API key 的 Chat → Chat 在协议层匹配。两架构夹具预期先在正式网关的模型来源选择阶段以 `UnsupportedCli` 拒绝，回环上游收到零推理请求。隔离前序补齐后再验收两轮回复、同一工具调用 ID 与结果回放、取消及连接撤权后的零新增请求。
- ChatGPT GPT-6.1 Sol 的 Chat → Responses 在当前绑定连接合同下没有可用转换。现阶段两架构均预期先触发 Linux 平台门控。启用已审驱动后，另外断言协议拒绝与零推理请求。
- `cli_local` 对照沿用任务 32 的独立私有配置和正式网关探针，覆盖 Chat 续轮、取消、授权撤销。补丁候选另有选中 Skill 和 MCP 工具结果回放用例。两项都留待原生运行。 [绑定连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/mimo-code.json) · [隔离探针](../../../../../scripts/acp_skill_coexistence/mimo_code_linux_acceptance.py)

本轮未执行 Cargo、单测或实机验收。两架构的原生 host、实际制品摘要、退出码、请求协议和认证结果均待取证。统一回归时先用 `rustc -vV` 核对宿主，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的对应正式安装目录树。每架构预期命中一项集成测试，其中分别断言两个选模拒绝场景。记录命令、源码提交、实际退出码、命中数及脱敏回执。

2026-12-03 再核对正式安装、驱动分派和前序交付，以上门控仍存在。候选构建合同与补丁已齐，缺口具体为正式受审 Linux 托管制品校验和文件、网络、子进程及 MCP 隔离接线；不能把 macOS Seatbelt 配置或独立 `acp --pure` 探针作为生产等价入口。新增 Linux 单测锁定 native-only、无托管驱动，并直接调用普通配置和 MCP 配置，断言隔离错误发生在配置写入及环境变更之前。该补充仅为待执行测试，实际断言数为 0；可独立回归既有拒绝路径，正向托管路径继续等待任务 32 与任务 136 的交付。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_mimo_code_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_mimo_code -- --ignored --exact --nocapture
```
