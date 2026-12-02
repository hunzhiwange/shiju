# OpenClaw 2026.10.10 Linux 验收

本轮已接入正式网关的固定版原生安装和发现，并编写回归探针。Cargo、单元测试和两种架构的实机探针均未运行。

| 项目 | GNU x86_64 | GNU aarch64 |
| --- | --- | --- |
| 正式安装、发现、重复安装、错误架构及摘要拒绝 | 待回归 | 待回归 |
| `cli_local` 原生模型、流式多轮、取消后再提示、两层网关及 ACP 重启后的续接 | 待回归 | 待回归 |
| `session_model` 能力查询和会话启动 | 生产拒绝，独立 Gateway 候选待回归 | 生产拒绝，独立 Gateway 候选待回归 |
| 原生工作区技能读取、会话技能投影、stdio MCP | 原生技能待回归。会话挂载生产拒绝，直连候选待回归 | 原生技能待回归。会话挂载生产拒绝，直连候选待回归 |
| 当前完全访问授权与取消清理 | 待回归 | 待回归 |
| Gateway 工具逐次批准与拒绝 | 生产缺少审批和操作系统隔离证据 | 生产缺少审批和操作系统隔离证据 |
| 供应商登录、授权及真实账号请求 | 缺授权及实测 | 缺授权及实测 |

## 安装与门控

正式安装沿用固定 npm 发行包、上游完整性检查和仓库的扫描器与 stdio 所有权补丁。在私有暂存目录准备，并在发布前核对入口、补丁文件、npm 锁记录、对应架构的三个原生 ELF 和 SHA-256。已装发现与固定入口再次启动时重查制品。固定参数为 `acp`。Linux 目录使用独立修订 `openclaw-2026.10.10-linux-cli-v1`。临时目录中的诊断制品无法成为正式默认入口。无固定安装时继续发现用户的显式原生安装。

安装要求网关 PATH 上的 Python 3、npm、Node.js 24.22.3 和 npm 仓库访问。运行时仍通过原生 npm 入口及宿主 PATH 选择 Node。验收会检查实际 Node 版本，按清单取得对应架构的 Node 归档时应先核对归档 SHA-256。OpenClaw 包及三个受审入口文件的摘要、原生依赖完整性与架构摘要分别见 [发行合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) 和 [Linux 清单](../../../../../patches/acp-model-source/openclaw/linux.json)。

正式探针使用同一个网关安装并发现的入口，通过真实 ShiJu 网关完成 `cli_local` 会话和后续轮次。独立的前台 OpenClaw Gateway 负责原生会话，探针核对进程拥有的回环监听、实际使用的本地模型、不同进程中的 ACP 桥、取消终态以及清理。取消后及 ShiJu、OpenClaw Gateway 和 ACP 桥重启后，以先前提示标记检查对话延续，并用另一会话检查历史隔离。在未授权及授权撤回时检查正式入口拒绝。回环服务只替代模型上游和 MCP 服务。

直连诊断用相同的固定版分别启动空选集、挂载和撤除会话。测试 Gateway 显式选用另一模型，检查原生和选中技能正文与附件、未选技能不可见、根外读取拒绝及 stdio 返回值按调用 ID 到达模型。预期只有挂载轮执行一次只读 MCP，原生桥收到的 ACP 逐次审批数为零。该对照验证工具执行路径和缺失的审批回调。Linux 还需证明操作系统级工作区、文件、网络及进程约束，并经正式网关验证实时拒绝、撤权、恢复及分叉，才能开启受管模型与挂载。HTTP/SSE 和原生来源的会话挂载继续受生产门控。历史适配及 Darwin 受限路径见 [OpenClaw MCP 验收](../openclaw.md) 和 [技能共存验收](../../skill-coexistence/openclaw.md)。

## 统一回归

在两种非 root Linux GNU 目标上分别执行，保留退出状态、实际断言与效果计数、失败阶段和授权结果。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_openclaw_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_openclaw_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent openclaw --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/openclaw.json"'
```

公共报告将候选诊断的断言与正式路由的效果分别计数。生产门控生效期间，受管模型、会话挂载和逐次审批阶段应保留缺证状态。另行记录非交互 PATH 缺少 Node、安装中断后的重试、沙箱外越界与供应商登录结果。
