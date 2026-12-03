# 任务 50 · Qwen Code · `qwen` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `qwen` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.26.7。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/qwen.json`。
- 新建本适配器的探针 `scripts/acp_windows/qwen.py` 与脱敏回执 `docs/dev/acp/windows/qwen.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/qwen.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/qwen.rs`。
- 核查或定向修改 `crates/libs/acp-agent-registry/src/managed_runtime/qwen.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/qwen/`。

## 上下文

当前注册命令 `npx`，默认参数 `QWEN_ACP_ARGS`。受管需验证技能根、私有状态和认证锁，并保留 ToolSearch 默认行为。

- 仓库对照 [ qwen.md ](../../docs/dev/acp/mcp-acceptance/qwen.md)。
- 仓库对照 [ qwen.md ](../../docs/dev/acp/skill-coexistence/qwen.md)。
- 仓库对照 [ qwen.py ](../../scripts/acp_skill_coexistence/qwen.py)。

## 测试计划

- 在 `scripts/acp_windows/qwen.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent qwen --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_qwen_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 固定 Windows npm 内容，验证已受信/不受信项目、管理员配置、技能和模型回读。调用完整服务工具名，同时记录默认搜索和明确的直接声明路由，覆盖同名、取消及上下游 ID。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 历史接线缺口

提交 `87b3b13072` 固定了 x64 官方 ZIP 与 ARM64 npm 候选，修复 Qwen 补丁在 Windows 的换行转换，并编写网关门禁探针和五个单元测试方法。首个实施断点在共享受管安装与发现，当前无法绑定已核验的 Node 与绝对 JS 参数。任务 53 处理共享启动身份、私有状态和技能门禁后复验。两个模型来源保持关闭。 [持久回执与统一复验命令](../../docs/dev/acp/windows/qwen.md)

本轮只做静态核对。Cargo、单元测试、打包与原生运行均未执行，双架构原生用例数均为 0。

续办提交 `320d12c3eb` 补双架构原版版本、架构及网关握手探针。复核确认共享层已支持单 PE 安装和 stdio/HTTP 验收，但生产启动仍缺 Node 与已核验脚本的绑定，Qwen 私有启动配置和技能门禁仍待接线。继续保持 `已阻塞`，本次未执行运行验证。

## 本轮快速实施续办

已补 Qwen Windows 历史目录 DACL 准备、固定管理员配置路径、技能完整 command/args 身份校验，并编写四个 `windows_qwen_` 定向用例。遵循快速执行要求，Cargo、单元测试、打包与实机验收均未运行，留待统一回归。

保持 `已阻塞`：首个生产断点仍是任务 53 所属 `managed_runtime/windows.rs` 无法生成受审 Node + 绝对 JS 启动参数；`model_source/profile.rs` 又只允许 GLM 分配 Windows 私有启动目录，在进入 Qwen 驱动前即拒绝。已检查固定 EXE/单 PE 与 GLM npm 兼容路径，两者均不能安全表示 Qwen 启动，不采用 npx、cmd 或未核验 Node 回退。Qwen 自有文件可推进部分已落地，合约及能力继续关闭。所需输入为任务 53 的共享入口与非 GLM 私有配置支持，之后再补双架构原生标准用户验证证据；保留本卡追踪。

## 任务 53 Node/JS 接线后的续办

共享提交 `16d86e170a` 已消除固定 ZIP 的 Node/绝对 JS 绑定缺口。本卡将 x64 官方 0.26.7 ZIP 接入生产 `reviewed` 安装/发现，固定 1,418 个运行文件摘要，静态读取七个 PE 均为 x64；包内原版 Node 与 JS、完整 CLI 运行树、ConPTY、clipboard、ripgrep、许可证和根 manifest 进入同一白名单。只排除发行物的 npm/corepack/shim 和可选原生麦克风采集包，未放宽共享路径门禁；详细排除依据及清单摘要见持久回执。

新增六个 Python 测试方法，覆盖生产 ZIP 安装函数、依赖闭包、Node/JS 身份、冷装/幂等和三类篡改探针；更新旧探针与 Windows Rust 集成测试的分架构预期。实现阶段未运行 Cargo、单元测试、打包或实机验收。安装与发现的运行回归按持久回执执行，原生用例数仍为 0。

继续 `已阻塞`：x64 的 `cli_local=false`，正式启动仍要求来源门禁，Qwen 权限指纹未识别 Node + 绝对 JS 身份，原版配置覆盖、自更新、信任/审批/撤权待审；`session_model=false`，共享 profile 尚不允许 Qwen 分配私有启动目录，Qwen 驱动还需识别已核验 JS 首参数并接入受管补丁。ARM64 仍缺带原生搜索依赖和完整文件闭包的固定 ZIP，不把 npm 组合冒充现有 ZIP。现有 EXE/GLM 兼容入口无法替代这些门禁；需要任务 53 补共享私有状态与 Qwen 权限身份，再由本卡续办受管接线。原生麦克风若需交付，另需共享路径支持和八个可选包文件，当前不宣称支持。


## 2026-12-03 受管 x64 制备与驱动实施

本轮已实际制备受管运行树，不再停留于原版安装：生产 x64 合约固定五个原版输入和补丁输出，新增内置 `qwen.patch`（SHA-256 `220d2f4856963a2e9b0bbb08e9aa6cebec552cb550e0f4d18a3d0a9bfc09590e`）。私有制备目录为 `/tmp/shiju-qwen-windows-managed-20261203-v2`，`runtime/` 内含完整 1,418 文件，`receipt.json` 保存来源、摘要及零供应商进程执行记录。原版输入缓存 `/tmp/shiju-qwen-win.2dJQQI/qwen-win-x64.zip` 已按固定 SHA-256 回读；没有下载新版本或纳入无来源文件。

制备入口 `patches/acp-model-source/qwen/prepare_windows.py` 校验 ZIP、完整原版清单、受审 recipe 和五个输出，再生成生产 unified patch 与合同。首次无上下文 diff 暴露共享补丁器对纯插入行的定位差异，现改为一行上下文，使用生产 `apply_reviewed_patch` 重新制备后 1,418 文件摘要全部一致；这是制品制造步骤，不是单元测试或实机验收。Windows 权限指纹固定整个运行树为 `40010e2b33815279b42595e4ede1f4c31713177e8afd1abfbfead88abec4ecf2`，包括 Node、脚本、权限实现及原生依赖，不只识别 Node 名称。驱动验证完整 Node/JS 安装身份，私有 QWEN_HOME 与请求凭据随 profile 回收，历史按租户/项目/会话持久化并跨模型修订保留；Windows 受管环境使用既有清空继承凭据路径。

已编写 Windows 私有配置正向用例（主辅模型、私有中继、回收）、历史轮换隔离用例、权限身份及制备单元测试；尚未运行。`cli_local` 仍关闭。第一阶段暂不打开 `session_model`，等待本波任务 115 的共有文件写入完成后立即接续以下精确接线，避免并发覆盖：

- `model_source/profile.rs::new_for_agent` 允许 Qwen 分配既有私有目录，但分配前验证空配置环境与完整 Qwen 安装身份；`bind_state_root` 为 Qwen 持有状态父目录 guard。
- `managed_runtime/windows.rs::verify_launch` 对 Qwen 受管参数先调用 `acp_access_policy::access_policy::qwen::verified_entry` 核对完整固定树与精确七项受管后缀，再用前三项基参数核对已发现安装，不放宽其它 key 或本地来源。
- `windows.rs::native_directory` 给 Qwen 受管补丁单独的摘要目录身份，避免旧原版 0.26.7 目录与补丁版冲突；同步本卡回环夹具位置。
- `acp-client/src/client/process.rs` 的 Qwen NPM pin 使用 Windows argv 首项的绝对 JS 作为 bootstrap，不得误把 node.exe 写入 bootstrap。

制备复跑（不执行供应商代码）：

```powershell
py -3 patches/acp-model-source/qwen/prepare_windows.py --archive "$env:SHIJU_QWEN_FIXED_ZIP" --output "$env:SHIJU_QWEN_PRIVATE_OUTPUT"
```

回归沿用下文定向命令，新增 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-access-policy windows_qwen_`。完整受管树的权限身份原生静态验证需设 `SHIJU_QWEN_WINDOWS_REVIEWED_RUNTIME` 指向上述 `runtime/`，再单独运行 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-access-policy windows_qwen_permission_identity_matches_reviewed_tree -- --ignored --exact`（名称需包含实际模块路径时使用定向过滤并确认命中数）。Cargo、单元测试与原生验收继续留待统一回归。

## 本轮：双架构原生账户与 ARM64 生产安装

已完成两个架构的完整树权限身份、Node + 绝对 JS 启动 pin、Windows 握手后原生权限回读及工具一次性审批接线。`cli_local` 按受审身份开放，拒绝原版树冒充受管后缀、重定向入口、额外模式标志和本机来源混用模型中继环境；本机登录配置保持原生语义。新增启动环境、双来源参数/摘要和真实 ACP 授权/撤权单元用例，复用已有活动回合先取消再撤权屏障。

ARM64 已直接接生产固定 ZIP + 追加归档安装器：Node 22.23.4 官方 ARM64 ZIP 作主输入，Qwen npm、ConPTY loader、ARM64 ConPTY、微软 ARM64 ripgrep 四个 npm 归档补完整清单。固定 1,403 个文件及六个 ARM64 PE，同步同一受审五文件补丁，不再缺 Node/JS/ConPTY/ripgrep。没有修改任务 41 占用的共享 Windows 安装/发现代码，没有运行重打包或供应商程序。路径范围、摘要和许可证依据见持久回执，另有独立生产安装函数与发现门禁测试。

本轮只做静态源代码/语法/制品字节核对及修改文件格式化；未运行 Cargo、单元测试、打包或实机。统一回归使用持久回执命令，双架构原生执行数仍为 0。保留 `已阻塞`：原卡要求的 Windows 技能挂载仍被 `skill_mounts::validate` 公共门禁拒绝，受控 MCP 投影/共存尚须完整接线和逐能力验证；ARM64 `session_model` 保持关闭。已交付本机来源与安装的生产实现，不以这些剩余能力缺口撤回已有支持，也不将其记作深度验收成功。
