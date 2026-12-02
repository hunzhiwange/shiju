# Harn Linux 模型连接静态记录

| 原生 Rust host | Harn 0.10.201 候选 | 正式制品与回执 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 固定源码构建 GNU x64 引擎 | 缺同架构受审引擎摘要、固定入口发现及原生隔离回执 |
| `aarch64-unknown-linux-gnu` | 固定源码构建 GNU ARM64 引擎 | 缺同架构受审引擎摘要、固定入口发现及原生隔离回执 |

Linux 深度接入任务 25 固定源码 `4914194ae9f56b0046210ca90ef6f927988e727e`。候选目录为 `harn-0.10.201-model-source-v5-linux`，入口 `harn` 的契约 SHA-256 为 `c27063ec7feb7fd69811b5cdc99a0a819e265a7f63b8a9baaa14632a109b2258`。候选启动器无外层参数，内部调用 `harn-native serve acp --session-environment isolated`。引擎摘要由各架构构建收据提供，仍待受审。正式 Linux 安装 profile 为 `Unavailable`，驱动表未注册 Harn，两种模型来源均保持门控。 [制品合同](../../../../../patches/acp-model-source/harn/linux.json) · [Linux 安装 profile](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/harn.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [前序静态记录](../../mcp-acceptance/linux/harn.md)

共享提交 `5fe52fb082` 将聊天入口的统一拦截改为按受审驱动和绑定协议准入。Harn 驱动固定为 Chat，候选探针通过私有 Provider 配置向回环发送流式 `/v1/chat/completions`。受管路径要求工具能力，启动前核对受审入口并拒绝自定义参数、环境及项目 Provider 覆盖。选中 Provider、pipeline、状态目录及会话中继令牌属于私有启动配置，供应商凭据留在网关。当前 Linux 启动在写入这些配置之前被拒绝。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Harn 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/harn.rs) · [候选探针](../../../../../scripts/acp_skill_coexistence/harn_linux_acceptance.py)

- API key 的 Chat → Chat 协议匹配。夹具预期当前生产选模以 `UnsupportedCli` 拒绝，回环上游零推理请求。具备受审 Linux 安装和隔离后补正向回环，核对两轮回复、同一工具 ID 与结果回放、取消关闭上游流、撤权或错误来源后的零新增请求。
- ChatGPT GPT-6.1 Sol 的 Chat → Responses 在当前绑定合同下不适用。当前夹具断言更早的 Linux 选模门控及零推理请求。待具备受审驱动后另验实际协议拒绝。
- 现有 Linux 能力表对 `cli_local` 也返回 `UnsupportedCli`，没有正式原生配置对照可运行。

## 统一回归

双架构选模拒绝夹具已对应预登记的 `acp_bound_linux_harn`。2026-12-03 复核共享提交 `20f8c0ed88`：共有解析器已允许非数字员工的 Bound 场景省略 runtime，通过 `validate_prelaunch_rejections` 限定为连接或选模阶段拒绝；回复和聊天阶段拒绝仍须制品。Harn 两种架构的 API key、ChatGPT 用例均为选模拒绝，旧 `missing reviewed runtime metadata` 阻塞已消除。无 runtime 时入口不读取 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，真实网关选择拒绝分支仍检查预期错误和零上游推理请求。该负向用例已实施、待统一回归，可独立于候选安装推进。五项 Linux 单测已由现有 Harn 驱动测试模块登记。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/harn.json) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Linux 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/harn_linux_tests.rs)

在两种原生 GNU 主机分别用 `rustc -vV` 核对宿主。单测过滤预期命中 5 项。定向集成命令预期命中 1 项，内含两种选模拒绝。分别保存仓库版本、原生 host、命令、退出码、实际命中数和脱敏请求结果。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_harn_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_harn -- --ignored --exact --nocapture
```

本轮执行 0 项测试。红灯、绿灯、候选实机回环与真实账户均待验，目前无原生退出码、实际请求协议或认证布尔值。真实账户回执仅在获授权的私有环境采集。

## 本次接续结论（2026-12-03）

本次只静态核对现有实现、夹具、正式入口和前序交付，不新增重复代码或测试。任务 25 编号卡已清理，按当前生产 profile、候选契约和前序静态记录核对交付；卡片删除不等于取得原生验收回执。当前工作区没有 `target/acp-linux-evidence`，Linux profile 仍为 `Unavailable`，驱动表没有 Harn 注册，不能以候选 launcher 摘要代替原生引擎审查。

- 可独立推进：两种 GNU 原生架构各运行五项门控单测和一项集成用例（含 API key、ChatGPT 两个选模拒绝场景）。无需候选制品、真实账户或付费请求；本次未运行。
- 正向实施仍受阻：每种 GNU 架构分别缺固定源码的受审 `harn-native` 引擎摘要、同架构构建收据、正式入口发现及隔离回执。前序负责补齐冷安装、失败重试和流式会话隔离证据；随后由共有驱动所有者按同架构证据接入正式 profile 与 Linux driver，本卡再补正向夹具及工具回放、取消和撤权回归。现有候选直连探针提供协议对照，无法替代正式网关的受审入口。
- 真实账户分支继续等待私有环境的明确授权及脱敏回执；不阻断上述负向回归。未宣称正向连接、Chat → Responses 协议拒绝或真实账户已经通过。
