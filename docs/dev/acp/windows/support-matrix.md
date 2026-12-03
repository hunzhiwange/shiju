# Windows ACP 双架构交付矩阵

按当前内置注册表记录 42 个 ACP、84 个目标架构格子。x64 指原生 Windows x64，ARM64 指原生 Windows ARM64。下表的合约状态来自注册表旁的 Windows 受管合约，逐 key 回执保留制品身份、观察范围、首断点与复跑入口。两架构的实际安装、模型、会话、挂载与权限结果均待原生验收；当前通过数和经实测确认的上游不适用数均为 0。

当前清单含 756 项能力结论，其中 335 项缺实现，413 项待原生环境或证据，8 项待供应商授权。双架构 ZIP、MSI 和 macOS 兼容共五项发布检查均待取证。

相比上一版，本轮新增 19 个可进入原生安装回归的格子（x64 10 个、ARM64 9 个）。Claude、CodeBuddy、Codex、Cortex Code、DeepAgents、Gemini、Pi、Poolside 各新增双架构，Kiro 和 Vibe 新增 x64，Qwen 新增 ARM64。

当前 Windows 计划留有 28 张编号卡，其中 27 张已阻塞、1 张待回归（第 33 卡 Goose）。第 54 卡保持已移除。

| ACP 回执 | x64 合约 | ARM64 合约 | 首个断点或证据缺口 |
| --- | --- | --- | --- |
| [aionrs](aionrs.md) | `pending` | `pending` | 固定发行无原生桥接及引擎 PE，缺受审构建。 |
| [amp-acp](amp-acp.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺含固定双包、同架构 Node 和完整依赖的受审 ZIP。 |
| [auggie](auggie.md) | `pending` | `pending` | 缺固定 npm 依赖树、原生入口的受管安装与身份绑定。 |
| [autohand](autohand.md) | `reviewed` | `reviewed` | 双架构受管安装及本机来源已接线，受管模型投影和会话 MCP 审批待接。 |
| [claude](claude.md) | `reviewed` | `reviewed` | 官方组件安装与发现已接通。缺 Windows 私有状态、企业策略及固定 Node/引擎启动的模型接线。 |
| [codebuddy](codebuddy.md) | `reviewed` | `reviewed` | 固定组件组合安装与 Node/JS 发现已接通。缺私有模型状态、受控 Shell 和审批接线。 ARM64：固定组件组合安装已接通，并固定原生 ripgrep。仍缺私有模型与审批接线，受限执行和搜索替换待原生取证。 |
| [codex](codex.md) | `reviewed` | `reviewed` | 固定多归档安装、引擎身份和私有启动租约已接通。模型来源仍关闭，待双架构原生模型回归。 |
| [copilot](copilot.md) | `reviewed` | `reviewed` | 原版本机来源已接线，受管模型与会话活动技能投影待接。 |
| [cortex-code](cortex-code.md) | `reviewed` | `reviewed` | 固定 TAR.GZ 安装已接通，Playwright 链接按清单物化为普通转发文件。缺隔离工作区与受控模型/MCP 中继。 ARM64：固定 TAR.GZ 安装与 Playwright 本地物化已接通。缺受控模型/MCP 中继，另待核对供应商 ARM64 支持及签名信任。 |
| [corust-agent](corust-agent.md) | `reviewed` | `pending` | 固定 ZIP 已接入安装，受管会话缺 Windows 本机模型与隔离接线。 ARM64：固定版本缺 Windows ARM64 原生发行。 |
| [cursor](cursor.md) | `reviewed` | `reviewed` | 固定 ZIP 已绑定同架构 Node 和绝对 JS 入口，待原生安装与供应商登录取证。两种模型来源仍关闭，受管补丁和 Windows 私有历史待接。 |
| [deepagents](deepagents.md) | `reviewed` | `reviewed` | 双架构固定归档组装安装已接通。缺 LPAC 的只读运行树、私有状态投影及受控模型通道。 |
| [dimcode](dimcode.md) | `pending` | `pending` | 已编写离线 x64 ZIP 制备入口，缺实际制备摘要、授权托管及重分发依据，安装合约仍待审。 ARM64：固定版本未发布 Windows ARM64 npm 包。 |
| [dirac](dirac.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺含同架构 Node、固定包及完整依赖树的受审 ZIP。 |
| [droid](droid.md) | `reviewed` | `reviewed` | 原版托管安装已接线，缺 Windows 私有模型状态与受控启动。 |
| [employee-acp](employee-acp.md) | `authenticated_host` | `authenticated_host` | 探针缺认证宿主聊天、重连与停止的同一会话观测，当前仅有诊断。 |
| [gemini](gemini.md) | `reviewed` | `reviewed` | 官方组件安装和 x64 私有模型绑定候选已接通。两种来源仍关闭，需原生绑定回归，工具、技能及本机来源仍有缺口。 ARM64：官方组件安装已接通，ARM64 私有模型绑定仍明确拒绝。两种来源和工具、技能门禁继续关闭。 |
| [glm-acp-agent](glm-acp-agent.md) | `glm_compat` | `glm_compat` | 兼容安装已接线，Windows 技能私有视图与原生扫描器身份仍缺深度证据。 |
| [goose](goose.md) | `reviewed` | `pending` | 原版 ZIP 安装已接通，Windows 安全补丁与制备入口已编写。首缺受审的原生补丁 PE/ZIP，最终启动参数、技能和 MCP 接线待补。 ARM64：Windows 安全补丁和 ARM64 制备入口已编写，首缺原生构建、固定 PE/ZIP 与安装身份登记。 |
| [grok](grok.md) | `reviewed` | `reviewed` | 固定 PE、私有模型状态、解释器、投影锁和启动边界已接通。两种来源继续关闭，待原生模型与投影取证。公开技能挂载仍由共享门禁拒绝。 |
| [harn](harn.md) | `pending` | `pending` | 缺受审启动器与会话隔离。 ARM64：缺固定版 ARM64 原生制品和会话隔离。 |
| [hermes](hermes.md) | `pending` | `pending` | 缺固定 Python 环境的托管安装和入口绑定。 ARM64：缺受管安装以及固定版本要求的原生终端依赖。 |
| [iflow](iflow.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺含固定包、依赖树和同架构 Node 的受审 ZIP。 ARM64：缺正式受审 ZIP，另待验证原生替换版 ripgrep 的兼容性。 |
| [junie](junie.md) | `reviewed` | `reviewed` | 固定 ZIP 安装已接通，Full Access 无挂载的官方 Java 候选待原生验证。首缺 Safe 模式的同端口模型/MCP 桥，两种来源仍关闭。 |
| [kilocode](kilocode.md) | `reviewed` | `reviewed` | 原版本机来源已接线，受管模型和宿主 MCP 审批桥待接。 |
| [kimi](kimi.md) | `reviewed` | `reviewed` | 固定 EXE 和用户明确触发的私有终端登录已接通，待原生登录回归。首缺受审原版会话对登录态的绑定及模型子进程令牌隔离。 |
| [kiro](kiro.md) | `reviewed` | `pending` | 固定 MSI 的签名核验及只读提取已接通，安装待原生回归。缺 Windows V3 的实际 Node/Bun、脚本和补丁身份。 ARM64：缺同版 Windows ARM64 原生制品或受审源码构建。 |
| [mimo-code](mimo-code.md) | `reviewed` | `reviewed` | 原版 ZIP 安装已接通，LPAC 私有模型会话及逐次审批工具消费者已写入。首缺双架构受审补丁 PE，网关仍缺满足约束的 MCP 执行器和技能挂载。 |
| [nova](nova.md) | `pending` | `pending` | 缺固定 npm 包、原生 Node 和依赖树的受管安装及入口绑定。 |
| [omp](omp.md) | `reviewed` | `reviewed` | 原版 PE 安装与私有模型管道已接通。首缺固定受审的管道版 EXE，文件/MCP/技能及历史代理仍待接。 |
| [openclaw](openclaw.md) | `pending` | `pending` | 共享 Node/JS 安装已接线，缺包含已核对依赖的双架构受审 ZIP。独占网关仍缺受控进程和中继。 |
| [opencode](opencode.md) | `reviewed` | `reviewed` | 原版安装和驱动私有配置已接通，内部 HTTP 鉴权补丁已编写。缺补丁版受审 PE 及与回环监听相容的受限执行。 |
| [pi](pi.md) | `reviewed` | `reviewed` | 固定官方组件安装、Node 和脚本引擎绑定已接通。缺 Windows 受限 profile、工具/MCP、技能和子进程隔离。 |
| [poolside](poolside.md) | `reviewed` | `reviewed` | 固定 TAR.GZ 与显式 EULA 同意安装已接通，正向安装待原生回归。首缺受控 Windows Docker、宿主隔离及私有状态。 |
| [qoder](qoder.md) | `reviewed` | `reviewed` | 原版 ZIP 已接入安装，两个模型来源仍关闭。 |
| [qwen](qwen.md) | `reviewed` | `reviewed` | 固定 ZIP 已接通，本机来源与受管模型来源均已接线，待原生回归。首缺完整技能/MCP 共存，公共挂载仍关闭。 ARM64：固定 ARM64 Node ZIP 与追加官方组件安装已接通，本机及受管来源待原生回归。完整技能/MCP 共存仍缺接线。 |
| [sigit](sigit.md) | `pending` | `pending` | 固定原版缺工具逐次审批和禁止不受控本机回退的受审补丁。 |
| [snow](snow.md) | `pending` | `pending` | 缺固定 npm 依赖树的受管安装和入口绑定。 |
| [stakpak](stakpak.md) | `reviewed` | `pending` | 官方原版安装已接通，LPAC 私有模型及普通 ACP 调度已接线。首缺已构建并登记的纯聊天候选 PE/ZIP，完整工具/MCP/技能待接。 ARM64：纯聊天候选源码和 LPAC 初始化已齐，首缺 ARM64 原生构建、受审摘要及安装绑定，完整工具/MCP/技能待接。 |
| [trae](trae.md) | `reviewed` | `reviewed` | 原版 ZIP 已接入安装，缺 Windows 模型来源与技能挂载接线。 |
| [vibe](vibe.md) | `reviewed` | `pending` | 原版 ZIP 安装与 Windows 私有会话绑定已接通。首缺固定 wheel、覆盖补丁和完整 CPython 依赖组成的正式受管制品。 ARM64：缺供应商原生运行时或带完整依赖的受审本机构建。 |
| [vtcode](vtcode.md) | `reviewed` | `pending` | 固定 x64 制品已接入安装，模型来源仍关闭。 ARM64：固定版本缺 Windows ARM64 原生发行。 |

`reviewed` 表示固定制品已接入当前生产安装合约；`pending` 表示待开启的合约；`glm_compat` 表示现有 GLM 兼容入口；`authenticated_host` 表示专用认证产品入口。安装、普通会话、真实恢复、进程生命周期和各模型来源的待验收状态见 [matrix.json](matrix.json)。其中 `implementation_missing` 记录已知的实现缺失，`pending_environment` 记录等待匹配的原生环境或证据，`pending_authorization` 记录已接线的来源尚缺供应商授权回执，也需要配套原生运行。模型来源以已安装架构的合约与网关门禁为准。Grok、Codex 和 Gemini x64 的模型待验项仍受关闭的生产来源门禁约束；Qwen 双架构在核验安装身份后具备两种来源的接线。上游不适用须按固定版本给出依据及可观测的网关拒绝或省略结果。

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
