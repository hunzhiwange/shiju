# 任务 32 · CodeBuddy · `codebuddy` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `codebuddy` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 2.179.3。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 当前实施与剩余阻塞（固定组件接续）

- 生产安装入口已实现：使用 Gemini `9010064a0` 同版官方 Node 22.22.3 字节与共享固定成员安装能力；无需修改任务 45 所有的共享格式。双架构合约现为 `reviewed`，以 Node ZIP + 固定 npm 组件直接接入正常安装/发现/整树重验。x64 固定 9,366 文件与 23 包；ARM64 固定 9,351 文件与 23 包，声明运行依赖、传递依赖和必要 peer 已闭合。
- 保留原 launcher 全部引导逻辑，以成员重命名为 `.cjs` 满足当前共享 Node/绝对 JS 边界；内容摘要及相对目录不变。ARM64 消费 Qwen `6c1abf325` 已审的 Microsoft 原生 ripgrep，映射至供应商所有 Windows 共用的 `vendor/ripgrep/x64-win32/rg.exe`，固定来源、MIT 许可、SHA-256 与 `0xaa64` 身份，未改 bundle 或回退 PATH/x64 仿真。
- 本轮静态读取与核对官方归档，私有组装两套完整选定源树并按生产合约逐字节核对；不运行供应商代码或安装器。补写独立生产安装器夹具测试、双架构配方/依赖闭包和 ARM64 搜索正反测试，更新真实网关探针冷装/幂等/发现/整树/篡改拒绝路径。历史补丁器 UTF-8/LF 修复保留，旧 Unix Shell 技能补丁不应用于此 stock Windows 安装。
- 首个剩余断点：固定 Node/JS 启动的私有模型/账户状态与审批语义仍无 CodeBuddy Windows 完整合约，`cli_local` / `session_model` 保持 false。Shell 原生回调、ToolSearch/DeferExecuteTool、技能与工具投射、ARM64 受限执行/trash 等效能力仍待实施和原生取证，不以安装支持升档这些能力。
- 不再等待共享安装格式；后续需要原生 Windows 两架构环境中的请求形状、供应商账户/回环模型与权限回执，或合法 ARM64 受限执行组件。版本、源配方和剩余清单见 [持久回执](../../docs/dev/acp/windows/codebuddy.md)。本卡因真实实施缺口保留 `已阻塞`。
- 按 `$do-task-plans-speed` 未运行 Cargo、单元测试、打包、安装或实机；有效执行用例数 0。仅源归档身份/文件树组装、Python AST 与差异空白检查。统一回归命令见回执，新增 `py -3 -m unittest discover -s scripts/tests -p test_codebuddy_windows_components.py`。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/codebuddy.json`。
- 新建本适配器的探针 `scripts/acp_windows/codebuddy.py` 与脱敏回执 `docs/dev/acp/windows/codebuddy.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/codebuddy.rs`。
- 核查或定向修改 `crates/libs/acp-client/src/client/codebuddy_access.rs`。
- 核查或定向修改 `crates/libs/acp-agent-registry/src/managed_runtime/codebuddy.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/codebuddy/`。

## 上下文

当前注册命令 `codebuddy`，默认参数 `&["--acp"]`。Windows 核心断点是固定受管入口、--acp 参数及 ToolSearch/DeferExecuteTool 分派。

- 仓库对照 [ codebuddy.md ](../../docs/dev/acp/mcp-acceptance/codebuddy.md)。
- 仓库对照 [ codebuddy.md ](../../docs/dev/acp/skill-coexistence/codebuddy.md)。
- 仓库对照 [ codebuddy.py ](../../scripts/acp_skill_coexistence/codebuddy.py)。

## 测试计划

- 在 `scripts/acp_windows/codebuddy.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent codebuddy --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_codebuddy_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 验证 npm 实际 Node 入口带 --acp、私有模型和技能隔离，保留延迟发现并确认 Shell 回调与工作区中文路径。测完整服务名和来源、同 ID 续轮、显式拒绝和退出。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。
