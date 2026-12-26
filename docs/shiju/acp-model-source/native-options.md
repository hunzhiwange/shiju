# ACP 原生选项覆盖基线

2026-12-26 静态清单，仅供构造夹具和核对遗漏，禁止生成生产开关。**本轮所有行的原生账号目录、平台实机与切换效果均未实测**。同名同版本也须按执行主机、租户、身份、目录、档案、来源与会话重新发现。

## 读表

- key 链接到注册定义。入口列为本地命令（斜线分隔候选名）及 npx 包规格，省略安装参数，包沿用所列 ACP 参数。iFlow 仅列定义命令，Kimi 仅 macOS 有本地候选。版本来自[驱动基线](../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs#L224)，不能推断 PATH、范围依赖或实际安装版本。
- [非 Windows 来源](../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs#L166)列中，原表示公布 cli_local，审表示同样公布原生且 macOS arm64 通用分支公布托管还需受审命令。托管均受版本、目标及[连接检查](../../../crates/libs/llm-runtime/src/acp/model_source/mod.rs#L134)限制，Linux 优先取对应驱动，GLM 单验参数。禁原时托管不可用也不能回落原生。
- 每行均受[平台命令解析](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L139)约束。Linux 要求受审默认入口时缺件即停。Windows 逐架构取[已发现制品的两项来源标志](../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs#L865)，GLM 兼容目标另判，缺件不套用非 Windows 列。
- C 表示 configOptions → session/set_config_option，模型列默认 ID 为 model。M 表示 models → session/set_model，D 表示 modes → session/set_mode。? 表示未实测或证据不足。会表示有会话级线索，仅在首发前或空闲期核验。锁表示对应路径不开放原生改写。涉及审批、工具或执行边界的项均隔离于原生选项写入。
- 验指 [ACP 验收](../../dev/acp/ACP验收.md)中的历史路径，含隔离探针与托管中继。接为接入记录，权为权限调查。负例只限该样本。权限回读、模型 HTTP 请求和原生账号选项分别记账。

## 注册表逐项记录

| key（显示名） | 别名 | 入口与包规格 | 驱动版本 | 非 Windows 来源 | 模型 | 思考 | 其他通道与权限边界 | 时机 | 证据 |
|---|---|---|---|---|---|---|---|---|---|
| [`employee-acp`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L259)（识矩数字员工） | — | `宿主注入` | — | 员工专用 | 锁 | 锁 | 身份与权限由员工入口控制 | 锁 | [宿主](../../../crates/vw-agent/src/session/llm/acp/request.rs#L133) |
| [`aionrs`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L268)（aionrs） | — | `aionrs-acp` | 0.2.11 | 审，Linux 禁原 | M 沙箱单值 | ? | 仅接受启动模型，不支持恢复 | 沙箱锁 | [验](../../dev/acp/ACP验收.md#L1804) [接](../../dev/evidence/acp-onboarding-aionrs.md) [桥](../../../crates/libs/acp-server/src/aionrs/backend.rs#L204) |
| [`omp`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L277)（omp） | — | `omp acp` · `@oh-my-pi/pi-coding-agent@18.22.0` | 18.22.0 | 审 | C，旧 M 失败 | ? | ? | 会 | [验](../../dev/acp/ACP验收.md#L1831) |
| [`mimo-code`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L286)（MiMo Code） | — | `mimo acp` · `@mimo-ai/cli@0.1.17` | 0.1.17 | 审 | M 回显 | ? | 自报 OpenCode，角色不可照搬 | 会 | [验](../../dev/acp/ACP验收.md#L1633) |
| [`vtcode`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L295)（VT Code） | — | `vtcode acp` | 0.183.0 | 审 | C，M 未实现 | ? | provider 回读，不开放路由改写 | 会 | [验](../../dev/acp/ACP验收.md#L1607) [接](../../dev/evidence/acp-onboarding-vtcode.md) |
| [`stakpak`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L304)（Stakpak） | — | `stakpak acp` | 0.3.88 | 审 | M | ? | ? | 会 | [验](../../dev/acp/ACP验收.md#L1582) |
| [`poolside`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L313)（Poolside） | — | `pool acp` | 1.0.16 | 审，托管可用即禁原 | C | ? | 空配置需认证 | 会 | [验](../../dev/acp/ACP验收.md#L1556) |
| [`junie`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L322)（Junie） | — | `junie --acp=true` | 26.11.2 (4100.5) | 审，仅 GNU Linux 可原 | ? | ? | ? | ? | [验](../../dev/acp/ACP验收.md#L1512) |
| [`harn`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L331)（Harn） | — | `harn serve acp --session-environment isolated` | 0.10.201 | 禁原 | C 仅绑定 | ? | 隔离启动，禁止覆盖 | 锁 | [验](../../dev/acp/ACP验收.md#L1502) [接](../../dev/evidence/acp-onboarding-harn.md) |
| [`corust-agent`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L340)（Corust Agent） | — | `corust-agent-acp` | 0.6.0 | 审 | ? | ? | ? | ? | [验](../../dev/acp/ACP验收.md#L1448) |
| [`cortex-code`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L349)（Cortex Code） | — | `cortex acp serve` | 1.2.46 | 审 | ? | ? | ? | ? | [验](../../dev/acp/ACP验收.md#L1437) |
| [`amp-acp`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L358)（Amp） | — | `amp-acp` | 0.12.0 (Amp 0.0.1778732631-gc5875c) | 禁原 | 启动绑定 | ? | 本地 ThreadWorker 受审 | 锁 | [验](../../dev/acp/ACP验收.md#L1351) [接](../../dev/evidence/acp-onboarding-amp-acp.md) |
| [`sigit`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L367)（siGit Code） | — | `sigit --acp` · `@smbcloud/sigit@1.7.10` | 1.7.10 | 审，Linux 禁原 | 新会话绑定 | ? | ? | 会内 ? | [验](../../dev/acp/ACP验收.md#L1324) [接](../../dev/evidence/acp-onboarding-sigit.md) |
| [`nova`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L376)（Nova） | — | `nova acp` · `@compass-ai/nova@1.1.65` | 1.1.65 | 审 | M 接受无效值 | ? | 工作模式非授权，保留宿主审批 | 会 | [接](../../dev/evidence/acp-onboarding-nova.md) |
| [`grok`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L385)（Grok Build） | — | `grok agent stdio` · `@xai-official/grok@1.0.77` | 1.0.24、1.0.77 | 原 | 目录与配置 | C reasoning_effort 回读 | 宿主审批独立 | 会 | [验](../../dev/acp/ACP验收.md#L1195) [接](../../dev/evidence/acp-onboarding-grok.md) |
| [`glm-acp-agent`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L394)（GLM Agent） | — | `glm-acp-agent` · `glm-acp-agent@1.17.1` | 1.17.1 | 审 | M 恢复回读 | ? | ? | 会 | [验](../../dev/acp/ACP验收.md#L1168) [接](../../dev/evidence/acp-onboarding-glm-acp-agent.md) |
| [`dirac`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L403)（Dirac） | — | `dirac --acp` · `dirac-cli@0.5.24` | 0.5.24 | 原 | ? | ? | ? | ? | [验](../../dev/acp/ACP验收.md#L1139) [接](../../dev/evidence/acp-onboarding-dirac.md) |
| [`dimcode`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L412)（DimCode） | — | `dim acp` · `dimcode@0.5.28` | 0.5.28 | 原 | ? | ? | ? | ? | [验](../../dev/acp/ACP验收.md#L1079) [接](../../dev/evidence/acp-onboarding-dimcode.md) |
| [`autohand`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L421)（Autohand Code） | — | `autohand --acp` · `autohand-cli@0.9.11` | 0.9.11 (46a28b16) | 审 | C 负例，M 未实现 | ? | ? | 会 | [验](../../dev/acp/ACP验收.md#L909) [接](../../dev/evidence/acp-onboarding-autohand.md) |
| [`auggie`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L433)（Auggie CLI） | auggie-cli、auggie cli | `auggie --acp` · `@augmentcode/auggie@latest` | 0.37.1 | 审 | ? | ? | 客户端逐次批准 | ? | [验](../../dev/acp/ACP验收.md#L440) [权](../acp-full-access/evidence/auggie.md) |
| [`claude`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L442)（Claude Code） | agentclientprotocol-claude、claude code、claudecode | `claude-agent-acp` · `@agentclientprotocol/claude-agent-acp@^0.26.0` | 0.26.0 (SDK 0.2.96 / Claude Code 2.1.96)、0.31.0 (SDK 0.2.119 / Claude Code 2.1.119) | 审 | C / M | C effort 仅新版线索 | C/D mode 涉审批 | 会 | [验](../../dev/acp/ACP验收.md#L120) [权](../acp-full-access/evidence/claude.md) |
| [`codex`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L451)（Codex CLI） | codex-cli、codex cli | `codex-acp` · `@agentclientprotocol/codex-acp@latest` | 2.13.0 (Codex 0.175.0) | 审 | 按声明核验 | C reasoning_effort 线索 | 沙箱与审批隔离 | 会 | [验](../../dev/acp/ACP验收.md#L132) [权](../acp-full-access/evidence/codex.md) [分类](../../../crates/libs/llm-runtime/src/acp/controls.rs#L14) |
| [`antigravity`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L460)（Antigravity） | — | `agy/antigravity acp` | 1.5.27 | 原，托管另判目标 | C | C thought_level | C/D mode 涉审批 | 会 | [官方](https://antigravity.google/docs/ide/extensions/acp/) |
| [`codebuddy`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L469)（CodeBuddy） | — | `codebuddy --acp` | 2.179.3 | 原 | ? | ? | C/D mode 涉审批与计划 | 会（权限） | [验](../../dev/acp/ACP验收.md#L476) [权](../acp-full-access/evidence/codebuddy.md) |
| [`goose`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L478)（Goose） | — | `goose acp` | 1.57.0 | 审 | ? | ? | C/D mode 涉审批，保留 chat | 会（权限） | [验](../../dev/acp/ACP验收.md#L571) [权](../acp-full-access/evidence/goose.md) |
| [`vibe`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L487)（Mistral Vibe） | — | `vibe-acp` | 3.0.4 | 审 | ? | ? | C/D 切整个 agent，可能自动批准 | 会（角色） | [验](../../dev/acp/ACP验收.md#L885) [权](../acp-full-access/evidence/vibe.md) |
| [`hermes`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L496)（Hermes Agent） | — | `hermes acp` | 0.19.0 | 审 | ? | ? | D 编辑审批，勿写隐藏配置 | 会（权限） | [验](../../dev/acp/ACP验收.md#L600) [权](../acp-full-access/evidence/hermes.md) |
| [`snow`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L505)（Snow CLI） | — | `snow --acp` | 0.9.14 | 原 | ? | ? | 旧样本无 C/D，CLI yolo 不外推 | ? | [验](../../dev/acp/ACP验收.md#L838) [权](../acp-full-access/evidence/snow.md) |
| [`copilot`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L514)（GitHub Copilot） | copilot-cli、github-copilot、github copilot、githubcopilot | `copilot --acp --stdio` | 1.0.105 | 原 | ? | C reasoning_effort（BYOK） | 启动授权独立 | 会 | [验](../../dev/acp/ACP验收.md#L339) [权](../acp-full-access/evidence/copilot.md) [档位](evidence/copilot.md#L46) |
| [`cursor`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L523)（Cursor） | — | `cursor-agent acp` | 2026.11.11-b912975 | 审 | ? | ? | 工作模式与 force 分离，通道 ? | ? | [验](../../dev/acp/ACP验收.md#L506) [权](../acp-full-access/evidence/cursor.md) |
| [`deepagents`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L532)（DeepAgents） | — | `deepagents-acp` · `deepagents-acp@0.1.42` | 0.1.42 | 审 | 旧样本无 M | ? | agent/plan 工作模式，权限另验 | 会（模式） | [验](../../dev/acp/ACP验收.md#L929) [接](../../dev/evidence/acp-onboarding-deepagents.md) |
| [`droid`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L541)（Factory droid） | factory-droid、factory droid、factorydroid | `droid exec --output-format acp` | 1.9.0 | 审 | ? | ? | 自治等级不证明审批模式 | ? | [验](../../dev/acp/ACP验收.md#L544) [权](../acp-full-access/evidence/droid.md) |
| [`gemini`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L550)（Gemini CLI） | gemini-cli、gemini cli | `gemini/gemini-cli --experimental-acp` · `@google/gemini-cli@latest` | 0.66.0 | 审 | ? | ? | 旧样本 C 未实现，D 涉审批及工具 | 会（权限） | [验](../../dev/acp/ACP验收.md#L371) [权](../acp-full-access/evidence/gemini.md) |
| [`iflow`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L559)（iFlow） | — | `iflow --experimental-acp` | 0.5.19 | 审 | ? | ? | D 涉审批，load 可能缺失 | 会（权限） | [验](../../dev/acp/ACP验收.md#L628) [权](../acp-full-access/evidence/iflow.md) |
| [`kilocode`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L568)（Kilocode） | — | `kilocode acp` · `@kilocode/cli` | 7.8.18 | 原 | C | C effort | C/D mode 选角色，工具可变 | 会 | [验](../../dev/acp/ACP验收.md#L655) [权](../acp-full-access/evidence/kilocode.md) |
| [`kimi`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L577)（Kimi Code CLI） | kimi-code、kimi code、kimi code cli、kimi-code-cli | `kimi acp` | 2.5.0 | 原 | C | C thinking | C/D mode 涉审批与计划 | 会 | [验](../../dev/acp/ACP验收.md#L684) [权](../acp-full-access/evidence/kimi.md) |
| [`kiro`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L586)（Kiro） | kiro agent、kiro-agent、kiro-cli-chat | `kiro-cli acp` | 3.0.0 | 原 | ? | ? | policyPreset 属授权，角色另验 | new/load 授权 | [验](../../dev/acp/ACP验收.md#L712) [权](../acp-full-access/evidence/kiro.md) |
| [`opencode`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L595)（OpenCode） | open-code | `opencode acp` · `opencode-ai@latest` | 1.19.5 | 原 | C | C effort | C/D mode 选角色，工具可变 | 会 | [验](../../dev/acp/ACP验收.md#L331) [权](../acp-full-access/evidence/opencode.md) |
| [`openclaw`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L604)（OpenClaw） | — | `openclaw acp` · `openclaw` | 2026.10.10 | 原 | ? | D thinkingLevel | C elevated_level 涉网关权限 | 会 | [验](../../dev/acp/ACP验收.md#L414) [权](../acp-full-access/evidence/openclaw.md) |
| [`pi`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L613)（PI） | pi-acp | `pi-acp` · `pi-acp@^0.0.22` | 0.0.22 (Pi 0.73.1) | 审 | M | D 思考 | 本地工具不经 ACP 审批 | 会 | [验](../../dev/acp/ACP验收.md#L746) [权](../acp-full-access/evidence/pi.md) [模型](evidence/pi.md#L37) |
| [`qoder`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L622)（Qoder CLI） | qoder cli、qoder-cli | `qodercli --acp` · `@qoder-ai/qodercli@latest` | 1.1.88 | 审 | ? | ? | C/D mode 涉审批（1.1.83） | 会（权限） | [验](../../dev/acp/ACP验收.md#L777) [权](../acp-full-access/evidence/qoder.md) |
| [`qwen`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L631)（Qwen Code） | qwen code、qwen-code | `qwen/qwen-code --acp --experimental-skills` · `@qwen-code/qwen-code@latest` | 0.26.7 | 审 | ? | ? | C/D mode 涉审批，计划另行确认 | 会（权限） | [验](../../dev/acp/ACP验收.md#L813) [权](../acp-full-access/evidence/qwen.md) |
| [`trae`](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L640)（TRAE CLI） | trae cli、trae-cli | `traecli acp serve` | 0.121.3 | 审 | M 探针 | ? | 启动 yolo 与沙箱隔离 | 会 | [验](../../dev/acp/ACP验收.md#L872) [权](../acp-full-access/evidence/trae.md) |

## 版本差异与夹具

按 [ACP 配置规范](https://agentclientprotocol.com/protocol/v1/session-config-options)构造请求、响应和通知。基线 [SDK 0.10.4 与 schema 0.11.4](../../../Cargo.lock#L543)。只有 SDK 可表达且对端明确声明 sessionCapabilities.options 时才用 session/options。否则在用户打开选择器后按需用受控 session/new，无法隔离时提示需要连接。不得在枚举注册表时启动进程、发送探测 prompt、授权工具或写历史。取消和换源须清理草稿。

| 夹具 | 输入与证据 | 选择器与网关预期 |
|---|---|---|
| 双通道和缺项 | [Claude 0.26.0](https://github.com/agentclientprotocol/claude-agent-acp/blob/v0.26.0/src/acp-agent.ts#L1665) 有模型，未声明 effort。[0.31.0](https://github.com/agentclientprotocol/claude-agent-acp/blob/v0.31.0/src/acp-agent.ts#L2087) 增加 effort。另给 Codex 仅声明 reasoning_effort 的样本 | C 与 M 同时公布模型只显示一次。C 缺模型才用声明的 M。按真实 ID 写回，不从版本补档，不在 C 被拒后试 M。旧 M 仅成功应答须与远端回读区分 |
| 模型联动 | [Antigravity](https://antigravity.google/docs/ide/extensions/acp/) 只在模型有变体时提供 thought_level，mode 可改审批。[目标平台](../../../crates/libs/acp-agent-registry/src/antigravity.rs#L10)为 macOS arm64、Windows 和 GNU Linux 的 arm64/x64 | 切换时禁提交，按完整响应替换目录，档位消失则清除失效选择并提示重选。审批项不进模型控件 |
| 条件枚举 | [Kimi 固定提交](https://github.com/MoonshotAI/kimi-code/blob/480019652d029623fa31133cfa613adf9afa1417/packages/acp-server/src/config-options.ts#L55) 的 thinking 可缺失、开关式或按模型列档，强制思考可无 off | 按 select 传原字符串，不转布尔，不补 off。该源码与本机发行包一致性未实测 |
| 角色与旧模式 | [OpenCode 1.19.5](https://github.com/anomalyco/opencode/blob/v1.19.5/packages/opencode/src/acp/service.ts) 和 [Kilo 7.8.18](https://github.com/Kilo-Org/kilocode/blob/v7.8.18/packages/opencode/src/acp/service.ts) 的 mode 选 agent。[Pi](../acp-full-access/evidence/pi.md) 与 [OpenClaw](../acp-full-access/evidence/openclaw.md) 的旧模式控制思考 | 角色独立展示，影响工具或语义不明时只读。仅可信实现且缺等价 C 时将 D 映射为思考。拒绝 elevated_level、审批、沙箱及伪装成普通类别的敏感 ID |
| 项目自定义（另计） | 示例 project-demo 发布分组模型，ID 含斜杠、空格和中文，另有 speed、model_config、安全自定义项、未知类型及布尔项 | 复用同一选择器，保序并按原 ID 写入。布尔需协商且传布尔值。未知类型只读。拒绝重复、越界、错型、未公布值和冒用内置身份 |
| 无选项（另计） | 空目录、仅一项、需登录、查询失败分别构造 | 空目录保留「跟随智能体默认」，单项显示当前值，不自动提交首项。登录与失败分别提示认证、重试。不能把显式选择静默降成默认 |
| 绑定与恢复 | 仅原生、强制模型、数字员工、后台任务、跨账号旧结果，以及 config_option_update 和 current_mode_update | 仅原生仍允许发现，禁切托管。只对最终绑定匹配的 CliLocal 接受原生意图。员工专用约束、强制绑定、SessionModel 和非 ACP 不可绕过。恢复或后台执行先重读再确认，拒绝过期结果、未确认值和运行中写入，禁止扩权 |

## 静态核对记录

按 [BUILT_IN_AGENT_DEFINITIONS](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L258) 顺序逐行对照，43 个定义对应 43 行，含员工，缺失、重复、额外 key 各 0。[AGENT_ALIASES](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L651) 的 31 对映射归入目标行。claude-legacy 仅见于[兼容注册](../../../crates/libs/acp-agent-registry/src/agent_registry.rs#L765)与权限归一化，不增加定义。

[旧权限矩阵](../acp-full-access/support-matrix.md)覆盖 22 项，另 21 项为员工、aionrs 至 autohand 的 18 项、Antigravity 和 DeepAgents。旧矩阵中的 Codex 2.5.0、Qoder 1.1.83 等证据不跨版本沿用。[历史来源快照](support-status.md)中的五项限制也不能代替当前执行主机的来源查询。注册表用例逐行比对定义、别名和证据列。新定义即使尚无实测结果，也要以问号记录缺口。

## 网关执行回归（2026-12-26）

**用例已编写，未编译、未运行，没有通过数或实机结论。** 统一验证时分别在 `acp-agent-registry` 和 `vw-agent` 的库测试中筛选 `acp_native_19_`，记录实际执行数及失败项。脚本对端需要 Python 3。以下为预期断言。

| 入口 | 预期证据 |
|---|---|
| 注册表、目录 | 动态枚举内置定义和项目自定义样本，分别投影 C、M、D 与空目录。员工和受限来源不可写，伪装成模型的沙箱项不泄露值 |
| 聊天 HTTP | 首轮使用 b，空闲修改后下一轮省略补丁仍使用 a。拒绝跨租户、错误目录、并发写入、权限注入及强制绑定冲突 |
| 控制失败 | 先改模型再校验关联档位。对端忽略 max 时恢复 base，失败轮不发 prompt。重选后使用完整组合 ID 和 max。空目录拒绝显式选择，默认可发 |
| 定时 | 到期与立即运行读取同一保存值。模拟账号目录收缩后阻止发送和客户端回退，清除后新进程采用当前默认 |
| 任务与阶段 | 普通任务从存储读取组合 ID。阶段退回人工后清除快照，再进入按新指派配置执行 |
| 起草 | 生产路由拒绝未受审命令，非 macOS arm64 受平台限制。成功路径在测试路由注入脚本代理，检查禁用工具、独立两次选择和预览结果。未证明受审 Codex 实机起草 |
| 回复与工作台 | 回复重连继承后可清除。工作台重开原会话不重发历史，下一轮使用已确认值，过期写入或选项消失时拒绝覆盖 |

[注册表断言](../../../crates/libs/acp-agent-registry/src/agent_registry_tests.rs)、[网关执行夹具](../../../crates/vw-agent/src/gateway/api/handlers/session/acp_native_execution_tests.rs)、[聊天路由](../../../crates/libs/gateway-session/src/acp_source_acceptance.rs)和[工作台重开](../../../crates/vw-agent/src/gateway/api/handlers/cli_workbench/recovery_acp_tests.rs)分别覆盖不同层次。源码或版本线索、协议握手、公开目录、控制回读、prompt 时的对端配置、供应商实际请求应逐层记账。脚本仅记录合成 ID 与方法类型。Codex、Antigravity、Claude 和其他真实账号的握手、选项目录、控制及供应商请求均未在本轮验证。
