# Cursor Windows 模型连接静态记录

2026-12-03 接续核对生产源码、任务 38 的制品合同和共享交付。红绿灯、Cargo、单元测试、回环、原生启动及真实账户验收均未执行，实际用例数为 0。实际 OS、Rust host、进程版本、命令退出码、请求协议和认证布尔值待采集。

| 原生 Rust host | 原版 ZIP 合同 SHA-256 | 正式制品状态 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `0ea5e57da6af09f4717397c22d1c31c3bc18e40a1453b89f643069b86d28ba59` | `reviewed`（共享工作区在途） |
| `aarch64-pc-windows-msvc` | `387d718a3a732a89251b2b1e07443e06834499620dd95c7ad0901be74fb8c147` | `reviewed`（共享工作区在途） |

固定版本为 `2026.11.11-b912975`。原版入口 `dist-package/cursor-agent.cmd acp` 调用随包 Node 和 `index.js`。共享提交 `16d86e170a` 已增加受审 `script` 字段，将绝对脚本路径与同架构 Node、固定参数绑定，限定支持 `node_modules` 下合法 npm scope 路径，并过滤 Node 加载器环境。旧脚本绑定和 npm scope 解析缺口已有实现。提交前再核对共享工作区：前序任务正在将双架构清单接入 `reviewed` 原版安装合约，使用 `bin=dist-package/node.exe`、`script=dist-package/index.js` 和固定 `acp` 参数，两个模型来源仍为 false。这一在途交付消除了正式合约未消费脚本字段的实施缺口；完整依赖树安装与原生身份回执仍待统一回归。原版诊断握手与生产发现分别取证。 [Windows 制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/cursor.json) · [任务 38 制品与隔离记录](../../windows/cursor.md) · [共享打包交付](../../windows/packaging.md)

旧流入口统一拦截绑定连接。共享修复 `5fe52fb082` 改为按受审平台、模型能力与绑定协议准入。正式 Cursor 驱动的客户端协议为 Chat Completions，受管配置要求受审入口、固定 `acp` 参数和带端口的 HTTP 回环地址。会话私有 `model.json` 仅携带中继令牌，历史使用独立配置和数据目录。Windows 候选还缺适配两种制品的模型桥，以及覆盖配置和历史的 DACL、重解析点、启动身份与原生进程隔离回执。现有历史校验在 Windows 会拒绝。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Cursor 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/cursor.rs)

| 分支 | 双架构预期 |
| --- | --- |
| 回环供应商 API key，Chat → Chat | 供应商连接独立建立并选中。正式选模因平台制品尚未受审返回 `UnsupportedCli`，预期上游推理请求为零。 |
| 合成 ChatGPT GPT-6.1 Sol，Chat → Responses | 当前 Windows 夹具经生产连接入口预期返回 `unsupported model connection method`，上游推理请求为零。任务 6 的本机授权证据仅影响此分支。授权入口就绪后仍需满足 Cursor 平台门槛，现有绑定准入只接受带认证的同协议路由，届时另验协议拒绝与零请求。 |
| Cursor 原生账号与 `cli_local` | 当前生产启动门槛关闭。受审原版就绪后，另用 Cursor 自有的隔离配置及已授权账号验证实际会话。 |

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/cursor.json) · [Windows 驱动单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/cursor_windows_tests.rs)

## 统一回归

夹具已使用预先登记的 `acp_bound_windows_cursor`，两种拒绝预期均发生在进程启动前。共有提交 `20f8c0ed88` 已让无制品的 Bound 夹具通过 `validate_prelaunch_rejections`，仅接受 connection/selection 阶段拒绝；子进程回执标记 `artifact=unavailable`，启动或聊天分支仍要求受审制品。现有双架构场景符合该合同，旧 `missing reviewed runtime metadata` 阻塞已消除，无需设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 或提供候选 ZIP。每种原生架构预期各命中 1 项端到端用例，分别执行 2 个拒绝场景。驱动过滤预期命中 2 项，已覆盖 Chat 协议与双来源关闭，不重复添加用例。以上均为静态核对，尚未执行。 [已登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

可独立推进的是双架构启动前拒绝对照，列为待回归，不依赖任务 6 或 Cursor 模型桥。真实供应商 Chat 与 `cli_local` 仍阻塞于前序任务 38 的 Windows 登录和隔离缺口；受管模式另缺两种 `index.js` 对应的模型桥补丁及产出摘要。共享 `cursor.rs::configure` 仅接受 `["acp"]`，且 `history_directory` 在非 Unix 明确拒绝；`session-model.cjs::validateConfig` 仍依赖 Unix mode、UID 和 `process.getuid()`，不能直接复用 Node 脚本绑定来宣称受管模式可用。共有驱动修改按公共职责交 Cursor 共享卡或任务 136 收口，本卡不改共有文件。

恢复输入包括双架构固定原包对应的受审模型桥和摘要、与模型桥匹配的最终 Node/绝对脚本参数合约，以及配置与持久历史 DACL、所有者、重解析点和进程身份隔离回执。供应商 `.cmd`、相对脚本路径或 Darwin 模型桥均不能替代这些输入。前序静态记录中关于共享字段仍缺失的历史描述，以本次源码核对为准。任务 6 已实施 Windows 私有授权存储和定向用例、待回归，生产本机入口继续关闭，仍待双架构、异用户及真实浏览器回执，只影响 ChatGPT 分支。任务 122 保留已阻塞，拒绝对照单独待回归。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_cursor_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_cursor -- --ignored --exact --nocapture
```

在两种原生目标上分别记录源码版本、实际 OS 与 Rust host、Node 和 Cursor 的版本、制品摘要、退出码、命中数与执行分支。零推理请求时，实测请求协议和认证均记为不适用。受审正式入口接通后，经正式聊天入口补验供应商 Chat 请求、两轮回复、同一工具调用 ID 与结果续传、取消与进程回收，以及撤权后零新增推理请求。回环仅替换远端授权与推理。回环和已授权真实账号各自留证，只记录实际协议和脱敏认证布尔值。
