# 任务 15 Kimi Code CLI 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 15。任务 14 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/15-kimi.md`。本项使用 `ACP_AGENT=acp-kimi`、后端 `kimi` 和目标 `acpdemo/kimi/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/kimi/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `kimi` 受管安装、`acp-kimi` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/kimi/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 开发网关与受管安装

- 第 14 项已结束。共享开发网关 PID 58890 监听 `127.0.0.1:42617`，工作目录为本次 ShiJu 检出目录。沿用原 Rue.js 工作区，`acpdemo/kimi/` 起初不存在。基线包含 6,048 个普通文件，排除 `.git`、`node_modules`、`target`。
- 连接、供应商和模型目录三项均为 HTTP 200、curl 0。项目已选中可推理的 `openai / chatgpt-token-sharing`，供应商目录将 `gpt-6.2-sol` 标记为 active。`/v1/models` 的默认列表未列出该模型，运行时选模另由会话和中继账本核对。
- 安装状态报告 `kimi=true`。安装视图显示 npm 固定安装命令，模型来源接口报告 `session_model` 可用、`Darwin arm64` 和 2.5.0。共享网关首次解析到的 npm 入口未通过绑定源的原生制品校验。复验将官方下载的 ARM64 Mach-O 2.5.0 放入私有目录，只给本项临时网关使用。版本命令退出 0，SHA-256 为 `d4dd02d40f18f3a784699fc37ae0c55d676a4704c37a3b91ab96541b0db673a1`。保留既有受管驱动和制品校验。

## 会话与 SSE

| 回合 | HTTP | curl 退出 | 秒 | SSE 结果 |
| --- | --- | --- | --- | --- |
| 共享网关首次启动 | 200 | 0 | 2.354654 | 1 个 `chat.error`，受审原生 2.5.0 制品校验拒绝，零工具写入 |
| 原会话接入固定版制品 | 200 | 28 | 300.002680 | 104 个工具事件，连接超时 |
| 原请求按 ID 和游标续传 | 200 | 28 | 180.005951 | 只有心跳，无新增事件和终态 |
| 原会话诊断 | 200 | 0 | 182.508568 | 复现转换拒绝，停止接口 HTTP 200，最终 1 个取消型 `chat.error` |
| 原会话诊断帧类别 | 200 | 0 | 85.478447 | 再次复现，停止接口 HTTP 200，最终 1 个取消型 `chat.error` |
| 修复后原会话复验 | 200 | 0 | 198.868907 | 1 个 `chat.done`、0 个 `chat.error`，正常停止，1,639 个工具事件 |

- 原会话为 `ses_24b91accd001MxgTp6DhnAbtdi`。终态 `ui/summary` 与 `acp-options` 均为 HTTP 200、curl 0。读回 `acp-kimi / kimi`、`full_access=true` 和 `session_model / openai/gpt-6.2-sol`。接入原生制品后的首轮采到 `connected=true`，最终轮终态为 false。最终中继账本为 12 条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。
- 持续失败出现在原生 Responses 流转发。观察器已认可保活元数据，转发解码器拒绝了无响应对象、无响应 ID、无错误的非 `response.*` 事件。修复沿用观察器识别的 `ping`、`heartbeat` 和 `keepalive`，将符合条件的帧转为 SSE 注释，保留响应关联、错误和终态校验。两轮临时诊断均已从源码移除。

## 文件和页面检查

- 成功完成的写入工具在 `acpdemo/kimi/` 生成 6 个文件，分别为 `.gitignore`、`README.md`、`index.html`、`main.tsx`、`style.css`、`vite.config.mjs`。静态核对了页面与运行说明、textarea 输入、非空白字素即时计数、`localStorage` 保存和初始化恢复。Vite 的示例别名将 `@rue-js/rue` 指向本仓库 `packages/rue/src`。Vite 配置的 `node --check` 退出 0。
- Kimi 的工具成功完成 Vite 生产构建和 jsdom 断言，覆盖输入、组合字素计数、原样保存与重建恢复、清空和存储拒绝提示。开发服务器的第一次探针失败，重试以 HTTP 200 核实页面和 Rue TSX 编译。Chrome 设计检查实际执行且未通过，报告涉及 CTA、展示素材、动效及版式。编辑功能的行为断言在 jsdom 中执行。构建及检查临时产物已清理。
- 最终快照包含 6,054 个普通文件。目标外 Git 状态一致，普通文件变化仅出现于被忽略的 RustCodeGraph 日志和索引数据库及其 SHM/WAL。已停止本项启动的 Rue.js 索引守护进程，清理 PID 文件。

## 定向检查与环境恢复

- `python3 scripts/cargo_slot.py cargo test -p model-protocol --lib responses_stream::tests::native_responses` 命中 8 项，通过 8 项，退出 0。`git diff --check` 通过。
- `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 使用槽位 1。两次诊断编译退出 0。首次修复版构建遇到工作区中并行变更尚缺 `task_board` 模块，模块文件到位后重试退出 0。最终复验网关 PID 87681、端口 54383，二进制 SHA-256 为 `4f843ed90b96d469c9f663263ef21108cd87b42e78bb430e29ccbdfc61170708`。
- 预设读回恢复停用，项目订阅连接与基线相同，安装状态仍为 true。四个临时网关均退出 0，监听端口已释放。共享网关 PID 58890 继续监听原端口。原始证据留在开发数据目录的 `acp-kimi-subscription.GARV6mJg`，目录权限 0700，请求头文件权限 0600。 [订阅回执](../../../docs/dev/acp/ACP验收.md#kimi-code-cli-回执openai-订阅)
