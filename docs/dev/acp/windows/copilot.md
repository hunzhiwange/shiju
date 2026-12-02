# GitHub Copilot 1.0.105 Windows 回执

任务 37 为 x64 与 ARM64 接入 GitHub 官方独立 ZIP。共享安装器固定归档和文件摘要，发布到网关私有目录。发现及实际启动复核绝对路径、原生 PE 与精确的 `--acp --stdio --no-auto-update`。经安装身份校验后，网关提供原版 `cli_local` 选择。原生执行证据待统一回归。 [官方发布](https://github.com/github/copilot-cli/releases/tag/v1.0.105) · [发布资产与摘要](https://github.com/github/copilot-cli/releases/expanded_assets/v1.0.105) · [固定合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/copilot.json)

| 架构 | ZIP SHA-256 | copilot.exe SHA-256 |
| --- | --- | --- |
| x64（PE `0x8664`） | `34e16e9cf47de0e1534920171d6f39fa246638bddbb6ece820870b382bcc061a` | `ab6d710d551c137c766a6c8ef6ee2e7779c106870c96b9a91a91fa17b9748624` |
| ARM64（PE `0xaa64`） | `647876bca9ca6ea77f5a28d002e1d135d1bb899c12bcd3f2eb1e860d6199ed90` | `54ad3e79aafa326934794890b00a50c5a2b064278810e9427e62f5f812e1e297` |

两份原始归档各含一个 `copilot.exe`，SHA-256 与 GitHub 发布页一致，PE 中均存在证书表。Authenticode 信任链和执行时依赖留待原生验证。npm 平台包声明许可见 `LICENSE.md`。当前生产安装从 GitHub ZIP 下载独立 PE，无 npm 加载器或外部 Node 启动步骤。 [x64 平台包](https://www.npmjs.com/package/@github/copilot-win32-x64/v/1.0.105) · [ARM64 平台包](https://www.npmjs.com/package/@github/copilot-win32-arm64/v/1.0.105)

ACP 自身通过 stdio 交换 NDJSON。Darwin 的固定版回执表明，`session/new` 能接受请求，却不接纳其中的 **stdio MCP** 服务。该版协商声明 HTTP/SSE MCP，历史回执走原生 HTTP/SSE。Windows 保留这一对照，待原生握手核实。固定版原生 grep 曾与 MCP 同时可见，显式 `--available-tools` 可改变可用工具目录。该参数不授予审批，Windows 目前采用精确的固定启动组。 [官方 ACP 启动协议](https://docs.github.com/en/copilot/reference/copilot-cli-reference/acp-server) · [固定版 MCP 对照](../mcp-acceptance/copilot.md) · [Darwin 私有技能对照](../skill-coexistence/copilot.md)

## 任务 53 接线与验证缺口

- **私有 Provider 与历史。** `model_source/profile.rs::AcpLaunchProfile` 的 Windows DACL 目录入口仅允许 GLM。`drivers/copilot.rs::preserve_history` 依赖 Unix 私有目录、所有者检查和软链接，Windows 分支明确拒绝。先让经过制品与命令校验的 Copilot 复用 DACL 临时 profile，再实现按租户、用户、会话、规范项目与绑定身份校验的持久历史。建议优先采用供应商支持的独立历史路径。若固定版只能从 `COPILOT_HOME/session-state` 读写，应使用经过宿主校验的历史暂存与原子回写，处理锁、失败和回收，避免把 Provider 配置与凭据写入持久目录。命令在共享校验中已包含 `--no-auto-update`，启用受管驱动前需精确核对基础参数，并保证该开关只出现一次。验证同 ID 恢复、网关重启、并发和改目录拒绝，随后再开放 `session_model`。
- **技能。** `skill_mounts/mod.rs::validate` 关闭 Windows 选集，`drivers/copilot.rs::open_project_skill_settings` 只有 Unix 的逐组件句柄保护。原版 ZIP 没有 Linux/Darwin 私有解包后的 `cli-main.js` 补丁入口。应先固定可审的 Windows 私有加载形态和补丁输入、输出、原生依赖，再投影只读选集及三个项目技能字段。Windows 校验应逐组件拒绝重解析点和硬链接，并将授权绑定到规范项目。保持全量配置、插件、内置发现及模型或 MCP 凭据隔离。复验启用、撤除、拒绝、同名优先级、原始技能与显式排除项。
- **MCP 与会话。** 任务 6 的共享探针自带单路只读 SSE 模型夹具。深度回归需补 Copilot 的 OpenAI Chat 续轮场景，按原调用 ID 同时匹配原生 grep 和已授权 MCP 的真实结果，验证客户端 stdio MCP 被拒以及 SSE 断线重连。另测 `initialize`、无登录与失效、退出重登、`session/new`、协商支持的 `load/resume`、取消、超时、崩溃和原会话 ID。重启或改目录后严查恢复边界，检查拒绝和撤除后的服务调用数及 Job Object 回收。供应商原生工具的宿主隔离和权限按现有共享门禁取证，保持默认审批策略。

## 待统一回归

探针编写了冷装、幂等、PE 和摘要、篡改拒绝与恢复发现、原生版本进程回收、`cli_local` 选择回读和 `session_model` 明确拒绝。完成这些断言后，深度模式预期以 `copilot_windows_reviewed_session_model_unavailable` 失败。两架构的原生回环与真实模型有效用例数均为 0，暂无 ACP 终态和进程回收观测。安装取消及重试、MSI 启动后的发现、原版与补丁对照、真实账号登录与能力全链路均待统一执行。本轮未运行 Cargo、单元测试、打包或原生探针。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_copilot_windows_probe.py
py -3 scripts/verify_acp_windows.py --agent copilot --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```
