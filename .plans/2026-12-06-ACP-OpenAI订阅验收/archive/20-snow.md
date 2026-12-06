# 任务 20 Snow CLI 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 20。任务 19 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/20-snow.md`。本项使用 `ACP_AGENT=acp-snow`、后端 `snow` 和目标 `acpdemo/snow/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/snow/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `snow` 受管安装、`acp-snow` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/snow/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 网关、安装与会话

- 第 19 项已归档。复用监听 42617 的开发网关 PID 31242，实际 CLI 为当前检出的 `target/rust-slot-1/debug/shiju`，SHA-256 为 `d5e8d64b7aadb918eb652e04f5923d736073f0fba8b39e68ad185dfd345a9f4f`。未启动新网关，未运行 Cargo。本次使用 Rue.js 原工作区，`acpdemo/snow/` 起初不存在。
- 连接、供应商和模型查询均 HTTP 200、curl 0。项目已选择可推理的 `openai / chatgpt-token-sharing`。OpenAI 供应商目录含 `gpt-6.2-sol`，默认 `/v1/models` 未列出。连接选择全程维持基线。
- 受管安装由 false 变为 true，安装调用 HTTP 200、curl 0、1.730553 秒。核对 `snow-ai@0.9.14`、`snow-0.9.14-model-source-v4`、`node_modules/.bin/snow --acp` 及入口 SHA-256 `b3fb29de76fe1e89ab229b0954bca728589948940e2f203d0ca7ab56ea8702dd`，与合同一致。版本命令退出 0。受管 v4 独立诊断 HTTP 200、curl 0、0.754926 秒，结果为 `connected`。`acp-snow` 临时启用的 HTTP 为 200，预设读回为启用。
- 按原提示新建会话。聊天请求 HTTP 200、curl 0、269.295004 秒；SSE 有 96 个 `chat.tool`、1 个 `chat.done`、0 个 `chat.error`。执行中及结束后的 session summary 与 acp-options 均 HTTP 200、curl 0，绑定 `acp-snow / snow`、`full_access=true`，选模读回为 `session_model / openai/gpt-6.2-sol`。执行时 connected 为 true，结束后为 false。访问能力为 `client_only`。
- 同会话的 Snow 中继记录 23 条，均为成功，供应商为 `openai`，请求和响应模型均为 `gpt-6.2-sol`。安装、选模、推理和工具写入均通过，无需修复网关或重放请求。

## 产物、页面检查与恢复

- `filesystem-create` 工具完成，实际新增 `index.html`、`main.tsx`、`vite.config.mjs` 和 `README.md`。静态检查确认页面入口、仓库内 Rue 源码别名、纯文本输入、实时 Unicode 字素统计、`localStorage` 保存恢复和运行说明。Vite 配置的 Node 语法检查退出 0。
- Snow 工具在 Chrome 打开页面。首次填充超时，改用派发输入事件。复验脚本在到达存储异常断言前已完成 5 字混合文本计数、刷新恢复和清空后刷新检查。异常提示在后续页面快照中显示，验证到存储失败时仍可编辑和计数。另有一次诊断因页面导航中断。Snow 报告 Vite 生产构建通过；本会话独立复核限于静态检查。Snow 已关闭浏览器标签页和 Vite 监听，并清理临时构建产物。
- Rue.js 普通文件摘要 6,074 → 6,079 项。目标目录外 Git 状态一致，普通文件差异为 5 个受 Git 忽略的 RustCodeGraph 运行文件。
- 预设停用返回 HTTP 200、curl 0，`acp-snow` 有效值与基线一致，其他预设和订阅连接读回均一致。配置接口保护内置预设，原先缺省状态恢复为显式停用。受管 v4 安装保留，共享网关仍监听 42617。
- 原始证据位于开发数据目录的 `acp-snow-subscription.CkWUJNyG` 私有目录，权限 0700，请求头文件权限 0600。 [订阅回执](../../../docs/dev/acp/ACP验收.md#snow-cli-回执openai-订阅)
