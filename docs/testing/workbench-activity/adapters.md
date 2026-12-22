# 协议适配器的入口与轮次证据

基线为 ShiJu `96763c14f0`。本次只整理仓内记录，未运行验证或采集新会话。五项均无可用于原生状态识别的 PTY 样本。以下“仅协议”限定于列明版本的已审入口，不外推到同品牌的其他程序。除 GLM 外，公共 ID 与标题相同。

- [安装配方](../../../crates/libs/app-lifecycle/src/native_cli/agents_adapters.rs) 与 [发行物验收记录](../../shiju/agent-apps/acp-native-cli/agents_adapters.md) 给出 macOS arm64、x64 的程序及首装、升级版本。
- 受管版本取自 [macOS 连接夹具](../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/) 中各键同名 JSON 的 arm64 项，入口另见 [受管清单](../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json)。下文驱动文件相对 `crates/libs/llm-runtime/src/acp/model_source/drivers/`。
- ACP stdio 按 JSON-RPC 消息区分会话、请求和响应。屏幕列×行、标题和底部区域均不适用。建会话后按当前轮 `session/prompt` 跟踪执行，未决的 `session/request_permission` 表示等待。按请求 ID 清除已应答项，仍有未决项就保持等待。轮次响应结束本轮，进程退出优先。历史回复里的问句不构成新的交互请求。

[ACP 外部组](acp.md) 的 Unix 用例 `cli_workbench_acp_external_activity_by_backend` 隔离网关上游。下列五键均待统一执行，未取得本轮产品实机或线协议回放结果。每键按平台尝试 L（`cli_local`）和 S（`session_model`），不可用来源预期返回 400。每个可用来源的首个会话依次覆盖双审批后继续并完成、拒绝后取消、第三轮断流，第二个会话在等待中停止。迟到事件不得覆盖终态，列表与项目快照应一致，ACP 的 `agent_activity` 应为空。Windows 未覆盖。

按[准入表](admission.md)，五项均无工作台原生启动授权。macOS 用例 `cli_workbench_native_adapters_admission` 仅模拟同名程序可见，预期扩展目录含 NativeCli，工作台隐藏、不可选，有无首条提示都返回 422。该用例待统一执行，不能证明真实启动或终端支持。无获准的交互路径，未接入 PTY 分派，未编写或运行 `cli_workbench_activity_adapters_live_turns`。以下反例均为误报风险。

## aionrs

- **入口依据**　归档交付普通 CLI `aionrs`。`aionrs.rs` 要求受审的无参 `aionrs-acp`，由桥接器对接引擎的 `--json-stream`。该参数选择 NDJSON，不能据此推断普通 CLI 的输入布局。
- **版本与平台**　macOS 安装 0.2.0 → 0.2.10。arm64 受管引擎 0.2.11，来源提交 `8e61a903`。
- **工作信号**　[引擎探针](../../../patches/acp-model-source/aionrs/probe.py) 中 `ready` 后发送 `message`，用 `msg_id` 关联当前轮。
- **交互与结束**　`tool_request` 按 `call_id` 等待一次性 `tool_approve` 或 `tool_deny`，同轮 `stream_end` 收尾。错误和提前 EOF 单列。
- **反例**　旧轮的结束帧、启动时的审批能力声明均不能改变当前轮状态。
- **协议证据**　Unix 外部组 `aionrs`，Linux 禁 L，S 按平台。引擎 NDJSON 仅说明桥接内部时序，待补同版 ACP 审批、取消和提前退出记录。
- **终端结论**　普通 CLI 尚缺证据。待补 0.2.10 的交互启动分支及连续两轮输入区样本，勿套用桥接器事件。

## corust-agent

- **入口依据**　归档取 `corust-agent-acp`。`corust.rs` 接受空参数，通过配置启动同名受管程序。清单另存原版为 `corust-agent-native`，改名不代表有终端子命令。
- **版本与平台**　macOS 0.5.1 → 0.6.0，均握手为 `corust-acp 0.1.0`。arm64 0.6.0 原版摘要前缀 `a2a644a8`。
- **工作信号**　[0.6.0 探针记录](../../dev/acp/mcp-acceptance/corust-agent.md) 分开记录建会话、提示请求和模型调用。
- **交互与结束**　真实写入触发权限请求，允许后仍受路径限制，拒绝后未写入。短提示返回 `end_turn`。[桥接探针](../../../patches/acp-model-source/corust-agent/probe.py) 另区分 `cancelled`。
- **反例**　`--help` 空输出、退出码 0 和固定握手版本均无法证明进入了交互界面或完成工作。
- **协议证据**　Unix 外部组 `corust-agent`，可 L，S 按平台。0.6.0 的写入审批与短提示结束有独立记录，待补同会话取消、再提交和断连。
- **终端结论**　当前无法准入原生终端。发行物仅确认了 ACP 行为，空帮助不足以排除其他分支。待补同摘要程序的命令分派依据及同会话连续轮次。

