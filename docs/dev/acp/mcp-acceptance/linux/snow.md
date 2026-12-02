# Snow 0.9.14 Linux 验收

状态为待统一回归。历史结果来自 [Snow macOS 验收](../snow.md)。

| Linux GNU 目标 | 固定原生搜索制品 | 本轮运行证据 |
| --- | --- | --- |
| x86_64 | `@vscode/ripgrep-linux-x64@1.18.0`，ELF Machine 62 | 未采集 |
| aarch64 | `@vscode/ripgrep-linux-arm64@1.18.0`，ELF Machine 183 | 未采集 |

固定 npm 包为 `snow-ai@0.9.14`。安装在用户私有暂存目录运行，跳过 npm 生命周期脚本，核对 Snow、ripgrep 包和架构包的归档完整性。复用 [补丁清单](../../../../../patches/acp-model-source/snow/linux.json) 和 Linux MCP 投影，发布前验证脚本、搜索助手的摘要和架构，再原子发布。安装、默认入口发现和启动校验共用固定入口 `snow-0.9.14-model-source-v5/node_modules/.bin/snow --acp`，目标为 `snow-ai/bundle/cli.mjs`。发现损坏的固定目录会报错。自定义入口按现有 CLI 配置解析。

## 正式网关

- `cli_local` 采用 Snow 自有配置，桌面会话须持有当前全访问授权。验收使用 0700 的私有 `SNOW_CONFIG_DIR` 和 0600 的配置文件，回环 Chat Completions 仅替代模型上游。探针检查冷装、重复安装、投影摘要篡改拒绝、ACP 版本、模型流式请求、连续对话、取消后续轮、网关重启后的历史和子进程清理。重启后只有模型请求保留先前对话时才计为恢复。
- 两种架构均继续拒绝生产 `session_model`、按会话选择技能和 MCP 及受限审批模式。探针验证能力查询、正式选源与聊天请求拒绝，检查拒绝阶段没有模型请求、MCP 调用或残留审批。
- 供应商登录、真实账号授权和付费模型分别待验。除 Chat Completions 外的托管协议、持久会话加载、分叉与档位仍缺双架构正式证据。

## 投影候选

供应商进程用私有配置连接回环模型与 MCP 服务。探针检查原始会话 STDIO 定义被拒绝，允许后由 MCP 服务读出随机磁盘值，拒绝后工具无执行副作用，模型续轮收到原调用 ID 对应的结果。取消后迟到的允许须失效。同一活动会话 `session/load` 撤去 MCP 后须停止发现和审批。此探针以测试服务模拟宿主投影入口。正式放行还缺实际宿主授权消费、沙箱、选中与未选技能隔离、撤权和重启恢复的网关证据。

## 待运行

在非 root 的原生 Linux GNU x86_64 和 aarch64 环境各执行一次，安装器需要 Node.js、npm、Python 3 和 npm 仓库访问。统一回归按目标记录 Node.js 和 libc 版本、源码与制品摘要、实际断言与审批计数、退出码和失败阶段。本轮仅实施并编写单测，未运行 Cargo、单元测试或实机探针。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_snow_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_snow_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent snow --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/snow.json"'
```
