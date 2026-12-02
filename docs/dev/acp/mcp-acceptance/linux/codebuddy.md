# CodeBuddy 2.179.3 Linux 验收

| GNU 架构 | 制品合同 | 当前缺口 |
| --- | --- | --- |
| x86_64 | 固定 npm 包、x64 原生助手与依赖、托管入口 `codebuddy --acp` | 待在非 root 宿主采集安装、会话、审批与清理证据 |
| aarch64 | 同一固定 npm 包、arm64 原生助手与依赖、托管入口 `codebuddy --acp` | 待在非 root 宿主采集安装、会话、审批与清理证据 |

供应商安装器在私有暂存目录按清单安装并应用已有补丁，校验主入口、原生助手和依赖后才发布。任务 2 已注册 `codebuddy` 安装槽位。正式发现和启动使用同一固定入口，启动前重新复核制品和固定参数。[Linux 制品合同](../../../../../patches/acp-model-source/codebuddy/linux-artifacts.json)

- 驱动核对冷装、重复安装、原生助手损坏后的拒绝和恢复发现。在私有工作区先核对缺少当前全访问授权的拒绝，再由独立获授权会话验证 `cli_local` 回读、回环模型请求、流式续轮、取消后续轮和网关重启恢复。回环模型仅返回文本。
- `session_model` 保持 Linux 门控。驱动核对能力查询和来源选择均拒绝。私有回环没有调用付费模型，未做供应商账号登录及授权验收。
- 私有原生进程的候选探针回读 `default → plan → default`，分别处理普通写入、STDIO MCP 的一次批准和拒绝，以及独立的退出计划确认。写入内容、MCP 审计行和原始调用 ID 用于核对候选行为。正式网关仍要求当前全访问授权，原生候选探针的结果单独用于回归。
- 选中 Skill 和 MCP 走正式拒绝校验。两种架构的选中与未选隔离、HTTP/SSE、撤权、分叉和进程清理仍待取证。[历史 macOS 验收](../codebuddy.md)

本轮只编写实现和测试。Cargo、单元测试及双架构实机验收留待统一回归。在两种架构的非 root Linux GNU 目标机分别运行：

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent codebuddy --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/codebuddy.json"'
```
