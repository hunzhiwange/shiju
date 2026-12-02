# VT Code Linux 模型连接静态记录

| 原生 Rust host | 原版安装合约 | 原生回执 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | VT Code `0.183.0`，可执行文件 SHA-256 `fa1b402186758531c9c6ed7bb1928b5a836d76d59a9ad0d6ab5329a4013a37e5` | 选模拒绝与 `cli_local` 回环待验，受管回环缺补丁制品和隔离验收 |
| `aarch64-unknown-linux-gnu` | VT Code `0.183.0`，可执行文件 SHA-256 `bb09d012e383f017e4615985e2ec47f11c6c504db2ac2c60dadf42042b4bae7f` | 选模拒绝与 `cli_local` 回环待验，受管回环缺补丁制品和隔离验收 |

两种架构均使用 `config/acp-runtime/vtcode-0.183.0-linux-cli-v1/vtcode`，参数为 `acp`。正式安装核对归档及可执行文件摘要，内置发现允许原版运行于 `cli_local`，受管制品发现返回空。Linux 深度接入任务 46 固定了候选补丁的源码提交 `4fd8e47a885c1224f122bde8b52f293071240525`，尚缺两种架构各自的补丁可执行文件摘要及 Bubblewrap、用户命名空间、seccomp 的原生回执。 [制品合同](../../../../../patches/acp-model-source/vtcode/linux.json) · [安装发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [Linux 深度验收记录](../../mcp-acceptance/linux/vtcode.md)

旧版聊天流入口统一拒绝绑定连接。共享提交 `5fe52fb082` 改为按适配器及连接协议准入。当前正式 Linux 驱动表没有 `vtcode` 槽，模型来源选择先以 `UnsupportedCli` 拒绝 `session_model`。独立夹具复用已登记的 `acp_bound_linux_vtcode`。每种架构先核对已安装原版的摘要和生产发现路径，再从网关选择回环 API key 或 ChatGPT 连接，调用正式选模路由，断言阶段、平台错误及零推理请求。 [测试登记](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [平台夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/vtcode.json) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [选模校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs)

候选驱动使用 `openai-chat`，将唯一所选模型写入私有配置。Linux 分支要求固定 HTTP origin、会话私有 Unix socket 和只读请求配置。前序 `cli_local` 回环用例基于非流式 Chat Completions。若受管候选制品保持该 wire，ChatGPT 连接的流式 Responses 合同不适用。现有夹具先命中平台门控，协议层拒绝需在具备受管启动条件后另验。 [VT Code 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/vtcode.rs) · [ChatGPT 传输合同](../../../../../crates/libs/model-transport/src/routing_selection.rs)

## 统一回归

分别在两种原生 GNU 主机用 `rustc -vV` 核对 host，记录 VT Code `--version`、可执行文件摘要和源码版本。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向只含当前架构原版制品的无凭据目录，按夹具路径摆放后执行以下命令。每架构预期命中 1 项，内含 2 个独立选模场景。另按 Linux 深度验收记录执行现有 `cli_local` 脚本，覆盖原生配置、多轮会话、取消后续轮及撤回全访问。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_vtcode -- --ignored --exact --nocapture
```

任务 46 补齐受审补丁制品及隔离后，按正式 Linux wire 接入 API key 正向场景，确认两轮回复、同一工具 ID 和结果回放、现有审批、取消及撤权后零新增推理。用例需要共有夹具支持非流式 JSON，并保持当前所选模型和会话中继身份的断言。真实账户另在获授权环境取证。

本轮未执行 Cargo、测试或原生验收。红灯与绿灯均待回归，本轮实际测试数为 0。两种架构均无退出码、请求协议、认证布尔值或真实账户回执。
