# OpenClaw · Windows 模型连接静态记录

2026-12-03 静态复核。Cargo、单元测试、红绿灯、Windows 原生回环和真实账户均留待统一回归。实际执行用例数为 0，无运行退出码或脱敏认证回执。

| 原生 Rust host | 固定候选 | 生产合约 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | OpenClaw 2026.10.10、Node 24.22.3 x64、fs-safe、proc-safe、ConPTY、sqlite-vec | `pending` |
| `aarch64-pc-windows-msvc` | OpenClaw 2026.10.10、Node 24.22.3 ARM64、fs-safe、proc-safe、ConPTY | `pending` |

候选入口为 `bin/node.exe node_modules/openclaw/openclaw.mjs acp`。两架构共用的 `openclaw.mjs` 合约 SHA-256 为 `469e60c9f60b615ff71c985a54238ee532a8f949866d76aebe7d6e4bc7219902`。该摘要取自固定候选合约。两个架构均缺少经审核的完整 ZIP，正式发现返回空，`session_model` 和 `cli_local` 保持关闭。 [前序 Windows 任务 47](../../windows/openclaw.md) · [双架构制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/openclaw.json)

共享提交 `5fe52fb082` 将旧版 `stream_inner` 对 ACP 绑定连接的统一拒绝改为按平台能力和供应商授权路由准入。当前 OpenClaw 驱动的 ACP stdio 进程桥接独占回环 Gateway，后者使用 `openai-completions` 和会话短期令牌连接私有中继。主模型、图像模型和辅助代理指向绑定别名，备用模型为空。驱动要求命令文件名为 `openclaw`、基础参数为 `acp`，与 Windows 候选入口有差异。前序提交 `aa946bfdf8` 已为 Windows 私有状态目录接入 `DirectoryGuard::open_private`，验证所有权、受保护 DACL 和重解析点并持有目录句柄；四个状态目录用例已编写但未执行。当前 `AcpLaunchProfile::new_for_agent` 的 Windows 私有启动目录仅允许 GLM 和 Kimi，仍不包含 OpenClaw；`OwnedGateway::start` 在非 Unix 提前拒绝，独占 Gateway 的 Windows Job 进程树托管仍待共享接线和取证。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [会话配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw.rs) · [Gateway 生命周期](../../../../../crates/libs/llm-runtime/src/acp/model_source/gateway.rs)

| 场景 | 两架构静态预期 | 推理请求预期 |
| --- | --- | --- |
| 原生 API key，Chat → Chat | API key 连接独立建立和选择。正式选模按 `UnsupportedCli` 拒绝；驱动路由对照覆盖 `chat/completions`、Bearer、流式及工具能力。 | 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前网关在创建 ChatGPT 连接时拒绝。待任务 6 原生授权就绪后，需重新核对正式拒绝阶段。独立路由对照预期 `ConversionUnavailable`。 | 0 |
| `cli_local` | 当前缺少受审制品。安装和隔离就绪后使用专用本机配置与私有 Gateway 补验。 | 待取证 |

## 统一回归

双架构夹具记录两个启动前拒绝场景，`runtime` 为空。预登记用例 `acp_bound_windows_openclaw` 已指向该夹具。共享提交 `20f8c0ed88` 已接入 `validate_prelaunch_rejections`：无制品时只接受 `connection` / `selection` 拒绝，其他阶段和正向用例仍要求受审制品。共有解析器单测已有无制品拒绝及改为 `chat` 阶段后拒绝的对照，本卡两个场景符合该静态合同，不再将解析器列为实施阻塞。该入口及本卡拒绝场景尚未运行，留待任务 136 统一回归。 [独立夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/openclaw.json) · [已登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 驱动单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw_windows_tests.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_openclaw_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_openclaw -- --ignored --exact --nocapture
```

每个原生目标预期命中 7 项驱动单测（原有 3 项及前序新增的 4 项状态目录用例）。集成入口预期命中 1 项，包含两个独立拒绝场景；此分支可独立于受审制品和 ChatGPT 正向授权回归。制品与隔离就绪后，从正式聊天入口补验空选集、挂载、撤除、相同工具调用 ID 与结果的两轮回放、取消、撤权后零新增推理请求，以及桥接进程和 Gateway 关闭。复用合成探针验证原生 Chat 供应商分支。真实账户单独取证。 [前序 Windows 探针](../../windows/openclaw.md) · [Chat 正向夹具参考](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/openclaw.json)

分别记录实际 OS、Rust host、源码版本、制品版本与摘要、命令与退出码、有效用例数、请求协议和脱敏认证布尔值。零推理请求的协议和认证记为不适用。合同拒绝、运行条件缺失、回环成功与获授权的真实账户成功分别留证。

## 本轮阻塞边界

- API key 的启动前选模拒绝、ChatGPT 的连接阶段拒绝和七项驱动合同/状态目录用例均已写齐；本轮不重复新增测试，不变更共有生产入口。任务 6 已实施 Windows 私有授权基础并标记待回归，生产 `available_locally` 仍要求 Unix，因此本卡 ChatGPT 连接拒绝预期保持不变。
- 正向 `session_model` / `cli_local` 仍缺双架构完整受审 ZIP（URL、摘要、逐文件清单和 Node 启动身份），以及 OpenClaw 私有启动目录、固定 Node/脚本入口与独占 Job Gateway 的共享接线。候选 npm 包不能替代完整受审运行树；PATH/npx 和已有共享 Gateway 不能满足固定身份与会话独占合同。
- 本卡保持已阻塞，仅限上述正向实施分支。取得前序 Windows 任务 47 的受审制品及共享入口交付后再接续；已有负向分支直接交任务 136 统一回归。本轮未运行 Cargo、测试或实机验收，有效用例数为 0。
