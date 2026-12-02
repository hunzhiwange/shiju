# AutoHand Linux 模型连接静态记录

| 原生 Rust host | 托管目录（位于 `config/acp-runtime`） | 原生回执 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `autohand-0.9.11-linux-x86_64-native-v1` | 待验 |
| `aarch64-unknown-linux-gnu` | `autohand-0.9.11-linux-aarch64-native-v1` | 待验 |

两种 GNU 架构的制品清单均固定 `autohand-cli@0.9.11`，由 `node_modules/.bin/autohand --acp` 启动。入口解析到 `node_modules/autohand-cli/dist/index.js`，清单 SHA-256 为 `339bdb0c8f4f8b7f9076108434d910b2cd5e14f2593b48c0e5858e04e91950eb`。正式发现还检查目录归属、权限、依赖锁与补丁文件摘要。Linux 安装合同只向 `cli_local` 提供该制品。受管驱动槽仍为空，缺少约束 AutoHand 及子进程文件访问和网络的正式启动隔离。 [制品清单](../../../../../patches/acp-model-source/autohand/linux-artifact.json) · [正式安装与发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/autohand.rs) · [Linux 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/linux/autohand.rs) · [前序验收](../../mcp-acceptance/linux/autohand.md)

旧版聊天流统一拒绝 ACP 绑定连接。共享提交 `5fe52fb082` 改为按受审启动能力和供应商协议校验。当前选模先检查 Linux 的来源能力。原生客户端协议按 Chat 编写，目标路径为流式 `POST /v1/chat/completions`。 [选模实现](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

- **API key**。Chat → Chat 协议匹配。当前预期在选模阶段触发 `UnsupportedCli`，回环推理请求数为零。
- **ChatGPT GPT-6.1 Sol**。上游是 Responses，当前绑定准入合同只接受原生协议匹配。夹具预期先触发同一平台门控，回环推理请求数为零。受管隔离具备后再验证协议层拒绝。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/autohand.json)
- **CLI 本地配置**。现有 Linux 探针按私有 `AUTOHAND_HOME` 和 `AUTOHAND_CONFIG` 配置合成凭据，覆盖独立原生 Chat 路由、读取工具调用 ID 与结果、续轮、取消、网关重启恢复及清理。两架构的回环成功和真实账户成功均待取证。真实账户使用已获授权的私有环境。 [Linux 回环探针](../../../../../scripts/acp_skill_coexistence/autohand_linux_acceptance.py)
- **私有中继与撤权**。共有配置使用会话专属回环端点和临时令牌，已有独立用例检查配置回收与令牌失效。历史目录复用分支限于 Darwin arm64。Linux 受管隔离具备后，再验证正式入口两轮回复、同一工具 ID 和结果回放、取消断流、旧令牌失效及撤权后零新增推理请求。 [共有配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/autohand.rs) · [回收用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/autohand_tests.rs)

## 统一回归

在两种 GNU 原生主机分别执行 `rustc -vV`，核对 Node.js ≥22、AutoHand 版本与清单摘要，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向对应的无凭据安装树。集成夹具将制品复制到临时目录，运行时以 `umask 077` 保持正式发现要求的 `0700` 目录权限。每架构预期命中一个登记用例，包含两个正式网关选模拒绝场景。CLI 本地配置对照沿用前序验收中的网关探针命令。记录实际源码版本、制品版本与摘要、退出码、命中数、已执行分支、请求协议及认证布尔值。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_autohand_
(
  umask 077
  python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_autohand -- --ignored --exact --nocapture
)
```

本轮未运行 Cargo、单元测试、红灯、绿灯或实机验收，执行用例数为零。两种架构均无本轮退出码、请求协议、认证布尔值、回环或真实账户回执。
