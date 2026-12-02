# Auggie 0.37.1 Linux 验收

Linux x86_64 GNU 和 aarch64 GNU 均待实机验收。本轮未执行 Cargo、单元测试或实机探针，两种架构均没有新增制品摘要、会话计数或登录结果。[macOS 既有证据](../../skill-coexistence/auggie.md)

| 路径 | x86_64 GNU | aarch64 GNU | 当前入口与证据缺口 |
| --- | --- | --- | --- |
| 原生 ACP 安装与发现 | 安装门控、发现待验证 | 安装门控、发现待验证 | 正式安装接口拒绝未审查的发行物。探针用仓库已固定的 npm 归档暂存原生入口，经正式网关回读 `auggie --acp`，再执行独立 `initialize`。此路径只提供发现与握手诊断。 |
| `cli_local` | 缺账号及会话证据 | 缺账号及会话证据 | 网关允许保存原生模型来源。私有验收环境无供应商登录状态，原生握手不能证明正式网关执行过模型请求。登录、授权以及实际请求单独验收。 |
| `session_model` | 生产门控拒绝 | 生产门控拒绝 | 探针要求正式能力查询返回 `unsupported_cli`，并要求新会话提交选择时返回对应的 HTTP 400。两种架构均缺经正式安装、发现、选模和启动的受审中继入口。 |
| 技能、MCP 与审批 | 生产门控拒绝 | 生产门控拒绝 | 原生本地技能由供应商控制。选中技能追加和受限 MCP 需要 Linux 宿主隔离、宿主批准与 MCP 请求 ID 关联。现有候选补丁仅为受限调用附带原始工具调用 ID。 |
| 多轮、恢复、取消与清理 | 待验证 | 待验证 | 需记录真实模型续轮、进程重启后的续接、取消后续轮、工作区及根外文件权限和 ACP、中继及 MCP 子进程清理。当前探针仅检查其启动的私有网关及原生握手进程的清理。 |

原生探针只暂存经 `contracts.json` 中的 npm SHA-512 和原始入口 SHA-256 核验的 Node.js 入口和包清单。供应商清单要求 Node.js 20 或更高版本，并声明可选原生依赖 `node-pty@1.2.0-beta.14`。正式安装仍缺双架构的完整包布局审查，包括 `node-pty` 制品或经审查的无 PTY 合同，探针跳过该可选依赖。

探针另在私有目录复制原包，依次执行 v2 补丁与 Linux MCP 补丁。后者先核验 v2 入口、模型桥摘要和唯一 MCP 锚点。候选文件留在私有目录，正式发现只接受本探针的原始入口。正式受限启动仍缺 Linux 宿主隔离和网关审批消费接线，需要约束文件与进程并将一次授权绑定到本次调用 ID、工具及参数。远程索引隔离、技能共存、符号链接拒绝以及批准一次和拒绝零次的 MCP 计数须在正式受限会话中取证。[Linux 候选补丁](../../../../../patches/acp-model-source/auggie/apply-linux.py) · [现有技能与续轮探针](../../../../../scripts/acp_skill_coexistence/auggie.py)

## 回归入口

在两种 GNU 目标上分别使用无 root 干净用户执行。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent auggie --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/auggie.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_auggie_
python3 -m unittest discover -s scripts/tests -p test_auggie_linux_acceptance.py
```

当前正式探针检查原生安装发现、来源门控和自身进程清理。只要缺真实模型请求或其他阶段的证据，报告整体仍为未通过。
