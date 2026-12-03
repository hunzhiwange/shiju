# Pi Linux 验收

2026-12-03 前序任务 37 接续新增无工具模型候选：双架构运行树、完整文件摘要及离线 Worker RPC/私有模型桥已实施，详情见 [候选制品与回归入口](../../../../../patches/acp-model-source/pi/LINUX.md)。它不提供 MCP、Skill 或原生文件工具，原生回归前不提升生产能力。原表中的缺托管制品仅描述旧 v1 路径，v2 模型候选制品已补齐；其他原生工具、审批与 MCP 门槛继续有效。

本轮补齐原生路径的正式网关探针和单元测试。GNU Linux x86_64 与 aarch64 均待回归，未运行 Cargo、单元测试、网关或供应商进程。下表记录待验证行为，实际运行及审批计数待采集。

| 路径 | x86_64 GNU | aarch64 GNU | 验收范围 |
| --- | --- | --- | --- |
| 安装与发现 | 待回归 | 待回归 | 私有 npm 前缀走正式网关安装两次，回读官方 PATH 入口及空参数。核对 pi-acp 0.0.22 的包身份和已装入口摘要、Pi 0.73.1 的归档完整性和入口摘要、Node ELF 架构，以及 Pi 版本。 |
| 原生 `cli_local` | 待回归 | 待回归 | 固定版 ACP 握手、新建会话、选择模型和思考档位。网关使用原生 `models.json` 和 `settings.json` 驱动回环流式模型。模型须收到同一调用 ID 的原生 `read` 结果及临时文件内容。取消时核对正在运行的 Pi RPC 子进程加载的绝对入口。 |
| 托管 `session_model` | 生产门控拒绝 | 生产门控拒绝 | 能力查询应返回 `unsupported_cli`，正式选模应拒绝。v2 无工具候选已生成双架构完整 `managed_files` 摘要，并实现独立离线启动与模型桥；原生执行及隔离回执、正式网关采纳和模型请求证据待回归。旧 v1 的原生工具范围仍未启用。 |
| Skill、MCP 与审批 | 生产门控拒绝 | 生产门控拒绝 | 检查显式 Skill 和 MCP 挂载被拒、缺少当前全访问授权时原生工具路径被拒。拒绝路径应有零个对应模型请求、零次 MCP 执行和零项待处理审批。原生工具仅在现有全访问语义下测试。Linux 仍需补齐文件与进程隔离、工具批准及拒绝的实际调用、撤权和结果回传证据。 |
| 多轮、取消、恢复与清理 | 待回归 | 待回归 | 校验同一会话的真实模型历史、取消后续轮、重启网关后恢复、网关与原生 Pi 进程退出。托管恢复、分叉及异常中断时的中继和 MCP 清理待逐架构取证。 |
| 供应商登录与授权 | 待独立验收 | 待独立验收 | 握手只核对原生认证方法公开情况。账号登录、OAuth 授权、真实模型上游及凭据失败场景须使用独立获授权环境。 |

Linux 保留原生安装和发现，也可使用现有显式 CLI 配置。复制到 Linux 配置目录的 Darwin 托管包不会成为默认入口。原生 pi-acp 的新建和加载都将 `PI_ACP_PI_COMMAND` 交给 RPC 启动器。探针绑定私有前缀中校验过的 Pi 0.73.1。官方安装路径的 npm 依赖树摘要、冷装中断和重试仍待取证。[Linux 制品清单](../../../../../patches/acp-model-source/pi/linux.json) · [上游 ACP 会话](https://github.com/svkozak/pi-acp/blob/8be5f22769f71d759aa48d798416c56e8be101ef/src/acp/agent.ts) · [上游 Pi RPC 启动器](https://github.com/svkozak/pi-acp/blob/8be5f22769f71d759aa48d798416c56e8be101ef/src/pi-rpc/process.ts)

现有直接受限探针依赖 Darwin arm64 Seatbelt，已在入口明确校验平台。Linux 正式探针在对应证据补齐前将托管选模、显式挂载和工具审批阶段留作 `blocked`，即使原生回环会话通过也不会生成整体通过报告。[Darwin 审批和工具结果证据](../pi.md)

## 双架构回归入口

在每个架构的干净、无 root GNU Linux 环境分别执行，安装满足固定包要求的 Node 与 npm。报告记录源码、网关、ACP 二进制摘要及实际阶段计数。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent pi --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/pi.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_pi_
PYTHONPATH=scripts python3 -m unittest discover -s scripts/tests -p test_pi_linux_acceptance.py
```
