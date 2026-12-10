# ACP 原生 CLI 产品索引

内置 ACP 规范键通过 `app_catalog::acp_projection::native_cli_app_id` 解析为原生产品。网关可以从 `catalog_with_acp()` 按稳定应用 ID 读取产品目录条目。别名由 ACP 注册表解析，由调用方确认是内置来源后再把规范键交给目录。

普通应用目录含 14 项，其中 11 项同时对应内置 ACP。另有 32 项仅由 ACP 投影提供。MiniMax Code（`mcode`）、DeepSeek Harness（`dsh`）和 Claude Desktop（`claude-desktop`）是普通目录对照。新增 ACP 身份的通用操作资格均为不支持。产品配方负责确认发行、命令和生命周期能力。ShiJu CLI 的 `shiju` 是宿主产品入口，`employee-acp` 是 ACP 规范键。

| ACP 规范键 | 应用 ID | 原生产品 | 配方任务与验收文件 |
| --- | --- | --- | --- |
| `aionrs` | `aionrs` | aionrs | [任务 10][task-10] |
| `amp-acp` | `amp` | Amp | [任务 8][task-8] |
| `antigravity` | `agy` | Antigravity | [任务 13][task-13] |
| `auggie` | `auggie` | Auggie CLI | [任务 9][task-9] |
| `autohand` | `autohand` | Autohand Code | [任务 9][task-9] |
| `claude` | `claude` | Claude | [任务 2][task-2] |
| `codebuddy` | `codebuddy` | CodeBuddy | [任务 6][task-6] |
| `codex` | `codex` | Codex | [任务 2][task-2] |
| `copilot` | `copilot` | GitHub Copilot | [任务 5][task-5] |
| `cortex-code` | `cortex-code` | Cortex Code | [任务 8][task-8] |
| `corust-agent` | `corust-agent` | Corust Agent | [任务 10][task-10] |
| `cursor` | `cursor` | Cursor | [任务 5][task-5] |
| `deepagents` | `deepagents` | DeepAgents | [任务 10][task-10] |
| `dimcode` | `dimcode` | DimCode | [任务 9][task-9] |
| `dirac` | `dirac` | Dirac | [任务 10][task-10] |
| `droid` | `droid` | Factory droid | [任务 5][task-5] |
| `employee-acp` | `shiju` | ShiJu CLI | [任务 12][task-12] |
| `gemini` | `gemini` | Gemini | [任务 2][task-2] |
| `glm-acp-agent` | `glm-agent` | GLM Agent | [任务 10][task-10] |
| `goose` | `goose` | Goose | [任务 7][task-7] |
| `grok` | `grokbuild` | Grok Build | [任务 2][task-2] |
| `harn` | `harn` | Harn | [任务 11][task-11] |
| `hermes` | `hermes` | Hermes | [任务 13][task-13] |
| `iflow` | `iflow` | iFlow | [任务 6][task-6] |
| `junie` | `junie` | Junie | [任务 7][task-7] |
| `kilocode` | `kilocode` | Kilocode | [任务 8][task-8] |
| `kimi` | `kimi` | Kimi Code | [任务 2][task-2] |
| `kiro` | `kiro` | Kiro | [任务 5][task-5] |
| `mimo-code` | `mimo-code` | MiMo Code | [任务 8][task-8] |
| `nova` | `nova` | Nova | [任务 11][task-11] |
| `omp` | `omp` | Oh My Pi | [任务 13][task-13] |
| `openclaw` | `openclaw` | OpenClaw | [任务 2][task-2] |
| `opencode` | `opencode` | OpenCode | [任务 2][task-2] |
| `pi` | `pi` | Pi | [任务 2][task-2] |
| `poolside` | `poolside` | Poolside | [任务 7][task-7] |
| `qoder` | `qoder` | Qoder CLI | [任务 6][task-6] |
| `qwen` | `qwen` | Qwen Code | [任务 6][task-6] |
| `sigit` | `sigit` | siGit Code | [任务 9][task-9] |
| `snow` | `snow` | Snow CLI | [任务 9][task-9] |
| `stakpak` | `stakpak` | Stakpak | [任务 7][task-7] |
| `trae` | `trae` | TRAE CLI | [任务 6][task-6] |
| `vibe` | `vibe` | Mistral Vibe | [任务 8][task-8] |
| `vtcode` | `vtcode` | VT Code | [任务 7][task-7] |

各链接指向对应任务计划交付的产品验收文件。[任务 14][task-14] 汇总 Windows 执行宿主验证。

应用锁和网关路径使用序列化应用 ID。POSIX 发现以应用身份、宿主和入口路径标识安装实例。Grok Build 沿用现有 `grok` 实例命名空间，已保存的安装 ID 可继续解析。

[task-2]: acp-native-cli/existing-apps.md
[task-5]: acp-native-cli/copilot_cursor.md
[task-6]: acp-native-cli/agents_editor.md
[task-7]: acp-native-cli/agents_binary.md
[task-8]: acp-native-cli/agents_vendor.md
[task-9]: acp-native-cli/agents_commands.md
[task-10]: acp-native-cli/agents_adapters.md
[task-11]: acp-native-cli/agents_experimental.md
[task-12]: acp-native-cli/employee.md
[task-13]: acp-native-cli/existing-native.md
[task-14]: acp-native-cli/windows.md
