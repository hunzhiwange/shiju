# Codex Linux GNU 验收

受审版本为 `@agentclientprotocol/codex-acp@2.5.0`，对应 Codex `0.165.0`。静态复核从 npm 归档读取桥接入口并顺序应用现有两份补丁，原始、模型来源补丁后和 Linux 补丁后的 SHA-256 均匹配各自清单。Linux 最终入口为 `node_modules/@agentclientprotocol/codex-acp/dist/index.js`，摘要为 `0dc0bb3066158b4e5c0d5121b48b83e9bb471ab45221ae94baac24fc485a9321`。候选受管参数为 `cli --shiju-model-source`。[固定制品清单](../../../../../patches/acp-model-source/codex/linux-engine.json) · [历史 Darwin 验收](../codex.md)

| Linux GNU 架构 | 预期原生引擎 SHA-256 | 正式路径待补证据 |
| --- | --- | --- |
| `x86_64` | `c06a67fd8ac76508dc78bd99ce20c9f317b8d568beda59485f3f4134df9962d5` | 固定制品正式安装与发现、正式网关实际 ELF 与模型链路、加载恢复与取消、原生授权及撤权 |
| `aarch64` | `b32ece31af06440da980b733fb8fefdd1f193439595fda84096f1caaceec543f` | 同项逐架构取证，另记录实际 Node/npm、GNU libc、装包重试与异构拒绝 |

## 已实现的探针

- 候选 staging 脚本核对桥接包、包装器和本架构平台包的 npm 锁记录，禁止执行安装脚本。补丁前后核对桥接包摘要。Rust 验证器额外检查本机 ELF machine。驱动复用 Codex 技能验收的 Node 解析和版本检查，拒绝重定向的包装器、平台包与入口，并在会话存活时从 `/proc` 检查真正运行的 `app-server`。
- 正式网关探针读取安装说明与能力，提交 `cli_local`、被门控的 `session_model` 和选中 STDIO MCP，检查来源回读与拒绝后无连接或工具执行。当前 Linux 仍缺固定制品的正式安装/发现接线，探针避免执行浮动版本的默认安装。
- 候选探针启动真实桥和原生引擎，使用私有本地 Responses 服务验证模型与 Bearer 绑定、带历史续轮、取消后续轮和更换凭据后的加载。检查错误引擎覆盖、额外 argv 和缺少凭据的拒绝，检查引擎 argv 与持久化历史中没有令牌，以及 ACP 和引擎进程退出。候选观察无法解除正式网关门控。

两种架构仍待验证 Skill 选集与撤除、HTTP MCP 投影、批准和拒绝后的执行计数与原调用 ID、运行中撤权、受限原生沙箱以及网关重启后的恢复。生产安装层的供应商 profile 分发当前缺 Codex 槽位，注册模块的 Linux Codex 校验器仅在测试配置编译。正式能力仍关闭 `session_model`、选集挂载和审批候选。登录及授权单独验收，两种架构均缺已授权账号会话和真实供应商请求证据。

本轮未执行 Cargo、单元测试或 Linux 实机探针。统一回归在两种非 root Linux GNU 环境分别运行。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_codex_
python3 -m unittest discover -s scripts/tests -p test_codex_linux_acceptance.py
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent codex --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/codex.json"'
```
