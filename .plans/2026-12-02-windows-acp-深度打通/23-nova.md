# 任务 23 · Nova · `nova` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8、9
- 状态 `已阻塞`
- 目的 完成 `nova` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 1.1.65。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/nova.json`。
- 新建本适配器的探针 `scripts/acp_windows/nova.py` 与脱敏回执 `docs/dev/acp/windows/nova.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/nova.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/nova.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_nova.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/nova/`。

## 上下文

当前注册命令 `npx`，默认参数 `&["-y", "@compass-ai/nova@1.1.65", "acp"]`。owner approval 下原生没有会话 MCP 三传输闭环，受管用独占会话扩展。

- 仓库对照 [ nova.md ](../../docs/dev/acp/mcp-acceptance/nova.md)。
- 仓库对照 [ nova.md ](../../docs/dev/acp/skill-coexistence/nova.md)。
- 仓库对照 [ nova.py ](../../scripts/acp_skill_coexistence/nova.py)。

## 测试计划

- 在 `scripts/acp_windows/nova.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent nova --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_nova_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 为 Windows 运行时核对私有模型表和扩展加载，证明审批前零下游调用，允许后官方只读与 MCP 共存；测同名服务归属、拒绝、取消和目录撤除。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 快速实施回执

固定版 Windows 专用包查询返回 404。官方通用包已校验，但生产安装入口目前只接受带原生 PE 入口的 ZIP，且现有 Nova 会话补丁的 Windows 授权待确认。原版同摘要 bundle 在 owner approval 模式拒绝显式 MCP 挂载。继续实现需要受审的原生 Node 与固定依赖接线，以及供应商允许的会话扩展方案。双架构合约保留 `pending`。

已补网关拒绝探针和测试用例。Cargo、单元测试、打包及实机验证均留待统一回归。详情、最小共享修复及复跑命令见 [Nova Windows 回执](../../docs/dev/acp/windows/nova.md)。

复查共享工作区，Windows 仍仅提供 ZIP/PE 和 GLM 专用 Node 入口。Nova Linux 投影接线仍限定 Linux。已补现有归档的包装器与 bundle 摘要、安装诊断和技能门禁断言。待提供双架构受审 Node/固定依赖接线及供应商许可的会话扩展方案。

## 2026-12-03 接续实施

- 使用 `do-task-plans-speed`，本轮仅实施与编写测试，不执行 Cargo、单元测试、打包或实机验收。
- 已复查持久回执、独占合约、当前共享 Windows 分派和 Nova 补丁。首个生产断点仍为 `check_install_target` 对 Nova `Pending` 的拒绝。共享入口现支持 ZIP/PE 与单文件 PE，但尚无固定 Node 加 npm 全依赖的组合安装；GLM 专用入口与 Linux 投影均不能直接复用于本 key。
- 修复非忽略协议夹具硬编码 `python3`：Windows 改用 `py.exe -3 -u`。新增 HTTP、SSE MCP 拒绝用例，连同 stdio 断言拒绝后未发送建会话和 prompt 请求。现有生命周期、权限拒绝、owner approval 和失败终态用例复用该平台入口。仅调整本 key 独占测试与回执，未开放 Windows 能力。
- 已评估原版 npm 组合安装、GLM Node 复用、Linux 投影迁移；分别受缺完整固定依赖与安装合约、key 专用门禁、平台和会话扩展许可限制。所需输入为双架构受审 Node 与全部固定依赖摘要、任务 53 的组合安装接线，以及供应商允许 Windows 会话扩展的依据或受支持方案。无上述输入不能安全启用目标能力，继续保持 `已阻塞`，保留编号卡。
- 本轮实际测试数 0。复跑命令沿用持久回执，所有运行验证留待统一回归。
