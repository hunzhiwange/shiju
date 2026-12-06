# 任务 35 Junie 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 35。任务 34 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `348617f63b` 的 `.plans/2026-11-12-ACP缺失接入/35-Junie-验收.md`。本项使用 `ACP_AGENT=acp-junie`、后端 `junie` 和目标 `acpdemo/junie/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/junie/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `junie` 受管安装、`acp-junie` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/junie/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。


## 2026-12-07 脱敏回执

### 受管安装与订阅选模

- 第 34 项已归档并恢复。使用原 Rue.js 工作区，`acpdemo/junie/` 初始不存在。开发网关监听 `127.0.0.1:42617`，PID 91344，槽位 1 的二进制摘要为 `75cdc702d6983cac494394c811e36463fadb0c654af31f238d986d9e20c2e6a2`。沿用已经有效的项目范围。选中的 OpenAI `chatgpt-token-sharing` 连接可推理。授权的 `gpt-6.2-sol` 见于 `/v1/provider`，同范围 `/v1/models` 未列出。
- 基线中 `acp-junie / junie` 为内置预设、已停用、继承 MCP。通过开发网关安装合同冷安装，HTTP 200、curl 0、15.845965 秒。读回安装状态为 true，同范围 `session_model=supported`。原生版本为 26.11.2（4100.5），应用签名校验退出 0，启动器 SHA-256 `e26a1a389b7ec546d88e7399ebe07624a9d0c91b7bf3c14ff4f228ff979606ae`。临时启用只涉及本预设，读回成功。

### 会话、推理与实际写入

- 首轮 HTTP 200、curl 0、0.708669 秒，SSE 有一个 `chat.error`，首个断点为 Chat → Responses 选模拒绝。为 Apple 芯片上受管 Junie 接通已绑定的官方 OpenAI Bearer 中继。原会话重试 HTTP 200、curl 0、5.056801 秒，Junie 在 MCP 工具绑定阶段失败。把本预设的 MCP 列表临时设为空后再试原会话，HTTP 200、curl 0、2.900304 秒，仍在同一步失败。归档该会话并读回归档状态后重开。
- 替代会话首轮 HTTP 200、curl 0、10.399963 秒。SSE 有 `chat.done`，但正文报告模型错误，账本有两条 422，未写入文件。接通缓冲返回后在该会话重试，HTTP 200、curl 0、11.511075 秒，仍有两条新增 422。受审原生探针确认辅助、主工具和工具回放均使用非流式 Chat，并发现固定 `user`、`seed`、`n` 和文本命令结束符。中继仅接受并移除对应的固定值，再将 Responses 事件聚合为 Chat JSON。
- 最终沿用替代会话原样重放提示，HTTP 200、curl 0、113.487708 秒，SSE 一个 `chat.done`、零个 `chat.error`。最终轮 31 条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。同一会话保留早期两轮的四条 422。运行中读回 `acp-junie / junie`、`full_access=true`、`connected=true` 和 `client_only`。连接释放后保持 `session_model / openai/gpt-6.2-sol` 的绑定。
- 两条完成的原生 `edit` 事件对应 `acpdemo/junie/index.html` 与 `README.md`。HTML 的 import map 指向本仓库浏览器产物，静态确认该产物导出 `ref`、`watchEffect`。模块脚本语法检查通过。编辑器监听输入，按 Unicode 字素对非空白内容计数，输入时保存 `localStorage`，启动时恢复。README 写明本地 HTTP 启动命令和缺失构建产物时的生成命令。页面服务及浏览器行为检查为零项。

### 定向验证与环境恢复

- 槽位入口 `python3 scripts/cargo_slot.py` 复用槽位 1，目标和构建缓存均为 `target/rust-slot-1`。网关最终 `cargo build -p vw-cli --bin shiju` 退出 0，SHA-256 `1b1117cb68c0478e52994503174b76eb8b08e1fef2f7427e4d5e19d377354f62`。选模定向断言和中继缓冲、固定默认值及工具回放定向断言各通过 1 项。未运行 macOS 绑定连接组合夹具或桌面构建。
- Rue.js 摘要从 6122 项变为 6125 项。两个目标文件新增，目标外三份 RustCodeGraph 运行文件变化并新增一个 PID 文件，均为 Git 忽略项。常规 Git 短状态与基线一致。
- 共享开发网关读回 Junie 的有效预设为停用并继承 MCP，项目订阅连接和安装状态均与基线一致。新安装的受管制品移入私有证据目录。原始配置保留等效的显式停用覆写，另有本项未写入的 `channels_config` 差异。三个临时网关都退出 0，端口已关闭，原共享进程仍监听。
- 原始证据保存在 `~/.shiju-harness-dev/acp-junie-subscription.Y3QvLQ4L/`，目录权限 0700，请求头权限 0600。

[订阅回执](../../../docs/dev/acp/ACP验收.md#junie-回执openai-订阅)
