# 任务 22 Mistral Vibe 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 22。任务 21 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/22-vibe.md`。本项使用 `ACP_AGENT=acp-vibe`、后端 `vibe` 和目标 `acpdemo/vibe/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/vibe/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `vibe` 受管安装、`acp-vibe` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/vibe/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 复验记录

### 网关、安装和选模

- 任务 21 已完成并恢复环境。复用 macOS ARM 共享开发网关 `127.0.0.1:42617`，PID 50495，实际进程由本仓库的 `target/rust-slot-1/debug/shiju` 启动。进程仍映射旧 inode 137855888，沿用其启动记录的 SHA-256 `a80c9df85fe97b54d86b4a8a68397d42f0ec4996371c1449c0e97c115e23cbfa`。同路径磁盘文件已被前批构建替换。本轮没有编译、重启网关或运行 Rust 单测。
- 使用原 Rue.js 工作区，目标目录起初不存在。三个目录和连接请求均为 HTTP 200、curl 0。项目已选中可推理的 `openai / chatgpt-token-sharing`，提供商目录含 `openai-responses` 且列出 `gpt-6.2-sol`。默认 `/v1/models` 未列出该模型。
- 安装读回起初为 false，模型来源为 `session_model: unsupported_cli`。受管安装 HTTP 200、curl 0、9.471811 秒。复查安装为 true 且 `session_model: supported`。入口 `~/.local/share/shiju/acp-runtime/vibe-3.0.4-model-source-v4/bin/vibe-acp` 无额外参数，版本命令退出 0、读回 3.0.4。入口 SHA-256 为 `80547aa0b83be7cd1d63536ff041daf93cae8b43fd7c6ee645ff1da67927b7b1`，合同列出的 8 个补丁文件全部匹配。普通 ACP 诊断 HTTP 200、curl 0、2.292435 秒，结果为 `authentication_required`。会话模型结果另见下文。

### 原提示、续传和实际推理

- 仅临时启用 `acp-vibe`。启用和预设读回 HTTP 200、curl 0。原提示在新 ShiJu ACP 会话发送，HTTP 200，300.001148 秒后 curl 因本地超时退出 28。按原请求 ID 与 `Last-Event-ID: 181` 续传同一个请求，HTTP 200、curl 0、45.248099 秒。两段事件序号 1–235 连续，合计 1 个 `chat.done`、0 个 `chat.error`、78 个工具事件，5 个写入调用完成。没有重发轮次或修改适配器。
- 会话摘要和 ACP 选项均为 HTTP 200、curl 0。摘要绑定 `acp-vibe / vibe`，`full_access=true`。运行中 `connected=true`，完成后仍读回 `session_model / openai/gpt-6.2-sol`。按本会话的 Vibe 中继标识比对用量账本，32 条 OpenAI 请求全部 HTTP 200 成功，请求与响应模型均为 `gpt-6.2-sol`。

### 产物、页面检查和恢复

- 实际写入 `index.html`、`editor.js`、`style.css`、`serve.mjs` 和 `README.md`。静态核对了 import map 对本仓库 Rue 浏览器构建产物的映射、纯文本输入、Unicode 字素计数、`localStorage` 保存恢复和运行说明。Node 对两份脚本语法检查通过，核对本地 Rue 构建产物导出的 `signal` 和 `watchEffect`。
- Vibe 会话内的无头 Chrome 检查通过，覆盖输入、Unicode 计数、字面文本、刷新、清空、存储拒绝与五种视口宽度。另跑的设计检查报告 9 项失败，报告所列问题包括缺少视觉素材、布局与文案规则。编辑器服务由 Vibe 停止，4178 已释放，临时设计产物已清理。
- 排除 `.git`、`node_modules`、`target` 后，Rue.js 普通文件快照 6,082 → 6,088。目标目录外 Git 状态一致，普通文件差异限于 Vibe 查询索引时产生或更新的 5 个受忽略的 RustCodeGraph 运行文件。
- 恢复请求 HTTP 200、curl 0。全量预设和项目订阅连接读回与基线一致。预设的存储形态由缺省变为显式 `enabled=false`，保留受管安装，共享网关继续监听。原始证据仅留本机私有目录 `~/.shiju-harness-dev/acp-vibe-subscription.yPuW4F35/`（0700），请求头文件为 0600。

[订阅回执](../../../docs/dev/acp/ACP验收.md#mistral-vibe-回执openai-订阅)
