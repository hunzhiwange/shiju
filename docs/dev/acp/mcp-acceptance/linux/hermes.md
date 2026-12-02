# Hermes 0.19.0 Linux 验收

正式安装入口接入 Linux GNU x86_64 和 aarch64。网关通过同一启动器发现并启动托管 Hermes，固定参数为 `acp`。安装使用 Python 3.12 与 `[acp,cli,mcp]`，校验 Hermes 0.19.0、MCP SDK 1.26.0 和 ACP SDK 0.9.0 的 wheel 摘要。依次应用会话状态、技能共存和 Linux MCP 补丁。发布前核对 Python ELF 架构、wheel 元数据、启动器和补丁后文件摘要。发布使用私有暂存与原子改名，重装复用通过校验的目录。

| Linux GNU 架构 | 安装及 `cli_local` | `session_model`、选中技能及 MCP | 登录或授权 |
| --- | --- | --- | --- |
| x86_64 | 已接入，待原生回归 | 生产入口拒绝，待宿主隔离和调用租约证据 | 供应商账号未验 |
| aarch64 | 已接入，待原生回归 | 生产入口拒绝，待宿主隔离和调用租约证据 | 供应商账号未验 |

`cli_local` 由 Hermes 自己选择和配置模型。桌面原生工具会话须有当前全访问授权。受限启动需要 Linux 的文件、终端、网络隔离证据。托管 MCP 还需证明生产网关能在下游调用前消费与当前会话、工具和原始调用 ID 绑定的单次批准，并能在撤权和恢复后阻止旧租约。两架构仍缺这些证据，生产门控保留。原有 [Hermes MCP 回执](../hermes.md) 覆盖 Darwin。

## 统一回归

在两种架构的非 root Linux GNU 宿主分别执行并保留各自 JSON。回环模型只替代上游 API，MCP 测试端提供随机附件和调用审计。供应商账号登录与真实上游另行验收。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent hermes --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/hermes.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_hermes_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_hermes_
```

正式网关探针覆盖两次安装、摘要损坏后的发现拒绝、来源回读、真实模型请求、流式续轮、取消后继续、网关重启后恢复、挂载门控和进程清理。直接 ACP 探针覆盖私有工作区读写、历史重载、原生项目技能和选中技能共存、未选技能隐藏、终端批准和拒绝，以及模型按原调用 ID 收到 MCP 调用结果。直接探针使用测试端投影，生产挂载和审批阶段保持阻塞状态。当前未执行 Cargo、单元测试或 Linux 实机验收。
