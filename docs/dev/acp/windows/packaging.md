# Windows ACP 安装包回归

第 53 卡已接入共享修复和验收准备。x64、ARM64 的 ZIP 与 MSI 均待原生回归。本轮未运行 Cargo、单元测试、打包、安装、实机探针或发布。

## 制品与回归步骤

CI 从同一份 cargo-dist 预构建目录生成每个目标的 `ShiJu-<target>-dist.zip` 和 `ShiJu-<target>-dist.msi`。脚本在写入制品前检查桌面、WebView、网关和 ACP 的 PE 架构。MSI 保留现有安装位置、快捷方式和系统 PATH 约定。两种格式都提供 `Start ShiJu Service.cmd`。

在有 WiX 5.0.2 及对应 UI 扩展的 Git Bash 中，从仓库根执行。令 `CARGO_TARGET_DIR` 指向解包后的预构建产物根目录，其中包含目标的 `dist` 子目录。

```bash
for target in x86_64-pc-windows-msvc aarch64-pc-windows-msvc; do
  TARGET="$target" PROFILE=dist SKIP_BUILD=1 CREATE_MSI=1 CREATE_ZIP=1 \
    OUT_DIR="dist/windows/$target" bash scripts/bundle_windows.sh || exit $?
done
```

每种格式和架构使用独立的 Windows 11 原生快照。ZIP 用 `Expand-Archive` 解包，MSI 用既有权限安装。把实际文件绝对路径赋给 `$AcpMsi`，再执行以下命令并保存退出码及重启需求。

```powershell
$Install = Start-Process msiexec.exe -ArgumentList @('/i', ('"' + $AcpMsi + '"'), '/qb', '/norestart') -Wait -PassThru
$Install.ExitCode
Get-FileHash -Algorithm SHA256 $AcpMsi
```

- 在含空格与中文的目录验证冷装、新终端 PATH、快捷方式与独立服务入口。以标准用户验证运行期，记录真正启动的网关、ACP 与供应商进程路径、架构及 SHA-256。
- 用旧版本升级对照安装位置、产品预设、受管状态与服务账户。在 MSI 修复、取消、卸载后检查安装器管理项，以及外部用户文件的保留。ZIP 使用该轮实际解包目录中的服务启动器，核对旧安装服务引用和新网关进程路径。
- 对实际安装目录中的 `shiju.exe` 运行[逐 key 探针](README.md)。覆盖本机桌面和远端网关，核对 UI 选模及读回、重启会话、取消、终端和文件回调、挂载与撤除。按架构和格式保存提交、制品摘要、安装退出码和脱敏回执。回环、真实服务、仿真和交叉构建分别记录。

## 共享接线与证据缺口

| 范围 | 静态接线与待回归证据 |
| --- | --- |
| 模型来源 | Windows 暂省略验证版本与平台字段，发布这两个字段需要按架构的真实模型请求证据。双架构用 VT Code 拒绝对照、GLM 与可用的 `cli_local` 制品核对网关读回。 |
| 传输 | 公共四轮验收可使用 SSE、原生 Python stdio 或 Streamable HTTP 下游夹具。逐 key 探针仍须走实际挂载或宿主审批桥，证明原调用 ID、单次审批、实际下游读取及撤除和拒绝零调用。HTTP 夹具只记录抵达下游的证据。Codex、Dirac、Kilo Code、DeepAgents 等的受管入口和桥接按各自回执补齐。 |
| 数字员工 | 专用回执已接入打包子命令、认证拒绝及通用模型来源拒绝的诊断。深度完成需观测认证聊天、原网关及 ACP 会话 ID、重连、停止、原生子进程身份和 Job 清空。当前 Windows 探针仍缺认证会话观测，诊断完成后保持非零。 |
| 技能 | 网关私有视图能创建 Windows 选集，供应商挂载需另有逐 key 的受审入口、视图身份和撤除证据。GLM 当前发布代码读取 symlink 目标，Windows 视图复制内容，仍需验证扫描器契约及路径身份。请求、供应商准备和原生扫描器分派继续拒绝未受审选集。 |
| 运行时 | Windows 安装路径支持固定 ZIP（含 Node/JS）、固定 TAR.GZ、单文件原生 PE 及 GLM 兼容入口。逐 key 合约继续约束安装和模型来源。MiMo Windows 桌面原生工具要求当前完全访问授权。 |
| 生命周期 | 普通 ACP/终端沿用先挂起、再分配 Job 的入口。异常退出正好落在创建与分配之间仍可能留下挂起进程。现有 AppContainer 路径提供创建时入 Job，其受限标准流形状不能直接替换稳定 Rust/Tokio 的普通子进程。分离的队列 owner 另有启动窗口。详见[生命周期回执](process-lifecycle.md)。 |
| 原生隔离 | 低权限 AppContainer 需在两种架构实证零网络能力、工作区拒绝、授权回调、取消与回收。离线标准流入口只适用于满足其文件和子进程约束的进程，涉及直接工作区、原生子进程、网络或代理投影的 key 继续依赖各自授权与隔离证据。详见[原生隔离回执](../mcp-acceptance/windows/native-isolation.md)。 |

