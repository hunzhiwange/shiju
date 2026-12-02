# TRAE Linux ACP 接入与回归记录

2026-12-02，任务 44。正式托管入口是 0.121.3 原版 `traecli acp serve`，复用既有 Linux 安装、发现和启动校验。验收脚本和门控单测已编写，Cargo、单测及实机验收留待统一执行。来源、固定参数和制品 SHA-256 见 [Linux 制品清单](../../../../../patches/acp-model-source/trae/linux.json)。

| GNU Linux 架构 | 原包 | ELF machine | 实测状态 |
| --- | --- | --- | --- |
| x86_64 | `trae-cli_0.121.3_linux_amd64.tar.gz` | 62 | 待原生回归 |
| aarch64 | `trae-cli_0.121.3_linux_arm64.tar.gz` | 183 | 待原生回归 |

两架构共用清单中的预期构建提交 `72fe00ff52f56b0eb11a37bd561d4f10a4a44354`。安装器核对归档摘要、唯一常规归档项、可执行文件摘要及 ELF 架构。Linux 探针经正式网关请求检查初次和重复安装、发现、篡改拒绝、网关重启后的发现以及原版版本和构建标识。原版 ACP 初始化、可用时的空会话创建及进程退出在私有目录检查。网关诊断使用同一安装入口。

| 能力 | 两架构的门控与证据缺口 |
| --- | --- |
| `cli_local` | 能力查询允许选原生来源。正式工具会话要求当前全访问授权。探针检查无授权及撤销授权后的拒绝。 |
| 供应商登录及模型 | 探针以空凭据运行。需用获授权的隔离账号实测登录、失效和退出，核对指定模型请求、流式多轮、取消后续轮及进程重启后的历史恢复。 |
| `session_model` | 正式选源拒绝。两架构缺少受审私有制品、限于绑定回环中继的网络隔离及凭据边界证据。旧共存脚本从入口报告该缺口。 |
| 选中技能和会话 MCP | 保持拒绝。探针覆盖技能、stdio 与 SSE 配置的拒绝。待验证原生技能共存、选集隔离、HTTP MCP，以及只读工具批准和拒绝、原调用 ID 关联与撤权。 |
| 进程清理 | 探针检查原版 ACP 和私有网关进程退出。供应商模型会话、并行会话隔离和取消后的子进程清理待回归。 |

Darwin arm64 的私有原生组合和模型、挂载证据见 [TRAE MCP 对照记录](../trae.md)。

## 统一回归入口

在两种目标架构的非 root GNU Linux 环境分别运行。网关 JSON 包含通用断言、效果和拒绝计数。登录及真实供应商模型需单独取证，当前探针会将缺证阶段报告为阻塞。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_trae_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent trae --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/trae.json"'
```
