# ACP Linux 支持与放行矩阵

2026-12-02 快照。范围为注册表中的 42 个规范 key，覆盖 Linux GNU `x86_64` 与 `aarch64`。当前两架构各有 **0 个已验证可用、42 个受限**。仓库已归档逐项验收说明，正式运行 JSON、原生包回执和同期 macOS 回归结果均待统一归档。候选版本及链接中的清单摘要用于预期值对照。实际入口、版本和摘要由同架构的运行回执给出。

每个架构单元格的首项是该 key 全部阶段的默认状态，随后按阶段覆盖。**待**为待实机，**阻**为缺制品、授权或正式能力门控，**否**为版本合同与正式拒绝均已取证，**通**为正式入口已有对应效果证据。阶段为安装/发现（`installation`）、会话启动（`launch`）、原生与客户端来源（`cli_local` / `session_model`）、流式续轮（`continuation`）、同会话恢复（`recovery`）、选中 Skill（`skill`）、MCP（`mcp`）、审批（`approval`）、取消（`cancellation`）和清理（`cleanup`）。续轮到清理阶段的通过和拒绝按来源记录，例如 `skill@session_model=通`。无来源后缀的待验及阻塞覆盖两种来源。原生 Skill、供应商登录、付费上游、分叉、档位与各 MCP 传输边界按对应记录逐项取证。

每个编号对应原适配器任务。其维护者负责候选和最先失败的阶段，Linux 回归负责人按记录在两种原生架构运行。需网关正式接线或隔离能力时回任务 2（制品与发现）、3（选模及挂载）或 4（子进程及隔离）。先核对制品与路径，再补证并审阅矩阵声明。

Aionrs 和 Auggie 的阻塞继续在各自任务追踪。[任务 6](../../../.plans/2026-12-02-ACP-Linux深度接入/6-aionrs-linux.md) · [任务 8](../../../.plans/2026-12-02-ACP-Linux深度接入/8-auggie-linux.md)

