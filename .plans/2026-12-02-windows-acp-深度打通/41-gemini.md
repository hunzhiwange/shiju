# 任务 41 · Gemini CLI · `gemini` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `gemini` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.66.0。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/gemini.json`。
- 新建本适配器的探针 `scripts/acp_windows/gemini.py` 与脱敏回执 `docs/dev/acp/windows/gemini.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/gemini.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/gemini.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/gemini/`。

## 上下文

当前注册命令 `npx`，默认参数 `GEMINI_ACP_ARGS`。存在目录信任门禁，受管审批元数据须匹配活动提示与工具。

- 仓库对照 [ gemini.md ](../../docs/dev/acp/mcp-acceptance/gemini.md)。
- 仓库对照 [ gemini.md ](../../docs/dev/acp/skill-coexistence/gemini.md)。
- 仓库对照 [ gemini.py ](../../scripts/acp_skill_coexistence/gemini.py)。

## 测试计划

- 在 `scripts/acp_windows/gemini.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent gemini --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_gemini_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 验证 Windows 的可信和不可信项目、管理员认证配置冲突，以及固定 npm 原版与受审包差异。覆盖 cli_local 与私有模型、同一轮工具结果、单次审批、拒绝、撤除，逐项记录握手声明的传输。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 快速执行回执

- 本卡独占变更已提交为 `d2395094e5`。

- 首个实施断点在共享 Windows 生产安装与发现。现有审核路径仅接收原生 EXE/ZIP，GLM 兼容分支也限自己的 key。Gemini 候选需要绝对 Node 与 JS 入口联合核验、固定 npm 运行树与安全发布。未开放双架构安装、内置启动或选模能力。
- 已静态核对官方 Gemini CLI 0.66.0 归档、补丁输入、双架构 Node 及 ConPTY 摘要与 PE 架构，已编写独立网关拒绝探针和单元测试。
- 任务 53 的最小共享接线、受管管理员策略和 ACL、工具审批与技能门禁，以及原版/补丁同版和双架构复跑命令均已记录在 [Gemini Windows 回执](../../docs/dev/acp/windows/gemini.md)。
- Cargo、单元测试、打包与 Windows 实机验收均未运行，回环与真实模型原生用例执行数均为 0。

### 续办复查

- 本轮已移除正式 ZIP 托管断点：双架构改为正常安装入口消费官方组件配方，各固定 5 个来源与 475 个最终文件，包含 Node 许可证。共享 `windows.rs`/`install.py` 完成严格配方校验、私有有界下载/解包、整树与全部原生模块校验、原子发布和发现；不执行 npm 或生命周期脚本。两个模型来源保持关闭。
- 已补生产安装入口的独立 Python 夹具与 Rust 双架构配方/整树/原生辅助件测试，更新网关探针为真实安装及幂等检查。仅静态读取固定上游归档取得完整成员身份，未制备运行树、未打包、未运行 Cargo/单测/实机、未发布。
- 当前安装实施已齐备；编号卡仍因 Windows 受管配置/历史 ACL、审批与技能门禁及原生回归缺口保留 `已阻塞`，不再要求外部托管 ZIP。下一步接通这些具体门禁，再统一做双架构原生验收。以下为历史回执。

- 最新续办：任务 53 的 `16d86e170` 已交付固定 Node/绝对 JS 的 ZIP 安装、发现及完整启动身份，旧共享接口阻塞已解除。本卡已新增离线 `prepare_windows.py`，复用双架构固定输入和精确补丁校验，生成原版/预补丁版的确定性 ZIP、完整逐文件摘要及共享 `bin`/`script`/`args` 候选草稿。双架构候选合约固定布局但保持 `pending`，生产能力未开放。
- 已编写独立单测覆盖两架构两变体的确定性、完整树摘要、篡改/错架构/覆盖拒绝与路径限制；全部 EXE/DLL/Node 原生文件须核对架构，包含原采样清单以外的辅助件。未运行制备、打包、单元测试、Cargo 或实机验收，未发布制品。
- 当前首个断点更新为：无正式受审 ZIP、实际 ZIP 摘要及固定 HTTPS 发布入口；其次是原生签名/模块解析/辅助件安全证据，Windows 管理员设置、私有历史 DACL、审批和技能门禁。本卡保留 `已阻塞`。可行替代已落实为不联网、不运行 npm/供应商程序的离线制备源码，不能替代正式制品或安全回执。后续需授权制备与双架构原生审计，复跑入口和候选转正式合约约束见持久回执。以下为历史断点记录。

- 2026-12-03 按 `$do-task-plans-speed` 复查，当前 `windows.rs` 仍只有 ZIP/PE 归档与 EXE 入口验证，不支持固定 Node/npm 树、npm scope 路径或绝对 JS 参数身份。共享冻结文件由任务 53 归属，本卡继续 `已阻塞`，不能仅因探针齐备删除。
- 已推进独占实现：候选归档通过完整摘要与成员校验后，以精确上下文/行号在内存中实际应用固定 history 补丁，校验全部参考输出摘要，新增 `patch_outputs_checked` 回执；不依赖外部 patch/npm/shell，保留原版运行树。补入重复文件段和篡改拒绝的单元测试。
- 可行替代为私有原版 Node/JS 对照及受审补丁产物预核对，不能取代生产发布。所需输入：任务 53 的固定 Node/npm 安装、完整运行树验证和绝对 JS 启动身份接口；之后再消费该接口接线，双架构原生环境用于统一回归。本轮不运行 Cargo、单元测试、打包或实机验收。

- `098412e8d1` 补上双架构原版对照探针和单测，从已固定输入准备私有运行树，检查进程架构、CLI 版本、受管启动参数的拒绝和网关 ACP 诊断状态。
- 共享层已接入 ZIP 和单文件 PE，仍缺固定 Node/npm 安装及绝对 JS 启动身份的生产接线。该缺口阻止原版和受管候选发布，保留本卡。任务 53 所需输入见持久回执。
- 本轮只做静态检查，Cargo、单元测试、打包和 Windows 实机验收均未运行。
