# Dirac 0.5.24 Linux 验收

实现已接入 Linux GNU x86_64 和 aarch64 的正式安装与发现入口。两种架构均待统一回归。本轮未运行 Cargo、单元测试或实机探针。

| 范围 | x86_64 | aarch64 |
| --- | --- | --- |
| 安装、发现、重复安装、摘要失效 | 待回归 | 待回归 |
| `cli_local` 流式多轮、取消后续轮、网关重启后恢复 | 待回归 | 待回归 |
| 私有 `session_model` | 生产拒绝，直连候选待回归 | 生产拒绝，直连候选待回归 |
| 会话技能与 MCP | 生产拒绝，直连候选待回归 | 生产拒绝，直连候选待回归 |
| 原生工具授权和进程清理 | 待回归 | 待回归 |
| 供应商登录、凭据和真实账号请求 | 缺授权及实测 | 缺授权及实测 |

正式安装沿用固定 npm 发行版与 MCP SDK 1.32.2 的归档完整性校验，在私有目录依次应用原补丁和 Linux 补丁，再校验后原子发布。安装和运行需网关 PATH 上的 Node.js，安装还需要 npm、Python 3 及访问固定 npm 和 ripgrep 下载地址。发现与启动重查补丁入口、MCP 模块、会话模块及对应架构的 ripgrep 摘要。固定启动参数为 `--acp`。预期文件和归档 SHA-256 见 [Linux 制品清单](../../../../../patches/acp-model-source/dirac/linux-artifacts.json)。

正式网关探针使用隔离的原生配置和回环 Chat Completions 模型。它检查安装和摘要失效、当前全访问授权、禁用的模型来源和挂载选项、实际启动的固定入口、原生技能读取与搜索、多轮及恢复、取消与进程退出。回环仅替代模型上游和 MCP 服务。

私有模型候选经同一个已安装入口直连 ACP，使用独立的 `DIRAC_DIR` 和 `DIRAC_DATA_DIR`。探针检查选中和未选技能的可见性、STDIO MCP 结果随调用 ID 进入模型续轮、同一会话的再次提示，以及批准、拒绝、取消三种结果。预期只有批准的一轮触发一次下游工具调用。无挂载会话可尝试恢复。固定补丁要求挂载在新会话中建立，已挂载会话在进程重启后必须拒绝加载、恢复和分叉，即使请求提交空选集。探针随后新建空选集会话，检查技能与工具不再可见。HTTP/SSE、额外服务环境变量和正式网关持久化挂载未获 Linux 验收。真实供应商登录与正式托管模型、挂载授权各自保留证据缺口。

在两种非 root Linux GNU 目标上分别执行：

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_dirac_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent dirac --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/dirac.json"'
```

公共报告记录各阶段的断言、效果和拒绝数。生产门控仍生效时，`session_model`、挂载及其授权阶段应保留为缺证，直连候选结果只用于诊断。分别归档实际退出状态、断言计数及登录结果。
