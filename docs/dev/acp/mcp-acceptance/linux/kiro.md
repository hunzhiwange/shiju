# Kiro 3.0.0 Linux 验收

网关使用固定制品安装 Kiro CLI。安装器在私有暂存目录校验 ZIP 及原生入口，再用已校验入口提取内置 Node 和 KAS V3。依次核对原始 ACP server 摘要、技能与终端补丁、Linux 隔离与审批补丁。发布前和发现、启动时核对入口、原生 CLI、Node、补丁后 server 的摘要，以及两项 ELF 架构。发布使用原子改名，重复安装复用已校验目录。托管入口固定参数为 `acp --agent-engine v3 --auth-method cli`，原有独立自定义命令仍可按本地 ACP 规则解析。 [固定制品清单](../../../../../patches/acp-model-source/kiro/linux.json)

| Linux GNU 架构 | Kiro 3.0.0 ZIP SHA-256（清单预期） | 正式网关路径 | 登录 |
| --- | --- | --- | --- |
| x86_64 | `83dd96e00a75937958096da0436703562bc8c841bef66bde00a4caa5494d8be8` | 固定安装和全访问 `cli_local` 待原生回归 | 供应商账号未验 |
| aarch64 | `e7965abd104a432ebdf2acdb24659c96d70397695699156186915eb333142df6` | 固定安装和全访问 `cli_local` 待原生回归 | 供应商账号未验 |

- 正式网关探针覆盖冷装、重复安装、摘要被篡改后的发现拒绝、恢复固定入口、原生选模回读、真实 V3 `/v1/responses` 流式请求、多轮、取消后继续、网关重启后续接与进程清理。回环仅替代控制面、模型上游和 MCP 服务。安装重试、特定发行版的 glibc 兼容性、账号授权和付费上游仍需逐架构实测。
- 两种架构的 `session_model`、受限原生会话、宿主技能和 MCP 挂载保持生产门控。网关探针检查能力查询、托管来源选择、无授权和撤权后启动、两种显式挂载的拒绝，并检查拒绝时无模型请求或 MCP 工具执行。待取证项包括回环以外的网络拒绝、敏感和越界路径拒绝、工作区符号链接边界、宿主会话绑定的审批撤销，以及恢复和分叉时应用当前策略。全访问原生工具使用供应商原生策略。
- 独立 ACP 探针使用固定 Linux 补丁、私有测试账号目录和合成凭据，检查 `session/new` 与重启后的 `session/load`、策略参数、历史回放、原生和选中技能的可见性、未选技能隐藏、stdio 实际执行、拒绝时零额外执行与原调用 ID 的模型续轮。候选诊断通过也只证明直接 ACP 所观察到的行为。共享验收报告将缺证的生产能力标为 `blocked`。HTTP/SSE 挂载和真实登录另行取证。 [Darwin 原生 MCP 记录](../kiro.md)

## 统一回归

在两种原生 GNU 架构的非 root 环境分别执行并归档 JSON。报告包含架构、glibc、网关和驱动摘要、阶段断言、效果、拒绝及清理状态。正式安装探针以清单校验四项安装文件。当前仅实施与静态核对，未运行 Cargo、单元测试或实机验收。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_kiro_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_kiro_
python3 scripts/cargo_slot.py sh -c '
  cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp &&
  python3 scripts/verify_acp_linux_backend.py --agent kiro \
    --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" \
    --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" \
    --output "target/acp-linux-evidence/$(uname -m)/kiro.json"'
```
