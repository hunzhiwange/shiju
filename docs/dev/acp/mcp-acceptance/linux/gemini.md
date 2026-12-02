# Gemini CLI 0.66.0 Linux GNU 验收

网关安装固定版本 `@google/gemini-cli@0.66.0`。npm 分别使用 `x64` 和 `arm64`，跳过安装脚本并省略可选依赖。安装在私有暂存目录校验 npm 归档完整性、原包文件、历史补丁和 Linux MCP 补丁的产物摘要，再原子发布。网关发现与启动重新校验同一制品，固定启动参数为 `--experimental-acp`。托管安装限 Linux GNU 两种架构，显式自定义命令沿用现有语义。[npm 合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) [Linux 补丁摘要](../../../../../patches/acp-model-source/gemini/linux-hashes.json)

| Linux GNU 架构 | 安装、发现与 `cli_local` | `session_model` | Skill、MCP 与审批 |
| --- | --- | --- | --- |
| `x86_64` | 已接固定制品路径，待同架构冷安装、摘要回读、真实 CLI 回环、续轮、取消和网关重启实测 | 生产入口拒绝，缺正式网关的私有中继、请求与模型绑定证据 | 生产入口拒绝，缺正式挂载、审批、撤权及清理证据 |
| `aarch64` | 已接固定制品路径，待同架构冷安装、摘要回读、真实 CLI 回环、续轮、取消和网关重启实测 | 生产入口拒绝，缺正式网关的私有中继、请求与模型绑定证据 | 生产入口拒绝，缺正式挂载、审批、撤权及清理证据 |

正式验收通过私有网关冷安装及重新发现，破坏并恢复私有副本的启动文件以检查摘要门禁。真实进程使用回环 Gemini GenerateContent，上游核对认证、请求模型与前一轮内容，网关核对绑定和流式结果。验收同时检查 `session_model` 能力查询与选择拒绝，以及未受审的会话挂载拒绝。登录和供应商授权单列，两种架构均缺真实账号、付费模型及授权证据。

Linux 候选使用同一份固定 CLI，以测试宿主直接驱动 ACP。它要求 `initialize` 协议为 1，在私有工作区显式授予 Gemini 文件夹信任。候选检查原生 Skill、选中 Skill、未选 Skill 和 STDIO MCP，按次批准后落盘一次，拒绝后零次，并用原始模型调用 ID 核对结果及模型续轮。候选重启后先尝试 `session/resume`，仅收到 JSON-RPC Method Not Found 时以同一会话 ID 调用 `session/load`。挂载、审批与恢复候选仍待实测。HTTP/SSE MCP、撤权、跨租户隔离和分叉均缺正式证据。历史 macOS 结果另见原验收记录。[macOS MCP 验收](../gemini.md)

## 统一回归

在 Linux GNU `x86_64` 和 `aarch64` 两种非 root 主机分别运行，准备 Node.js 22 或更高版本、npm、GNU patch 和 Python 3.10 或更高版本。公共 JSON 保存网关、ACP 与驱动摘要及阶段计数。归档时一并留存受管制品摘要、Node 版本和 npm 锁文件摘要。当前仅实施代码和编写测试，Cargo、单元测试及 Linux 实机验收均留待统一回归。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent gemini --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/gemini.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_gemini_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_gemini_
python3 -m unittest discover -s scripts/tests -p 'test_gemini_linux_acceptance.py'
```
