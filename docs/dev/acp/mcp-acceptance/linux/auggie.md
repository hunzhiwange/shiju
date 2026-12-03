# Auggie 0.37.1 Linux 验收

状态：已阻塞。2026-12-03 按快速实施约束仅阅读源码、固定归档与发行元数据，编写候选及独立测试；未运行 Cargo、单元测试、Node/Auggie 进程或实机探针。下述新增摘要均为制品静态分析，不是 Linux 运行证据。[macOS 既有证据](../../skill-coexistence/auggie.md)

| 路径 | 两种 GNU 架构的当前状态 | 具体边界 |
| --- | --- | --- |
| 正式安装 | 拒绝 | Node、供应商与 PTY 归档已固定；安装槽位未消费候选，系统动态库和会话暂存布局未形成可发布合同。 |
| 原生发现 / cli_local | 待验证 | 原生诊断支持 SHA-512 校验、原子暂存和完整缓存重试，预检稳定版 Node >=20；未运行正式网关或供应商进程。登录和真实模型请求需单独授权。 |
| session_model | 生产拒绝，候选代码已补写 | 模型文件使用逻辑原点；共享层提供私有 Unix 监听与直接挂载。安装与暂存闭环仍未完成。 |
| 技能 / MCP / 审批 | 生产拒绝，供应商合同已补写 | 选中技能使用宿主校验快照；只读文件保存当前 HTTP 声明，launcher 从宿主工具目录生成别名和 ask-user 规则，原 call ID 交给严格台账。尚无实际批准/拒绝计数。 |
| 多轮 / 取消 / 恢复 / 清理 | 待双架构取证 | 不以静态 HTTP/流式/取消代码和单元测试文件代替供应商实测。 |

## 当前共享接口与适配器接线

共享任务 3 的 `0586d21e5a` 已将 Auggie 正常候选路由接到严格审批投影与 Unix 中继；共享任务 4 的 `2a52c649e` 已将该套接字直接挂载到 Linux 子进程。共享 `prepare_reviewed_mcp_batch` 负责当前授权、受审 STDIO 来源和过滤后的工具目录；消费者按原 call ID、工具、参数和当前审查消费一次许可。Linux 不再依赖 Darwin sandbox-exec，也不借用宿主 TCP 网络。

任务 8 的 `configure` 在写模型/供应商会话文件后读取 `AcpLaunchProfile.managed_mcp`，把当前 HTTP 声明序列化到 `model.json.mcpServers`；仅接受 `http://127.0.0.1:1/shiju-vtcode-mcp/<service>` 和单独的 Authorization bearer。`configure_linux_mcp` 复核当前审查，拒绝 STDIO 透传、重复/非法工具别名、其他 URL 或凭据格式。Linux 不追加宿主路径参数或认证环境。

`linux-launch.mjs` 固定读取 `/run/shiju/config/model.json` 和同目录 `session.json`。它通过私有 socket 对每个已批准 HTTP 声明执行无副作用的 tools/list，从当前宿主目录按 `<tool>_<service>`、截断 64 个 ASCII 字符的规则生成别名，与共享消费者一致。拒绝重复/非法名称、超量目录、撤权或错误响应。只为这些别名添加 ask-user 规则，目录和令牌不放入命令行。这里的目录请求没有执行工具。

`apply-linux.py` 校验 v2 双文件摘要与唯一锚点后注入 `linux-mcp.mjs` 和原生 HTTP transport。受限 Linux 只从只读模型文件加载 MCP，不继承项目/用户 MCP 配置，不执行直接 STDIO，也不接受 SSE。模型和 MCP 经同一个 `/run/shiju/relay.sock`，分别限定模型路由和批准服务 URL；MCP bearer 必须匹配声明。请求 `_meta.shijuCallId` 保留供应商原调用 ID，由宿主严格消费者核验；禁止 DNS/TCP 回退和重定向，保留流式响应与取消。

