# Stakpak Windows 私有模型通路候选

此目录固定 Apache-2.0 上游 `0.3.88` / `d3eba6f502a79b993b826ef3ab4065eec9e38dfa`。`windows-source.json` 记录源码归档、许可证、上游 Cargo.lock、Rust `1.94.1` 工具链、补丁及输出文件摘要。候选保持 `not_deployed`，两个生产模型来源均关闭。

## 不构建的源码制备

从清单 `source_url` 取得原始归档，执行：

```powershell
py -3 patches/acp-model-source/stakpak/prepare_windows.py --source-archive C:\inputs\stakpak-source.tar.gz --output C:\candidates\stakpak-source
```

该命令先核对归档，再安全解包，按顺序应用 `skills.patch`、`linux-approval.patch`、`windows-model.patch`，最后核对输出摘要并写制备回执。拒绝已有目标、符号链接、Windows 路径别名、重复路径及逃逸路径；不继承调用者的 Git 仓库或配置。这里的 Linux 审批补丁只提供相同的精确工具审批修复，不授予 Linux 或 Windows 沙箱能力。脚本不运行 Cargo、不解析依赖、不安装或开启能力。

上游 Windows 原包不能替代补丁源码构建。制备结果含原始 LICENSE 和固定 Cargo.lock；需要原生 MSVC x64、ARM64 分别构建、记录 PE 及归档摘要，不能声称源码制备已产生原生 EXE。

## 可组合的宿主入口

- `acp_host_io::stakpak_windows::run`：复用 `spawn_isolated_stdio_with_scratch` 的离线 LPAC、私有命名管道 stdio 和 Job。只下发固定 `acp` 参数，不接受调用者环境、工作区挂载或网络授权；结束时调用现有取消/回收入口。stderr 仅排空并丢弃。
- `acp_host_io::stakpak_windows::dispatch`：同一 stdio 上区分普通 ACP 与子进程发起的 `_shiju/stakpak/model`，保留普通响应、权限、文件和终端请求给既有 ACP 宿主。4 MiB 帧上限、8 帧写队列、仅一个在途模型 RPC；反向调用拒绝。取消时先丢弃模型 future，再通知中继关闭活动流，并转发原生 ACP 取消。两侧断开也关闭闲置模型流。
- `model_relay_http::StakpakStdioRelay`：接收宿主现有 `RelayBinding` / `RelayBackend` / `RelayHost`，只允许 `:stakpak` 绑定。直接调用正式 Chat HTTP handler，复用身份、连接修订、精确模型、速率、用量、协议路由、请求期限与撤权；没有 TCP listener，也没有新授权后门。

以下为组合方式；`binding`、`backend`、`host` 必须来自当前正式请求作用域，`reviewed_entry` 必须已通过制品身份校验，ACP 输入输出来自该会话的既有宿主。此 API 不负责安装或能力广告。

```rust
let relay = std::sync::Arc::new(tokio::sync::Mutex::new(
    model_relay_http::StakpakStdioRelay::new(binding, backend, host)?,
));
acp_host_io::stakpak_windows::run(
    &reviewed_entry, acp_input, acp_output,
    move |params| {
        let relay = relay.clone();
        async move { relay.lock().await.request(params).await.map_err(|_| ()) }
    },
).await?;
```

模型扩展只接收 `open {request}`、`read {stream}`、`close {stream}`、`cancel`。请求必须是流式 Chat，模型必须精确匹配绑定；URL、头、凭据及作用域覆盖按现有 handler 拒绝。每次读取最多返回 16 KiB 原始 SSE 字节，代次防止旧流句柄跨流消费；错误仅返回固定文字。会话中继令牌也仅保留在宿主内存，不写进子进程配置。

## 原生侧与剩余实施

`windows-model.patch` 在 Windows ACP 连接上装配有界内部请求队列和扩展转发，并在 `AgentClient::chat_completion_stream` 使用该通路。模型流直接反序列化原生 `ChatCompletionStreamResponse`，保留工具 ID、分片、文本和用量。它接受分片 SSE/CRLF，仅在 `[DONE]` 时正常结束；提前 EOF、超限或异常响应失败。消费者丢弃时按流代次关闭；打开期间消费者取消也会关闭刚授予的流。

这是一条已实现的传输切片，尚未形成完整可启动的受管 Stakpak：上游启动仍会创建本地 MCP/代理 HTTP listener，并依赖原生模型目录与配置初始化。它们在无网络 LPAC 下不能兑现，必须继续改为宿主选模目录和工具/MCP/技能投影；不得通过放开网络、恢复供应商配置或绕过审批补足。此前 `windows-bridge.patch` / `windows_stdio.py` 是现有 Python 适配器桥的管道候选，本切片的 Rust 扩展是 ACP 子进程与宿主之间的模型通道，两者不是可互换的完整启动器。

