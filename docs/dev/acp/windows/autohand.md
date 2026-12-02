# AutoHand 0.9.11 Windows 回执

任务 28 已接线双架构原生安装和 `cli_local`。受管 `session_model`、宿主选集和会话级 MCP 审批实施仍依赖任务 53 的共享接线。原生运行验证待统一回归。两个架构采用官方 v0.9.11（`46a28b16`）发布 ZIP，自带 Bun 编译的 CLI。归档与内含入口均已静态核对 SHA-256，入口 PE machine 分别为 `0x8664` 与 `0xaa64`。发布页显示源码提交有 GitHub 验证签名，PE Authenticode 信任链待核。固定版 npm 包声明 Apache-2.0，归档包含许可证。 [官方发布](https://github.com/autohandai/code-cli/releases/tag/v0.9.11) · [发布资产与摘要](https://github.com/autohandai/code-cli/releases/expanded_assets/v0.9.11) · [本仓合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/autohand.json)

| 架构 | ZIP SHA-256 | `autohand.exe` SHA-256 |
| --- | --- | --- |
| x64 | `58a9194f40e6a676427001572128062e712332766d1189acdb5fbbbf59ca2a5d` | `0e6fc52fb49ec9086840dcaba13b844f4f8e071270774ffab8606edfb01f6d47` |
| ARM64 | `aac7573682e77954cb7bd86498c1a33d48fa50f8e29bed8a9b8838f485d59b3c` | `8a764f6db97333eca5810d375ea5dcac10f8cedbb84d81a9de129e25540b25f1` |

两个 ZIP 各含 `autohand.exe` 和 `ahtraces.exe`。生产安装器仅解出校验通过的 `autohand.exe`，私有目录发布后继续校验摘要和 PE，网关使用绝对路径和精确的 `--acp`。发布 `cli_local` 前要求已发现并验证该入口。原版 `--acp` 使用供应商配置，`session_model` 保持拒绝。 [原版 ACP 入口](https://docs.autohand.ai/integrations/acp-mode)

npm 对照固定为 `autohand-cli@0.9.11`、Node.js ≥22、`dist/index.js`。归档 SHA-256 为 `791adb3ffc9d26db164fd2f956aee2ff670dcbc2dc56ee1dc52bf240383196ff`，SHA-512 与 registry 和仓库依赖锁一致。npm 包入口 SHA-256 为 `339bdb0c8f4f8b7f9076108434d910b2cd5e14f2593b48c0e5858e04e91950eb`，与 Darwin 对照一致。npm 安装生命周期还包括 PTY、Ink、Zit、ahtraces 与 computer-use 五个步骤。注册默认保留两个跳过额外组件的变量，Windows 托管 ZIP 安装走独立分支，无 npm 生命周期。原生 npm 对照仍需核验两种架构下实际组件落盘和工具可用情况。 [npm 归档](https://registry.npmjs.org/autohand-cli/-/autohand-cli-0.9.11.tgz) · [锁文件](../../../../patches/acp-model-source/autohand/package-lock.json) · [Darwin 共存对照](../skill-coexistence/autohand.md)

## 任务 53 接线与验证缺口

1. **会话模型。** `managed_runtime/windows.rs::verify_launch` 按制品合约拒绝当前 `session_model`。`model_source/profile.rs::AcpLaunchProfile::new_for_agent` 的 Windows 私有启动目录当前只允许 GLM。AutoHand 的 OpenAI Chat 私有配置驱动已经验证回环地址、精确参数组与模型约束。先复用 Windows 宿主 DACL、重解析点校验和进程约束，绑定已校验入口、账号、模型与会话中继，再为明确受审的制品发布 `session_model`。现有补丁 `apply.py` 固定 npm 原始 JS 散列，不能应用到 Bun PE。若沿用 JS 补丁，需接入固定 Node PE、npm 及完整依赖树的受管入口。另一实现路径是在固定源码中移植边界后构建可校验的 Windows 独立 ZIP。两条路径均需补每架构的实际路由、失效、退出、并发和租户隔离。
2. **选集与 MCP。** `skill_mounts/mod.rs::validate` 拒绝 Windows 选集，`request.rs` 将 AutoHand 的受管审批投影限定在 Darwin arm64。 `session-boundary.mjs` 的 POSIX 权限掩码和路径比较不能作为 Windows DACL、大小写及重解析点的证明。最小做法是复用宿主生成的只读快照及受审入口身份，在 Windows 回调建立路径边界，再以宿主单次审批中继强制连接、工具及精确参数匹配。复验项目同名工具、已设名单、批准前零派发、拒绝和撤除后零派发、取消、恢复时更新选集。公共 Windows 验收器已支持 stdio，AutoHand 仍需接入宿主中继投影并补全挂载和审批场景，按原调用 ID 核对原生只读工具与真实 MCP 结果。
3. **默认与直出。** 依 Darwin 历史，发行版默认 Code Mode 通过 `tool_search` 和 `run_tool_script` 搜索及派发。独立测量该路径。直出组以成对参数 `--set features.codeMode=false --set ui.completionReportEnabled=false` 启动，单独核对目录、参数、结果、原调用 ID 和终态。Windows 的原版合约当前精确匹配 `--acp`，如获受审证据需要支持第二个启动形态，在共享校验中仅接受完整的参数组。通过私有原版测试验证项目名单和明确拒绝，继续覆盖 `initialize`、`session/new`、原生模式协商、`load` 或 `resume`、同会话续聊、重启、SSE 重连和 Job/目录清理。 [既有 Code Mode 与直出对照](../mcp-acceptance/autohand.md)

## 待统一回归

复核共享工作区时，Windows 安装器新增了单文件 PE 支持，但本卡仍使用已固定的 ZIP。该新入口同样无法承载现有的 npm JS 补丁。私有启动目录的 AutoHand 准入、受审的 Windows 补丁制品以及宿主审批投影仍缺。现有网关源码已留空 Windows 的 `verified_cli_release` 和 `verified_platform`，待实际请求取证后再补平台回读。

探针经正式网关断言冷装、重装幂等、实际入口清单、PE、摘要、篡改拒绝、`cli_local` 回读和合法形状的 `session_model` 选择被拒。新增原版版本与进程架构核对，并通过网关诊断使用不同的私有目录分别检查默认参数和显式直出参数的握手。再通过正式会话执行默认 `cli_local` 回环，核对模型请求携带原生 Code Mode 目录，通过 `tool_search` 查找 `read_file`，并验证搜索结果按原调用 ID 进入续轮、实际流式回复、唯一终态和来源回读。直出诊断仅覆盖握手。脚本派发、实际读取和下游 MCP 调用仍待补证。

上述断言满足后，深度探针预期退出 1，分类为 `autohand_windows_reviewed_session_model_unavailable`。Windows x64 与 ARM64 原生回环和真实模型有效轮次均为 0。本轮未运行 Cargo、单元测试、打包或原生探针。安装取消与重试、MSI 启动和网关重启后的发现、协议终态与进程回收均待观测。供应商账户验证使用已有授权。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_autohand_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_autohand windows_autohand_
py -3 scripts/verify_acp_windows.py --agent autohand --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```