Linux `sandbox` 对接 `launch/linux/state/history`，将两个私有配置文件复制到 `launch/linux/config`；选中技能通过 `SkillLease.snapshot` 校验后原子发布到 `launch/linux/skills`，空选集生成空目录，不继续传递宿主符号链接和技能路径环境。通用启动器要求 workspace/state/config/skills/package/libraries 互不重叠，并以 threads-only 策略启动已审 Node。

## 固定发行物查证

静态清单位于 [linux-runtime.json](../../../../../patches/acp-model-source/auggie/linux-runtime.json)。本轮没有执行归档中的安装脚本或本机/外架构可执行文件。

- 仓库已有 Auggie 归档通过现行 SHA-512，归档 SHA-256 为 `f5bd2a0bcd517b86c3eab012ddffe8afd298c5b51c6172ac8e5059e152662a0f`；入口摘要仍为 `7d809fef34f9cb0eae57559ced737e225ec74a390cf325ea453871d847d716c9`。与 [npm 精确版本元数据](https://registry.npmjs.org/@augmentcode/auggie/0.37.1) 一致：Node >=20，只有可选 `node-pty@1.2.0-beta.14`，归档仅含清单、README、许可和 bundle。
- [node-pty 精确版本](https://registry.npmjs.org/node-pty/1.2.0-beta.14) 的上游归档已下载并核对 SHA-512，SHA-256 为 `1c00a3190b95ac1639f39215d792366fd9cf91265e41a55fab152b65346baef0`，含 Linux x64 和 arm64 的 pty.node。两者 ELF machine 分别 62/183，摘要及运行时 JS 已固定。无需用 @lydell 变体替换供应商依赖；node-addon-api 是构建依赖，预编译布局不运行 node-gyp 或 npm 生命周期。
- 固定 Node 24.22.3 的两个官方 GNU 归档，已对照 [官方 SHASUMS256](https://nodejs.org/dist/v24.22.3/SHASUMS256.txt) 并下载检查入口摘要和 ELF。x64 归档 SHA-256 为 `4f2b175a6d53a5c617a80dba2676238a0688cef28c6da4eba35c7d844e66fcfb`，arm64 为 `6e51a2ada00f0011cc266f65d98922b403d7ad88f809ca2aa615a5fe1ce6e86c`。
- ELF DT_NEEDED 显示 Node 还需 libstdc++.so.6、libgcc_s、libm、libdl、libpthread、libc 及目标 loader；PTY 另需 libutil.so.1。静态可见 GLIBC_2.28 字符串，Node CXXABI_1.3.11、PTY GLIBCXX_3.4.22 等版本线索已存清单，不能据此宣称某 Linux 镜像已可运行。
- 无 PTY 路径的源码线索：唯一 require 被 jBr 的 try/catch 延迟加载；缺失时 daemon 能力不列 pty，OPEN_PTY_SESSION 返回 pty_unsupported，唯一 WOe 构造位于 daemon PTY 分支。这证明存在可选缺失处理，仍不足以证明 ACP 初始化和所有会话路径完全不依赖 PTY，因此没有据此解锁生产合同。

新增 [prepare-linux.py](../../../../../patches/acp-model-source/auggie/prepare-linux.py) 离线装配器：只消费上述固定归档，校验整个归档和选中文件的摘要/架构，保留 node-pty 原包运行布局，在私有临时目录应用仓库补丁并原子发布候选。输出 candidate.json 明确标注不可安装，不运行供应商、Node、npm 或 vendor 生命周期脚本。该装配器本轮也未运行。

## 仍未完成的实质接线与外部证据

1. 系统动态库封装尚未落实：两种 Linux GNU 宿主分别提供与已固定 Node/PTY 匹配的 loader、libstdc++、libutil 等实际文件、摘要、依赖递归与来源证据。共享沙箱只绑定部分系统库；libraries 输入不能用任意宿主目录或可写搜索路径替代。
2. 正式安装/会话暂存仍缺代码闭环：linux_profiles/auggie.rs 仍为 Unavailable，未将候选、系统库和补丁输出作为一个合同安装/重发现；会话尚不能把该受审运行时及当前授权 workspace/state/config 快照组织为 launch/linux 并使配置命令绑定其 node。现有 skill/model 配置代码与共享启动接口不能代替此工厂。门控继续拒绝，任务保留已阻塞，不能标作仅待回归。
3. 共享进程代码目前显式核验 linux-http.mjs 和 linux-launch.mjs；新增 linux-mcp.mjs 必须纳入同一代码/制品摘要合同，不能只按存在性接受。候选安装合同尚未启用，当前不会执行未核验新模块。
4. 双架构真实 Linux 证据均缺：安装/发现重试、供应商 initialize、真实模型流式多轮、远程索引隔离、审批一次/拒绝零次、撤权、取消/恢复、根外访问和进程清理。原生登录及付费模型请求另需供应商账号与授权。

## 安装接口复核与后续前置项

已只读复核 `managed_runtime/linux_profiles.rs` 的 Reviewed、`managed_runtime::install`、Stage/publish_linux_runtime 和 AutoHand 的独占安装实现。现有接口可在完整受审输入到位后复用原子暂存/发布及并发安装后的重新发现；无需为归档下载和校验另建共享安装栈。但是 Reviewed/ReviewedLocal 只能提供正式安装：supports_current_target 为真才执行安装，并要求 discover/discover_host 随后返回受审入口；Unavailable 明确拒绝。不存在“可装配但不可运行”的候选注册槽位，因此没有把静态候选挂到正式安装路由，也没有添加永不启用的空安装实现。

本任务独立的 prepare-linux.py 已完成可安全完成的包校验、唯一成员校验、架构校验、原子暂存和 Node/package/node_modules/node-pty 布局生成。candidate.json 只是脱敏制品清单，既不包含系统库证明，也不是运行授权，不应由安装器直接采信。装配器本轮未执行。

继续接正式安装的明确前置项：

- 库来源候选是 Ubuntu 22.04 官方 [libc6](https://packages.ubuntu.com/jammy/libc6)、[libstdc++6](https://packages.ubuntu.com/jammy-updates/libstdc%2B%2B6) 和 [libgcc-s1](https://packages.ubuntu.com/jammy/libgcc-s1)，不是任意宿主目录或其它供应商重打包。尚未固定这些包的签名索引、逐架构归档和实际 SONAME 文件摘要；系统 loader/libc 与补充库必须按同一发行版闭包审查。清单将这些源明确标为 not_reviewed_do_not_install。
- 安装器需将固定 Node、全部补丁输出、PTY 及已审库作为同一合同发布，并在重发现/启动时复核；本任务的独占 profile 可以实现此合同，但当前受审库输入不齐，不能先令 supports_target 成功。单个 ELF 的 linux_cli Artifact 也不能自动证明整棵 Node 包/库树已受审。
- 还需确定持久安装入口到每请求暂存入口的共享契约。当前安装发现返回持久命令，AuggieSandbox 则要求命令等于 profile.directory()/linux/node；AcpLaunchProfile 的 config 为私有字段，只有不可变 config()，没有经过来源核验的换绑接口。不能通过放松命令验证或只复制 node 解决。需由任务 2 明确 verify_launch 接受会话派生入口的来源证明，任务 3/会话工厂在核验后构建新的命令和当前授权 workspace/state 快照；之后任务 8 才能补齐独占安装与布局接线。

因此当前不是“只差测试”的待回归状态。共享边界、候选配置与离线装配均有实现，但尚无可信库输入和完整正式会话工厂，继续保留已阻塞。

## 后续统一回归入口

以下命令本轮均未运行；先补齐正式安装与库闭环，再在两种 GNU 目标分别执行。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_auggie_
python3 -m unittest discover -s scripts/tests -p 'test_auggie_linux*.py'
node --test patches/acp-model-source/auggie/linux-http.test.mjs patches/acp-model-source/auggie/linux-launch.test.mjs patches/acp-model-source/auggie/linux-mcp.test.mjs
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent auggie --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/auggie.json"'
```

回归需确认实际测试数；静态摘要、零测试、握手或 capability 拒绝均不能计为真实模型/审批通过。
