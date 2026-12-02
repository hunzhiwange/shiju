# Windows 数字员工 ACP 回执

当前状态为待回归。x64 和 ARM64 均未执行原生探针、单元测试或回环集成测试。两个架构的系统版本、制品签名和 SHA-256、实际子进程架构、终态、有效用例数与进程回收结果均待记录。未采集固定 macOS 制品的实测对照；静态对照为两平台共用的认证网关与 ACP 服务源码。

| 架构 | 发行目标 | 本卡入口 |
| --- | --- | --- |
| x64 | `x86_64-pc-windows-msvc` ZIP / MSI | 安装的 `shiju.exe employee-acp` |
| ARM64 | `aarch64-pc-windows-msvc` ZIP / MSI | 安装的 `shiju.exe employee-acp` |

两目标复用 [ShiJu 发行配置](../../../../dist-workspace.toml) 和 [ZIP / MSI 安装流程](../../../../release/README.md)，没有独立供应商安装包。Windows 合约的 `authenticated_host` 由注册层用于关闭独立安装与普通选模，`binary` 和 `subcommand` 由本卡探针核对。生产网关使用现有绝对可执行路径，将账号凭据注入数字员工子进程。会话记录保存绑定引用，凭据来源仍为当前请求认证。

## 已编写的检查

- 安装后发现、二进制和子命令、生产诊断 ACP 初始化、拒绝独立安装、两类普通模型源不发布、拒绝设置会话模型源、保护保留启动项和普通 ACP 凭据环境配置、拒绝独立进程及网关缺凭据请求。探针只输出通用验收器的脱敏信息。
- 现有数字员工回环用例可在 Windows 启动测试版 `shiju.exe`。用例覆盖两个用户的私有和共享员工、仅当前消息提交、原网关会话 ID、上游断线和网关重启后的续聊、转发请求拒绝、伪造目标、错账号、停止及撤权。网关单元用例增加同一用户无法跨租户加载员工绑定的对照。该回环用例使用私有 HTTP 夹具替代 IAM 和员工服务。
- 员工 ACP 实现提供文本、会话加载与列表，并拒绝 `session/new` / `session/load` 中的 MCP 参数。员工配置清空普通工具与技能授权列表。运行验证须确认普通模型源、MCP、技能及审批广告与拒绝行为一致。

## 第 53 卡共享接线及验证缺口

1. `scripts/verify_acp_windows.py` 的 `Context.finish` 要求所有 key 具备 `PHASES` 四轮、MCP 单次真实审计与子进程身份；`acp-server/src/employee.rs` 的 `session_directory` 会拒绝 MCP。因此本探针完成基础对照后返回 `employee_authenticated_turn_evidence_required`，任何基础对照失败优先返回其实际失败。最小修复是在共享验收器为固定的 `employee-acp` 接入专用证据路径，要求认证聊天、原 ACP/网关会话 ID、停止与重连、能力拒绝和真实子进程身份及 Job 清空证据。普通适配器继续使用四轮验收器。
2. `acp-server/src/employee_state.rs` 的所有权检查和 `O_NOFOLLOW` 仅在 Unix 生效。受管根在 Windows 已由 `config_runtime_paths::windows_private_dir::create_or_verify` 核对 DACL 和重解析点。第 53 卡应让员工状态根及其账号/目标子目录使用同一机制，并在锁与状态文件读写处拒绝重解析点。实机对照应包括缺失目录、正常 ACL、可被其他用户访问的 DACL、重解析目录或文件、并发持锁与重启恢复。
3. 补 Windows 标准用户回执。现有网关要求直连本地回环，远端或经代理的数字员工请求应返回 403，实机验证须保留该负对照。还需补双用户与跨租户 HTTP 读取/停止/重放拒绝、普通 ACP 子进程实际环境清除、运行中员工进程身份和停止后的 Job 清空。真实服务需要已授权测试账号及员工目标，凭据和原始追踪留在私有验证目录。

## 回归命令

在两个 Windows 架构上独立执行，先将 `SHIJU_ACP_WINDOWS_GATEWAY` 指向已安装的同版本可执行文件。公共探针的完整深度结果依赖第 53 卡的证据路径。

```powershell
py -3 scripts/verify_acp_windows.py --agent employee-acp --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-agent --lib employee_acp_gateway_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-cli --features employee-acp-test-support --test employee_acp_roundtrip employee_acp_gateway_roundtrip -- --exact
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-server --lib employee_acp_rejects_mcp_non_text_and_oversize_without_http -- --nocapture
```
