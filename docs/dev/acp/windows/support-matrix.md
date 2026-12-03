# Windows ACP 双架构交付矩阵

按当前内置注册表记录 42 个 ACP、84 个目标架构格子。x64 指原生 Windows x64，ARM64 指原生 Windows ARM64。下表的合约状态来自注册表旁的 Windows 受管合约，逐 key 回执保留制品身份、观察范围、首断点与复跑入口。两架构的实际安装、模型、会话、挂载与权限结果均待原生验收；当前通过数和经实测确认的上游不适用数均为 0。

当前清单含 756 项能力结论，其中 371 项缺实现，379 项待原生环境或证据，6 项待供应商授权。双架构 ZIP、MSI 和 macOS 兼容共五项发布检查均待取证。

| ACP 回执 | x64 合约 | ARM64 合约 | 首个断点或证据缺口 |
| --- | --- | --- | --- |
| [aionrs](aionrs.md) | `pending` | `pending` | 固定发行无原生桥接及引擎 PE，缺受审构建。 |
| [amp-acp](amp-acp.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺含固定双包、同架构 Node 和完整依赖的受审 ZIP。 |
| [auggie](auggie.md) | `pending` | `pending` | 缺固定 npm 依赖树、原生入口的受管安装与身份绑定。 |
| [autohand](autohand.md) | `reviewed` | `reviewed` | 双架构受管安装及本机来源已接线，受管模型投影和会话 MCP 审批待接。 |
| [claude](claude.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺含固定 ACP 包、SDK、引擎及同架构 Node 的受审 ZIP。 |
| [codebuddy](codebuddy.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺含完整 npm 运行树和同架构 Node 的受审 ZIP。 ARM64：缺受审 ZIP，固定候选仅含 x64 ripgrep，仍缺原生搜索及沙箱对照。 |
| [codex](codex.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺含固定 JS 适配器、同架构 Node 及原生引擎的受审 ZIP。 |
| [copilot](copilot.md) | `reviewed` | `reviewed` | 原版本机来源已接线，受管模型与会话活动技能投影待接。 |
| [cortex-code](cortex-code.md) | `pending` | `pending` | 共享 TAR.GZ 安装已接线，该版供应商归档含 Playwright 链接，缺受审的无链接制品。 ARM64：该版供应商归档同样含 Playwright 链接，另待供应商确认原生 ARM64 支持范围。 |
| [corust-agent](corust-agent.md) | `reviewed` | `pending` | 固定 ZIP 已接入安装，受管会话缺 Windows 本机模型与隔离接线。 ARM64：固定版本缺 Windows ARM64 原生发行。 |
| [cursor](cursor.md) | `reviewed` | `reviewed` | 固定 ZIP 已绑定同架构 Node 和绝对 JS 入口，待原生安装与供应商登录取证。两种模型来源仍关闭，受管补丁和 Windows 私有历史待接。 |
| [deepagents](deepagents.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺含固定 ACP 适配器、引擎、完整依赖和同架构 Node 的受审 ZIP。 |
| [dimcode](dimcode.md) | `pending` | `pending` | 已编写离线 x64 ZIP 制备入口，缺实际制备摘要、授权托管及重分发依据，安装合约仍待审。 ARM64：固定版本未发布 Windows ARM64 npm 包。 |
| [dirac](dirac.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺含同架构 Node、固定包及完整依赖树的受审 ZIP。 |
| [droid](droid.md) | `reviewed` | `reviewed` | 原版托管安装已接线，缺 Windows 私有模型状态与受控启动。 |
| [employee-acp](employee-acp.md) | `authenticated_host` | `authenticated_host` | 探针缺认证宿主聊天、重连与停止的同一会话观测，当前仅有诊断。 |
| [gemini](gemini.md) | `pending` | `pending` | 已编写确定性 ZIP 制备入口，缺双架构正式受审 ZIP、制成品摘要和授权的固定 HTTPS 发布入口。 |
| [glm-acp-agent](glm-acp-agent.md) | `glm_compat` | `glm_compat` | 兼容安装已接线，Windows 技能私有视图与原生扫描器身份仍缺深度证据。 |
| [goose](goose.md) | `reviewed` | `pending` | x64 原版可安装，Windows 私有状态和模型来源待接。 ARM64：固定版本缺 Windows ARM64 原生发行或已审构建。 |
| [grok](grok.md) | `reviewed` | `reviewed` | 固定 PE 已接入安装与发现，缺 Windows 私有模型状态与投影。 |
| [harn](harn.md) | `pending` | `pending` | 缺受审启动器与会话隔离。 ARM64：缺固定版 ARM64 原生制品和会话隔离。 |
| [hermes](hermes.md) | `pending` | `pending` | 缺固定 Python 环境的托管安装和入口绑定。 ARM64：缺受管安装以及固定版本要求的原生终端依赖。 |
| [iflow](iflow.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺含固定包、依赖树和同架构 Node 的受审 ZIP。 ARM64：缺正式受审 ZIP，另待验证原生替换版 ripgrep 的兼容性。 |
| [junie](junie.md) | `reviewed` | `reviewed` | 固定 ZIP 已接入安装，缺 Windows 私有登录和模型状态接线。 |
| [kilocode](kilocode.md) | `reviewed` | `reviewed` | 原版本机来源已接线，受管模型和宿主 MCP 审批桥待接。 |
| [kimi](kimi.md) | `reviewed` | `reviewed` | 固定 PE 与 Windows 私有配置已接线，模型来源仍关闭。缺固定终端登录执行及 Git Bash、MCP 和终端子进程的令牌隔离。 |
| [kiro](kiro.md) | `pending` | `pending` | 缺固定 MSI 与 CAB 到受管安装的接线。 ARM64：固定版本缺 Windows ARM64 原生发行。 |
| [mimo-code](mimo-code.md) | `reviewed` | `reviewed` | 原版 ZIP 已接入安装，缺私有模型来源与原生技能、受管 MCP 接线。 |
| [nova](nova.md) | `pending` | `pending` | 缺固定 npm 包、原生 Node 和依赖树的受管安装及入口绑定。 |
| [omp](omp.md) | `reviewed` | `reviewed` | 固定 PE 已接入安装，受管启动缺 Windows 隔离接线。 |
| [openclaw](openclaw.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺包含已核对依赖的双架构受审 ZIP。独占网关仍缺受控进程和中继。 |
| [opencode](opencode.md) | `reviewed` | `reviewed` | 固定 ZIP 和驱动私有状态校验已接线，生产启动仍缺内部 HTTP 的子进程认证注入。 |
| [pi](pi.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺包含同架构 Node、固定适配器、脚本引擎和完整依赖的受审 ZIP。 |
| [poolside](poolside.md) | `pending` | `pending` | 固定 TAR.GZ 候选已对齐共享安装合约，缺显式 EULA 同意入口，后续仍需 Windows Docker 隔离。 |
| [qoder](qoder.md) | `reviewed` | `reviewed` | 原版 ZIP 已接入安装，两个模型来源仍关闭。 |
| [qwen](qwen.md) | `reviewed` | `pending` | 固定 ZIP 已绑定 x64 Node 和绝对 JS 入口，安装待原生回归。模型来源仍关闭，权限指纹和受管私有启动待接。 ARM64：缺包含原生 Node、搜索工具和完整依赖的受审固定 ZIP。 |
| [sigit](sigit.md) | `pending` | `pending` | 固定原版缺工具逐次审批和禁止不受控本机回退的受审补丁。 |
| [snow](snow.md) | `pending` | `pending` | 缺固定 npm 依赖树的受管安装和入口绑定。 |
| [stakpak](stakpak.md) | `reviewed` | `pending` | 原版 ZIP 已接入安装，缺受控启动及模型来源接线。 ARM64：固定版本缺 Windows ARM64 原生发行。 |
| [trae](trae.md) | `reviewed` | `reviewed` | 原版 ZIP 已接入安装，缺 Windows 模型来源与技能挂载接线。 |
| [vibe](vibe.md) | `pending` | `pending` | 固定原版候选缺受管安装与发现。 ARM64：固定版缺 ARM64 原生发行或已审构建。 |
| [vtcode](vtcode.md) | `reviewed` | `pending` | 固定 x64 制品已接入安装，模型来源仍关闭。 ARM64：固定版本缺 Windows ARM64 原生发行。 |

`reviewed` 表示固定制品已接入当前生产安装合约；`pending` 表示待开启的合约；`glm_compat` 表示现有 GLM 兼容入口；`authenticated_host` 表示专用认证产品入口。安装、普通会话、真实恢复、进程生命周期和各模型来源的待验收状态见 [matrix.json](matrix.json)。其中 `implementation_missing` 记录已知的实现缺失，`pending_environment` 记录等待匹配的原生环境或证据，`pending_authorization` 记录已接线的来源尚缺供应商授权回执，也需要配套原生运行。上游不适用须按固定版本给出依据及可观测的网关拒绝或省略结果。

## 统一回归

先用同一候选提交的 [ZIP 和 MSI](packaging.md) 在两个原生架构验收。每种格式和架构独立回执。逐 key 用矩阵中对应架构的命令启动实际安装的网关，补齐 [公共探针](README.md) 和本 key 回执的生产检查。已支持的每种模型来源分别保留回环、真实服务回执。真实服务用授权账号，按各探针的环境变量引用运行。网关绑定及实际模型请求需一起确认来源与无回退；挂载、撤除、允许、拒绝和撤权覆盖每个已公布的通用模型来源。员工 ACP 走独立认证产品路径，并补通用入口拒绝。macOS 共享链和现有网关兼容回归见安装包回执。

```sh
python3 -m unittest discover -s scripts/tests -p test_check_acp_windows_matrix.py
python3 scripts/check_acp_windows_matrix.py --matrix docs/dev/acp/windows/matrix.json --strict
python3 scripts/check_acp_windows_matrix.py --matrix docs/dev/acp/windows/matrix.json \
  --evidence-root "$ACP_EVIDENCE" --candidate "$ACP_CANDIDATE" --strict
```

第 54 卡已编写检查器、初始矩阵及单元测试。以上命令和原生验收均留待统一执行。严格检查按设计要求 42 个 key、84 个原生架构格子、0 个未解决必需能力缺口，以及双架构 ZIP、MSI 和 macOS 共五项发布检查全部通过。当前矩阵保留已知缺口；严格检查预期返回非零。省略 `--strict` 时，检查器可输出待验收统计，结构或证据错误仍返回非零。

## 脱敏评审文件

`--candidate` 使用本轮待发布的完整 Git 提交，`--evidence-root` 指向有权访问的绝对路径。只保存脱敏的观测、用例数、标识摘要和退出码。由评审者核对候选和制品来源，并与私有日志逐项关联。检查器校验汇总字段、当前探针与运行报告摘要、原生架构、候选、安装网关身份和深度报告内容。制品实际安装步骤及评审中的人工观测须由原生验收执行者确认。

- `<arch>/<format>.review.json` 对应各 ZIP、MSI，`macos/gateway.review.json` 对应 macOS 共享链。每份评审包含 `schema: 1`、`candidate_commit`、`native: true`、`platform`、`architecture`、`execution`、`gateway_sha256`、`checks`。平台值为 `windows` 或 `macos`，架构值为 `x64` 或 `arm64`。Windows 增加 `windows_build`、`rust_host`、`format` 和同目录的 `artifact` 引用，`execution` 为 `installed_package`。macOS 的 `execution` 为 `gateway_workbench`。
- `<arch>/<key>/acceptance.review.json` 使用相同的候选与原生身份字段，增加 `agent`、`package` 以及按能力名索引的 `observations`，`execution` 为 `formal_gateway`。`package` 填 `zip` 或 `msi`，网关摘要与该格式评审一致。同架构两种包的网关摘要须相同。每项评审的 `status` 与矩阵声明一致；未解决项留在矩阵中。
- `observations` 的每项声明包含 `checks`。上游不适用另需 `upstream_contract` 的 `version` 和 `basis`。通过的模型来源另需 `models.loopback` 和 `models.real`，分别包含本次的 `checks` 和 `report`，评审根对象记录 `harness_sha256`。报告直接使用公共探针输出的 JSON，每次独立执行并保存。
- 引用使用 `{"file": "文件名", "sha256": "摘要"}`，文件放在评审同目录。检查键见检查器中的 `CHECKS`、`PROFILE_CHECKS`、`EMPLOYEE_CHECKS`、`EMPLOYEE_CAPABILITY_CHECKS`、`PACKAGE_CHECKS` 和 `MACOS_CHECKS`。每个检查记录 `exit_code: 0`、正整数 `assertions` 和 20 位小写十六进制 `observation_id`。报告退出成功仍需原生进程身份、Job 清空和真实续轮；诊断、仅握手、空流和重复报告无法使矩阵升档。检查器还核对 ZIP 内四个 PE 的架构及网关摘要，核对 MSI 文件摘要和容器签名。MSI 安装后的进程身份来自原生评审。
