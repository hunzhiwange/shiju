# Codex CLI Windows 模型连接静态记录

| 原生 Rust host | 固定候选引擎 | 候选 `codex.exe` SHA-256 | 生产合约 |
| --- | --- | --- | --- |
| `x86_64-pc-windows-msvc` | `@openai/codex@0.165.0-win32-x64` | `d4b2e6a054ea1dfe53217f9d8942c5f8a9f4b76171a1e0bb76ced5759915300a` | `pending` |
| `aarch64-pc-windows-msvc` | `@openai/codex@0.165.0-win32-arm64` | `f8a536fc74dc05de2ea84c0fff9f92e95fd78e076cc0dc578c837f6ff00daa1d` | `pending` |

两架构共用 Codex ACP `2.5.0`。Windows 补丁后的候选 `dist/index.js` 摘要为 `289ef5606eb359f7498faed83234a18562442e966480987a003e11c046cb6d37`。现有安装器需要有受审 PE 入口的 ZIP，候选 ACP 入口为 JavaScript，仍需绑定原生 Node、桥脚本和对应架构的引擎树，再经正式私有安装和进程隔离入口启动。私有模型配置的 Windows 租约当前只接入 GLM，Codex 的独立历史目录已有 DACL 和重解析点校验。工作台的受管 Codex 入口当前只在 macOS ARM64 编入。 [合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/codex.json) · [前序制品与隔离](../../windows/codex.md) · [私有启动租约](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [工作台入口](../../../../../crates/vw-agent/src/gateway/api/handlers/cli_workbench/terminal/native.rs)

旧 `stream_inner` 对所有绑定连接的 ACP 请求返回 `Use the official client's local model source for this connection`。当前公共入口按已审平台驱动及绑定模型的原生协议准入，Codex 客户端分派为 Responses。受管启动使用 `cli --shiju-model-source`，将单次启动的回环配置与会话私有历史分开，供应商认证由网关持有。Windows 在进入该分支前受安装合约门控，两种模型来源均关闭。 [当前准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Codex 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codex.rs)

| 场景 | 两架构静态预期 | 预期上游推理请求数 |
| --- | --- | --- |
| 回环 API key，Responses → Responses | 供应商连接独立建立并选中。Codex 会话选模以 `UnsupportedCli` 拒绝，原因是缺少受审 Windows 制品。 | 0 |
| ChatGPT GPT-6.1 Sol，Responses → Responses | 当前生产网关在连接阶段返回 `unsupported model connection method`。任务 6 的 Windows 本机授权开放之后，仍需单独通过 Codex 运行时门控。 | 0 |
| `cli_local` | 生产启动门控拒绝。待受审 Windows 运行时就绪后，用单独授权的原生配置复验。 | 待取证 |

独立双架构夹具使用已登记的 `acp_bound_windows_codex`。两个拒绝场景都先于启动，因此没有填写受审运行时元数据。共享提交 `20f8c0ed88` 已消除此解析阻塞：`parse_card` 通过 `validate_prelaunch_rejections` 允许仅断言 connection/selection 拒绝的场景省略运行时；`run` 在无运行时时不读取 `SHIJU_ACP_BOUND_RUNTIME_ROOT`、不复制或校验制品，仍走正式网关场景。涉及启动的场景继续要求已安装受审制品。共享合约断言也覆盖无运行时选模拒绝可解析、改为 chat 阶段则拒绝的边界。Windows 单测覆盖 Responses 分派和两种模型来源的安装门控，现有两项私有历史 DACL 用例仍在同一过滤范围。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/codex.json) · [公用入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codex_windows_tests.rs) · [ChatGPT 门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

## 统一回归

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_codex_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_codex -- --ignored --exact --nocapture
```

单测过滤在每架构预期命中 4 项。当前端到端过滤在每架构预期命中 1 项，包含两个独立拒绝场景。受审制品与隔离接入后，从正式聊天入口验收原生供应商 Responses，覆盖两轮、工具 namespace、同一工具调用 ID 与结果回放、终帧、会话重开后的私有历史、取消和撤权。错来源和撤权后要求上游零新增请求。工作台、`cli_local` 和获授权的 ChatGPT 真实账户各自留证。

本轮只核对源码与前序静态制品记录，并编写夹具和单测。Cargo、红绿灯、单测、Windows 回环和真实账户均未执行，实际测试数为 0。两架构均待采集 OS、Rust host、源码版本、Node 与 CLI 版本、制品摘要、命令退出码、命中数、实际协议、脱敏认证布尔值和执行分支。

## 2026-12-03 接续核对

- 既有交付 `b4369ad5cb` 的双架构拒绝夹具和四项 Windows 单测仍在正式入口接线，未重复补写。上述共享解析阻塞已排除，两个拒绝场景属于待统一回归分支，可独立于安装制品执行；本轮未执行它们，不能视为拒绝回执。
- 正向 Responses、`cli_local`、恢复、工具往返、取消和撤权仍阻塞于前序 Windows 深度接入任务 31／任务 53 的交付：两架构 `codex.json` 仍为 `pending`，只有候选 ACP 和引擎摘要，缺少受审 Node、ACP 桥与完整引擎树绑定的可安装入口及正式安装身份。不能用 PATH 上的 Node、npx 或单独的 `codex.exe` 替代 ACP 入口。
- 私有模型租约 `new_for_agent` 的 Windows 分支仍只允许 `glm-acp-agent`；工作台 `managed_codex` 仍仅在 macOS ARM64 编入。须由前序在同一受审安装身份下交付私有租约、启动与 Job 隔离接线，随后本卡消费正式入口补正向夹具。现有 DACL 历史函数不能代替这些缺口。
- ChatGPT 单独依赖任务 6 的 Windows 本机授权与隔离回执。当前 `available_locally` 的 Windows fixture 放行仅受 `cfg(test)` 控制，集成验收特性不能据此宣称正式连接可用；仍保留连接阶段拒绝预期。普通 API key 的拒绝分支不依赖该授权。
- 本轮只做静态核对和文档更新，未运行 Cargo、测试或实机验收，实际测试数为 0。任务整体保留已阻塞；可执行的拒绝分支待统一回归，正向分支所缺输入如上。
