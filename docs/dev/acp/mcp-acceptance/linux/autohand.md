# AutoHand Linux 验收

生产原生入口固定为 `autohand-cli@0.9.11`，安装后的默认参数是 `--acp`。验收驱动通过正式网关在隔离用户目录安装两次，核对包版本、入口 SHA-256、发现路径和默认参数。原生模型轮使用私有 OpenAI Chat Completions 配置和回环模型服务。驱动同时传入 `--set features.codeMode=false` 和 `--set ui.completionReportEnabled=false`，通过模型收到的调用 ID 核对原生技能正文和附件的读取。后续轮校验上一轮答复进入实际模型请求，挂起的模型轮通过网关取消，再重启网关检查同一会话续接和进程清理。

| 目标 | 本轮状态 | 待补证据 |
| --- | --- | --- |
| Linux GNU x86_64 | 验收驱动已编写 | 正式原生安装、入口摘要和环境版本、实际请求及续轮、取消、重启恢复、进程清理 |
| Linux GNU aarch64 | 验收驱动已编写 | 同项逐架构记录，包含实际 Node/npm 版本、GNU libc 和制品摘要 |
| 两架构的 `session_model` | 保留生产拒绝 | 固定依赖锁的 Linux 托管制品、安装及发现接线、真实上游模型路由、异常及恢复 |
| 两架构的选集与 MCP | 保留生产拒绝 | 宿主选集快照实际挂载、撤权和恢复、MCP 批准/拒绝计数及调用 ID、清理与项目配置隔离 |
| 供应商登录或授权 | 未验证 | 需在各架构用已获授权账号验证 |

候选补丁在启用 Linux MCP 保护时只允许连接当前会话的 HTTP 投影，使用固定的 URL 和自有 `Authorization` 请求头。单元用例覆盖替换连接拒绝、审批拒绝与取消均不派发、批准的精确参数只派发一次。正式驱动核对能力接口和实际的源选择拒绝，并检查选中 MCP 时网关拒绝派发。生产安装的共享分发仍调用未带 Linux 保护参数的 macOS 补丁入口，Linux 没有托管安装条目，也没有 AutoHand 的受审模型和挂载分发。候选实现需要这些共享入口和对应架构证据才能启用。历史通过记录来自 Darwin arm64。 [AutoHand 技能共存记录](../../skill-coexistence/autohand.md)

本轮未执行 Cargo、单元测试和 Linux 实机验证。统一回归在两种 GNU 架构的无 root 环境使用 Node 22 或更新版本分别执行：

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent autohand --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/autohand.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_autohand_
node --test patches/acp-model-source/autohand/linux-mcp-boundary.test.mjs
```

正式报告会将缺证阶段标为 `blocked`。原生回环通过只代表本机配置路由，依赖锁、受管补丁摘要及审批执行证据须随正式托管入口验证。