| key | 任务 | 候选版本 | 验收记录 | x86_64 | aarch64 | 内置专用 | 接续角色与缺口 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `employee-acp` | 5 | 随 ShiJu 版本 | [记录](../../dev/acp/mcp-acceptance/linux/employee-acp.md) | 待 cli_local=阻 continuation=阻 recovery=阻 cancellation=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 cli_local=阻 continuation=阻 recovery=阻 cancellation=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | 产品流式会话、IAM、DenyAll | 产品与 IAM 验收负责人补双账号、私有与共享员工、真实 Worker 停止和撤权 |
| `aionrs` | 6 | 桥接随 ShiJu / 引擎 0.2.11 | [记录](../../dev/acp/mcp-acceptance/linux/aionrs.md) | 阻 | 阻 | — | 适配器、打包和宿主负责人补双制品及 Linux 引擎与 MCP 沙箱，单独核对随包桥接 |
| `amp-acp` | 7 | 0.12.0 / Amp 0.0.1778732631-gc5875c | [记录](../../dev/acp/mcp-acceptance/linux/amp-acp.md) | 待 cli_local=阻 session_model=阻 continuation=阻 recovery=阻 cancellation=阻 skill=阻 mcp=阻 approval=阻 | 待 cli_local=阻 session_model=阻 continuation=阻 recovery=阻 cancellation=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器与模型负责人验证固定版原生来源拒绝及网关至真实 Worker |
| `auggie` | 8 | 0.37.1 / 1.2.0-beta.14 | [记录](../../dev/acp/mcp-acceptance/linux/auggie.md) | 待 installation=阻 cli_local=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 installation=阻 cli_local=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器与供应商账号负责人补受审安装、授权会话及可用 Provider 合同 |
| `autohand` | 9 | 0.9.11 | [记录](../../dev/acp/mcp-acceptance/linux/autohand.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 宿主负责人补会话网络、文件及项目钩子隔离 |
| `claude` | 10 | ACP 0.26.0 / 0.31.0 | [记录](../../dev/acp/mcp-acceptance/linux/claude.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器与宿主负责人区分两组 SDK/引擎，补原生 Messages、选集及撤权 |
| `codebuddy` | 11 | 2.179.3 | [记录](../../dev/acp/mcp-acceptance/linux/codebuddy.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器与网关负责人核对助手身份、独立计划确认、挂载和撤权 |
| `codex` | 12 | ACP 2.5.0 / Codex 0.165.0 | [记录](../../dev/acp/mcp-acceptance/linux/codex.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器与宿主负责人补真实 app-server、原生授权及私有中继接线 |
| `copilot` | 13 | 1.0.105 | [记录](../../dev/acp/mcp-acceptance/linux/copilot.md) | 待 session_model=阻 skill=阻 mcp=阻 | 待 session_model=阻 skill=阻 mcp=阻 | — | 适配器与网关负责人回归原生回环、一次性审批及受管选模 |
| `cortex-code` | 14 | 1.2.46+175654.6f8561fd271f | [记录](../../dev/acp/mcp-acceptance/linux/cortex-code.md) | 待 cli_local=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 cli_local=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 供应商账号和宿主负责人补登录、隔离启动与工具审批 |
| `corust-agent` | 15 | 0.6.0 | [记录](../../dev/acp/mcp-acceptance/linux/corust-agent.md) | 阻 | 阻 | — | 发行负责人补 aarch64 制品，x86_64 先在 glibc 2.39+ 取证，另核对 Ubuntu 22.04 拒绝 |
| `cursor` | 16 | 2026.11.11-b912975 | [记录](../../dev/acp/mcp-acceptance/linux/cursor.md) | 待 cli_local=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 cli_local=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 供应商账号和网关负责人补真实推理、Provider 合同及工具运行 |
| `deepagents` | 17 | 0.1.42，安装 v5 / 候选 v6 | [记录](../../dev/acp/mcp-acceptance/linux/deepagents.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器与宿主负责人补 v6 制品、正式回环中继和恢复 |
| `dimcode` | 18 | 0.5.28 | [记录](../../dev/acp/mcp-acceptance/linux/dimcode.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 网关与宿主负责人补 RelayBinding 撤销、MCP 传输和原调用 ID |
| `dirac` | 19 | 0.5.24 | [记录](../../dev/acp/mcp-acceptance/linux/dirac.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 网关与宿主负责人补选集隔离、调用 ID 和带选集恢复拒绝 |
| `droid` | 20 | 1.9.0 | [记录](../../dev/acp/mcp-acceptance/linux/droid.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 宿主负责人补配置根目录及挂载隔离，回归原版双向会话 |
| `gemini` | 21 | 0.66.0 | [记录](../../dev/acp/mcp-acceptance/linux/gemini.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 网关与宿主负责人补模型绑定、正式挂载、审批和撤权 |
| `glm-acp-agent` | 22 | 1.17.1 | [记录](../../dev/acp/mcp-acceptance/linux/glm-acp-agent.md) | 待 | 待 | — | 适配器与回归负责人复测双来源、撤权及旧批准重放拒绝 |
| `goose` | 23 | 1.57.0 | [记录](../../dev/acp/mcp-acceptance/linux/goose.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器与网关负责人补同架构补丁、私有中继及权限回调 |
| `grok` | 24 | 1.0.77 (50ca579fa996) | [记录](../../dev/acp/mcp-acceptance/linux/grok.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 网关与宿主负责人补正式投影、审批及远程 MCP 实际执行 |
| `harn` | 25 | 0.10.201 | [记录](../../dev/acp/mcp-acceptance/linux/harn.md) | 阻 | 阻 | — | 适配器与发行负责人补同架构构建摘要、冷装和正式网关全链路 |
| `hermes` | 26 | 0.19.0 | [记录](../../dev/acp/mcp-acceptance/linux/hermes.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 宿主负责人补终端、文件、网络隔离及批准租约撤销 |
| `iflow` | 27 | 0.5.19，托管 v4 | [记录](../../dev/acp/mcp-acceptance/linux/iflow.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 网关负责人补公共选模开放证据，显式会话探针单独留档 |
| `junie` | 28 | 26.11.2 (4100.5) | [记录](../../dev/acp/mcp-acceptance/linux/junie.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 宿主与供应商账号负责人补 Java 制品、Linux 私有启动和真实授权 |
| `kilocode` | 29 | 7.8.18 | [记录](../../dev/acp/mcp-acceptance/linux/kilocode.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 宿主与网关负责人补正式启动隔离、HTTP MCP 和运行中撤权 |
| `kimi` | 30 | 2.5.0 | [记录](../../dev/acp/mcp-acceptance/linux/kimi.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 网关与宿主负责人补正式逐次批准及带挂载恢复 |
| `kiro` | 31 | 3.0.0 | [记录](../../dev/acp/mcp-acceptance/linux/kiro.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 网关与宿主负责人补 V3 许可、文件/网络边界与现行撤权 |
| `mimo-code` | 32 | 0.1.17 | [记录](../../dev/acp/mcp-acceptance/linux/mimo-code.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器及网关负责人补受管 overlay 制品和正式选模、挂载及权限 |
| `nova` | 33 | 1.1.65 | [记录](../../dev/acp/mcp-acceptance/linux/nova.md) | 待 cli_local=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 cli_local=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 账号与宿主负责人补获准原生模型、会话投影和运行中撤权 |
| `omp` | 34 | 18.22.0 | [记录](../../dev/acp/mcp-acceptance/linux/omp.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器及宿主负责人补受管入口、隔离及正式挂载回执 |
| `openclaw` | 35 | 2026.10.10 | [记录](../../dev/acp/mcp-acceptance/linux/openclaw.md) | 待 session_model=阻 skill=阻 mcp=阻 | 待 session_model=阻 skill=阻 mcp=阻 | — | 适配器及网关负责人补两层网关重启与正式工具投影 |
| `opencode` | 36 | 1.19.5 | [记录](../../dev/acp/mcp-acceptance/linux/opencode.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 宿主负责人补 Seatbelt 对应隔离、客户端 effort 和选集撤权 |
| `pi` | 37 | ACP 0.0.22 / Pi 0.73.1 | [记录](../../dev/acp/mcp-acceptance/linux/pi.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器与宿主负责人补 managed_files 摘要、进程隔离和正式来源 |
| `poolside` | 38 | 1.0.16 | [记录](../../dev/acp/mcp-acceptance/linux/poolside.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 宿主负责人补同架构 rootless 容器、文件回调和原调用 ID |
| `qoder` | 39 | 1.1.88 | [记录](../../dev/acp/mcp-acceptance/linux/qoder.md) | 待 cli_local=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 cli_local=阻 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 账号及适配器负责人补个人账号权益、真实 ACP 请求、专用配置隔离 |
| `qwen` | 40 | 0.26.7 | [记录](../../dev/acp/mcp-acceptance/linux/qwen.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 宿主与网关负责人补 Landlock 守卫接线、原生审批及恢复撤权 |
| `sigit` | 41 | 1.7.10 | [记录](../../dev/acp/mcp-acceptance/linux/sigit.md) | 阻 | 阻 | — | 适配器与宿主负责人补双架构受审入口，检查无本地文件和终端回退 |
| `snow` | 42 | 0.9.14 | [记录](../../dev/acp/mcp-acceptance/linux/snow.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 宿主负责人补正式投影、单次批准消费及取消后权限失效 |
| `stakpak` | 43 | 0.3.88 | [记录](../../dev/acp/mcp-acceptance/linux/stakpak.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器及宿主负责人补 overlay ELF、审批消费及子进程隔离 |
| `trae` | 44 | 0.121.3 | [记录](../../dev/acp/mcp-acceptance/linux/trae.md) | 待 cli_local=阻 session_model=阻 continuation=阻 recovery=阻 cancellation=阻 skill=阻 mcp=阻 approval=阻 | 待 cli_local=阻 session_model=阻 continuation=阻 recovery=阻 cancellation=阻 skill=阻 mcp=阻 approval=阻 | — | 供应商账号与宿主负责人补授权会话及专属目录隔离 |
| `vibe` | 45 | 3.0.4 | [记录](../../dev/acp/mcp-acceptance/linux/vibe.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 网关与宿主负责人补中继、调用批准、撤权及进程清理 |
| `vtcode` | 46 | 0.183.0 | [记录](../../dev/acp/mcp-acceptance/linux/vtcode.md) | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | 待 session_model=阻 skill=阻 mcp=阻 approval=阻 | — | 适配器与宿主负责人补可信补丁 ELF、Bubblewrap 及中继闭环 |

## Darwin arm64 对照

[2026-11-05 的模型来源快照](support-status.md#有客户端模型能力记录17-项)记录了 17 个有客户端模型证据的 key。按该快照逐项对照，Claude、CodeBuddy、Snow、Copilot、KiloCode、Kimi、Kiro、OpenCode、OpenClaw、Codex、Gemini、iFlow、Qwen、Pi、Goose、Vibe 和 Hermes 的 Linux `session_model` 仍缺正式能力回读、选模和实际请求回执。iFlow 的 Linux 显式请求路径有专门探针，公共能力查询仍受门控。历史快照中 Auggie、Cursor、Droid、Qoder、TRAE 的客户端模型各有独立限制，目前仍按对应 Linux 行接续验证。新旧版本不同的组合按各自制品重新取证。

同一模型来源快照的固定版本档位证据只覆盖 Codex、OpenCode、Claude 和 Copilot 的指定协议与模型。四项 Linux 客户端档位均缺正式入口回执。macOS 的 Skill / MCP 挂载与生命周期按各行验收记录引用的历史回执逐项对照。

[2026-11-06 的完全访问审计](../acp-full-access/support-matrix.md)记录了 Codex、Claude 和 Qwen 的固定版原生免审批及撤销，以及 Gemini 的客户端批准与原生提权拒绝。四项 Linux 仍需分别回归当前授权、工具实际效果、硬拒绝、撤权和恢复后的拒绝。其他后端的权限实现按原审计证据等级理解。

## 发行与公共回归

| 任务 | 目标 | 当前结果 |
| --- | --- | --- |
| [47](../../dev/acp/mcp-acceptance/linux/desktop-packages.md) | x86_64 DEB amd64 | 待原生包、已装网关与桌面取证 |
| [47](../../dev/acp/mcp-acceptance/linux/desktop-packages.md) | x86_64 RPM x86_64 | 待原生包、已装网关与桌面取证 |
| [47](../../dev/acp/mcp-acceptance/linux/desktop-packages.md) | aarch64 DEB arm64 | 待原生包、已装网关与桌面取证 |
| [47](../../dev/acp/mcp-acceptance/linux/desktop-packages.md) | aarch64 RPM aarch64 | 待原生包、已装网关与桌面取证 |
| [48](../../dev/acp/mcp-acceptance/linux/gateway-workbench.md) | Linux GNU x86_64、aarch64 | 分架构等待 ACP 端到端、网关与工作台回归 |
| [48](../../dev/acp/mcp-acceptance/linux/gateway-workbench.md) | macOS arm64 | 待同提交的恢复、平台分发和挂载回归 |

任务 47 的包回执应记录制品 SHA-256、架构和包元数据、ELF、依赖、执行权限、实际安装/升级，以及已装桌面与网关至 ACP 的执行路径。Aionrs 随包桥接与原生引擎、数字员工诊断入口与获授权的产品会话分别取证。任务 48 按平台保留实际断言数、退出码、制品摘要和原始回执。

## 核验与归档

统一回归执行以下命令。矩阵完整且如实保留缺口时，核验成功并输出 JSON。调用方按目标架构读取 `release_ready` 判断是否具备完整放行证据。该字段要求每个 key 具备安装/发现、启动、至少一个模型来源的续轮、取消及清理证据。两个来源均须有结论，通过的来源还须逐项验证其余能力。同时需要本架构两种包、本架构公共回归及同候选 macOS 回归。

```sh
python3 -m unittest discover -s scripts/tests -p test_verify_acp_linux_matrix.py
python3 scripts/verify_acp_linux_matrix.py \
  --evidence-root docs/dev/acp/mcp-acceptance/linux \
  --matrix docs/shiju/acp-model-source/linux-support-matrix.md
```

归档候选后追加 `--candidate <完整提交 SHA>`，使用同候选的验收器和驱动源码核对报告摘要。

1. 在对应架构目录保存 `<key>.json`，使用公共 `verify_acp_linux_backend.py` 生成。报告保留 key、架构、glibc、网关及桥接二进制版本及摘要、驱动及验收器摘要、阶段断言/效果/拒绝数、最后失败阶段、清理、退出码和完成状态。非零退出可记录未闭环能力，一旦出现执行异常或清理失败便保留该报告用于排障。
2. 复核正式入口的脱敏回执后才改为 `通` 或 `否`。每个 `<key>.review.json` 记录 `architecture`、`candidate_commit`、`native: true`、`execution: "formal_gateway"`、`report_sha256` 及 `observations`。归档人核对真实架构、非 root 原生宿主、候选制品和可重跑命令。上游模型或 MCP 服务可回环替代，适配器和网关使用真实制品。fixture 自测、直连候选、显式请求绕开公共门控的路径留在诊断记录。
3. `observations` 以矩阵声明为 key，例如 `installation`、`cli_local` 或 `skill@session_model`。每项包含脱敏后仍保留结构的绝对 `entrypoint`、实际 `version`、入口 `sha256`、`checks` 及 `receipt`。带来源的记录填写 `source`。模型阶段通过时还记录与公共报告一致的 `upstream`，区分 `loopback` 与 `supplier`。数字员工产品流使用获授权的供应商证据。明确不支持需要 `version_contract` 与正式拒绝回执。Amp 固定版的原生模型来源与数字员工固定合同的客户端模型来源均待补正式拒绝回执。必需检查名见核验器的 `CAPABILITIES`。[核验器](../../../scripts/verify_acp_linux_matrix.py)
4. 每个 `receipt` 记录同目录脱敏文件名 `report`、`report_sha256`、`passed: true`、`exit_code: 0` 和正整数 `assertions`。回执应能核对执行路径、制品、候选、结论及各检查名对应的实际观察。对 `session_model` 必须保存正式能力查询与来源回读；Skill、MCP、审批分别归档实际可见性、工具调用结果、批准/拒绝与撤权。
   `session_model` 通过时另填同一回执格式的 `capability_receipt`。其 JSON 记录 `endpoint`（`/v1/acp-model-source/<key>`）、`http_status` 和脱敏 `response`，保留实际 `model_source_capabilities` 数组。核验器从正式响应检查所选来源状态。
5. 任务 47 在各架构目录分别归档 `deb.review.json` 与 `rpm.review.json`，任务 48 归档各架构下及 `macos-arm64/` 下的 `gateway-workbench.review.json`。这些记录包含 `platform`（`Linux` 或 `macOS`）、`architecture`（macOS 使用 `arm64`）、`candidate_commit`、`native: true`、`execution`（包用 `installed_package`，工作台用 `gateway_workbench`）和按检查名索引的 `checks` 回执。包另有 `package`（`deb` 或 `rpm`）、`package_architecture`（包元数据中的架构）和 `artifact`（`version`、`sha256`）。检查名见 `PACKAGE_CHECKS`、`WORKBENCH_CHECKS`。[核验器](../../../scripts/verify_acp_linux_matrix.py)
