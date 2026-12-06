# 任务 13 iFlow 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 13。任务 12 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/13-iflow.md`。本项使用 `ACP_AGENT=acp-iflow`、后端 `iflow` 和目标 `acpdemo/iflow/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/iflow/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `iflow` 受管安装、`acp-iflow` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/iflow/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。


## 受管安装与订阅

- 使用原 Rue.js 工作区，目标目录起初不存在。桌面对应的开发网关为 PID 58890，监听 `127.0.0.1:42617`。项目已选用可推理的 `openai / chatgpt-token-sharing`，`/v1/provider` 中的 `gpt-6.2-sol` 为 active。`/v1/models` 返回默认模型目录，实际选模由会话读回和中继账本核实。
- 受管安装接口返回 HTTP 200、curl 0、0.007772 秒，安装前后均读回 true。实际使用 `iflow-0.5.19-model-source-v2/node_modules/.bin/iflow`，模型来源声明 Darwin arm64、版本 0.5.19，原生版本命令也为 0.5.19。受审入口摘要为 `55710b7cfea2e5aefebfe0acec4eaf3e647d34538ee5835a3d724a49853d1fa6`，引擎摘要为 `e8590e0e5923809928c2c831272fe4d05f917a13e95dfd862fb1c52c4634cd57`，均与合同一致。`acp-iflow` 是内置预设，基线停用。

## 同一请求的 SSE 终态

| 回合 | HTTP | curl 退出 | 秒 | 结果 |
| --- | --- | --- | --- | --- |
| 初次选模 | 200 | 0 | 0.722343 | 1 个 `chat.error`，选模拒绝 Chat → Responses，无推理和工具写入 |
| 接通中继后在原会话重试 | 200 | 0 | 272.685815 | 21 次订阅推理成功，3 次中继 502，以 `chat.error` 结束，仅创建空目标目录 |
| 原会话再次重试 | 200 | 0 | 142.834472 | 3 次中继 502，以 `chat.error` 结束，无文件写入 |
| 替代会话原请求 | 200 | 28 | 300.007344 | 达到客户端限时，保留最后事件 ID 159 |
| 同请求续传 | 200 | 0 | 117.631201 | 事件 ID 160–203，合并后 1 个 `chat.done`、0 个 `chat.error` |

- 原会话两次收到中继 502 后保留失败记录并关闭临时网关，再在空目标目录用原提示开替代会话。该请求用原 `x-vw-stream-request-id` 和 `Last-Event-ID: 159` 续传，响应仍为原替代会话。替代会话 `ses_24b7218aa0012KSigV38N3BWmB` 的运行及终态查询均为 HTTP 200、curl 0。绑定为 `acp-iflow / iflow`，`full_access=true`，选定 `session_model / openai/gpt-6.2-sol`，运行时 `connected=true` 且原生权限为 `partial`，终态 `connected=false`。该回合中继账本有 59 条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。
- 修复将 Chat → Responses 接线限定在 Darwin arm64 已受管 iFlow 的已绑定官方 token sharing。网关校验 iFlow 采样及输出参数，按订阅协议使用上游默认值，保留已校验的工具调用和结果历史。iFlow 的非流式调用由网关将完整上游 SSE 转为 Chat JSON。原会话的中继 502 未在替代会话复现，远端原因未确定。临时诊断已从最终源码移除。

## 文件与页面检查

- `edit` 工具成功写入 `index.html` 和 `README.md`。静态核对 textarea、本仓库 Rue 浏览器产物的 import map、`watchEffect`、字素计数、`localStorage` 保存与读取，以及 Python 静态服务命令。提取内联 ES 模块执行 `node --input-type=module --check`，退出 0。
- iFlow 的 Chromium 工具验证本地 Rue 加载、输入和实时计数、刷新恢复、清空后刷新为空、禁用存储时仍可编辑、320px 无横向溢出。两次浏览器求值工具调用失败，随后取得相应页面状态。控制台记录一次 `/favicon.ico` 的 HTTP 404，浏览器页面与静态服务已关闭。
- 工作区普通文件快照从 6039 项增至 6041 项。目录外 Git 状态一致，唯一内容变化为 Git 忽略的 `.rustcodegraph/daemon.log`。期间启动的 Rue.js 索引守护进程已退出，新增 PID 文件已清理。

