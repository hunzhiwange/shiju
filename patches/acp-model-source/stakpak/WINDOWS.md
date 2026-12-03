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
