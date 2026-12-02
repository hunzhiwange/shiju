# 任务 10 · 识矩数字员工 · `employee-acp` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7
- 状态 `未开始`
- 目的 完成 `employee-acp` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前首方数字员工内置注册，历史通用共存矩阵以外的条目。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/employee-acp.json`。
- 新建本适配器的探针 `scripts/acp_windows/employee_acp.py` 与脱敏回执 `docs/dev/acp/windows/employee-acp.md`。
- 核查或定向修改 `crates/libs/acp-agent-registry/src/lib.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/request.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/request_tests.rs`。
- 核查或定向修改 `crates/vw-agent/src/gateway/api/handlers/session/employee_acp_tests.rs`。

## 上下文

现有认证宿主通过当前可执行程序起 ACP，子进程凭据只由认证网关注入。


## 测试计划

- 在 `scripts/acp_windows/employee_acp.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent employee-acp --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_employee_acp_` 定向复验。另用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-agent --lib employee_acp_gateway_` 核对现有跨用户、停止和恢复边界。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 用安装后的 shiju.exe 走数字员工正式入口，比较本机和远端网关、双用户同租户、不同租户与中断后重连。核对当前消息、流取消、会话原 ID 及首方凭据只对该子进程可见。用跨用户读取、伪造目标与普通 ACP 环境继承当反例。按数字员工原契约验证普通选模、MCP 和技能能力未被误广告。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。
