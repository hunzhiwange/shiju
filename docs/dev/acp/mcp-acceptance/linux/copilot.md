# GitHub Copilot ACP Linux 验收

Linux GNU 的一键安装和发现接入 Copilot 1.0.105。正式网关使用固定 npm 别名和 `--acp --stdio --no-auto-update` 启动原生 `cli_local`。安装在私有目录禁用 npm 生命周期脚本，先校验两个包的完整性、SEA 摘要和提取后补丁文件，再核对实报版本并原子发布。重复安装、发现和会话启动复用制品校验。已有自定义 CLI 入口继续沿用原生语义。

| 能力 | x86_64 GNU | aarch64 GNU |
| --- | --- | --- |
| 固定制品 | `@github/copilot-linux-x64@1.0.105`，待验证 ELF、Node 运行条件和正式安装 | `@github/copilot-linux-arm64@1.0.105`，待独立核验同一合同 |
| 原生 `cli_local` | 待验收真实 Chat Completions、客户端指定模型隔离、流式续轮、取消与重启恢复 | 同左，需本机运行 |
| `session_model` | 生产入口拒绝，缺少使用受管中继选模、账号隔离和连接回收的实测 | 同左，需本机运行 |
| 会话 Skill / MCP | 保留生产拒绝。STDIO 与 SSE 已编写拒绝探针。HTTP、挂载后的调用与撤权尚缺证据 | 同左，需本机运行 |
| 原生工具与登录 | 已编写逐次允许和拒绝、禁用工具以及网关退出探针。供应商实际账号登录与付费模型待授权验收 | 同左，需本机运行 |

[固定制品清单](../../../../../patches/acp-model-source/copilot/linux-artifacts.json) 记录主包与平台包归档完整性、SEA 和提取载荷的预期摘要。验收脚本经网关触发安装和重复安装，独立检查 ELF 与固定摘要并验证篡改入口后拒绝发现。断网重试、失效缓存清理和低版本 Node 兼容仍缺逐架构实测。

回环只替代模型上游和 MCP 服务。原生配置与客户端候选模型使用不同模型、端口和临时凭据。探针检查回环实际收到原生模型请求，并核对客户端候选端口零请求。审批探针检查同一工具调用 ID 的结果、一次允许和一次拒绝以及临时文件状态。禁用工具使用 `deny-all` 检查 prompt 前拒绝。网关清理检查宿主会话进程退出。原生握手记录登录方式数量，实际登录另行验收。历史工具证据见 [Copilot 动态挂载记录](../copilot.md)。

## 统一回归

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_copilot_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_copilot_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent copilot --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/copilot.json"'
```

两个目标均使用非 root 的 GNU Linux。报告保留架构、glibc、网关摘要、各阶段断言、效果和拒绝计数。当前缺证的受管来源及挂载阶段标记为 `blocked`。本轮未运行 Cargo、单元测试或 Linux 实机验收，两种架构均无实测断言数和安装后摘要。
