# Nova 1.1.65 Linux 验收

Linux GNU x86_64 和 aarch64 都待回归。本轮只改源码并编写测试，未运行 Cargo、单元测试、网关或供应商进程。以下为代码路径和待取得的证据，所有运行计数均待采集。[Darwin arm64 既有证据](../../skill-coexistence/nova.md)

| 路径 | x86_64 GNU | aarch64 GNU | 正式入口与证据缺口 |
| --- | --- | --- | --- |
| 安装与发现 | 待回归 | 待回归 | 沿用正式网关的固定版本 npm 安装和 PATH 发现，参数为 `acp`。探针用私有用户前缀重复安装，核对 npm 包身份、原始 wrapper 与 JS bundle 摘要并回读实际发现的入口。原生架构制品、安装中断重试和干净主机握手待取证。 |
| `cli_local` | 需要授权夹具 | 需要授权夹具 | 可通过网关保存 CLI 原生选模。正式会话仍需供应商登录或授权的原生回环配置，以及真实 ACP 请求、审批和多轮证据。 |
| `session_model` | 生产门控拒绝 | 生产门控拒绝 | 能力查询应报告 `unsupported_cli`，选模应返回 HTTP 400。Linux 本地 CLI、Darwin v3 和 Linux v5 候选都无法作为正式已审宿主入口。 |
| 技能、MCP 与审批 | 宿主接入待验证 | 宿主接入待验证 | Linux 宿主拒绝显式技能投影及未审的托管 MCP 启动。候选使用 Messages 模型和 HTTP 投影夹具，覆盖全局及项目原生技能、已选与未选目录、工具结果 ID、单次允许和拒绝计数。仍需正式网关将投影绑定到真实会话、隔离和当前权限，并取证宿主侧实际 MCP 调用与运行中撤权。 |
| 多轮、恢复、取消与清理 | 待回归 | 待回归 | 候选探针检查同连接续轮、独立进程 `session/load` 时保存的历史和移除选集后的目录。正式网关重启续接、取消后再提示、分叉和 ACP、中继、MCP 子进程清理仍需两架构证据。 |

Linux v5 补丁依次核对上游 JS、v3 输入和 Linux 覆盖文件的摘要。流式读取 Node HTTP 响应直接迭代 `IncomingMessage`。单元测试覆盖成功的目录和工具 JSON-RPC 响应、原调用 ID、拒绝后零次重试以及外部投影地址与错误凭据的门控。候选探针校验固定 npm 归档的 SHA-512，使用目标架构的 Node 启动补丁入口。输出只含架构、libc、Node 版本、摘要和断言对应的计数。[Linux 覆盖清单](../../../../../patches/acp-model-source/nova/linux.json)

## 双架构回归入口

在各目标上使用无 root 的干净用户执行。正式网关报告应保留仍缺证明的阶段。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent nova --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/nova.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_nova_
node --test patches/acp-model-source/nova/linux-mcp.test.mjs
```

候选探针单独使用固定 npm 归档和经供应商流程授权的测试同意记录。它在私有临时目录复制最小同意文件，仅连接回环模型和 MCP 投影夹具。登录和真实供应商上游仍需独立验收。

```sh
PYTHONPATH=scripts python3 -m acp_skill_coexistence.nova_linux_acceptance \
  --archive /path/to/nova-1.1.65.tgz --consent /path/to/authorized-consent.json
```

发布门禁保持关闭，直到逐架构取得正式网关模型请求、宿主技能和 MCP 审批、取消与恢复证据。
