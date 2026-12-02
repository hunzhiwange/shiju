# Windows ACP 原生验收

从仓库根目录使用 Windows 11 标准用户和原生 Python 3.11 或更新版本。分别在 x64 与 ARM64 主机上使用对应架构、同一待验收提交的 `shiju.exe`，并保留其同版本配套文件。原生 Python、网关及探针观测的 ACP 进程都需与主机架构一致。

```powershell
py -3 scripts/verify_acp_windows.py --list-agents
$env:SHIJU_ACP_WINDOWS_GATEWAY = (Resolve-Path 'C:\private\build\shiju.exe').Path
py -3 scripts/verify_acp_windows.py --agent claude --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

清单来自内置注册表。每次深度检查加载该 key 对应的探针。缺少探针时回执记录 `probe_missing` 并返回非零。网关使用独立用户目录、私有 SQLite 和随机配对密钥，监听系统分配的回环端口。初次运行可用 `--private-parent` 指定本机非重解析点目录，默认使用 `TEMP`。脚本用当前用户专属的可继承 DACL 创建独占子目录。

## 回环和真实服务

默认 `--model loopback`。探针需把实际 ACP 的模型侧接到私有回环夹具，并观测真实 Gateway、ACP、原生工具和 MCP 执行。实际服务用独立调用和回执。首次配置应在获授权私有主机上通过既有供应商或网关授权流程，使用获授权的专用测试账号及探针私有的凭据存储。凭据引用的格式由该 key 的探针文档定义。下例只向脚本传递变量名。

```powershell
py -3 scripts/verify_acp_windows.py --agent claude --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep --model real --credential-env SHIJU_CLAUDE_TEST_CREDENTIAL_REF
```

探针通过 `context.credential_ref` 获取变量值，可用于在内存中解析已授权的引用。网关与 ACP 子进程使用构造出的私有环境。探针应按供应商现有入口临时加载授权，并将供应商写入的状态置于私有目录内。凭据、账号状态、实际请求与响应正文都应留在私有边界内。无法观测真实上游模型及续轮证据时，保留该 key 的缺口。

## 探针接口

每个 key 在 `scripts/acp_windows/<key_with_underscores>.py` 提供 `AGENT = "<key>"` 及 `run(context)`。脚本绑定具体文件、记录源码摘要，并在已认证的私有网关启动后调用探针。

1. 使用 `context.request(route, body=None, method=None)` 配置网关和探针的原生入口。使用 `context.env` 和 `context.workspace` 准备夹具，启动子进程时显式使用私有环境。使用 `context.new_session()` 创建本次独占的测试会话。若用例要求原会话恢复，可在本轮使用属于同一次运行的会话 ID。
2. 使用 `with context.coexistence(transport="sse") as mcp:` 创建保持整个测试期间存活的只读 MCP 夹具。按供应商受审传输选择 `sse`、`stdio` 或 `http`。stdio 使用同架构 Python 的绝对路径和空环境覆盖，HTTP 可作为宿主审批桥的下游。将返回的定义按实际挂载方式接到网关。按 `baseline`、`mounted`、`removed`、`rejected` 顺序进入 `with context.turn(phase) as turn:`。每轮使用 `turn.native_path` 的私有只读文件。供应商探针负责安装与能力检查、技能夹具、挂载选集及撤除的对应网关操作。
3. 使用 `turn.chat(session_id, body, approves_mcp=..., approves_read=...)` 完成聊天。请求体使用现有聊天 API 并指定 `acp_model_source`，脚本固定工作目录和审批模式。两个回调仅匹配当前轮准确的夹具操作。MCP 匹配具体 `coexistence/read_probe` 工具和空参数，原生读匹配探针发出的只读技能与私有文件操作。公共检查器只在 `mounted` 轮同意 MCP。拒绝轮仍可发现工具，调用尝试数必须为零。
4. 在观测供应商真实模型请求时调用 `turn.model_request(endpoint, results=(), calls=None)`。将该请求中的工具结果规范化为含 `tool_use_id`、`is_error` 和 `content` 的字典。将对应模型响应中发出的新调用以角色到原始 ID 的映射传入 `calls`。每次实际请求记录一次。基础和撤除轮包含 `native` 与 `native_read`；挂载和拒绝轮还包含 `selected`、`selected_read` 与 `mcp`。原生文件及 MCP 响应中的本轮随机值由公共脚本校验；拒绝轮要求模型收到带原 ID 的错误结果。不要将随机值放进用户提示。公共检查器要求实际模型续轮、非空 SSE 回复、单一成功终态和无错误事件。
5. 用 `context.adapter_identity(pid, version)` 在进程存活时记录当前网关 Job 内真实 ACP 进程的架构、二进制摘要和已观测版本。Node 等入口使用实际宿主进程，探针还应按 key 记录供应商入口脚本或引擎的独立制品身份。取消、恢复、账号切换、不支持模式及其它各 key 专有检查由适配器探针和回执覆盖。发生缺口或错误时抛出异常，可使用由小写字母、数字和下划线组成的固定失败类别。

## 回执、私有日志与清理

`employee-acp` 使用认证宿主专用回执。诊断记录子命令、认证拒绝和通用能力拒绝。完整回执需在同一运行中观察认证聊天、重连和停止，并以实际网关及 ACP 会话 ID 核对连续性，记录原生员工子进程身份及 Job 清空。当前探针仅产生诊断回执，深度验收仍待补证。

标准输出是一份 JSON 回执，包含 key、模型边界、Windows 与进程架构、网关和适配器身份、逐轮请求与审计计数、经随机盐脱敏的会话和调用 ID、首个失败阶段及退出码。回环与真实服务分别保存。脚本退出码为 `0` 表示本次公共深度检查完成，`1` 表示失败或缺证，`130` 表示中断。网关进程退出码单独记录，正常收尾由 Job Object 终止自有进程并确认成员已清空。供应商若要求验证原生优雅退出，应另留对应证据。

默认收尾删除独占目录。排查时加 `--keep-private`，脚本将目录位置写到本机标准错误。目录包含网关日志、运行时 SQLite、MCP 审计及探针明确保留的私有证据。共享或提交前只提取脱敏回执。收集完毕后按 stderr 的实际目录移除，确认递归删除的对象属于该次验收。探针不得输出任何凭据或未经脱敏的业务正文。

定向回归命令如下。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_verify_acp_windows.py
py -3 scripts/verify_acp_windows.py --list-agents
```

第 6 卡已提供公共脚本及测试源码。上述命令、原生进程夹具以及使用生产网关和供应商账号的回归均待执行。
