# 任务 27 · DimCode · `dimcode` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `dimcode` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.5.28。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/dimcode.json`。
- 新建本适配器的探针 `scripts/acp_windows/dimcode.py` 与脱敏回执 `docs/dev/acp/windows/dimcode.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/dimcode.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/dimcode.rs`。
- 核查或定向修改 `crates/libs/acp-client/src/client/dimcode_access.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_dimcode.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/dimcode/`。

## 上下文

当前注册命令 `npx`，默认参数 `&["-y", "dimcode@0.5.28", "acp"]`。历史 HTTP/SSE 实测，Windows 的构建入口和挂载时官方工具共存缺证。

- 仓库对照 [ dimcode.md ](../../docs/dev/acp/mcp-acceptance/dimcode.md)。
- 仓库对照 [ dimcode.md ](../../docs/dev/acp/skill-coexistence/dimcode.md)。
- 仓库对照 [ dimcode.py ](../../scripts/acp_skill_coexistence/dimcode.py)。

## 测试计划

- 在 `scripts/acp_windows/dimcode.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent dimcode --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_dimcode_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 固定 npm 包，验证 HTTP/SSE 与现有传输限制、原生工具与已准许服务并存和结果映射；对不可落实名单的条件保留明确报错。测私有 Provider 配置不会覆盖用户配置。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 执行记录

- 已提交 `8050f34d20`，固定 x64 原版 npm 归档和 Bun 补丁输出摘要，编写私有 Provider DACL 写入、网关拒绝探针及定向测试。
- x64 首个实施断点是生产安装器只接收独立 ZIP 和文本补丁，固定供应商包是 TAR.GZ，且共存需二进制补丁。ARM64 同版本 npm 查询返回 HTTP 404，需同版本原生制品或获授权的固定源码构建。两架构保持 `pending`。
- 共享安装器、私有目录及技能门禁交给任务 53。静态依据、最小接线和验证缺口见 [持久回执](../../docs/dev/acp/windows/dimcode.md)。未执行 Cargo、单元测试、打包和 Windows 原生验收。
- 复查 `f1695da496` 和 `cdbd137ec0`。Windows 历史身份回读已修正，新增独立 PE 安装要求下载与入口摘要一致且不接受补丁，仍无法消费 DimCode 固定归档。共享工作区只找到既有 Darwin 缓存。保留 x64 制品处理和 ARM64 同版本原生入口两个实施断点。
- 已提交 `c4c4b34794`，新增 x64 本地固定归档原版握手探针、隔离状态与架构检查，以及安装原因和模型来源回读断言。未重复下载；本轮未运行 Cargo、单元测试、打包或 Windows 原生验收。
- 本轮按 `do-task-plans-speed` 复查共享安装器，仍只支持 ZIP/单 PE 与文本补丁。新增独占 `prepare_windows.py`：在 Windows 原生 x64 的新 DACL 私有目录内，将本地固定 TGZ 经归档/入口/补丁/输出摘要及 PE 架构核验后制备为可重复的单入口 ZIP 候选，保留能力关闭与来源回执；新增 5 个独立单元用例，覆盖篡改、输出拒绝、清理和不覆盖。未执行候选制备、Cargo、单元测试、打包或实机验收。
- 保留 `已阻塞`：x64 首个生产断点仍是共享安装器不能直接消费固定 TGZ 与 Bun 二进制补丁。替代路径已写齐候选 ZIP 制备，但尚需实际制品摘要、获授权的固定 HTTPS 地址及重分发依据，随后由任务 53 接入现有 ZIP 安装器、私有模型目录和技能门禁。ARM64 仍需同版本原生制品或有许可/授权依据的固定源码入口。原生验收缺口另待统一回归，不能以此替代实施阻塞。
- 提交曾被活跃后台 `git status --ignored --porcelain=v1 -z` 持有的 `.git/index.lock` 拒绝；`lsof` 已确认实际持有者。未删除他人锁，保留本任务独立文件与定向暂存，等待可用窗口重试提交。
