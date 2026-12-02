# Factory Droid 1.9.0 Linux 验收

正式网关在 GNU x86_64 和 aarch64 上安装 Factory 原版到独立目录 `droid-1.9.0-cli-linux-v1`。安装先检查供应商原版长度和 SHA-256，再在私有暂存目录校验并原子发布。默认发现、已安装状态及正式启动使用同一制品与 `exec --output-format acp` 参数。发现损坏的托管入口时拒绝自动降级。尚未安装时，沿用原生 CLI 发现规则。

| GNU 架构 | 原版 SHA-256 | 补丁候选 SHA-256 |
| --- | --- | --- |
| x86_64 | `205b94a003aec97a2343212ad40bc378bc0bdbf6d7826bd6e07372b2b3ec5cec` | `f125a2548c35bf5391f56e2ffc4b74ebdf3b4dcd23deffa743840cc80e780231` |
| aarch64 | `a5e5c1f0465d4ee73fbac38e444716f5dcafe68afb862a846a978a93f8c0ae97` | `528b38c18aefd0f8b9ab4729a4483bddb520202c54a8e27eeab0aa0d8a017bfe` |

补丁候选沿用既有固定版补丁和摘要。旧的托管补丁目录 `droid-1.9.0-model-source-linux-v2` 被排除在 Linux 原生启动入口之外，因为该补丁负责在模型目录中发布会话 MCP 工具，宿主隔离仍欠 Linux 证据。两种架构的 Linux `session_model`、受限模式、会话 Skill 与 MCP 继续关闭。桌面网关原生工具继续要求当前有效的全访问授权。其他 Linux ABI 和架构的一键安装保持关闭。[Linux 制品清单](../../../../../patches/acp-model-source/droid/linux.json)

## 验收范围与缺口

- 正式网关脚本覆盖首次和重复安装、重定向入口拒绝与恢复发现、模型来源选择及回读、原生回环 Chat Completions 流式多轮、取消后续轮、网关重启后原会话续接及进程清理。原版 ACP 进程还单独检查退出后的 `session/load` 历史重放和实际模型续轮。两个架构均待实测，也待记录下载中断后重试、非交互 PATH 和错架构制品拒绝。回环只使用测试模型，供应商登录和授权需另行取证。
- 脚本检查缺少当前全访问授权、托管模型选择及会话 Skill 和 MCP 组合的正式拒绝。私有候选复用真实 Droid ACP 进程，检查原生技能读取、选中与未选技能、撤除，以及 STDIO MCP 的逐次批准和拒绝。它通过实际工具输出、审计行与关联调用 ID 核对结果。候选的原生审批行为不能证明网关宿主隔离，阶段保持待补证。
- 两种架构均缺 Linux 宿主只读、审批后由宿主写入、根外与符号链接访问拒绝、撤权后阻断、HTTP/SSE MCP 隔离，以及受限会话重启恢复与分叉的证据。[历史 macOS 验收](../droid.md)

## 统一回归

在 GNU x86_64 和 aarch64 非 root 环境中分别运行，并按架构归档。报告应保留真实断言数、拒绝计数和未完成阶段。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_droid_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent droid --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/droid.json"'
```

本轮仅写入实现、单元测试和验收脚本。Cargo、单元测试与实机验收留待统一回归。
