# AutoHand Linux 验收

Linux GNU x86_64 和 aarch64 的一键安装接入网关的托管目录。安装器使用固定的 `autohand-cli@0.9.11`、npm 完整性和依赖锁，在私有暂存目录禁用 npm 生命周期脚本，应用 Linux MCP 补丁并校验文件摘要后原子发布。发现和启动复查同一制品。托管入口默认使用 `--acp`，自定义启动只额外接受成对的 `--set features.codeMode=false` 和 `--set ui.completionReportEnabled=false`。原有外部 CLI 配置沿用原生语义。

验收驱动通过正式网关安装两次，核对发现路径、参数、依赖锁和补丁文件摘要，并检查缓存补丁损坏时发现入口明确拒绝。CLI 本地模型轮使用私有 OpenAI Chat Completions 配置和回环模型，通过调用 ID 核对原生技能正文及附件读取。后续轮校验上一轮答复进入实际模型请求，挂起的模型轮通过网关取消，再重启网关检查同一会话续接和进程清理。

| 目标 | 本轮状态 | 待补证据 |
| --- | --- | --- |
| Linux GNU x86_64 | 已接线，待运行验收 | 托管安装和重复安装、Node/npm 及 GNU libc 版本、可选本机依赖、实际请求及续轮、取消、重启恢复、进程清理 |
| Linux GNU aarch64 | 已接线，待运行验收 | 同项逐架构记录，含入口和补丁摘要 |
| 两架构的 `session_model` | 保留生产拒绝 | 正式启动时约束 AutoHand 及其子进程的文件访问和网络，仅允许使用当前会话中继。完成隔离后补实测路由、异常及恢复 |
| 两架构的选集与 MCP | 保留生产拒绝 | 正式隔离下的宿主选集只读、未选路径不可见、项目钩子隔离、下游一次性批准与撤权、调用 ID 及清理 |
| 供应商登录或授权 | 未验证 | 需在各架构用已获授权账号验证 |

Linux 补丁文件摘要由缓存中的固定 npm 发布包生成，发布包 SHA-512 与现有锁文件一致。候选补丁在受管模式下只连接当前会话的 HTTP 投影，检查固定 URL 和自有 `Authorization` 请求头。单元用例覆盖替换连接拒绝、审批拒绝与取消均不派发、批准的精确参数只派发一次。托管制品当前只供 `cli_local` 发现，正式驱动核对能力及模型来源选择拒绝，并检查选中 MCP 时网关拒绝派发。历史通过记录来自 Darwin arm64。 [固定 Linux 制品清单](../../../../../patches/acp-model-source/autohand/linux-artifact.json) · [AutoHand 技能共存记录](../../skill-coexistence/autohand.md)

本轮未执行 Cargo、单元测试和 Linux 实机验证。统一回归在两种 GNU 架构的无 root 环境使用 Node 22 或更新版本分别执行：

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent autohand --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/autohand.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_autohand_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_autohand_
node --test patches/acp-model-source/autohand/linux-mcp-boundary.test.mjs
```

正式报告会将缺证阶段标为 `blocked`。原生回环只覆盖 CLI 本地配置路由。受管模型与审批执行需随正式隔离入口另行验收。