```powershell
py -3 -m unittest discover -s scripts/tests -p test_verify_acp_windows.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_acp_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-client --lib windows_acp_process_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-host-io --lib windows_acp_isolated_
```

打包夹具回归使用 `python3 -m unittest discover -s scripts/tests -p test_windows_bundle.py`。原生回归记录实际有效用例数。macOS 运行本卡指定的 `vw-acp` 别名用例及已授权的 GLM 挂载烟测。

## 单文件 PE 合约

逐 key 会话在目标架构审定独立发行物后，可在该架构的 `reviewed`、`standalone` 条目中填写 `archive_format: "pe"`、固定 HTTPS `archive_url`、精确的 `archive_size` 和 `archive_sha256`。用根目录内唯一的 `bin` EXE 名作为 `files` 的唯一键，两个 SHA-256 必须相同。合约固定 ACP 启动参数，使用空补丁文件，省略 `engine`、`engine_version`、`original` 和 `patch_sha256`。下载按固定字节数停止并校验 SHA-256。网关在私有暂存和发布后复核文件集合、字节数、摘要及目标 PE 架构，发现与启动继续校验安装身份和参数。

- OMP、Grok、Kimi 可按各自回执核对独立 EXE 的 URL、大小、摘要、目标架构、签名策略和启动参数，再由对应会话审核启用。选模能力单独取证，本轮保持候选合约。参见 [OMP](omp.md)、[Grok](grok.md) 和 [Kimi](kimi.md)。
- Poolside 使用下文的 TAR.GZ 合约。生产合约启用前需完成 EULA 同意接线。参见 [Poolside](poolside.md)。
- Junie 沿用已审 ZIP 合约。第 17 卡 `90bba09fff` 确认 Windows CPython 的 `ZipInfo.filename` 已规范化反斜杠，现有白名单可直接匹配。

