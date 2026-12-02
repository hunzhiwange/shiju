# GitHub Copilot Windows 模型连接静态记录

任务 37 的固定合约为 GitHub Copilot CLI 1.0.105 Windows 独立 ZIP。网关从私有安装根发现 `copilot.exe`，校验架构、摘要和精确参数 `--acp --stdio --no-auto-update`。合约允许安装后选择 `cli_local`，关闭受管 `session_model`。以下摘要来自仓库固定合约，Windows 主机的版本和摘要待原生回读。 [前序回执](../../windows/copilot.md) · [固定合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/copilot.json)

| 原生 Rust host | 固定供应商包 | `copilot.exe` SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `@github/copilot-win32-x64@1.0.105` | `ab6d710d551c137c766a6c8ef6ee2e7779c106870c96b9a91a91fa17b9748624` |
| `aarch64-pc-windows-msvc` | `@github/copilot-win32-arm64@1.0.105` | `54ad3e79aafa326934794890b00a50c5a2b064278810e9427e62f5f812e1e297` |

## 绑定连接

`5fe52fb082` 移除了旧 `stream_inner` 对绑定连接与 ACP 的统一拒绝。当前网关先检查平台与模型来源，再检查协议。共有 Copilot 驱动按供应商选择 Chat Completions 或 Anthropic Messages，要求模型支持工具和 temperature，并显式拒绝 Responses。Windows 固定参数已含 `--no-auto-update`，共有 BYOK 驱动的基础参数校验只接受两项基本参数和字面工具筛选，配置时再追加禁用更新开关。临时 profile 的 Windows DACL 入口当前只接线到 GLM，Copilot 的持久会话历史当前依赖 Unix 权限校验和符号链接。这些缺口阻止 Windows 客户端绑定能力发布，独立于 ChatGPT 本机授权。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Copilot 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/copilot.rs) · [私有 profile](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)

| 分支 | 两个架构的静态预期 | 回环推理请求 |
| --- | --- | --- |
| Chat API key 或 Messages API key | 独立建立并选中供应商连接。Copilot 会话选模以 `UnsupportedCli` 拒绝。 | 0 |
| Responses API key | 先在选模命中 `UnsupportedCli`。独立协议测试验证 Responses 适配器和兼容适配器的 Responses 端点都被驱动拒绝。 | 0 |
| ChatGPT GPT-6.1 Sol | 当前在连接阶段返回 `unsupported model connection method`。本机授权具备原生回执后，继续核对 Windows 选模门槛及 Responses 限制。 | 0 |

独立 JSON 夹具已由 `acp_bound_windows_copilot` 的现有入口读取。共享运行器目前通过普通目录复制受审 Windows 制品，生成的 `config/acp-runtime/windows` 缺少生产发现要求的显式私有 DACL。任务 136 需使共享运行器在复制前使用现有 Windows 私有目录入口创建该目录，并使其发现校验通过。当前夹具的四个网关拒绝场景尚未执行。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/copilot.json) · [共享运行器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs)

## 原生模型来源

Windows 深度探针复用生产安装、Job Object 和私有目录。独立 `cli_local` 对照用合成 key 和独立 Copilot home 配置回环 Chat 模型，走正式聊天入口进行两轮。回环要求正确的认证与路径，发出 `view` 并在工具结果和第二轮中验证同一调用 ID 与工作区合成文件内容。脱敏回执只输出协议、认证布尔值、轮数、请求数和哈希后的工具 ID。深度命令完成这些断言后仍预期报告受管绑定入口缺口。 [Windows 回环探针](../../../../../scripts/acp_windows/copilot.py) · [探针单测](../../../../../scripts/tests/test_copilot_windows_probe.py)

原生 Messages、取消及进程回收的实际结果待 Windows 主机取证。GitHub 本机登录与真实供应商 BYOK 分别使用获授权的私有配置。受管启动补齐后，通过同一聊天入口验收 Chat 与 Messages 两轮回复、工具调用和回放、取消、撤权。错误来源或撤权后断言上游零新增请求。

## 统一回归

在两种 Windows 原生 MSVC 架构上分别运行 `rustc -vV`。为绑定夹具设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，指向无账号数据且保留 `config/acp-runtime/windows` 相对布局的安装树。共享暂存接通后，每个架构的端到端过滤预计命中 1 项；独立 Rust 协议和门槛测试在每个架构预计命中 3 项。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --test acp_copilot_windows
py -3 -m unittest discover -s scripts/tests -p test_copilot_windows_probe.py
py -3 scripts/verify_acp_windows.py --agent copilot --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_copilot -- --ignored --exact --nocapture
```

本轮未运行 Cargo 检查、编译、单测、红绿灯、Windows 回环或真实账户验收，实际执行测试数为 0。两架构分别记录 OS、Rust host、源码版本、CLI 版本和摘要、命令退出码、命中数、请求协议、脱敏认证布尔值及实际执行分支。
