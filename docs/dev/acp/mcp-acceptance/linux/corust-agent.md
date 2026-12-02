# Corust Agent Linux 验收

任务 15 的实现和测试已编写，Linux 运行证据待统一回归。固定版本为 Corust Agent v0.6.0。Darwin arm64 的私有模型、技能与 MCP 历史回执见[共存验收](../../skill-coexistence/corust-agent.md)。

| 目标 | 托管安装与原生入口 | 模型与工具边界 |
| --- | --- | --- |
| Linux GNU x86_64 | 固定制品 `agent-linux-x64.tar.gz`（资产 ID `419147802`），内含唯一的可执行入口 `corust-agent-acp`，ACP 参数为空。ELF 版本需求包含 `GLIBC_2.39`。安装器拒绝较旧或无法识别的 glibc，Ubuntu 22.04 的 glibc 2.35 无法运行该制品。兼容宿主上的网关安装、重装及发现待回归。 | `cli_local` 回环推理、同会话续轮、取消后续轮、重启恢复与原生读取审批待回归。`session_model` 仍缺已审 Linux 进程与 MCP 隔离。选中的宿主技能和会话 MCP 仍被拒绝。 |
| Linux GNU aarch64 | v0.6.0 的发布页没有 Linux ARM64 制品。对应标签树只有发布工作流、许可证、扩展清单和图标，未找到可复现构建所需的 Corust 源码。托管安装与跨架构制品启动保持拒绝。 | 缺固定入口，原生会话、模型、工具与回收均待补证。`cli_local` 的通用配置选项允许用户提供自有入口。私有模型及会话挂载继续拒绝。 |

静态读取官方资产并核对仓库清单。归档 SHA-256 为 `2a2e42572b317c83d38f3c373ef5f417e83b0ccabf2fb43ff2aa038ab9f73ba2`，入口 SHA-256 为 `3392fe6c6609a84824323f755b720f31f2d158ab6c74dbe360843334e02f1547`。入口为 x86-64 ELF，最低 glibc 版本来自 `llvm-readelf --version-info`。 [官方制品](https://github.com/rustingai/corust-agent-release/releases/expanded_assets/v0.6.0) · [官方标签树](https://api.github.com/repos/rustingai/corust-agent-release/git/trees/v0.6.0?recursive=1)

## 网关验收

单 key 驱动通过桌面安装 API 安装两次，通过 ACP 默认配置核对命令、参数、入口摘要和篡改后的拒绝。它用固定入口检查初始化及创建会话，再经网关提交真实 ACP 请求。回环服务只替代 OneRouter 上游，匹配模型 ID、请求提示、上一轮答复及原生读取结果的原始调用 ID。原生读取各请求一次批准与拒绝。显式技能和 STDIO MCP 拒绝轮要求模型请求和 MCP 执行计数均为零。审批、取消、恢复、清理和真实断言数以运行生成的 JSON 为准。

供应商账号、登录、在线模型和当前租户授权未执行。Linux 私有中继、批准后执行会话 MCP、挂载撤权和恢复隔离需要独立的受审启动边界及本机回执。ARM64 运行应留下托管安装的拒绝证据和制品缺口。

## 统一回归

x86_64 使用非 root、glibc 2.39 或以上的 Linux GNU 宿主。aarch64 使用独立非 root Linux GNU 宿主。按各自架构归档报告。

```sh
python3 -m unittest discover -s scripts/tests -p test_corust_linux_install.py
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_corust_agent_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent corust-agent --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/corust-agent.json"'
```

本轮未运行 Cargo、单元测试或 Linux 实机验收。没有 Linux 网关或会话运行回执。
