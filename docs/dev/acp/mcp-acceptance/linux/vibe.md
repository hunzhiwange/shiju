# Mistral Vibe Linux GNU 验收

网关在 GNU `x86_64` 和 `aarch64` 经受管安装入口选择 Mistral Vibe 3.0.4 的架构专属 wheel。安装器需要 glibc 2.28 及以上、Python 3、`patch` 和 uv。uv 在私有暂存区准备 Python 3.12 虚拟环境，复制安装 wheel，应用会话绑定与 Linux 宿主审批补丁。安装前核对 wheel 与补丁的摘要，发布前核对两份原生制品、补丁文件、固定启动器和版本输出。发布后，发现与原生会话都使用 `bin/vibe-acp`，固定参数为空。旧版、受管路径重定向、摘要不符及其它 Linux 架构的受管入口均拒绝。 [架构清单](../../../../../patches/acp-model-source/vibe/linux.json) · [安装器](../../../../../patches/acp-model-source/vibe/install_linux.py)

| Linux GNU 架构 | 安装、发现与 `cli_local` | `session_model` | 会话 Skill、MCP 与审批 |
| --- | --- | --- | --- |
| `x86_64` | 已接线。冷安装、重复安装、真实请求和恢复待回归 | 生产拒绝。缺该架构网关私有中继与生命周期证据 | 生产拒绝会话挂载。缺该架构的宿主批准、拒绝、取消、撤权及进程清理证据 |
| `aarch64` | 已接线。冷安装、重复安装、真实请求和恢复待回归 | 生产拒绝。缺该架构网关私有中继与生命周期证据 | 生产拒绝会话挂载。缺该架构的宿主批准、拒绝、取消、撤权及进程清理证据 |

正式网关驱动对照首次安装与重复安装后的入口，临时改写私有启动器并确认网关撤回发现。原生回环轮验证选定模型实际收到 Chat Completions、第二轮读取前轮历史、停止流后可继续，以及网关和适配器重启后的续轮。能力查询、切换来源和选中挂载请求均检查当前门控。公开报告记录各阶段网关请求数、断言数与效果数。固定 wheel 与启动器摘要见架构清单。

候选探针从同一个已安装入口启动真实 ACP 进程。程序化搜索和工具执行保持启用，检查原生技能与选中技能正文及附件、未选和显式禁用技能、真实 HTTP MCP 的批准和调用 ID 回传。批准后下游执行一次，拒绝和审批中取消后下游计数维持一次。另在跨进程加载同一会话时移除宿主技能视图和 HTTP MCP，检查原生模式及前轮历史仍在、挂载目录消失。候选直接使用回环模型及 ACP 测试宿主回调，生产的来源、挂载与审批阶段继续记为 `blocked`。Linux 宿主审批补丁在会话绑定下拒绝原生 STDIO MCP，STDIO 宿主投影、其它模型协议、分叉、跨租户及真实授权仍缺证据。供应商登录及付费模型请求待独立授权与验收。 [Linux 审批补丁](../../../../../patches/acp-model-source/vibe/linux-host-approval.patch) · [历史 Darwin 证据](../vibe.md) · [原生共存合同](../../skill-coexistence/vibe.md)

## 统一回归

在两种 Linux GNU 架构的非 root 环境分别执行并归档。正式安装需要访问 PyPI 和 uv 的 Python 发行源。公共脚本对缺证阶段预期退出码为 1，需逐项查看 JSON，区分门控与实际失败。本轮未运行 Cargo、单元测试或实机验收。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_vibe_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_vibe_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent vibe --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/vibe.json"'
```
