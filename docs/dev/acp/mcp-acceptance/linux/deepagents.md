# DeepAgents Linux GNU 验收

受管版本为 `deepagents-acp@0.1.42`。在 GNU `x86_64` 和 `aarch64` 上，网关沿用固定 v5 安装和发现路径。安装使用仓库固定锁文件与 `npm ci --ignore-scripts`，并按受管合同验收 npm 归档完整性与补丁文件。默认启动入口是安装目录下的 `node_modules/.bin/deepagents-acp`，固定参数为空。其他 Linux 架构或 libc 拒绝托管安装。历史 macOS 结果单独记录。 [受管合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) [固定锁文件](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/deepagents-lock.json) [macOS 验收](../deepagents.md)

| Linux GNU 架构 | 安装、发现与 `cli_local` | `session_model` | Skill、MCP 与宿主文件 |
| --- | --- | --- | --- |
| `x86_64` | 正式 v5 路径，缺同架构冷安装、摘要回读和网关流式续轮实测 | 正式入口拒绝，缺 v6 同架构制品、私有中继和隔离的正式实测 | 会话 Skill 与 MCP 生产门控关闭，缺同架构挂载、读写和审批实测 |
| `aarch64` | 正式 v5 路径，缺同架构冷安装、摘要回读和网关流式续轮实测 | 正式入口拒绝，缺 v6 同架构制品、私有中继和隔离的正式实测 | 会话 Skill 与 MCP 生产门控关闭，缺同架构挂载、读写和审批实测 |

## 正式网关与候选入口

- 正式验收用私有 HOME 从网关冷安装、重复安装并回读固定命令和锁文件。破坏私有副本的守卫文件后检查发现撤回，恢复原文件后重新验证安装。Node 可执行文件按目标 ELF 架构核验。正式会话用安装入口和显式原生模型参数发起流式请求，检查模型收到此前用户消息及网关读回的 ACP 绑定与来源。另有取消后续轮和重启网关后回放的断言。单独断言 `session_model` 能力查询和选择拒绝，以及 Skill、MCP 挂载在模型和工具启动前被拒绝。
- Linux 候选在私有目录复制该 v5 产物，应用固定 v6 overlay 并检查全部文件摘要。`session/new` 覆盖空选集、受管投影和非法传输；同一 ACP 进程的 `session/load` 验证原选集回放、不同工作区、缺失挂载和替换投影凭据的拒绝。回环 MCP 服务独立核对按次批准与同一调用 ID，读盘计数必须为批准一次、拒绝零次。候选还覆盖选中和原生 Skill、未选内容不可见、宿主读写、拒写无本地回退、取消后续轮及进程退出。候选阶段使用 ACP 测试宿主回调和回环投影，生产 Skill/MCP 与 `session_model` 阶段仍待取证。 [Linux v6 合同](../../../../../patches/acp-model-source/deepagents/linux-contract.json)
- 正式入口仍缺网关和 ACP 重启后的恢复、网关取消、跨租户/项目权限、运行中撤权和原生 MCP 隔离证据。候选检查不覆盖 HTTP/SSE 上游服务支持，生产组合继续拒绝。回环模型请求单独标记，供应商凭据和真实付费模型未经授权验证，未取得登录或授权证据。

## 统一回归

在两种非 root Linux GNU 主机分别执行，准备 Node.js 22 或更高版本、npm 和 Python 3。公共 JSON 保存网关、ACP 及验收源码摘要，以及各阶段的断言和效应计数。制品摘要与 Node 版本在驱动内校验，归档时应同时留存脱敏制品回读。两种架构均未运行 Cargo、单元测试或实机验收。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent deepagents --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/deepagents.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_deepagents_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_deepagents_
node --test patches/acp-model-source/deepagents/linux-mcp.test.mjs
```
