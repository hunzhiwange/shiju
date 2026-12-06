# TRAE macOS 绑定模型连接

受审运行时为 TRAE CLI 0.121.3。下表记录各平台的模型连接范围。

| 原生目标 | 固定制品与门控 | 待验场景 |
| --- | --- | --- |
| `aarch64-apple-darwin` | TRAE CLI 0.121.3，`config/acp-runtime/trae-0.121.3-model-source-v1/traecli`，入口为 `acp serve`。受审安装确认后开放 `session_model`。 | API key 绑定通过 Chat Completions 完成两轮。检查 `Skill` 结果和同一工具调用 ID、取消及撤权。已绑定的官方 OpenAI Token Sharing 可使用 Chat → Responses。Responses 型 API key 组合作为选模拒绝用例。 |
| `x86_64-apple-darwin` | 当前受审安装器和私有本地组合只覆盖 Apple 芯片。Intel 缺受审入口、私有二进制与回环隔离回执。 | API key 和 ChatGPT 绑定均按平台门控在选模阶段拒绝，上游推理零请求。正向回环待补齐 Intel 受审制品。 |

Apple 芯片合同中的启动器 SHA-256 为 `de3bb2e987468cfc57023dbf64b8e990ef7228a4253b6f7f0e5e50201d3f1f1c`。受审清单同时固定原始 `native/trae-cli` 与私有 `native/trae-local` 的摘要。启动器核验会话引用及私有配置权限，通过 Seatbelt 将网络限制到绑定的本机中继端口。TRAE 只持有会话中继令牌，上游认证由网关执行。驱动要求模型具备工具调用能力。历史技能回执提供协议、制品和工具名称依据。 [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [TRAE 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/trae.rs) · [私有启动器](../../../../../patches/acp-model-source/trae/launcher.py) · [历史 TRAE 回执](../../skill-coexistence/trae.md)

旧聊天入口曾统一拒绝绑定连接。共享修复 `5fe52fb082` 依据当前平台受审驱动、模型工具能力和已认证路由准入。生产分派为 TRAE 选择 Chat。macOS ARM 的受管 TRAE 可使用连接绑定的官方 OpenAI Token Sharing 订阅桥接，复用按会话、连接和修订隔离的工具历史。原生 Chat 路径要求模型支持温度参数。订阅路径由上游管理采样，仍要求工具调用能力。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/trae.json)

两种架构的能力表均允许选择 `cli_local`。该路径使用原版 CLI 的供应商账户和配置，独立的已授权账户回合与私有配置隔离待验。受审会话组合的回环覆盖选定的自带供应商连接。真实供应商请求须在已获授权的私有环境另验。

## 统一回归

两种架构先以 `rustc -vV` 记录原生 host。Apple 芯片需要系统 Python 3、Seatbelt 和无凭据的受审安装目录树，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向该目录。记录入口的 `--version` 输出并核对三个合同摘要。Intel 的选模拒绝用例无需制品暂存树。下列入口在每个架构预期精确命中 1 项，运行两个隔离连接场景。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_trae -- --ignored --exact --nocapture
```

保存实际源码版本、命令、退出码和命中数，以及脱敏的 `acp-bound-runtime` 与 `acp-bound-result`。Apple 芯片首次运行还须确认同一调用 ID、工具正文和撤权错误片段符合当前原生运行结果。
