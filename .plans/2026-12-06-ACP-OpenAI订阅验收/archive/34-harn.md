# 任务 34 Harn 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 34。任务 33 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `21b92c75fb` 的 `.plans/2026-11-12-ACP缺失接入/34-Harn-验收.md`。本项使用 `ACP_AGENT=acp-harn`、后端 `harn` 和目标 `acpdemo/harn/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/harn/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `harn` 受管安装、`acp-harn` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/harn/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。


## 2026-12-07 脱敏回执

### 受管安装与选模

- 第 33 项已归档并恢复。使用既有 macOS ARM 开发网关和原 Rue.js 工作区，目标目录初始不存在。预设为内置 `acp-harn / harn`，基线停用并继承 MCP。项目 OpenAI `chatgpt-token-sharing` 已选中且可推理。`/v1/provider` 含 `gpt-6.2-sol`，同范围 `/v1/models` 未列出该模型。
- 开发实例最初未安装受审 v5。安装首轮 HTTP 000、curl 28、300.010218 秒，延长客户端等待后收到 HTTP 408、curl 0、310.002424 秒。只延长 Apple 芯片上 Harn 安装 POST 的网关截止时间至 910 秒。修复版安装 HTTP 200、curl 0、659.460077 秒，读回 Harn 0.10.201 Darwin arm64，`session_model=supported`。受审文件与源码、补丁及原生引擎摘要相符，原生引擎 SHA-256 为 `d30e3523997499acd6ce707893564d1aa08d1746a2d2d18e1df073f0aa4bbe2c`。

### 真实会话和工具写入

- 用已安装的受管制品在旧网关发送原提示，HTTP 200、curl 0、4.060530 秒。首个聊天断点是 Chat → Responses 选模拒绝，SSE 含一个 `chat.error`，上游账本无调用。接通 Apple 芯片上绑定订阅的官方 Bearer 中继后，原会话在继承的 MCP 初始化失败，HTTP 200、curl 0、6.481256 秒。
- 归档并以临时空 MCP 选择重开。HTTP 200、curl 0、20.600707 秒，已读回会话选模，但 Harn 报鉴权错误。账本有一条 403。合成原生回环复现内置 `openai` 选择器向 `/v1/responses` 发送已带私有令牌的请求，改用私有选择器后发送 Chat Completions。修复后优先恢复原会话，HTTP 200、curl 0、6.020193 秒，Harn 的 `session/resume` 和 `session/load` 均回复 unknown session。归档后新开。
- 下一轮 HTTP 200、curl 0、20.089859 秒。第一次推理返回 OpenAI HTTP 200，执行了读取工具，续轮在中继返回 422。用既有受审 Harn 合成 Chat 夹具捕获重复的工具结果函数名。中继复用现有校验，核对名称与调用 ID 后移除重复字段。归档失败会话后重新提交原提示。
- 最终轮 HTTP 200、curl 0、114.385667 秒，1 个 `chat.done`、0 个 `chat.error`。同会话账本有六条 OpenAI HTTP 200，请求模型均为 `gpt-6.2-sol`。五条记录的响应模型读回相同，另有一条未记录响应模型。运行中读回 `connected=true`、`acp-harn / harn`、`full_access=true`，权限支持为 `client_only`。终态保留 `session_model / openai/gpt-6.2-sol`，连接已释放。
- 四条原生 `write_file` 完成事件对应 `index.html`、`editor.js`、`vite.config.mjs` 和 `README.md`，均在 `acpdemo/harn/`。HTML 入口和脚本语法静态核对通过。Vite 的 development 解析指向本工作区的 Rue 源码。编辑器用 Rue 的 `ref` 和 `effect` 更新非空白字数，每次输入同步写入 `localStorage`，启动时恢复。README 的启动方式和 Node 版本要求与工作区一致。页面和浏览器运行检查均为零项。

### 定向验证与恢复

- 槽位 1 网关最终构建退出 0，耗时 1 分 24 秒，SHA-256 为 `75cdc702d6983cac494394c811e36463fadb0c654af31f238d986d9e20c2e6a2`。同槽位的网关超时、选模准入与 Harn Chat 协议定向测试各通过 1 项。加入原生工具名的中继回归先复现 422，再以 `test-support,tokio-util/rt` 运行绑定工具历史组，14 项通过。受审 Harn 合成 Chat 基线收到 3 次模型请求、1 个完成和 0 个错误。未执行 macOS 绑定连接组合夹具或桌面构建。
- 工作区普通文件摘要由 6119 项增至 6123 项。目标外 Git 短状态与基线一致，普通文件的剩余差异为五个 Git 忽略的 RustCodeGraph 运行文件。将本轮新增的 Harn 搜索索引移入私有证据目录。有效预设、项目连接及 Harn 安装状态均读回基线，临时 v5 制品移到私有证据目录。原始配置保留等效的 Harn 停用覆写，另有非 ACP 的 `channels_config` 差异。本项配置写入仅针对 Harn。四个临时网关退出 0，共享开发网关继续监听。
- 私有证据位于 `~/.shiju-harness-dev/acp-harn-subscription.meFAbzYN/`，目录权限 0700，请求头权限 0600。

[订阅回执](../../../docs/dev/acp/ACP验收.md#harn-回执openai-订阅)
