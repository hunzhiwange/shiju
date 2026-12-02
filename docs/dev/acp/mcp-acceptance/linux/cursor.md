# Cursor Linux 验收

固定版本为 `2026.11.11-b912975`。Linux GNU 的网关安装、默认命令发现和已安装状态共用对应架构的官方原版。安装先核验整包摘要，再从私有暂存目录解包并核验原始运行文件，最后原子发布。`cursor-agent acp` 使用供应商原生账号流程。桌面入口要求当前有效的全访问授权，固定命令只接受 `acp` 参数。

| 架构 | 官方归档 SHA-256 | `cli_local` | `session_model`、技能和会话 MCP |
| --- | --- | --- | --- |
| GNU x86_64 | `be01f42ad334f81d05a9992fcf060a52cc746f52cc451e849eb652146a6e3c91` | 正式安装、发现、握手待回归。登录和真实模型请求待授权取证。 | 生产门控关闭。候选的协议与权限断言待回归。 |
| GNU aarch64 | `f068af64ed91b5304605976586f690579679f740a41f388091a6b3a2e776987c` | 正式安装、发现、握手待回归。登录和真实模型请求待授权取证。 | 生产门控关闭。候选的协议与权限断言待回归。 |

两个架构的启动脚本摘要均为 `2ccc9a8e167797641448b5e5c936f006ba137a2555f117f38c5eb76a5238a233`。架构区分由归档、随包 Node、原生扩展及其余文件的摘要保证。候选补丁在独立目录应用，逐文件核验其摘要。模型桥摘要为 `136c5f321b0228c0091cc4e1cc81eb56a310711510773dcb04a9875d5d93a82b`。参见 [Linux 制品清单](../../../../../patches/acp-model-source/cursor/linux-artifacts.json)。

## 验收范围

- 正式网关检查首次安装、重复安装、改动模块后的发现拒绝、原生命令及模型来源选择。原生进程握手使用干净 HOME。生产配置继续拒绝选定 `session_model` 及会话 MCP，技能挂载门控由 Rust 定向用例覆盖。
- 候选通过真实 ACP 进程请求回环模型。检查模型和 Agent、Plan、Ask 档位回读。当前模型桥只支持 Agent 模式推理。Skill 对照覆盖原生、选中和未选目录。STDIO MCP 逐次批准、拒绝和取消均检验真实服务计数。续轮及子进程重启后的加载检查模型、历史和工具目录。候选进程组和正式网关分别检查清理。
- 两种架构均缺正式网关的已认证模型请求、取消后续轮、网关重启恢复和运行中撤权证据。候选进程的回环结果单列。会话级技能、HTTP MCP、分叉、根外及符号链接访问仍需在对应能力开放前取证。
- 登录授权单列。私有验收脚本使用干净 HOME，无供应商账号或付费请求。经授权后还需验证原生登录、模型及工具行为，并核对既有原生授权与当前网关授权。

## 统一回归

在两种目标架构的非 root Linux GNU 环境各执行一次。按架构归档脱敏的断言计数、通过阶段和缺口。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent cursor --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/cursor.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_cursor_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_cursor_
python3 -m unittest discover -s scripts/tests -p test_cursor_linux_acceptance.py
```

本轮未执行 Cargo、单元测试或实机验收。