下一步将上述初始化、选模目录与受控工具通路接入候选，再按正式安装/发现契约消费构建出的两架构受审制品。`cli_local` 与 ChatGPT 本机授权仍分别受原合约与任务 6 门槛控制；不能因 API 可组合就开放生产支持。

## 留待统一回归

新增 3 个宿主 stdio 用例、4 个中继用例、1 个候选原生模型流用例及 4 个源码制备用例。所有用例均未执行；本轮只做补丁应用、摘要核对、Rust/Python 语法和文本差异检查。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 -p acp-host-io --lib windows_stakpak_stdio_
py -3 scripts/cargo_slot.py cargo test -j 1 -p model-relay-http --lib windows_stakpak_model_
py -3 -m unittest discover -s scripts/tests -p test_stakpak_windows_source.py
# 下方 manifest 指向已制备的固定候选；在对应原生 MSVC host 执行：
py -3 scripts/cargo_slot.py cargo test -j 1 --locked --manifest-path C:\candidates\stakpak-source\Cargo.toml -p stakpak-api windows_model_stdio_stream_keeps_tool_ids_and_rejects_missing_done
```

正式构建和实机验收前继续保持能力关闭。定向过滤预期分别命中 3、4、4、1 项，必须另行确认实际执行数、退出码、原生 host、隔离和回收回执。


## 普通会话调度落点

`vw-agent` 的 `prepare_with_mounts` 在 Windows Stakpak 分支直接复用正式 `RelayContext` 构造模型管道绑定，提前返回 profile，不启动 TCP listener。`llm-runtime` 在普通请求拿到 prompt 锁后把该请求的绑定交给 `AcpClient`；actor 接续原有 ACP connection、消息 tap 和会话调度。启动时获取宿主回报的真实 PID，actor 关闭或初始化失败会撤权并 join 隔离运行任务。未绑定传输的受管请求不允许普通 Job 回退。正常完成与启动失败均撤销该 prompt 的模型绑定。

在构建前和 LPAC 创建前仍必须通过 `verify_windows_acp_launch(..., true)`：当前生产合约没有受审 session-model 制品，所以该路径保持拒绝。不能通过调用绑定 API 绕过固定 PE 摘要，也不能把源码制备回执当作可执行文件身份。最小入口不支持 MCP、技能或 full access；完整候选初始化、宿主选模目录、工具投影和双架构受审制品仍是实施前置。已有固定源码制备流程继续复用。

新增 10 个未运行用例覆盖普通 initialize/new/prompt、PID 与异步回收、无效启动身份、启动错误脱敏、drop 撤权、禁止普通 Job 回退以及 profile 门禁。Windows 原生回归预计 actor 过滤 7 项、绑定过滤 3 项；其他宿主 actor 过滤 5 项，不能据此声称 Windows 原生通过。

## 私有初始化与离线包契约接续

当前工作区已用 `windows-initialization.patch` / `.json` 接续 `windows-session-pipe.patch`，作为唯一原生候选：当且仅当继承了 `SHIJU_ACP_SESSION_PIPE` 且参数恰为 `acp` 时，在普通 CLI 配置、TLS、账号和 MCP 初始化前进入 `windows_private`。它不创建本地监听器，先通过既有宿主模型引导（`describe`）操作获取唯一绑定模型，再完成 ACP initialize / new-session / 单轮文本 prompt。它不广告或执行 MCP、技能、工具、媒体、会话恢复、写回或原生选模切换。

这条最小切片与既有请求租约一致：每个 LPAC 只执行一轮 prompt，终态即撤权并回收；不能把原生内存测试或两次独立请求说成持久会话续轮成功。跨租约上下文、工具及技能另行实施验收。

`prepare_windows.py` 将该固定初始化清单纳入输出回执并验证所有输入/输出摘要。当前已实际制备的源码目录为 `/tmp/shiju-stakpak-windows-source/initialized-current`，未运行 Cargo 或原生程序。正式 profile 固定 `session_model_id` 为绑定身份的模型，防止保存过的旧原生选模覆盖这唯一模型。现有普通 actor、PID 回报、LPAC 会话管道和正式 `StakpakStdioRelay` 调用者继续复用；没有新增旁路启动或账号授权。

双架构原生构建留到统一回归，以下命令均未运行；`--target` 必须与 `rustc -vV` 的原生 MSVC host 对应：

```powershell
py -3 scripts/cargo_slot.py cargo +1.94.1 build --locked -j 1 --release --manifest-path C:\candidates\stakpak-source\Cargo.toml -p stakpak --bin stakpak-windows-chat --no-default-features --target x86_64-pc-windows-msvc
```

已有原生 PE 后，用新增的无 Cargo 打包入口制备评审包：

```powershell
py -3 patches/acp-model-source/stakpak/package_windows_chat.py --source C:\candidates\stakpak-source --executable C:\build\stakpak-windows-chat.exe --target x86_64 --output C:\candidates\stakpak-x64
# ARM64 对应 --target aarch64；必须消费相应原生构建的 PE。
```

它验证当前源码回执、覆盖链、许可证、锁文件和 PE 机器类型，输出固定 ZIP、入口/归档/逐文件 SHA-256、构建来源记录，以及符合现有 Windows standalone 安装字段的 `contract-target.json`。ZIP 仅含 `stakpak-windows-chat.exe`、LICENSE、构建记录；容器元数据固定，最终二进制可复现性仍需原生构建证明。打包不能证明任意 PE 来自该源码，评审者必须核对实际构建回执。

优先构建独立的 `stakpak-windows-chat` bin，打包入口拒绝其他名称的 PE，安装字段也固定为 `stakpak-windows-chat.exe acp`，避免误用原版同架构 EXE。安装候选保持 `status: pending`、`session_model: false`、`cli_local: false`，没有虚构 HTTPS 来源或摘要。生产 `managed_runtime/windows/stakpak.json` 的原版 x64 与 ARM64 pending 保持原样；只有取得相应 PE/ZIP 身份及原生授权、隔离、Chat 回执后，才能经既有受审制品契约接入正式启动。初始化不再是这条纯聊天切片的代码缺口，当前仍缺原生编译、制品评审与实际回归。

本次新增 1 个初始化契约用例及 3 个打包用例，均未执行：

```powershell
py -3 -m unittest discover -s scripts/tests -p test_stakpak_windows_source.py
py -3 -m unittest discover -s scripts/tests -p test_stakpak_windows_chat_package.py
```


## 固定候选的离线初始化实现

`windows-initialization.patch/json` 严格消费 `windows-session-pipe.patch` 的输出，再核对 8 个原生源文件的最终摘要。`prepare_windows.py` 自动应用这一层，写入 `initialization` 回执；原始 LICENSE、Cargo.lock 与工具链身份保持不变。已实际从固定源码归档制备并核对输出，但没有构建、打包、测试或原生执行。

补丁提供 `stakpak-windows-chat` 独立入口，直接调用同一 `windows_private` ACP 实现；受管标记存在时，原 `stakpak acp` 也在 Clap、供应商配置、凭据、自动更新、代理/MCP listener 初始化之前进入该实现。只接受精确 `acp` 参数，错误不回退。没有标记的普通 Windows 入口及其他平台保留原流程，原 ACP 的无条件私有管道安装已移除。

选模仅经继承管道 `describe` 获取当前请求固定的一个模型 ID 和 `chat/tools=false/mcp=false/skills=false`，不读取配置、模型缓存、登录状态或供应商凭据。宿主在无活动 prompt 时仅允许这一无参数描述操作；覆盖模型、URL 或其他字段会被拒绝，描述仍受请求绑定和撤权检查。会话模型只回读这个单例，`session/set_model` 仅允许同会话相同模型的幂等确认。

最小会话只允许当前 scratch cwd、一个新会话和一轮文本 prompt；有界模型流通过原 ACP 通知返回，需终态和 `[DONE]` 完整结束，取消会丢弃在途生成。拒绝 MCP、技能元数据、非文本输入、未知扩展、模型工具调用和恢复，不执行任何文件或终端工具。宿主原来的 prompt/撤权/Job 回收路径继续负责终止进程。

新增原生初始化/拒绝/取消用例 6 个，宿主 bootstrap 与绑定用例各 1 个，制备输入、输出和补丁篡改用例 3 个；已有 API 流测试追加真实内部模型描述请求的基线。全部未运行。只核对源码语法、补丁应用与摘要，不能据此更新正式支持矩阵。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_stakpak_windows_initialization.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-host-io --lib stakpak_bootstrap_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_stakpak_binding_
# 在同架构的原生 MSVC host，指向 prepare_windows.py 的输出，留待统一回归：
py -3 scripts/cargo_slot.py cargo test -j 1 --locked --manifest-path C:\candidates\stakpak-source\Cargo.toml -p stakpak --bin stakpak-windows-chat --no-default-features windows_private_
```

上方原生过滤预期 6 项；宿主 bootstrap 预期 1 项，绑定过滤含原有用例共 4 项，Python 新过滤预期 3 项，需回归时确认实际数。两架构 PE/ZIP 身份仍未生成、正式合约仍关闭；工具/MCP/技能是后续独立实现范围，不在本最小模型入口中伪装支持。
