# 原生补充组的交互证据与缺口

基线为 ShiJu `fda82abb7f`。按 `crates/libs/app-catalog/src/{catalog,acp_projection}.rs` 区分公共 ID、可执行文件和 ACP 注册键。下文源码路径相对 `crates/libs/`，驱动目录为 `llm-runtime/src/acp/model_source/drivers/`，终端目录为 `app-launch/src/workbench_pty/activity/`。安装记录相对仓库根目录。

以下尺寸均为列×行。终端目录的 `*_tests.rs` 使用 cat 回显构造帧或直接喂入字节。尺寸和状态序列仅描述夹具。版本依据分别来自既有包审阅注释与 macOS 安装记录。本次未启动产品、运行测试或采集账号会话。任务 22、23 补样时只留版本、模式、尺寸、控制序列和脱敏布局，分别记录两轮及中断，进程退出单独判定。

## omp

- **入口依据**　`app-lifecycle/src/native_cli/existing_native.rs` 将 `omp` 交给 `native_kimi_omp.rs` 的官方二进制安装配方。原生交互使用 `omp`。驱动 `omp.rs` 限定 `omp acp`，另走协议轮次。
- **版本与平台**　`docs/shiju/agent-apps/macos/omp.md` 记录 macOS 27.0 arm64 的 18.8.9、18.17.0 和非交互 `--print`。终端目录 `omp_openclaw.rs` 的包审阅针对 `@oh-my-pi/pi-coding-agent` 18.22.0，引用上游 `src/modes/settings.ts`。不能外推到上述旧版。
- **工作信号**　无 herdr 插件时，18.22.0 默认启用 programStatus 与 titleState。先看根记录 `OSC 7501;state=working:app=omp ST`，再看标题 `π <转动符>`。按 `omp_openclaw_tests.rs`，80×24 当前底部依次是 `⎋ Working…`、计时与模型栏、输入边框。36×20 可见 `Esc Working...`。
- **交互与结束**　根记录可从 working 转 blocked（kind=question），答后 working，再 done。标题对应 `π !`、转动符、`π >`。屏幕兜底看当前 Approve/Deny 选框和操作提示，或折叠的 `Ask hidden` 与展开、取消键。回到静态模型栏和输入边框才有空闲依据。第二轮中断可回 idle，clear 撤销上报。对照 herdr `e8d7d970:src/integration/assets/omp/herdr-agent-state.ts`，agent_start 开始，tool_approval_requested/resolved 和 ask 工具起止切换阻塞，agent_end 遇自动重试会暂缓空闲。插件事件不能假定由本地 PTY 发出。
- **反例**　带子代理 id 的记录、其他 app 的状态、静态 π、正文中的旧审批和清屏重绘都不能单独判定当前轮次。
- **结论**　有证据的交互模式。任务 22 补同版无插件实录，分别保留默认上报、关闭标题与上报后的重绘、审批恢复和重试结束。

## openclaw

- **入口依据**　`app-lifecycle/src/npm.rs` 安装 `openclaw@latest`。交互入口为 `openclaw tui`，裸 `openclaw` 仅在配置使其进入 runTui 时适用。驱动 `openclaw.rs` 使用 `openclaw acp`。
- **版本与平台**　`docs/shiju/agent-apps/macos/openclaw.md` 记录 macOS 27.0 arm64 的 2026.10.10 与 2026.11.1。终端目录 `omp_openclaw.rs` 对照这两个版本的 `src/tui/tui.ts` 和 `packages/terminal-core/src/osc-progress.ts`。
- **工作信号**　`omp_openclaw_tests.rs` 的 80×24 帧从 TUI 标头到正文、状态栏、页脚和输入框。就绪后看状态栏的转动符、running 或 streaming、耗时及连接态。38×24 时状态栏和页脚可折行。区分网关 connected 和本地 local ready。
- **交互与结束**　当前 plugin approval 选择框优先于背后的 running，允许后可恢复 streaming。问答收起后底栏仍有 `Question pending` 和 `/question`，仍需处理。回答后看收尾及 `connected | idle` 和输入框。第二轮取消可回 idle，断连丢失依据。
- **反例**　`connecting | idle` 尚未就绪。静态连接图标、历史引用的 busy 行、已解决的审批文本、网关服务日志和 health/probe 的 OSC 9;4 都不能证明当前交互轮次在执行。
- **结论**　有证据的交互模式。任务 22 补裸入口实际分流、网关与本地模式的独立实录，保留窄屏折行、折叠问答和断连前后帧。