## deepagents

- **入口依据**　npm `deepagents-acp` 将同名命令指向 `dist/cli.js`。[固定包审阅](../../shiju/acp-model-source/native-help/provider-config.md) 区分 JS 适配器与独立 Python CLI。`deepagents.rs` 从空参数追加 `--model`、`--workspace`，两者均为配置项。
- **版本与平台**　macOS 安装 0.1.46 → 0.1.47。arm64 受管包 0.1.42。
- **工作信号**　[接入记录](../../dev/evidence/acp-onboarding-deepagents.md) 有同会话两轮及两次模型请求，按各自提示轮归属。
- **交互与结束**　[工具夹具](../../../patches/acp-model-source/deepagents/mcp_test.py) 处理权限请求后等待 `end_turn`。受管保护层分别处理允许、拒绝、取消和未知选项，工具获准后仍需宿主允许写入。
- **反例**　`--version` 回显、历史工具名及 Python CLI 的静态提示符均不能标记 JS 进程在等待。
- **协议证据**　Unix 外部组 `deepagents`，可 L，S 按平台。已有双轮记录，待补安装版权限异常后再提交、取消与等待中退出。
- **终端结论**　受管 JS 入口已证实仅协议。待补两个安装版的命令分派和权限异常后下一轮记录，不继承 Python 的终端能力。

## dirac

- **入口依据**　npm `dirac-cli` 交付 `dirac` → `dist/cli.mjs`，普通命令与 `--acp` 分流。`dirac.rs` 接受 `--acp` 或 npx 参数 `-y dirac-cli@0.5.24 --acp`，再追加 `--config`。
- **版本与平台**　macOS 安装 0.6.5 → 0.6.6。arm64 受管 0.5.24 使用 `dist/shiju-dirac.mjs`。
- **工作信号**　[0.5.24 接入记录](../../dev/evidence/acp-onboarding-dirac.md) 有同会话双轮及同进程加载，加载历史不启动新轮。
- **交互与结束**　写工具请求权限，`allow_once` 后继续宿主读写，拒绝无写入。活动轮可返回 `cancelled`，下一轮可正常 `end_turn`。
- **反例**　上游 401、404 错误更新后也可能返回 `end_turn`。轮次结束不能证明执行成功。
- **协议证据**　Unix 外部组 `dirac`，可 L，S 按平台。0.5.24 已记录取消后下一轮正常结束，待补安装版同序列与断流，区分错误更新和成功响应。
- **终端结论**　普通模式尚缺证据。待补原版无 `--acp` 时进入持续交互的确切参数、问答区与输入恢复布局，并区分一次性命令退出。

## glm-acp-agent

- **入口依据**　公共 ID 为 `glm-agent`。npm 包与命令均为 `glm-acp-agent`，受管入口 `dist/index.js`。`glm_acp_agent.rs` 要求空参数。发行物验收记录将公开入口限定为 ACP stdio。
- **版本与平台**　macOS 安装 1.18.0 → 1.19.0，握手分别回读对应版本。arm64 受管 1.17.1。
- **工作信号**　[1.17.1 接入记录](../../dev/evidence/acp-onboarding-glm-acp-agent.md) 有同会话两轮模型调用，分别收到 `end_turn`。
- **交互与结束**　写入请求等待权限，选择该版提供的 `allow` 后继续宿主写入。拒绝时工具失败，需继续跟踪轮次响应。仅有同进程加载证据。
- **反例**　旧工具失败行、静态状态图标及 `initialize` 回包均非未决审批。其他产品的 `allow_once` 在此样本被拒绝。
- **协议证据**　Unix 外部组 `glm-acp-agent`，可 L，S 按平台。1.17.1 有双轮和拒绝记录，待补两版公开入口的审批选项、拒绝后继续、取消及断连。
- **终端结论**　上述公开安装入口已证实仅协议。待补两版握手后的轮次、拒绝后继续及断连记录，不能从 1.17.1 推定选项相同。