本轮只编写了共享接线和测试，待统一回归两架构的错架构、篡改、下载超限、冷装、重启发现及幂等。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry --lib windows_acp_raw_pe_
```

## 固定 ZIP 的 Node/JS 入口

受审架构的 `reviewed`、`standalone` ZIP 合约可用 `bin` 指定随包的相对 `node.exe`，用 `script` 指定随包的相对 `.js`、`.mjs` 或 `.cjs`。把 Node、脚本、全部实际运行依赖及原生辅助文件的 SHA-256 写入 `files`。脚本合约允许 `node_modules/@scope/package/...`，仍核对路径、安装树、补丁输入输出和原生入口架构。发布时复用固定 ZIP 下载和私有原子安装，无 npm 运行步骤。需要独立原生引擎时可用既有 `engine` 核验该 PE 的架构。

网关发现给出绝对 Node 命令，argv 首项是安装树内的绝对脚本，其后追加固定 `args`。启动核对命令和完整 argv 并清除继承或配置的 `NODE_*`、`OPENSSL_*` 加载器环境。仅核对命令的旧入口对脚本合约继续拒绝。各驱动须复核包的依赖闭包、Node 模块解析、原生辅助件身份，以及二次子进程或配置覆盖，保留逐 key 的模型、权限和技能门禁。

| 编号 | 可继续的工作和前置证据 |
| --- | --- |
| 50 Qwen | x64 有官方固定 ZIP，可立即继续安装接线及运行文件逐项审定。ARM64 仍需包含同架构 Node、原生辅助件与完整依赖的固定 ZIP。受管选模与技能继续依赖私有状态、管理员配置与审批复验。 |
| 21 Amp、26 Dirac、30 Claude、31 Codex、32 CodeBuddy、39 DeepAgents、41 Gemini、42 iFlow、48 Pi | 可恢复合约和驱动的接线准备。正式安装需各架构经授权组装或由厂商提供的完整固定 ZIP、逐文件摘要、签名与原生辅助件证据。各驱动的私有配置、登录、二次引擎启动、受控工具与子进程限制仍按各自回执取证。 |
| 47 OpenClaw | 可对齐发现和固定 Node 命令。还需双架构完整受审 ZIP、独占 Gateway 的私有启动目录及受控进程与中继证据。 |

本轮仅完成共享接线和测试编写。原生验证需 Windows x64 与 ARM64 授权环境。真实模型和登录使用逐 key 获授权的私有账户。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry --lib windows_acp_node_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-client --lib windows_reviewed_node_
```

## 固定 TAR.GZ 合约

受审架构的 `reviewed`、`standalone` 条目可声明 `archive_format: "tar_gz"`、固定 HTTPS URL、归档 SHA-256、精确压缩字节数 `archive_size` 和精确解压字节数 `archive_unpacked_size`。解压字节数包括 TAR 头、文件补齐、结束块和尾部零填充。可用 `archive_root` 绑定一个精确的顶层目录，省略时按归档原始相对路径匹配。清单中的每个普通文件都必须出现，目录头只允许声明文件的祖先或 `archive_empty_directories` 的精确目录。版本与归档根支持 `+`，文件路径支持组件内空格、`+`、方括号和 npm scope。GNU 长名仅允许命名已声明成员并匹配紧随的截断头；拒绝 PAX、稀疏文件、路径别名、未声明成员及任意链接。`archive_links` 仅允许逐项固定的 Playwright CommonJS CLI 符号链接，在私有暂存内核对普通源文件身份与摘要，生成已哈希普通转发脚本，保留原模块的相对加载语义。默认没有转换条目，仍拒绝全部链接。下载、补丁输入输出、发布前后的文件摘要、PE 架构和启动身份继续走既有网关路径。

- 第 16 卡可继续为 Poolside 审核归档内原名及精确解压字节数。正式启用仍依赖供应商 EULA 同意、Windows Docker 隔离和相应权限证据。参见 [Poolside](poolside.md)。
- 第 20 卡已接入 Cortex Code 双架构完整清单及两个固定 CLI 链接的本地普通文件物化，不重新打包或发布。安装合约 `reviewed`，两种模型来源保持关闭；受控工作区、模型/MCP 中继及原生签名/协议验收仍缺。参见 [Cortex Code](cortex-code.md)。

