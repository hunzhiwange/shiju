# Codex CLI Linux 模型连接静态记录

源码核对基线为 `bc0d7b2712`。前序任务 12 固定 Codex ACP `2.5.0`、Codex CLI `0.165.0` 和正式安装入口 `config/acp-runtime/codex-2.5.0-linux-cli-v1/codex-acp`。注册表以空参数发现该启动器，复核启动器、桥接代码和原生引擎的摘要及 ELF 架构。下表为源码和清单推导的预期摘要。 [固定制品清单](../../../../../patches/acp-model-source/codex/linux-engine.json) · [注册表](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/codex.rs) · [前序 Linux 探针](../../mcp-acceptance/linux/codex.md)

| 原生 Rust host | 启动器 SHA-256 | 原生引擎 SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `09845f639883e7ec9fdb2d57acacec945520aebc6a7cfeb44abe122c8f719bab` | `c06a67fd8ac76508dc78bd99ce20c9f317b8d568beda59485f3f4134df9962d5` |
| `aarch64-unknown-linux-gnu` | `e9bcf380bae8ebadd2b23411458fd9b6c0aebcb985889352f54f506f3c150ac4` | `b32ece31af06440da980b733fb8fefdd1f193439595fda84096f1caaceec543f` |

## 生产分支与验收预期

- 旧版 `stream_inner` 对所有 ACP 绑定连接统一返回 `Use the official client's local model source for this connection`。共享提交 `5fe52fb082` 改为按适配器、连接和原生协议校验。Codex 的客户端协议固定为 Responses。Linux 注册表将固定制品登记为 `ReviewedLocal`，受管启动分派缺少经验证的 Linux Codex 驱动。两个架构的正式网关夹具分别用 API key 和回环 OAuth ChatGPT 连接选模，均预期在选模阶段返回 `UnsupportedCli` 且推理请求数为零。此时实发推理协议与认证布尔值不适用。 [选模检查](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/codex.json)
- `cli_local` 通过固定入口使用独立 Codex 配置。前序网关探针提供隔离 Responses 回环，可核对实际引擎、模型、两轮响应、取消后继续及网关重启恢复。登录和真实供应商请求需另用获授权的独立配置验收。 [前序 Linux 探针](../../mcp-acceptance/linux/codex.md)
- 受管候选使用 `cli --shiju-model-source`。驱动按会话引用区分私有历史与单次启动的中继配置。前序候选探针覆盖合成凭据绑定、带历史续轮、取消和更换凭据后的恢复。正式回环正向路径待 Linux 受管启动隔离获得回执后复验。届时须核对工具 namespace、同一调用 ID 及结果回放、Responses 终帧、两轮回复、会话重开后的私有历史、取消和撤权后零新增请求。真实 ChatGPT 账户与回环 OAuth 各自留证。 [Codex 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codex.rs) · [候选探针](../../../../../scripts/acp_skill_coexistence/codex_linux_acceptance.py)
- 工作台受管 Codex 的固定引擎启动与恢复入口当前仅编入 Darwin ARM64。Linux 没有对应的工作台受管启动合同，正式 ACP 回环与候选探针回执均不能用于发布该工作台能力。 [工作台入口](../../../../../crates/vw-agent/src/gateway/api/handlers/cli_workbench/terminal/native.rs)

## 统一回归

本轮未执行红绿灯、Cargo、单元测试、回环或真实账号验收，实际命中 0 项。两种原生目标的实际 OS、Rust host、版本与摘要、退出码及执行分支待采集。

在各目标机用 `rustc -vV` 核对 host，按前序入口安装固定制品，核对本机 Node 与原生 Codex 版本及摘要。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向保留上述正式路径的无凭据安装树。端到端命令在每个架构预期命中 1 项，执行两个隔离的选模拒绝场景。模型来源门控和 Responses 协议单测预期命中 2 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_codex_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_codex -- --ignored --exact --nocapture
```

归档实际 OS、Rust host、源码版本、制品版本与摘要、命令、退出码、命中数和脱敏回执。正式拒绝场景记录实际拒绝阶段和零推理请求。正向回环及获授权账号记录实际协议、认证布尔值和执行分支。