## 定向检查与恢复

- 串行使用 Rust 槽位 1，两个缓存路径均为本检出的 `target/rust-slot-1`。使用 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 编译网关，移除诊断后最终构建退出 0，二进制 SHA-256 为 `d4fc1e93cef985bf71c2fe79ef8c643a22daeef0fc9c8c2df14af8464e30eb81`。替代会话网关 PID 59772、端口 51681，二进制 SHA-256 为 `1bce07d0cfd11c1f37cdc2044d83fa9a6060f0bafbd48180f1c0a779f0f68a0c`。
- 使用槽位入口运行 `cargo test -p model-transport --lib --features test-support,tokio-util/rt subscription_replays_bound_responses_tool_history` 通过 5 项，`cargo test -p llm-runtime --lib iflow` 通过 10 项，`cargo test -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_connection_fixture_contract -- --exact` 通过 1 项，均退出 0。较早的一次中继夹具标题匹配失败和一次运行时测试调用签名编译失败已修正并重跑。
- 原生 `acp_bound_macos_iflow -- --ignored --exact --nocapture` 命中 1 项，API key 场景在聊天阶段报告上游端点或模型不匹配，进程退出 101。用同一测试二进制及隔离环境单独执行未获准 Responses 对照，命中 1 项并退出 0，选模拒绝且推理请求为零。Intel 对照未运行。
- 预设恢复停用，项目订阅选择与基线一致，受管安装保留。三个临时网关均退出 0，使用的端口已闭合，开发网关仍为 PID 58890。私有证据目录为开发数据目录下的 `acp-iflow-subscription.IG9vGJCJ`，目录 0700，请求头文件 0600。 [订阅回执](../../../docs/dev/acp/ACP验收.md#iflow-回执openai-订阅)

## 2026-12-07 macOS ARM 合并回归

从共享检出 `489720d0da` 开始。在 Rust 槽位 1 串行执行 `cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support`，仅运行下列精确过滤。基础产物 SHA-256 为 `ca3210354d4d4947e072e0b4aa8e9b8815766c5e864c4dba2be75d58ec922ec6`。正式构建耗时 5 分 47 秒。各场景使用无真实凭据的隔离目录和通过合同摘要校验的本机 ARM 受管制品。原始日志保存在开发数据目录下权限为 0700 的 `acp-arm-merge.bcRTAttG`。

### 原生 API key 回环基线

每行用同一产物执行 `acp_bound_macos_<名称> --ignored --exact --nocapture`，命中 1 项、通过 0 项、退出 101。均在第一个 API key 子场景退出。

| 夹具 | 现行失败 |
| --- | --- |
| iFlow | 聊天阶段端点或模型校验不符 |
| Qoder | 请求字段比对失败 |
| Qwen | 请求字段比对失败 |
| Trae | 缺少预期上游请求 |
| DimCode | 请求字段比对失败 |
| Grok | 上游请求多于预期 |
| Corust Agent | 缺少预期上游请求 |

### Gemini 与 OpenClaw 补跑

先前的编译障碍本次未复现。Gemini 和 OpenClaw 各命中 1 项、通过 0 项、退出 101。Gemini 在原生 API key 分支未能持久化选定模型。OpenClaw 在原生 API key 分支收到额外的上游请求。两个组合用例均在首个场景退出。

### Kilo Code 合同与原生对照

共享 `acp_bound_connection_fixture_contract --exact --nocapture` 命中 1 项并通过，退出 0。用同一产物额外运行 `acp_bound_macos_kilocode --ignored --exact --nocapture`，命中 1 项、通过 0 项、退出 101，原生 API key 子场景未通过请求字段比对。

### 共享原因与定向修补

临时诊断产物以原断言串行重跑 10 个原生过滤，每项命中 1 项、退出 101。诊断产物 SHA-256 为 `02906dc314ab8a8f01e4618d139d6a7419f59d240f50cb73213cb58a4c63338a`。诊断只记录请求形态、断言命中和阶段，提交前移除。

- iFlow 的第一条主请求具备预期端点、模型、认证和工具清单，原生请求省略 `stream`，而夹具要求 `stream: true`。拒绝后出现同形态重试。该差异与下述文本块问题无关。
- Qoder、Qwen 均在第一次工具续轮命中调用 ID、原助手调用与函数名，也满足 `stream: true`。受管 CLI 发送文本块数组，而夹具仅匹配字符串结果。共享匹配器新增显式文本块模式，只在这两个 ARM 场景启用。要求数组元素均为合法文本块，真实工具标记必须出现在文本字段中。保留字符串场景、原调用 ID、函数名、配对关系、轮次和拒绝断言。
- DimCode 续轮没有带回工具消息。Trae 已收到第一轮两次预期推理，后续会话操作出现 method not found，预期第三次请求缺失。Corust 在请求到达上游前出现 422。
- Grok 的额外请求没有工具和原提示。OpenClaw 在收到额外请求之前，已观察到带工具清单但缺工具结果的后续请求。Gemini 的模型持久化返回 HTTP 400。Kilo Code 的调用 ID 和配对正常，工具内容为错误字符串，缺少预期标记。这些失败保留各自原断言。

### 最终精确复验

- 槽位 1 构建同一目标，退出 0，耗时 5 分 47 秒。最终产物 SHA-256 为 `4afd93bcda6d2bb3c141faf6fae4d2a9a41cce74e065519b4adc0b8cb6014cb0`。用该产物串行执行以下用例。
- 合同过滤 `acp_bound_connection_fixture_contract` 命中 1 项、通过 1 项、退出 0，覆盖合法文本块及错误调用 ID、工具名、内容、块类型和字符串对照。
- 完整 Qoder、Qwen 原生回环分别命中 1 项、通过 0 项、退出 101。原工具结果字段失败变为 Qoder 缺预期上游请求和 Qwen 存在额外上游请求。各自的续轮和请求总数断言仍生效。
- 使用同一产物单独执行 iFlow、Qoder、Qwen、DimCode、Grok、Trae、Corust Agent、Kilo Code 的选模拒绝子场景，每个命中 1 项，8 项均通过、均退出 0，所有上游推理计数为零。Corust 初次子场景执行因暂存工作目录布局错误失败 1 项，按正式运行器布局纠正后通过。
- 各轮共实际执行 33 次测试，其中 10 次通过、23 次失败，计入重复的基线、诊断与拒绝复验。仍失败的完整原生回环为 iFlow、Qoder、Qwen、Trae、DimCode、Grok、Corust Agent、Gemini、OpenClaw、Kilo Code。没有运行全仓检查或其他 Cargo 目标。

## 2026-12-07 回归归因复核

以 `509a93a461` 为基准。该提交只登记 Codex 订阅回执，是本计划首个实现提交 `046923b946` 的直接父提交。对照至 `769f830cbb`，并检查工作区相关差异。复用上一轮的精确用例和脱敏诊断，无需补跑，本次实际执行 0 项。计划前各 macOS 绑定报告属于静态记录，无法据此认定完整回环当时已通过。

### iFlow 的 `stream` 字段

确认是存量夹具错配。基准与当前均使用同一 macOS ARM 的 iFlow 0.5.19 v2，入口和引擎摘要均符合基准合同。位于该制品的 Chat 请求构造以非流式为默认，只在流式模式写入 `stream: true` 和 `stream_options`。两版的受管启动使用同一回环地址格式、模型锁及入口参数。计划提交 `f053b41d8a` 增加的采样与流式缓冲分支要求已绑定的 ChatGPT token sharing 和官方 Responses 路由。受管原生 API key 路径在两版都将原始 Chat 请求交给相同的 `chat::prepare`，没有为缺失的 `stream` 补值。

基准的 API key 夹具第一条请求已经严格要求 `/stream: true`。上一轮 `iflow-probe.log` 中，两条同形态主请求的端点、模型和认证均匹配，且 `stream` 均缺失。合并这些证据可把该字段冲突定在计划之前，仍保留原夹具的工具续轮、取消和撤权检查。

### 其余九项原生 API key 回环

除合并回归提交 `cd3fac549f` 为 Qoder、Qwen 显式增加两次文本块形态匹配外，十项的 API key 正向场景定义与基准逐项相同。计划中的拒绝对照改动和 Gemini、OpenClaw 增加的订阅场景位于单独子场景。基准与当前的 API key 认证、同协议 Chat 请求准备和直通响应实现一致，新增的订阅转换需要匹配的连接凭据及协议。表中“未归因”表示缺少可把故障定在计划前后的运行证据。

| 夹具 | 归因判定及证据 |
| --- | --- |
| Qoder | 文本块错配可追溯至基准的字符串匹配器。基准的运行时发现已指向 v3，而夹具还写 v2。`c3c91fef00` 对齐了该路径，入口与模型桥摘要均符合基准合同。已由 `cd3fac549f` 修补文本块断言。完整回环仍缺后续请求，此断点未归因。 |
| Qwen | 文本块错配同样来自基准的字符串匹配器。v2 制品合同与原生驱动一致，`b7cfe1c28b` 的缓冲分支限订阅连接。已由 `cd3fac549f` 修补文本块断言。完整回环的额外请求未归因。 |
| Trae | 未归因。受管制品一致，`ca30fe6c56` 的采样例外和工具分片索引处理限订阅转换。原生分支仍要求工具与温度能力。诊断确认第一轮已收到两次请求，之后报会话方法未找到，缺第三次请求。 |
| DimCode | 未归因。固定制品与原生驱动一致，`726012f6c2` 增加的是订阅转换分支。原生第二条请求使用原端点、模型和认证，但没有预期工具消息。 |
| Grok | 未归因。固定制品与原生驱动一致，`52e8af9cff` 的推理强度处理需要订阅凭据。额外请求已到达原生 Chat 上游，其请求无工具、无原提示，用途尚未确定。 |
| Corust Agent | 存量模型能力错配是 422 的候选原因。基准与当前夹具均未声明温度能力，受管原生探针已确认该客户端固定发送 `temperature: 0.5`，而两版的原生 Chat 校验均拒绝模型不支持的采样字段。`311d273b91` 只在订阅转换移除该默认值。本次回环在上游前报 422，诊断未保留该请求的具体拒绝字段。 |
| Gemini | 未归因。原生用例在持久化选模时返回 HTTP 400，未到中继。原生驱动、制品和选模持久化逻辑一致。`d5e139733c` 的转换准入只作用于 OpenAI 提供商，原生用例使用独立夹具提供商。已有诊断未识别具体拒绝原因。 |
| OpenClaw | 未归因。最终计划版本与基准都为该原生夹具使用 `openai-completions`。订阅路径的加密推理逻辑需要相应订阅凭据，受管 Browse 环境例外需要匹配特定服务及环境值。已有线缆显示续轮缺预期工具结果且有额外请求，未看到把它们与上述改动相连的证据。 |
| Kilo Code | 未归因。受管制品和原生驱动一致，`a808ab20ed` 的推理强度转换需要订阅凭据。原生续轮的调用 ID、工具名及配对均命中，工具返回错误字符串，缺预期正文标记。 |

本次未发现可确认由本计划引入的完整 API key 回环失败。已提交的共同夹具修补仍为 `cd3fac549f`。本轮只归档判定，十项完整回环仍按失败记录。真实订阅验收继续以原提示、已绑定的实际模型推理、工具落盘和 SSE 成功终态为准。