本轮已编写正反单元测试。Cargo、测试、安装、打包及实机验收均待统一执行。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_windows_acp_tar.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry --lib windows_acp_tar_
```

## Kimi 私有启动与持久配置

第 44 卡已有双架构固定 Kimi EXE 和驱动内的 DACL、重解析点及 TOML 文件核验。共享 `prepare_profile` 在检查固定启动身份与模型来源之后，允许 Kimi 用现有的 Windows 私有临时目录。Kimi 启动配置拒绝传入环境覆写。请求持有状态根和其普通祖先的 Windows 目录句柄，防止配置存续期间被路径替换。现有 `acp-kimi-state` 命名空间、会话身份和驱动内私有叶目录校验继续处理历史；持久 TOML 只保存环境键名，轮换令牌仍随请求撤销。

Kimi 的两种模型来源及技能门禁继续按逐 key 合约判定。启用前还需在 Windows x64 和 ARM64 证明已授权登录与真实模型隔离、Git Bash/MCP/终端子进程拿不到中继令牌和启动引用，以及重启后的同会话恢复与进程回收。Grok 的受审解释器和投影锁、Pi 的私有引擎与子进程隔离仍分别取证。参见 [Kimi](kimi.md)、[Grok](grok.md) 和 [Pi](pi.md)。

独立用例覆盖状态复用、令牌轮换、路径替换、环境冲突及来源拒绝。本轮未运行 Cargo、单元测试、打包或原生验收。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_acp_private_kimi_
```

## 请求级 LPAC 诊断

Windows 的网关内置 `corust-agent` 诊断已接到生产 ACP `initialize`。请求只接受内置 key。网关选择当前架构中已安装且摘要匹配的固定入口，按诊断并发限制启动，退出、取消、超时和握手失败均由私有标准流与 Job 回收。诊断不发起登录、会话或提示，也不向子进程发布文件、终端、MCP 或模型回调。

子进程在新 AppContainer 的空白工作目录启动。工作目录只向当前用户与本次包 SID 授予访问，包 SID 的写权限仅覆盖该目录。宿主持有目录与普通祖先的句柄，检查实际进程 Token 和工作目录访问权，再恢复进程。子进程只继承既有私有标准句柄，零网络能力与子进程限制继续生效。正常关闭先确认 Job 退出，再移除 AppContainer；宿主被强制结束时仍需复核磁盘残留。 [AppContainer 配置路径](https://learn.microsoft.com/en-us/windows/win32/secauthz/implementing-an-appcontainer) · [配置清理 API](https://learn.microsoft.com/en-us/windows/win32/api/userenv/nf-userenv-deleteappcontainerprofile)

两架构的原生夹具待验证并发临时目录隔离、双向通信、取消和回收。Corust 的生产诊断待在有固定制品的 x64 主机验证，ARM64 当前仍缺受审制品。OMP、Stakpak、Junie 的真实项目映射、模型或 MCP 宿主代理及适配器权限仍需独立接线和取证。本轮未运行 Cargo、测试、打包或实机验收。

## Stakpak 会话模型管道

受限 Stakpak 启动器在 ACP 标准流之外只继承一个按请求创建的双向管道，子进程通过 `SHIJU_ACP_SESSION_PIPE` 取得打开的句柄。宿主只在收到已绑定的 ACP 提示后转发固定 Chat 请求，沿用现有模型代理的会话引用、供应商授权和流式回收。取消、请求撤权、提示终态和管道退出都会结束本次管道租约和 Job。子进程不读取模型令牌或目标 URL。

ACP 会话只使用 LPAC 自己的空白工作目录。网关移除宿主文件和终端能力，拒绝非空 MCP、子进程回调、跨会话取消及独立管道上的未知操作。该闭环当前只处理模型，真实工作区映射、供应商登录、工具与技能需各自接线和取证。

私有源候选制备入口在 `windows-model.patch` 后核验并应用 `windows-session-pipe.patch`，回执包含独立管道补丁的输入和输出摘要。该补丁以独立管道替换候选的 ACP 模型扩展传输，缺失句柄时启动失败。仍需把该补丁制成固定、受审的原生制品，将请求入口接到普通 ACP 会话调度，再用授权 Windows x64 和 ARM64 运行验证。本轮未开启普通网关 Stakpak 模型来源，未运行 Cargo、单测、打包或原生验收。参见[管道补丁身份](../../../../patches/acp-model-source/stakpak/windows-session-pipe.json)与 [Stakpak 回执](stakpak.md)。