## mcode

- **入口依据**　MiniMax Code 使用 `mcode`。`app-lifecycle/src/npm.rs` 对应 `@minimax-ai/code` 的 cli.js，另有 `native_grok_mcode.rs` 安装配方。仅原生，不计入 ACP。
- **版本与平台**　独立样本 `docs/shiju/agent-apps/macos/mcode.md` 与同目录 `mcode-registry.json`，macOS 27.0 arm64，npm 0.7.4 → 0.7.6。可复核的是版本输出与安装实例，交互屏幕尺寸及结构未知。
- **工作信号**　[官方 npm 0.7.6 发布包](https://registry.npmjs.org/@minimax-ai/code/-/code-0.7.6.tgz) 的 `chunks/launcher-YPJKYUCJ.js` 中，映射表 `ay` 和报告器 `bh` 在活动 TTY 且 `tui.programStatus` 未禁用时发送 `ESC ] 7501 ; state=working:app=mcode ESC \`。只接受该版本的完整报告，关闭上报或尚未收到报告时不从标题、进度条或屏幕推断。
- **交互与结束**　`perm/plan`、`ask`、`auth` 分别发出带 permission、question、auth 的 blocked。继续执行恢复 working，ready/cancel 发出 idle。done/error 沿用公共 OSC 结束映射 Idle，仅表示工作终止，不能区分成功失败或证明输入框可用。停用报告器也可能发送 idle。
- **回放**　`native_only_tests.rs` 按上游编码重建分包，第一轮就绪、工作、审批、继续、问答、继续、结束，第二轮窄屏工作、审批、取消，另含认证和错误。80×24 与 36×20 为模拟尺寸。MiMo、BEL 结尾的模拟标签、历史正文和其他应用均为反例。尚未实机采集或运行测试。

## dsh

- **入口依据**　DeepSeek Harness 使用 `dsh`。`app-lifecycle/src/npm.rs` 对应 `@deepseek-ai/dsh@latest --engine-strict`，入口 lib/bin.js。仅原生，不计入 ShiJu 内置 ACP。
- **版本与平台**　独立样本 `docs/shiju/agent-apps/macos/dsh.md` 与同目录 `dsh-registry.json`，macOS 27.0 arm64，0.2.1-rc.5 → 0.2.2-rc.1。已有版本探测与实例发现，交互屏幕尺寸及结构未知。
- **入口边界**　[固定版本启动参数](https://github.com/deepseek-ai/deepseek-harness/blob/dsh-v0.2.2-rc.1/apps/cli/src/args.ts) 中 `parseDshArgs` 要求配置名。裸 `dsh` 报缺少 profile，首个位置参数可指定配置。[内置配置清单](https://github.com/deepseek-ai/deepseek-harness/blob/dsh-v0.2.2-rc.1/apps/cli/README.md) 仅含 web、headless、sdk、sdk-minimal、acp。headless 单次输出后退出，其他模式服务于网页或协议客户端。
- **结论**　[上游终端快照记录](https://github.com/deepseek-ai/deepseek-harness/blob/dsh-v0.2.2-rc.1/.agents/notes/archived/testing/2026-07-18-tui-terminal-state-snapshots.md) 说明产品级 TUI 组合和 PTY 套件已移除。该版本无内置交互式终端，不支持从 PTY 判定工作、等待或恢复输入。自定义配置无统一信号，保持 None。启动错误、服务日志、多行历史与模拟 OSC 均为负例，未运行实机或测试。
