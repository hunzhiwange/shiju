# OpenCode 1.19.5 Linux 验收

GNU Linux 一键安装使用系统 curl 和 Python 3。网关在私有目录下载固定 npm 包，验证 npm SHA-512 完整性、原始 ELF 和补丁输出的 SHA-256 后原子发布。正式入口为 `acp-runtime/opencode-1.19.5-model-source-linux-v1/node_modules/opencode-ai/reviewed/opencode`，固定参数为 `acp`。发现与启动使用同一制品校验。已有受审目录中的 `node_modules/.bin/opencode` 仅在解析至验证通过的正式入口时可用。托管入口缺失时仍可发现 `OPENCODE_BIN` 或现有的本地安装。受审目录存在但无法核验时拒绝托管启动并保留现场。

| GNU 架构 | 固定 npm 包 | 补丁 ELF 的预期 SHA-256 | 运行证据 |
| --- | --- | --- | --- |
| `x86_64` | `opencode-linux-x64-baseline@1.19.5` | `7bae7fb457fa063fdd3d9305584afd5f113f8000dc86a625bfe722a5ceed01bf` | 待统一回归 |
| `aarch64` | `opencode-linux-arm64@1.19.5` | `fb44c311d591c6b6a4e7f24eebd2c829f36636f890c2058fcb37f5d989cb35de` | 待统一回归 |

[各架构上游包、原始 ELF 摘要与补丁锚点](../../../../../patches/acp-model-source/opencode/linux.json)

## 探针与生产门控

- **安装和发现**。探针覆盖干净目录的一键安装、重复安装、ELF 架构与摘要、检查篡改后拒绝、还原后再发现，以及托管入口优先于 `OPENCODE_BIN`。双架构下载中断后重试、非交互 PATH 与目标发行版依赖仍需独立取证。
- **原生模式与恢复**。`cli_local` 走正式网关，并要求当前会话的完全访问授权。探针核对回环 Chat Completions 实际请求、选模来源、流式多轮、取消后续轮、重启后撤权拒绝与重新授权后的会话恢复。独立 ACP 原生握手与提示探针核对默认及 high effort 的真实请求字段。进程退出和审批队列由验收入口检查，两个架构均待实测。
- **原生工具与挂载**。空选集探针核对原生 Skill 可见、未投影 Skill 不可见，且原生 Skill 和附件读取的结果按调用 ID 返回。显式 Skill 投影和会话 MCP 保持关闭。拒绝路径检查零次模型和 MCP 调用。受限启动器依赖 macOS Seatbelt，Linux 缺少等效文件、进程和网络隔离，也缺逐次批准、拒绝、撤权、恢复、分叉及同一调用 ID 续轮的证据。挂载与审批阶段保留为 `blocked`。 [Darwin OpenCode 既有验收](../opencode.md)
- **受管选模**。`session_model` 在两个架构均保留能力、选模和启动门控。缺少正式网关中的受审 Linux 隔离启动、私有中继绑定、模型请求与网关 effort 证据。独立原生 effort 探针只验进程协议和请求字段。报告将此来源标为 `blocked`。
- **登录与供应商授权**。双架构均未执行真实账号登录或付费模型授权。回环仅替代模型上游，挂载拒绝检查使用临时 MCP 服务定义。

## 统一回归

本轮未执行 Cargo、单元测试或实机验收。在非 root 的 GNU Linux x86_64 和 aarch64 各运行一次。结构化报告按架构归档，包含网关和驱动摘要、断言数、效果数、拒绝数以及失败阶段。表中制品摘要为固定预期值。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_opencode_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_opencode_
python3 scripts/cargo_slot.py sh -c '
  cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp &&
  python3 scripts/verify_acp_linux_backend.py --agent opencode \
    --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" \
    --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" \
    --output "target/acp-linux-evidence/$(uname -m)/opencode.json"'
```
