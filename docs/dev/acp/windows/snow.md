# Snow 0.9.14 Windows 候选回执

| Windows 原生架构 | 固定候选 | 网关状态 |
| --- | --- | --- |
| x64 | Snow npm 0.9.14、Node.js ≥22 x64、ripgrep 1.18.0 x64 | 托管安装、启动及两种模型来源保持关闭 |
| ARM64 | Snow npm 0.9.14、Node.js ≥22 ARM64、ripgrep 1.18.0 ARM64 | 托管安装、启动及两种模型来源保持关闭 |

Snow 的 0.9.14 GitHub 发布指向 `a9eba5f`，固定 npm 发布入口是 `bundle/cli.mjs`，启动参数是 `--acp`。两架构使用同一 npm 归档。归档内的 Snow 原生扩展仅有 Linux x64，Windows 可选扩展及搜索之外的能力仍待核对。两个固定 ripgrep 归档分别含 PE Machine `0x8664` 与 `0xaa64`。本轮从官方 npm 只读下载，核对 SHA-512 integrity，记录归档和选定成员 SHA-256。Snow 和 ripgrep 的包元数据均声明 MIT，Snow 的 npm 元数据包含签名和 provenance 链接，签名链与可选依赖仍待验。原包的 postinstall 会访问网络并尝试动态安装 sharp，生产安装应跳过生命周期脚本。 [Snow 发布](https://github.com/MayDay-wpf/snow-cli/releases/tag/v0.9.14) · [固定 Snow 包](https://registry.npmjs.org/snow-ai/0.9.14) · [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/snow.json)

## 同版本静态对照

- 原包 `session/new` 和 `session/load` 都保存 `mcpServers`。原版 `handlePrompt` 从 Snow 自己的缓存取目录，未消费 `session.mcpServers`，因此即使请求携带私有 stdio 服务，Chat 请求仍会遗漏挂载定义。现有 Darwin 补丁已接入 per-prompt stdio 发现、关闭及续轮。本候选基于同一输入，在 Windows 受管 ACP 分支保留官方目录，跳过 Snow 全局和项目的外部 MCP 缓存。挂载工具使用 `服务名-工具名`，重复名称或与官方工具冲突于模型调用前失败。
- 受管补丁要求明确的绝对 `SNOW_CONFIG_DIR`，并拒绝与启动目录不同的 `session/new` cwd。Rust 模型驱动已通过请求私有配置写入 Chat 模型和回环地址，Windows 技能驱动核验固定命令及参数并拒绝保留环境变量的大小写别名。原版支持从磁盘加载某些交互会话，但 ACP `session/new` 只将历史保留在内存，原版 `load` 也可对找不到的记录返回空成功。候选明确关闭 `loadSession` 广告和处理入口，以同一活动会话继续对话。持久恢复与重启后同 ID 续聊待实现或由网关准确拒绝。
- 候选使用 ACP 单次批准和拒绝，原生工具重试和嵌套调用重新请求批准。批准、拒绝以及失败结果沿用模型原调用 ID。取消后回滚未完成的模型历史并关闭本轮挂载客户端。脱敏回执只记录类别和摘要，原始模型请求、路径与权限数据由私有探针保存。 [Windows 补丁](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/snow.patch) · [macOS 历史基线](../mcp-acceptance/snow.md) · [Darwin 技能与工具对照](../skill-coexistence/snow.md)

## 任务 53 共享接线

1. **首个静态断点**。当前生产 `managed_runtime/windows.rs` 对 Pending 拒绝安装且不发现命令。`Reviewed` 要求 standalone ZIP、EXE 入口及 PE 验证，`GlmCompat` 仅支持 GLM。`install.py` 在 Windows 路径仅按 ZIP 提取固定成员。Snow 的入口是 npm 包内 JS，探针在核对安装、发现及两种模型来源的拒绝后返回 `snow_reviewed_windows_npm_runtime_unavailable`。
2. **安装和发现**。给 Windows 共享路径添加受审 Node/npm 布局。固定各架构 Node 构建、npm 完整依赖图及安装内容，跳过脚本，核对私有目录 DACL、重解析点、所有运行文件和补丁前后摘要，原子发布后从实际网关启动。以原生 Node 绝对路径和受管脚本绝对路径连同完整 argv 校验启动身份，防止借用 PATH 中的 `snow.cmd`、`npx`、未审 Node 注入参数或用户 npm 树。统一固定补丁 LF 字节或统一归一化，否则 Windows CRLF 检出会导致摘要不一致。验证冷装、取消、重试、重启发现、已装幂等、篡改和非交互 MSI PATH。
3. **目录与会话能力**。当前 `skill_mounts/mod.rs` 拒绝 Windows 选中技能挂载。固定安装接通后，仅为经验证的 Snow 原生目标开启门控。启动入口须使用宿主建立的私有 `SNOW_CONFIG_DIR`，按 `cli_local` 登录生命周期与请求级 `session_model` 区分路径。复测未知 ID 和重启后的 `session/load`、`resume` 拒绝。启用持久恢复前，需要按会话和调用 ID 有序保存完整 ACP 历史，并在恢复时使用当前批准的挂载选集。
4. **模型与 MCP 探针**。任务 6 的通用深度探针现有模型和服务观测按 SSE 设计。复用网关的授权与服务名单，为 Snow 测试 Chat Completions 的 `tool_call_id` 与本机 stdio 挂载。先对照原包在有、无挂载时的目录，再在受管入口覆盖挂载、撤除、允许一次、拒绝、同名冲突和取消。在同一活动会话内验证官方 `skill-execute`、`filesystem-read` 和 MCP 回执均按原调用 ID 返回，确认未批准工具零调用且无残留子进程。选中技能不能先于激活展开正文，项目与全局重名技能以当前官方优先级为准。原生 stdio 只有在证明 Windows Job Object 覆盖子进程和配置选集后启用。无法取证时保持关闭。真实模型与回环模型分开计数。

## 回归入口

在两种架构的原生 Windows 标准用户环境分别运行。可把 `SHIJU_ACP_WINDOWS_SNOW_ARCHIVES` 指向合约候选归档所在的绝对路径，补充本地归档及 PE 校验。

```powershell
py -3 scripts/verify_acp_windows.py --agent snow --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_snow_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_snow_
```

本轮完成静态制品核对、候选补丁、网关门禁探针及测试编写。两个架构的 Cargo、单元测试、打包、原生网关及真实服务验证均未运行。退出码、有效用例数、终态及子进程回收均待统一回归。
