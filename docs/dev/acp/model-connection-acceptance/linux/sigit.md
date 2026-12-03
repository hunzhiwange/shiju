# siGit Code Linux 模型连接静态记录

| 原生 Rust host | siGit Code 1.7.10 私有候选 | 正式安装与隔离 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | GNU ELF，`e_machine=62` | 缺受审入口、制品摘要、安装回读和网关原生隔离回执 |
| `aarch64-unknown-linux-gnu` | GNU ELF，`e_machine=183` | 缺受审入口、制品摘要、安装回读和网关原生隔离回执 |

Linux 深度接入任务 41 固定候选入口为 `sigit-1.7.10-model-source-v6/sigit --acp`。清单固定源码归档、宿主边界、Linux Skill 和 Linux MCP 补丁的摘要。每架构的 ELF 摘要由对应 `build-receipt.json` 提供。旧版正式 Linux 安装 profile 为 `Unavailable`，默认命令及参数为空。旧版 Linux 驱动分派未注册 siGit，`session_model` 和 `cli_local` 均返回 `UnsupportedCli`。现有 Linux 门控单测覆盖正式发现、手工入口和显式 Skill/MCP，本卡补充固定参数的启动拒绝和客户端协议断言。 [前序 Linux 记录](../../mcp-acceptance/linux/sigit.md) · [候选清单](../../../../../patches/acp-model-source/sigit/linux.json) · [安装 profile](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/sigit.rs) · [Linux 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/sigit_linux_tests.rs)

旧聊天流对 ACP 绑定连接统一拒绝。共享提交 `5fe52fb082` 将准入改为检查平台受审驱动、绑定协议和模型能力。siGit 客户端协议固定为 Chat Completions。受管配置要求精确的 `--acp`、工具能力与带端口的私有 HTTP 回环根地址，`OPENAI_BASE_URL` 指向回环的 `/v1`，`OPENAI_API_KEY` 使用会话中继令牌，供应商凭据由网关持有。`SIGIT_CONFIG_DIR` 使用独立状态目录，Unix 检查目录所有者、`0700` 权限和符号链接。正式 Linux 在写入该配置之前触发平台门控。 [准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议和驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/sigit.rs)

- **API key**。Chat → Chat 符合客户端协议。两架构的夹具从正式网关选择合成连接后，预期触发 `UnsupportedCli`，上游推理请求为零。受审安装和隔离到位后才能确认正式聊天入口的两轮回复、同一工具调用 ID 与结果回放、取消关闭上游流、错误来源或撤权后零新增请求。
- **ChatGPT**。GPT-6.1 Sol 对照使用 Responses。两架构夹具使用回环授权，预期同样先触发选模的平台门控，推理请求为零。当前生产绑定准入要求原生协议匹配，补齐正式 Linux 准入后需单独复验协议拒绝。真实授权账户待在私有环境取证。
- **本地来源**。正式 `cli_local` 当前关闭。任务 41 的私有候选探针使用独立配置和状态目录访问流式 `/v1/chat/completions`，包含会话续轮、取消和工具回放。候选回环有待双架构运行，正式网关原生配置对照还需完成受审安装与隔离。 [候选探针](../../../../../scripts/acp_skill_coexistence/sigit_linux_acceptance.py) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/sigit.json)

## 统一回归

2026-12-03 静态复核：预登记的 `acp_bound_linux_sigit` 已对应独立夹具。共享提交 `20f8c0ed88` 已补齐无制品场景：共有解析器通过 `validate_prelaunch_rejections` 将缺省 runtime 限定为连接或选模拒绝；隔离子进程只在提供 runtime 时回读制品，缺省时记录 `artifact=unavailable`。因此旧的 `missing reviewed runtime metadata` 阻塞已消除。两个选模拒绝用例均走正式网关并断言 `inference_requests=0`，无需安装候选或设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，当前状态为待统一回归，尚未获得通过回执。正式正向场景仍缺任务 41 的双架构受审制品、安装回读与网关原生隔离证明；Linux profile 和驱动分派仍保持关闭。手工入口、私有候选和本地来源不能替代这些输入，正向分支保留阻塞。 [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs)

在两种原生 GNU 主机分别执行 `rustc -vV`。单测过滤预期命中 5 项，集成过滤预期命中 1 项，包含两个独立的拒绝场景。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_sigit_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_sigit -- --ignored --exact --nocapture
```

本轮执行 0 项测试。红灯、绿灯、两架构原生回环和真实账户均待回归。归档实际 OS、Rust host、源码提交、制品版本与摘要、退出码、命中数、已执行分支和脱敏回执。选模拒绝回执记录推理请求数，推理协议和认证布尔值留待有实际推理请求时采集。

## 2026-12-03 前序扩围后的当前实现

已提供v7只读聊天固定源码制备、完整输出身份合同和受限生产启动，详见[前序接续](../../mcp-acceptance/linux/sigit.md)。此前关于`Unavailable`和未登记驱动的描述为旧基线：当前profile为受审表为空的`Derived`，已登记的条件驱动返回`None`，生产能力仍关闭。新增门控测试后，`acp_linux_sigit_`预期命中5项。

源码已生成于`target/acp-sigit-inputs/readonly-v7-final/source`，树摘要为`a5c1145f067fc6b9ad5c38381f323b94ad30d473dc0d4a2fda450a2735051c21`。尚无原生ELF、受审引擎/加载器/库摘要和隔离回执，不把源码制备计为正式会话成功。正向夹具需消费后续逐架构受审输出；当前两组选模拒绝可独立统一回归。
