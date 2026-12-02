# Stakpak Linux 模型连接静态记录

| 原生 Rust host | 0.3.88 固定归档 | 合同中的可执行文件 SHA-256 | 原生状态 |
| --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `stakpak-linux-x86_64.tar.gz` | `5329d4d44afbc9df57d4c99fd9f066750bce81c73d0e459171e6610640321663` | 回环和获授权账户均待验 |
| `aarch64-unknown-linux-gnu` | `stakpak-linux-aarch64.tar.gz` | `0e549ba092f298ba7bebc57da1da8a8cb47ab9a71acbaca5d896a233d0c7c3c1` | 回环和获授权账户均待验 |

正式安装入口为 `config/acp-runtime/stakpak-0.3.88-linux-cli-local/stakpak`，固定参数为 `acp`。任务 43 的 overlay 清单固定审批与桥接补丁摘要。双架构仍缺带可信摘要的受审候选入口、ACP 和 MCP 进程隔离及正式模型绑定。Linux 驱动表未注册 Stakpak 的 `session_model`，共享启动配置也会在写入私有配置前拒绝 Linux。 [固定制品合同](../../../../../patches/acp-model-source/stakpak/linux-cli.json) · [候选合同](../../../../../patches/acp-model-source/stakpak/linux-managed-overlay.json) · [驱动表](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Stakpak 启动配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/stakpak.rs)

共享提交 `5fe52fb082` 将聊天入口对已绑定 ACP 连接的统一拦截改成启动和协议校验。当前 Linux 网关在查询已绑定模型前，按模型来源能力返回 `UnsupportedCli`。前序 Linux 探针的 HTTP 断言已更新为当前网关反馈。 [网关选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [Linux 探针](../../../../../scripts/acp_skill_coexistence/stakpak_linux_acceptance.py)

- API key 的 Chat → Chat 协议匹配。两架构独立夹具预期在选模阶段拒绝并断言上游推理请求数为零。受审启动交付后，补正式聊天的两轮回复、工具调用 ID 和结果回放、取消及连接撤权后的零新增请求。 [绑定连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/stakpak.json)
- ChatGPT GPT-6.1 Sol 的 Stakpak 客户端仍使用 Chat，所选连接的上游为 Responses。共享中继支持普通流式文本和工具的 Chat → Responses 转换。当前夹具也预期在 Linux 选模阶段拒绝且上游推理请求为零。平台解阻后，按实际模型能力和账户合同验证可兑现的请求。若合同拒绝某个组合，记录具体原因及零上游请求。 [客户端协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [转换与账户合同](../../../../../crates/libs/model-transport/src/routing_selection.rs)
- `cli_local` 对照沿用前序原版探针，需当前会话的全访问授权。探针使用独立 HOME 下的 `.stakpak/config.toml` 和 `.stakpak/cache/models.json`，以 `local` profile 的 `shiju-session` 自定义 provider 请求回环 `/v1/chat/completions`。两轮回复、只读工具及同一 ID 的结果回放、取消后续轮、撤销全访问授权后零新增请求均待原生运行。原生来源由本地配置授权，绑定连接的撤权场景适用于 `session_model`。 [私有探针配置](../../../../../scripts/acp_skill_coexistence/stakpak.py) · [前序验收入口](../../mcp-acceptance/linux/stakpak.md)

本轮未执行 Cargo、单元测试、红绿灯或实机验收。统一回归时在两种 GNU Linux 原生主机上分别运行 `rustc -vV` 并核对 Stakpak 版本。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向对应的无凭据安装目录树。每架构预期命中一项集成测试，分别覆盖两个连接的选模拒绝。记录源码提交、原生 host、制品版本和实测摘要、命令、退出码、命中数、实际分支以及可用的脱敏协议与认证布尔值。实际未发请求的分支记录零请求，协议和上游认证填不适用。真实账户回执仅在获授权环境单独收集。

## 2026-12-03 接续核对

本轮以工作区基线 `7478a8535b` 及当前文件核对，未将历史提交号当作已验收依据。前序任务 43 的编号文件已清理，其交付以当前固定制品合同、安装解析器和前序验收记录为准。原版双架构归档及入口摘要已齐，不再列为安装实施阻塞；受管 overlay 清单仍只有审批及桥补丁摘要，没有任一 GNU 架构的候选 ELF 摘要或正式安装入口。`linux_driver` 未登记 Stakpak，`validate_linux_session_model_target` 和 `stakpak::configure` 仍拒绝受管启动。现有通用私有 provider 判定不能代替 Stakpak 的 Linux 文件、网络及 MCP 进程隔离交付。

| 分支 | 当前状态 | 后续所需输入或动作 |
| --- | --- | --- |
| 双架构 API key Chat 与 ChatGPT 连接选模拒绝 | 实施齐全，待统一回归 | 各自原生主机及固定原版安装树；运行下列集成入口，确认 selection 拒绝和零上游请求 |
| 原版与显式 overlay 的直接受管配置拒绝 | 单测已写齐，待统一回归 | 下列 `acp_linux_stakpak_` 过滤预期命中 5 项；新增原版入口对照，确认不会因已有 CLI 安装而写入中继私有配置 |
| 原版 `cli_local` 全访问及撤权对照 | 前序探针已写，待统一回归 | 两种 GNU 原生主机；沿用前序 Linux 验收入口的独立 HOME 与回环，不依赖受管候选 |
| `session_model` API key Chat 正向链路 | 实施阻塞 | 前序交付双架构受审候选 ELF、版本与摘要、正式发现入口、ACP 文件/网络隔离及 MCP 启动隔离合同，再由共享 driver 所有者接线 |
| `session_model` ChatGPT 正向链路 | 同一受管实施阻塞；账户回执另待授权环境 | 受管交付后先按模型合同跑 Chat → Responses 回环，再在已授权账户环境留存回执 |

不能把原版 `cli_local` 的摘要或本机配置当作受管制品的等价路径，也不能把候选桥脚本单测当作正式聊天成功。当前不新增生产放行；原版入口与 overlay 的配置拒绝共用断言，均检查拒绝后不存在 `.stakpak` 配置目录、运行目录环境变量和会话模型 ID。两个架构结论仍各自缺运行证据。本轮仅补写原版入口的拒绝单测，未运行任何测试或实机探针。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_stakpak_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_stakpak -- --ignored --exact --nocapture
```
