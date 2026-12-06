# 任务 9 Cursor CLI 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 9。任务 8 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/9-cursor.md`。本项使用 `ACP_AGENT=acp-cursor`、后端 `cursor` 和目标 `acpdemo/cursor/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/cursor/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `cursor` 受管安装、`acp-cursor` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/cursor/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 受管安装与选模

- 2026-12-06 从原始 Rue.js 工作区 开始，`acpdemo/cursor/` 起初不存在。开发网关为 `127.0.0.1:42617`，起始 PID 51321，最终 PID 58890，最终二进制 SHA-256 为 `2ac2d9973efb93ef116888f349752c63d4db6a8d1ff195a13b1d2f0dd8c59fd8`。
- 安装列表起初报告 Cursor 可用，模型来源仍拒绝 `session_model`。受管安装接口 HTTP 200、curl 退出 0、20.185 秒，补齐 `2026.11.11-b912975` v6。入口版本检查退出 0，351 个运行时文件与合同匹配。安装后模型来源读回支持 Darwin arm64 的 `session_model`。
- 现有项目连接已选中 `openai / chatgpt-token-sharing` 且可推理，供应商目录公布活跃的 `gpt-6.2-sol`。兼容接口 `/v1/models` 返回网关默认模型。实际会话读回 `acp-cursor / cursor`、`full_access=true`、`session_model / openai/gpt-6.2-sol`。

## 流式请求与修复

| 回合 | HTTP | curl 退出码 | 秒 | 终态与工具 |
| --- | --- | --- | --- | --- |
| 新会话原提示 | 200 | 0 | 9.686 | 1 错误，0 正常终态，0 写入 |
| 原会话诊断 | 200 | 0 | 11.710 | 1 错误。确认转换拒绝 `response.metadata` |
| 加密推理诊断 | 200 | 0 | 20.484 | 续轮已到达订阅端，后续转换拒绝加密推理项 |
| 修复后重放原提示 | 200 | 0 | 84.444 | 实际创建编辑器并通过构建，额外浏览器检查后收到 1 错误 |
| 同一会话补齐 README | 200 | 0 | 29.708 | 工具写入 README，1 正常终态，0 错误 |
| 同一会话补齐图标 | 200 | 0 | 28.777 | shell 更新 `index.html`，1 正常终态，0 错误 |

- 预设恢复后重启开发网关使用修复版。诊断期间原会话及替代会话均复现失败，替代会话完成编辑器与后续核对。首次图标续轮没有实际写入，明确使用 shell 读取及更新项目文件后完成。每一回合的原始 SSE、HTTP、退出码和会话标识留在私有证据目录。
- 网关校验元数据及流终态，在绑定会话内匹配完整的原可见请求前缀，重放已验证的原始 Responses 输出。工具 ID 保持一致，加密推理项只保存在网关内存。Chat 转换给每次完成发放独立 ID。最终图标回合账本有两条 HTTP 200 成功记录，请求和响应模型均为 `gpt-6.2-sol`。 [OpenAI 无存储推理回放说明](https://developers.openai.com/api/docs/guides/reasoning)
- 槽位 1 串行运行 `cargo test -p model-protocol --lib acp_bound_chat_responses_tool_roundtrip`，实际通过 4 项，随后通过 `cargo build -p vw-cli --bin shiju`。独立原生 Cursor shell 和技能读取夹具均通过。开发桌面未构建。

## 产物检查及环境恢复

- 静态确认 `index.html`、`main.tsx`、`style.css`、`vite.config.mjs`、`README.md` 和 `.gitignore`。页面使用本仓库 `@rue-js/rue`，文本输入刷新前后均由同源的 `localStorage` 处理。
- Chrome 实测输入 `ABC` 为 3 字、输入中文、空格、拉丁字母与 emoji 为 4 字，刷新后恢复正文和计数，清空后刷新为 0。补图标后脚本、控制台和 HTTP 资源错误均为 0。Vite 生产构建和配置语法检查通过。该测试的 Chrome、Vite 已关闭，生成目录已移到私有证据。
- 最终图标回合只有 `acpdemo/cursor/index.html` 变化，目录外 Git 状态和普通文件摘要一致。全程对比另有 RustCodeGraph 运行文件以及并行 Auggie、OpenClaw 产物变化。
- Cursor 预设停用，项目连接选择、受管安装列表和模型来源读回与基线一致。全量预设对比只差并行任务的 Auggie 启停。诊断 v7 已移回证据目录，保留受管 v6。原始证据保存在开发数据目录下的 `acp-cursor-subscription.i777G1r7`（0700），请求头为 0600。

- ShiJu 修复与回执提交：`328d2c365`。
