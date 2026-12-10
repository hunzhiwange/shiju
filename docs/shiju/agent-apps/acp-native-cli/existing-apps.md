# 已有 npm CLI 的网关生命周期验收

验收宿主为 macOS 27.0（26A428）、Apple Silicon，Node 24.22.3，npm 11.19.1。由正式领域入口预检并执行，使用临时 HOME、npm 配置、安装前缀和 PATH。各用例只运行产品的 `--version`，无需登录、API 密钥或连接中的网关。记录日期为 2026-12-11。

## 发行与版本矩阵

版本对来自 npm 登记的稳定发行。配方用固定 npm registry 和参数化 argv，按所选发行的 `engines` 严格校验 Node 版本。查询与安装使用同一个包。普通应用目录仍使用原有默认渠道，其中 OpenCode 1 的目录包为 `opencode-ai`。

| ACP 键 | 产品及入口 | 固定 npm 包 | 初装 → 升级 | 升级目标的 Node 要求 | 包许可 |
| --- | --- | --- | --- | --- | --- |
| `opencode` | OpenCode · `opencode` | [`@opencode/cli`](https://registry.npmjs.org/@opencode%2fcli/2.5.1) | 2.5.0 → 2.5.1 | 未声明 | MIT |
| `claude` | Claude Code · `claude` | [`@anthropic-ai/claude-code`](https://registry.npmjs.org/@anthropic-ai%2fclaude-code/2.1.341) | 2.1.340 → 2.1.341 | ≥22 | 见包 README |
| `codex` | Codex · `codex` | [`@openai/codex`](https://registry.npmjs.org/@openai%2fcodex/0.175.0) | 0.174.0 → 0.175.0 | ≥16 | Apache-2.0 |
| `gemini` | Gemini CLI · `gemini` | [`@google/gemini-cli`](https://registry.npmjs.org/@google%2fgemini-cli/0.73.0) | 0.72.1 → 0.73.0 | ≥20 | Apache-2.0 |
| `grok` | Grok Build · `grok` | [`@xai-official/grok`](https://registry.npmjs.org/@xai-official%2fgrok/1.0.106) | 1.0.105 → 1.0.106 | ≥20 | Apache-2.0 |
| `openclaw` | OpenClaw · `openclaw` | [`openclaw`](https://registry.npmjs.org/openclaw/2026.12.7) | 2026.12.6 → 2026.12.7 | ≥24.16、<25，或 ≥26.1 | MIT |
| `pi` | Pi · `pi` | [`@earendil-works/pi-coding-agent`](https://registry.npmjs.org/@earendil-works%2fpi-coding-agent/1.9.0) | 1.8.0 → 1.9.0 | ≥22.19 | MIT |
| `kimi` | Kimi Code · `kimi` | [`@moonshot-ai/kimi-code`](https://registry.npmjs.org/@moonshot-ai%2fkimi-code/2.10.0) | 2.9.1 → 2.10.0 | ≥24.15 | MIT |

安装文档见 [OpenCode](https://opencode.ai/docs/)、[Claude Code](https://code.claude.com/docs/en/setup)、[Codex](https://learn.chatgpt.com/docs/codex/cli)、[Gemini CLI](https://geminicli.com/docs/get-started/installation/)、[Grok Build](https://docs.grok.com/build/overview)、[OpenClaw](https://docs.openclaw.ai/install)、[Pi](https://pi.dev/) 和 [Kimi Code](https://moonshotai.github.io/kimi-code/en/guides/getting-started)。

八款产品分别通过两个正式版本的列表查询、空前缀发现、初装、升级后同一受管实例 ID 的版本回读、同版拒绝、无写授权时的只读状态，以及 PATH 优先的外部入口拒绝写入。外部观察使用同一个官方二进制的临时外部链接，产品的真实启动与版本解析仍由正式宿主探针执行。

## 领域接线

- 任务 3 可使用 `app_uninstall::local::{native_cli_status,native_cli_releases,preview,run}`。路由完成宿主读授权后向状态函数传入完整读视图，并按每项操作的网关授权决定是否传入写视图及是否公开动作。执行仍用 `prefix/bin` 的隔离视图并在现有操作锁下重新生成计划。
- `NativeCliVersion` 复用外层应用 ID 与可选实例 ID。OpenCode 旧目标和旧状态结构调用同一实现。目录常规安装、更新、卸载契约仍可使用原动作。
- OpenCode、Claude Code 和 Grok Build 的安装仅允许各自根包的安装脚本，要求确认支持白名单的 npm 11.19.1 或更新版本。其他已接入 npm 配方禁止安装脚本。验证在私有 staging prefix 运行，只有固定 manifest 身份、已注册入口和真实版本都匹配才替换现有安装。
- 受审制品与官方安装器接线从各组 `RECIPES` 注册。归档校验发布文件及可执行成员的 SHA-256，官方原位配方须实现自身的失败恢复。九组入口当前没有经各自任务验收的自动配方。运行中 ShiJu 宿主的正式升级保持独立确认。
- 本次实机证据限 macOS arm64。保留 OpenCode 原有 POSIX 平台范围。Windows 写执行与平台矩阵由任务 14 验收。

## 定向验证

槽位为 `target/rust-slot-1`。编译与中间产物均使用该仓库目录的绝对路径，分别由 `CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 指定。下表每条 Cargo 命令均通过仓库入口 `python3 scripts/cargo_slot.py` 在该槽位内执行。

| 命令 | 退出码 | 有效结果 |
| --- | --- | --- |
| `cargo test -j 1 -p vw-api-app-operations --lib cc_apps_action_contract_roundtrip` | 0 | 4 通过，0 失败 |
| `cargo test -j 1 -p app-versions --lib cc_apps_native_cli_releases` | 0 | 2 通过，0 失败 |
| `cargo test -j 1 -p app-lifecycle --lib cc_apps_npm_install_allowlist` | 0 | 4 通过，0 失败 |
| `cargo test -j 1 -p app-uninstall --lib native_cli` | 0 | 6 通过，0 失败，8 个联网用例单独运行 |
| `cargo test -j 1 -p app-uninstall --lib open_code_cli_discovers_external_installation_and_only_upgrades_owned_instance` | 0 | 1 通过，0 失败 |
| `cargo test -j 1 -p app-uninstall --lib official_native_cli_existing_npm_ -- --ignored` | 0 | 8 通过，0 失败 |
| `cargo test -j 1 -p desktop-settings-apps --lib native_cli_target_preserves_app_and_selected_version` | 0 | 1 通过，0 失败 |

实施前运行 DTO 测试，3 项通过，1 项因 `native_cli_version` 未注册而失败。Cargo 行为测试已经执行，沙箱随后拒绝槽位清理的 `ps` 查询，入口返回 1。后续在允许读取进程状态的环境完成定向回归和槽位清理。

本地拒绝用例覆盖旧版、同版、预发行、URL、额外参数、缺写前缀、符号链接目录、断链、外部实例、错误包身份、发布摘要错误、写后版本不符及激活失败回滚。
