# Auggie 0.37.1 Linux 验收

Linux x86_64 GNU 和 aarch64 GNU 均待实机验收。本轮未执行 Cargo、单元测试或实机探针，两种架构均没有新增制品摘要、会话计数或登录结果。[macOS 既有证据](../../skill-coexistence/auggie.md)

| 路径 | x86_64 GNU | aarch64 GNU | 当前入口与证据缺口 |
| --- | --- | --- | --- |
| 原生 ACP 安装与发现 | 待验证 | 待验证 | 正式安装使用 npm 的 `@latest`，发现使用原生 `auggie --acp`。探针从干净 npm 前缀执行两次正式安装，并要求网关发现同一原生入口。只有供应商版本、原始入口摘要和版本回读均匹配 0.37.1 时才执行原生 `initialize`。固定版本安装尚缺批次 1 的 Auggie 专用接线。 |
| `cli_local` | 缺账号及会话证据 | 缺账号及会话证据 | 网关允许保存原生模型来源。私有验收环境无供应商登录状态，原生握手不能证明正式网关执行过模型请求。登录、授权以及实际请求单独验收。 |
| `session_model` | 生产门控拒绝 | 生产门控拒绝 | 探针要求正式能力查询返回 `unsupported_cli`，并要求新会话提交选择时返回对应的 HTTP 400。两种架构均缺经正式安装、发现、选模和启动的受审中继入口。 |
| 技能、MCP 与审批 | 生产门控拒绝 | 生产门控拒绝 | 原生本地技能由供应商控制。选中技能追加和受限 MCP 需要 Linux 宿主隔离、宿主批准与 MCP 请求 ID 关联。现有候选补丁仅为受限调用附带原始工具调用 ID。 |
| 多轮、恢复、取消与清理 | 待验证 | 待验证 | 需记录真实模型续轮、进程重启后的续接、取消后续轮、工作区及根外文件权限和 ACP、中继及 MCP 子进程清理。当前探针仅检查其启动的私有网关及原生握手进程的清理。 |

原生包以 `contracts.json` 中的固定 npm 完整性与 `original` 摘要为对照。Linux 候选补丁以同一契约的 v2 入口和模型桥摘要为输入，且要求 MCP 调用锚点唯一。候选产物还缺少固定输出摘要和独立的 Linux 宿主隔离入口。正式安装器当前不应用该补丁。远程索引禁用属于会话模型补丁的行为，须在两种架构的正式受限会话中确认没有远程请求。选中和原生技能共存、未选技能不可见、越界/符号链接拒绝以及批准一次和拒绝零次的 MCP 计数均由后续回归取证。[Linux 候选补丁](../../../../../patches/acp-model-source/auggie/apply-linux.py) · [现有技能与续轮探针](../../../../../scripts/acp_skill_coexistence/auggie.py)

## 回归入口

在两种 GNU 目标上分别使用无 root 干净用户执行。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent auggie --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/auggie.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_auggie_
python3 -m unittest discover -s scripts/tests -p test_auggie_linux_acceptance.py
```

当前正式探针检查原生安装发现、来源门控和自身进程清理。只要缺真实模型请求或其他阶段的证据，报告整体仍为未通过。
