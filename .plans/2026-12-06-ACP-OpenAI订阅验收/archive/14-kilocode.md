# 任务 14 Kilocode 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 14。任务 13 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/14-kilocode.md`。本项使用 `ACP_AGENT=acp-kilocode`、后端 `kilocode` 和目标 `acpdemo/kilocode/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/kilocode/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `kilocode` 受管安装、`acp-kilocode` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/kilocode/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 开发网关与受管安装

- 任务 13 已归档且共享开发网关仍为 PID 58890，监听 `127.0.0.1:42617`。使用公共规则指定的原 Rue.js 工作区，目标目录起初不存在。保留 6,041 个普通文件的基线摘要，排除 `.git`、`node_modules`、`target`。
- 三个模型和连接接口均为 HTTP 200、curl 0。项目已选中可推理的 `openai / chatgpt-token-sharing`，`/v1/provider` 标记 `gpt-6.2-sol` 为 active。`/v1/models` 返回默认目录，实际所选模型另由会话读回核验。
- 受管安装报告 HTTP 200、curl 0、0.107843 秒，安装前后均读回 true。核实实际入口为 `kilocode-7.8.18-model-source-v2/node_modules/.bin/kilocode`，指向受审的 `reviewed/kilocode`。ARM64 Mach-O 摘要 `ffc69891010b026c41d2c04da987d311adc54408b3f83f7d6712243e1c38c88d` 与合同一致。原生版本命令退出 0 并返回 `7.8.18`。`/v1/acp-model-source/kilocode` 也读回 `Darwin arm64`、`7.8.18` 和 `session_model` 可用。

## 同一会话的请求与修复

| 回合 | HTTP | curl 退出 | 秒 | 结果 |
| --- | --- | --- | --- | --- |
| 初次选模 | 200 | 0 | 0.686802 | 1 个 `chat.error`，选模拒绝 Chat → Responses，零推理和工具写入 |
| 接通订阅中继 | 200 | 0 | 6.547805 | 1 个 `chat.error`，中继返回 2 次 422 |
| 转换阶段诊断 | 200 | 0 | 6.405070 | 1 个 `chat.error`，中继返回 2 次 422 |
| 路由入口诊断 | 200 | 0 | 9.514365 | 1 个 `chat.error`，实际主请求和辅助请求的 `reasoning_effort=low` 触发路由拒绝 |
| 修复后在原会话复验 | 200 | 0 | 131.271450 | 1 个 `chat.done`、0 个 `chat.error`，完成工具写入及页面检查 |

- 原会话为 `ses_24b7cbc47001Nl1SP1josXr4T4`。选模修复后读回 `acp-kilocode / kilocode`、`full_access=true` 和 `session_model / openai/gpt-6.2-sol`。
- 网关针对 Apple 芯片受管 Kilo Code 启用已绑定的官方 OpenAI token sharing Chat → Responses 路由，按所选模型的目录校验原生推理强度，并将其映射为 `reasoning.effort`。订阅中继保留现有会话与连接修订的历史边界，续轮携带已校验的工具历史和加密推理项。临时诊断已移除。
- 最终流含 107 个工具事件并正常结束，无需续传。中继账本有 12 条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。另有 1 条无 HTTP 状态的中继取消记录。运行中和终态的 ACP 选项已读回实际订阅模型，`connected` 采样均为 false。ACP 启动日志、工具事件和中继账本记录了实际执行。

## 文件和页面检查

- 完成的 `edit` 工具写入 `acpdemo/kilocode/` 内的 `.gitignore`、`README.md`、`index.html`、`main.tsx` 和 `vite.config.mjs`。Vite 工具构建成功，并在目标目录生成忽略的 `dist/index.html` 与 `dist/assets/index-BHQQr1VH.js`。
- 静态核对了页面入口、textarea、计数与 `localStorage` 代码、README 启动命令和 Vite 别名。实际 `@rue-js/rue` 指向本仓库的 `packages/rue/src`。Vite 配置和构建后模块的 `node --check` 均退出 0。
- Kilo Code 在 jsdom 中执行打包页面，断言输入后实时字素计数、保留空白的保存与重建恢复、清空后恢复为空，以及阻止存储时继续计数并提示。工具输出 PASS。真实浏览器未运行。
- 末次快照 6,048 个普通文件。目录外 Git 状态一致，普通文件差异为 Git 忽略的 RustCodeGraph 日志、索引数据库及其 SHM/WAL。任务启动的 Rue.js 索引守护进程已退出，PID 文件已清理。

## 定向检查与环境恢复

- `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 使用槽位 1 完成最终网关编译，退出 0。复验进程 PID 70271、端口 60201，二进制 SHA-256 为 `abdfeb9a2b061c2fc20c40791bffc315ddcbba66b83a06e130f9ae6d43fed18a`。
- 槽位入口定向运行 `model-transport` 的 `subscription_replays_bound_responses_tool_history`，通过 6 项。定向运行 `llm-runtime` 的 `managed_kilocode_subscription_requires_bound_official_responses`，通过 1 项。两者均退出 0。另一次 `vw-agent` 夹具合同命令在编译阶段中止，槽位入口退出 254，未执行测试。该轮与一次槽位 2 诊断构建短暂重叠，后续编译按槽位 1 串行执行。Kilo Code 夹具通过 JSON 解析，`git diff --check` 通过。
- `acp-kilocode` 预设恢复停用，项目订阅选择与基线一致，受管安装仍可用。四个临时网关端口已关闭，最终复验网关退出 0，三个早期诊断网关超时后结束，退出 -9。原开发网关 PID 58890 仍在原端口监听。
- 原始证据存于开发数据目录下的 `acp-kilocode-subscription.5gr82Yjp`，目录权限 0700，请求头文件权限 0600。 [订阅回执](../../../docs/dev/acp/ACP验收.md#kilocode-回执openai-订阅)
