# 任务 16 Kiro 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 16。任务 15 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/16-kiro.md`。本项使用 `ACP_AGENT=acp-kiro`、后端 `kiro` 和目标 `acpdemo/kiro/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/kiro/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `kiro` 受管安装、`acp-kiro` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/kiro/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 开发网关与安装

- 第 15 项已归档。共享开发网关 PID 58890 监听回环端口 42617，进程运行自当前 ShiJu 检出，启动时记录的二进制 SHA-256 为 `2ac2d9973efb93ef116888f349752c63d4db6a8d1ff195a13b1d2f0dd8c59fd8`。沿用原 Rue.js 工作区，目标目录起初不存在。普通文件基线 6,054 项。
- 连接、供应商、模型目录、安装、预设和模型来源基线查询均为 HTTP 200、curl 0。项目已选中可推理的 `openai / chatgpt-token-sharing`，供应商目录把 `gpt-6.2-sol` 标为 active，`/v1/models` 默认列表未列出该模型。
- 受管安装从 false 变为 true，安装 HTTP 200、curl 0、28.559660 秒。固定制品安装器校验归档和运行时组件。入口版本命令退出 0，输出 `kiro-cli 3.0.0`，入口 SHA-256 为 `184699ab81f2df5649a89f8036678ff682fbf881689e6273c09afecdfabd29e8`。模型来源读回 Darwin arm64、3.0.0 和 `session_model` 可用。
- 首次尝试从项目配置入口临时启用预设获 HTTP 400，提示预设应从租户全局配置更新。改用 `PATCH /v1/global/config` 后 HTTP 200、curl 0，预设读回 `acp-kiro / kiro` 且已启用。

## 会话和订阅

| 连接 | HTTP | curl 退出码 | 秒 | SSE |
| --- | --- | --- | --- | --- |
| 原始连接 | 200 | 28 | 300.006148 | 到达客户端期限，已写入页面入口，无终态 |
| 原请求续传 | 200 | 0 | 159.743841 | 从事件 187 后接续，1 个 `chat.done`，0 个 `chat.error`，正常停止 |

- 合并 217 个工具事件，按完成事件及磁盘文件核实 5 个交付文件的实际写入。会话始终绑定 `acp-kiro / kiro`，`full_access=true`。执行期间 `connected=true` 且原生访问能力为 partial。终态会话摘要与选项均为 HTTP 200、curl 0，读回 `session_model / openai/gpt-6.2-sol`，断开 ACP 连接。
- 用相同会话的中继来源过滤账本，HTTP 200、curl 0。36 条 OpenAI 请求均为 HTTP 200，32 条成功且请求及响应模型均为 `gpt-6.2-sol`，4 条被账本标为上游请求失败。SSE 最终正常结束。

## 产物和环境恢复

- `acpdemo/kiro/` 中交付 `index.html`、`main.tsx`、`style.css`、`vite.config.mts` 和 `README.md`。静态核对页面入口、运行命令、本地 Rue 源码别名、textarea、非空白字素实时计数和 `localStorage` 原样保存恢复。Vite 配置语法检查退出 0。
- Kiro 运行两次 Vite 构建，均成功。首次 Chrome 检查因状态定位器匹配两个元素退出失败。精确定位后退出 0，覆盖输入 5 个计数字素、刷新恢复、清空后刷新、存储权限受限时的反馈。保留 3 个生产构建文件，移出 SWC 缓存。
- 最终快照 6,062 项，新增均在目标目录。目标外 Git 状态一致，普通文件只出现四个受忽略的 RustCodeGraph 日志和数据库文件变化。
- 预设有效状态恢复停用。原配置没有显式覆盖，恢复后保留停用配置值。项目连接与基线一致，受管安装保留，共享网关继续监听，Kiro 原生进程已退出。本轮未执行 Cargo。原始证据保存在本机私有 `acp-kiro-subscription.V9tTbycF` 目录，目录权限 0700，请求头权限 0600。 [订阅回执](../../../docs/dev/acp/ACP验收.md#kiro-回执openai-订阅)
