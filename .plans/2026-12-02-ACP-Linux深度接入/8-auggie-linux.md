# 任务 8｜auggie Linux 深度接入

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】　依赖：批次 1

状态：待回归

2026-12-03 扩围实施完成：不再将仓库内安装与派生缺口记为外部阻塞。已固定 Auggie 0.37.1、Node 24.22.3、原包 node-pty 与双架构执行锁；获取 Ubuntu 22.04 签名快照索引、公钥及官方包，核对签名→索引→包→文件，并构建递归 SONAME/ABI/版本符号闭包。双架构各 37 个实际发布成员均入摘要清单，覆盖 linux-mcp.mjs 与所有脚本/库。离线候选已成功装配，不执行发行包脚本或供应商代码。

正式安装槽位改为 Profile::Derived，完整树校验、私有原子安装和 native/host 双入口发现已接通；使用任务 2 的 stage_reviewed_linux_runtime / bind_reviewed_linux_runtime 来源合同和双入口核验（724392f50e），会话工厂不另复制执行树。Auggie 专属工厂绑定当前认证会话/租户授权工作区，只读 descriptor 快照、技能租约快照、私有配置/历史和确认回收后的历史 checkpoint。拒绝自定义命令、环境覆盖、越界/链接/变化源与未确认恢复。

共享启动/审批已接：0586d21e5a、2a52c649e 提供当前审查 HTTP 声明和私有 Unix socket；原 call ID 严格审批，目录由当前宿主 tools/list 获取。固定 Ubuntu loader 使用私有库搜索路径，第一阶段 threads-only，固定 N-API 扩展在读配置及导入供应商前同步 TSYNC 禁止 exec（d510ee01c）。不开放网络或继承用户/项目 MCP。

新增真实供应商+回环验收入口：正式安装重试、37 成员核对、native initialize、网关 session_model 流式多轮、取消/继续、重启恢复、技能、MCP 批准一次/拒绝零次、连接撤权与清理。公共观察核对当前网关后代、独立命名空间、双层 seccomp、loader/node/guard 摘要和真实 MCP 独立计数，不用 capability 或静态摘要代替通过。

本轮只执行静态下载、签名/ELF 分析、原生锁静态交叉生成、离线装配和局部格式化；未运行 Cargo、单元测试、Node/Auggie 或实机探针。首次离线提取的 zstd helper 缺失已用有界数据解码修复后完成。双架构 Ubuntu 环境已就绪，余项为统一回归与真实回执；供应商账号/授权模型单列，不作为离线链路前置。最小启动命令及证据要求见 [Linux 验收记录](../../docs/dev/acp/mcp-acceptance/linux/auggie.md)。保持生产完整性与沙箱门控，不把待回归写成运行已通过。

2026-12-03 统一回归进展：专属 Python 39 例全部通过。macOS Node 首轮 10 例通过/9 例 Linux 跳过，随后在专用 x86_64 与 ARM64 Ubuntu 22.04.5 上使用固定 Node 24.22.3、私有 loader/libraries 执行；两架构初次均暴露活动响应取消错误类型，已修复 Unix HTTP 响应体的 AbortError 和实际断连，并补 reader.cancel 与普通传输错误测试。修复后每架构 21 例全部通过，零跳过。双架构运行时按新模块摘要重新装配，并暂存至虚拟机 candidate-v2；37 成员核对回执见验收记录。

当前等待任务 1 的同源码网关二进制，本任务未运行 Cargo、公共 runner/平台回执检查或真实供应商网关验收。构建必须包含本次模块和 linux-runtime.json 摘要修复。生产门控、独立网络空间与授权限制不变；账号/付费模型仍单列。任务继续待回归，所有回归通过后再删除。

2026-12-03 ARM64 生产构建反馈：任务 1 报 acp-client 的历史 checkpoint 使用 tempfile，但此前仅声明 dev-dependencies（E0433）。已按 Linux 模块编译范围补 cfg(target_os = "linux") 普通依赖，并保留跨平台测试依赖。同包其他 tempfile 调用均为测试；Cargo.lock 已含 acp-client → tempfile 及 3.27.0 解析，无需改动共享锁文件。本任务未编译，任务 1 在现有槽位继续增量重编 acp-client 和下游网关/ACP 二进制即可，不另起 Cargo check。

2026-12-03 ARM64 实机首轮（源码 7311106d7a550dee416703efdad01f5a4abad296，三件二进制 SHA-256 均匹配）：原始 umask 0002 下正式装配器 exit 0，但运行时根目录由共享 Stage 默认建为 0775，发布后来源核验报 Insecure Linux runtime directory ancestry。已在 Auggie 专属入口递归以 0700 创建自己新建的受管根，复用严格 ancestry 核验；已有不安全目录/重定向均拒绝且不 chmod。离线装配器也显式以 0700 创建候选根。新增独立 Rust 根目录拒绝测试，未运行 Cargo；Python 40 例复跑通过（含预留会话用例），umask 0002 下 ARM64 离线装配根确认为 0700。

旧二进制在明确记录的 umask 0077 下仅作诊断：正式安装/发现完成两次，37 成员复核、native initialize 有实际回执（installation 145 assertions / 9 HTTP / 4 effects，launch 1 effect），随后 session_model 在选模阶段 HTTP 400，尚无模型回环或 MCP 执行/批准/拒绝计数。原始失败及诊断保留在 evidence/auggie。正式安装须任务 1 包含根目录修复后重编 acp-agent-registry 与下游网关/ACP，再用原始 umask 0002 回归；HTTP 400 已经独立请求追踪确认为“changing a session model requires a new session”：验收脚本带 title 创建了已提交会话，现改用无标题预留会话，保持正式 API 的选模边界；无需为该脚本修复改网关。当前继续诊断后续阶段，不将私有 umask 结果算修复后通过。

2026-12-03 后续诊断：预留会话后选模 400“模型不可用”，provider API 实测配置模型存在/连接已选，但夹具继承的 /v1/models 仅含 alpha/beta，目标模型被发现层标 unavailable。已在 Auggie 专属 handler 实现仅精确路径、正确 bearer 才返回实际服务模型的目录，补真实 HTTP 拒绝用例；Python 共 41 例通过。后续复用公共 runner ed76be5454 的 --offline-only，授权缺口仍单列。此处为脚本修复，无须因此重编 Rust；私有安装根修复 40223edce 仍需重编并在原始 umask 复验。

2026-12-03 第五轮诊断：目录修正后选模到生产 profile 预检，实际拒绝为 Bound ACP launches require a gateway-owned model environment。默认 builtin AUGMENT_DISABLE_AUTO_UPDATE=1 与 native wrapper 尚未经 Auggie 专属转换；发消息入口已有转换，预检未复用。已在 model_source/mod.rs::prepare_profile 加仅限 Auggie Linux 的单分支，复用严格 managed_entry 先核对固定入口/参数/精确 env，再转换为受审 host Node 并清空 env，不放宽通用门控。新增独立 Rust 环境覆盖拒绝测试，未执行 Cargo；需 llm-runtime 与下游网关增量重编。原始失败和临时私有 umask 的后续诊断均保留，模型/MCP/恢复仍未宣称通过。

2026-12-03 第六轮仅诊断（旧 7311106d 二进制，私有 umask、固定下载缓存、受审 host Node/清空 builtin env；差异单独归档）：选模到配置阶段，实报 ACP private config already exists。已修 Auggie 配置两次写 model.json：首次写入前合并受审 MCP 投影，一次发布；挂载只核验当前投影/审查和配置相等，不重写或放宽共享 persist_noclobber。新增独立 Rust 一次发布、重复核验、篡改拒绝测试，未运行 Cargo；ARM64 Python 41 例通过。安装观测 147 assertions/9 HTTP/4 effects，模型 turn、沙箱进程、MCP/撤权、取消恢复均尚未到达，不虚报通过。需最小重编 llm-runtime 与下游网关并在标准入口复验；AMD64 37 成员候选/完整内核入口继续待编保留。

2026-12-03 ed76 ARM64 第七轮：新三件套 SHA-256 均匹配，在原始 umask 0002、无 runtime/cache 预置或命令环境转换覆盖下正式安装两次均成功，根模式两次均 0700，37 成员与 native initialize 有实际观察，安装根修复已新二进制复验。整轮仍被 ed76 尚未包含的预检环境修复拦住；202ac141f 和 c0f142462 均已提交，待最小下游增量后继续模型/沙箱/MCP/恢复。另以固定 Node/loader 实际加载双架构执行锁，均在缺继承 NNP/seccomp 时同步拒绝且不改策略，已证明 ABI/负向拒绝；未宣称 TSYNC 正向通过。原始回执和 AMD64 待编入口继续保留。

2026-12-03 c0 ARM64 第八轮：二进制摘要匹配，已过此前选模/配置错误，进入受限启动；公共 --disable-userns 被 Jammy Bubblewrap 0.6.1 拒绝，子进程 exit 1。双架构独立命令均复现，未删限制/放宽策略。确认后只中断 UID/argv 匹配的本轮 runner，原始回执保留 interrupted 与 gateway_cleanup=passed，未宣称模型/MCP/正向 TSYNC 通过。任务 4 正准备受审 Bubblewrap 0.13.1，待入口后复用 c0 三件套继续，无需再编网关。

失败还暴露线程池会等待未结束 SSE，已在本任务脚本补失败路径释放夹具、取消原 request-ID 流，5 秒未释放或取消失败则关闭自有网关，再传播原失败；新增独立取消清理用例后 Python 44 例通过。现成正向执行锁入口也受旧 Bwrap 参数阻塞，故未绕过策略制造通过；保留负向 ABI 与其他独立证据，待受审入口继续正向线程/exec 检查。

2026-12-03 严格工具诊断继续：任务 4 已提交生产发现 b724ec723，现有 c0 二进制仍固定系统路径。经授权，仅在独立 mount namespace 内把核验的 0.13.1 只读绑定到该进程所见 /usr/bin/bwrap，再恢复普通用户运行；包装外系统 0.6.1 不变。第九/十轮已过旧工具参数拒绝，但 session_model 仍在首个模型请求前超时，原请求有界取消、gateway_cleanup=passed；未宣称网关模型/MCP 通过。实际配置的模型、1024 输出上限、固定逻辑端点、非空且相同会话 token 和 0600 模式均核对，未保存 token。需继续定位网关链路，并用含 b724ec723 的生产二进制正式复验。

独立 ARM64 正向执行锁已复验：复用既有 process_sandbox rlib，薄探针不构建依赖；同一 execve 在锁前正常替换并 exit 0，锁后明确 EPERM。锁前已有 Node Worker 继续响应，锁后新 Worker 正常运行；全部 8 个存活线程 seccomp 从 1 层到 2 层，新线程同样继承双层与 NNP。核对私有 user/net/pid 空间及真实 loader/Node/扩展映射，未开放执行或网络。可复用探针与摘要回执已归档。另直接运行固定真实供应商，在相同受限命名空间经 Unix HTTP 回环完成 initialize、session/new、session/prompt，恰好 1 次模型请求、含 native view、返回 DIRECT_NATIVE_REPLY/end_turn、exit 0。两者均是临时装载独立诊断，不替代网关、双架构或授权模型验收。

目的：打通 `auggie` 的 Linux 正式安装、会话、适用模型来源及工具链路。

来源：内置 key `auggie`，历史受审版本 `0.37.1`，对照 `docs/dev/acp/mcp-acceptance/auggie.md`。

会话范围：只处理该适配器的发行物、配置与 Linux 行为。公共接线使用批次 1 的入口。

## 文件

- 实现与定位文件为 `crates/libs/llm-runtime/src/acp/model_source/drivers/auggie.rs`、`crates/libs/llm-runtime/src/acp/skill_mounts/auggie.rs`、任务 2 预接的 `crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/auggie.rs`（需变更安装行为时）。
- 复用 `patches/acp-model-source/auggie/` 和 `scripts/acp_skill_coexistence/auggie.py`。修改适配器专属补丁与测试。
- 新建 `scripts/acp_skill_coexistence/auggie_linux_acceptance.py` 与 `docs/dev/acp/mcp-acceptance/linux/auggie.md`。修改 Rust 行为时在对应 driver 下独立声明同目录 `auggie_linux_tests.rs`。

## 实施重点

1. 复用 `apply-linux.py` 和现探针，区分原生 ACP 与受管限制入口。
2. 验证选中和原生技能共存、远程索引隔离、工具续轮，以及受限入口与文件访问的最小权限。
3. 用批次 1 的入口连接供应商实现，使安装或发现、正式网关创建会话和能力查询选择同一受审入口。贴合公共验收覆盖模型、流式续轮、恢复与取消、适用挂载和权限。逐架构缺证的组合明确拒绝，记录具体缺口。

## 测试计划

- 用下方单 key 验收先定位缺失阶段并复跑。修改驱动时先新增 `acp_linux_auggie_` 用例，失败及通过运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_auggie_`。若变化在供应商补丁或配置，用真实进程及本任务专属断言比较修改前后。已有行为直接复验。
- 两种目标架构各执行一次，输出按架构归档。

  `python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent auggie --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/auggie.json"'`

- 完成证据按架构和来源包含安装/发现、制品摘要、真实模型请求、多轮与恢复、工具批准与拒绝计数、子进程清理及明确不支持项。回环只替代模型上游和 MCP 服务。单列登录或授权验收结果。

2026-12-03 正式生产发现复验：3e0055ac7a 三件套摘要/版本匹配，普通用户、正式发现、无临时挂载。第十八轮 30 秒、第十九轮 90 秒观察均未收到第一个模型请求，session_model=failed、gateway_cleanup=passed，其余未达阶段不计通过。第十九轮实际观察生产 bwrap 与供应商 loader，NNP=1、Seccomp=2、filters=2；约 44 秒时宿主已消耗 39 秒 CPU，原 30 秒窗口不足以覆盖此构建启动，但延长未解决随后协议阻塞。流仅 step_start/session_updated/取消持久化/error(cancelled)，模型、MCP 与恢复效果仍为零。同配置副本独立 initialize/session/new 成功，不能替代网关结论。

按调度授权，在共享 message_io.rs 的既有 vw_acp debug tracing 增加闭集协议标签：initialize/session/new/session/prompt 请求与对应结果/错误类型；不记录正文、ID、路径、凭据、请求元数据或进程输出，不改协议及权限。独立三项 Rust 测试已写，未运行 Cargo；随下一次必要修复合并验证。下一轮启用现有 RUST_LOG=vw_acp::protocol_boundary=debug，最小重编 acp-client 与下游网关。正式回执、进程/流元数据和源码差异见 evidence/auggie/2026-12-03-arm64-3e-*。

2026-12-03 第十九/二十轮后续定位：以现有 3e 产物做有界 FIONREAD 元数据观察，无协议正文读取，仍无模型请求且清理通过。已独立核验真实供应商 loader、Node 和执行锁动态映射摘要匹配，私有 user/net/pid 与 NNP/双层 seccomp 通过；stdin/stdout 排队字节均为零，不据此虚推 initialize/new/prompt 已完成。另仅针对两个真实差异做独立供应商探针：请求 ID=0、非阻塞 stdin/stdout 分别均能初始化和建会话，exit 0，不能解释网关阻塞；仍标为临时工具装载的独立诊断。下一步依赖包含 921066c80 的 acp-client/网关最小增量，通过现有 vw_acp debug tracing 精确核对三个收发边界，随后修复并重跑正式验收。未运行 Cargo，AMD64 正式网关仍待共享产物，账号/授权模型继续单列。

诊断启用校正：日志独立 target 为 vw_acp::protocol_boundary，Auggie 专属夹具在 context.env 显式设置该 RUST_LOG 后重启网关；不依赖公共 environment 白名单继承，也不打开其他 ACP 调试载荷。夹具正式启动观察窗口改为已取证的 90 秒。此变更后仅重跑受影响的 test_auggie_linux_acceptance 模块，实际 28 例通过；四模块 44 例为此前已归档结果。三项 Rust 边界测试仍待下一次统一增量验证。

2026-12-03 5e23 正式产物继续：三件套摘要及版本全部匹配，使用同源码夹具、普通生产发现和受审下载缓存，无运行时预装或临时挂载。第二十一轮仍无模型请求、gateway_cleanup=passed；固定协议标签为空。已核对实际网关继承限定 RUST_LOG，二进制包含固定诊断标记。第二十二轮仅对当前受控网关的 vw-acp-auggie 线程取无参数 GDB 栈并 detach，真实栈为 HarnLinuxSession mutex→build_event_client(event_client.rs:139)→connect_actor_transport(runtime.rs:146)。因此准确最后边界是构造事件客户端，尚未发出 initialize；session/new、prompt、模型和 MCP 均未达到。

已核对 5e23 的 spawn_actor_runtime 本来就有局部 harn 克隆（da8819c2eb），不是该处 await 临时 guard。实际问题是 event_client.rs 同一结构体表达式在第 104、139 行二次获取同一 mutex。任务 4 已独占提交 502f59c11e 修复并新增无/有 Harn 构造回归，本任务不重复改共享代码、不增绕行、不放宽权限。证据见 2026-12-03-arm64-5e-* 与 2026-12-03-arm64-auggie-before-initialize-stack.txt。等待含 502f59c11e 的最小共享增量后继续正式全链路；本任务未运行 Cargo，三项 Rust 日志测试由任务 1 执行。

2026-12-03 502f 正式三件套摘要/版本核对通过，普通正式发现，无临时挂载。第二十三轮确实完成 initialize/new/prompt 三组收发；首个真实回环响应 chat.done，模型效果 2 项（回环到达与返回）及沙箱身份观察均有实际回执。续轮失败于 Auggie history/stage directory must be private and owned，后续取消/恢复/MCP 未到达；gateway_cleanup=passed，整轮不算通过。

已定位 Auggie 宿主 HistoryLease::checkpoint 的 tempfile Builder 未声明目录模式，发布 checkpoint 后下一 restore 严格要求 0700。新增 permissions(0700) 在创建时保证私有；不 chmod 既有目录，不放宽验证。此处在宿主执行，不能依赖 dc4e8ab5e/dfb5485a9 的子进程 umask。新增独立子进程 umask=0000 的真实 checkpoint/恢复用例，断言子测试过滤实际命中 1 例并核对 0700，同时补已有多轮 checkpoint 模式断言；未运行 Rust/Cargo，交下一共同增量。第二十四轮补默认模式元数据，第二十五轮按授权仅给旧网关进程 umask 0077 继续后续诊断，均另记，不当默认正式通过。

2026-12-03 默认第二十四轮已取得模式实证：history root/staged history=0700，宿主 checkpoint=0775。f0e911040 的创建权限修复确属宿主路径。第二十五轮仅对旧 502 网关进程设 umask 0077，首轮、续轮及取消响应均有实际流结束/取消效果；取消后的继续请求拒绝 DIRTY，gateway_cleanup=passed。任务 2 已确认 profile 先删除暂存目录，2307ba5147 通过弱/强目录租约覆盖生命周期；本任务核对后未重复修改该批文件。

独立 MCP 第二十七/二十八轮明确是诊断，未声称取消/恢复或完整验收通过。原公共计数器脚本在直接 initialize/tools/list 探针中均返回匹配 ID 的有效结果，执行计数 0；早先转义怀疑不成立，未改公共脚本。第二十八轮只向受审计数器添加固定方法标签，实际受限实例收到 initialize、初始化通知及 tools/list，未记录正文或凭据。真实产品拒绝为 Invalid Linux Auggie staging or launch scope，发生在供应商 initialize 前；严格审批与批准/拒绝工具计数尚未到达。

定位为通用工厂把已批准 HTTP 投影再次传入 ACP mcpServers，而 Auggie Linux 启动器只接受只读 model.json 中的投影并拒绝通用列表。已在 session.rs 的工厂使用 Auggie 专属 protocol_mcp_servers 选择器：仅拥有 Auggie Linux Sandbox 时 SDK 声明为空，源投影不变，严格审批回调继续单独接入；其他适配器/未拥有会话维持原声明。新增两项独立声明边界测试，未运行 Cargo。需下一共同增量包含 f0e911040、2307ba5147 及此工厂修复，恢复默认 umask 正式复验取消恢复与完整 MCP。

工厂修复补充：在 request.rs 工厂调用前仅对 Auggie Linux 执行当前 profile 预检，缺失/撤权/失效审查直接拒绝；验证 SDK 输入声明等于已审 model.json，暂存配置须为所属用户的 0600 单链接普通文件（NOFOLLOW、NONBLOCK、有界读取）且与发布文件逐字节相等，再复核当前审查。随后 session.rs 选择器才省略通用 MCP 声明，严格审批回调与源声明保持原状。新增三项独立 Rust 方法，包含八类拒绝场景；未运行 Cargo。request.rs 当前差异仅本任务六行预检，任务 6 的并行实现已在其提交中。公共 CounterMcpService 未修改，原始脚本直接握手两响应匹配、执行计数 0 的证据已单独归档。

2026-12-03 9ffed48cc9 ARM64：三件套版本和 SHA-256 匹配，普通默认 umask 0002、正式 Bubblewrap 发现，无挂载包装。第二十九轮首轮模型流通过，续轮在旧 90 秒夹具期限失败且清理通过。第三十一轮仅扩大夹具启动等待，首轮 94.840 秒、续轮 105.256 秒、取消 61.190 秒实际通过；GDB 无参数栈证实在受审 verify_tree/SHA-256 树校验消耗 CPU，不是协议锁。第三十二轮重复首轮、续轮、取消通过，history/stage/checkpoint 均 0700；取消后续轮已发送 prompt 且收到响应，却没有新的模型请求，仍失败，不能归为旧目录问题或计作恢复通过。

据实将专属夹具的受审启动等待改为 180 秒、流传输为 240 秒，取消停止的 15 秒与模型回复释放后的 30 秒独立保持。受影响 Python 模块实际 28 例通过，未运行 Cargo。第三十三轮独立 MCP 诊断观察到 7 个认证模型请求，原生/选中技能实际读取通过，但后续发现该夹具在缺少下一工具时提前推进步骤，不能据此宣称 read_probe 或计数工具执行通过；批准/拒绝独立计数和撤权尚未完成。所有未达阶段继续待回归，账号授权单列；原始失败、闭集协议标签、计时和无参数栈见 evidence/auggie/2026-12-03-arm64-9ff-*。

第三十四轮闭集目录观测证实，模型只收到一个原生 view，未收到任一受管 MCP 工具。夹具现改为完整验证工具存在后才提交步骤，重复失败不会推进、保留原 pending ID；独立用例覆盖三次缺失失败后补齐真实工具的恢复，实际 Python 29 例通过。第三十五轮默认环境首轮、普通续轮、取消、取消后续轮、重启恢复均实际返回真实回复（32.325/29.962/26.820/29.664/30.568 秒）；随后挂载阶段失败，整轮不得宣称通过。

供应商 MCP 根因已修：只读投影经过 F5e 后，PluginMcpConfigCLI 的 settings accessor 又把空用户设置覆盖到受审服务器。apply-linux.py 以固定摘要/唯一锚点仅在 restricted 分支移除 accessor；非受限设置路径不改，认证不经 argv。双架构原归档/签名库重新装配 37 成员校验通过，新 augment SHA-256 e50c003efb22ebd87b7c03b1b1a2e7d7af5dfa0a4f6ef39fca70dac1320d5597。Python 定向 29 例通过，含缺失设置锚点拒绝发布；未运行 Cargo。

新增独立可复用供应商探针 auggie_mcp_projection.py：ARM64 真实供应商两轮各 3 个模型请求、两项工具可见；批准读取计数 1，拒绝读取计数 0，计数工具各执行 1，原调用 ID 一致。复用当前公共隔离源码与现成 libc，仅 rustc 编译薄入口，无依赖重编；正常严格 Bubblewrap 发现、私有 user/net/pid、双层 seccomp、Node/guard 映射摘要实测通过。此处计数服务是独立 Unix HTTP 夹具，不是正式宿主台账，不能替代网关批准/拒绝/撤权。正式双架构需共享增量纳入补丁与新清单后复验；旧 9ff AMD64 先继续实际模型阶段，授权模型单列。

正式挂载夹具补齐独立 MCP 审查撤权：批准/拒绝计数完成后禁用当前 review，原已选会话须拒绝且模型请求为零；HTTP 错误与 SSE error 两种拒绝均支持，done 或错误前已转发模型均不得通过。随后恢复原审查，再独立测试模型 key 撤权，避免失败原因互相掩盖。定向 Python 实际 30 例通过；真实撤权待新摘要正式网关回归。

AMD64 完整 QEMU 第三十七轮：9ff 三件套 SHA-256 全匹配，实际默认 umask 0002，未预安装运行时。使用同源派生模型专用驱动（明确跳过旧供应商 MCP 缺陷，保存源摘要和范围），安装阶段 4 断言/4 请求/1 效果后失败，尚未到模型或供应商启动，最终 gateway_cleanup_failed；此回执不构成模型启动超时。首个安装成功及默认入口效果已观察，后续发现边界的原错误被旧公共清理错误覆盖，临时日志已删除，不能补造原因或真实网关退出码。QEMU 内核 oom_kill=0，MemTotal 约 1.7 GiB、无 swap。第三十八轮保持期限与安全策略，仅增加每个安装/发现请求的闭集阶段、耗时、HTTP 状态/异常类型及真实网关退出码、受管目录权限元数据。下一轮可用公共 runner 1086d4184b 的首错/清理分离修复，无需重编。

第三十八轮另在初始网关 30 秒就绪窗口失败，未到安装，不能替代第三十七轮原因。第三十九轮采用 1086d4184b 公共 runner（SHA 550a52c88962315293dc7a686efa0eb5ecd4462f69f4ce4bab7e86de56a16215），仅在诊断进程把健康轮询有界延至 180 秒。实际安装 POST 成功 211.474 秒，默认入口 GET 成功 24.204 秒；installed GET 于 30.245 秒返回服务端 HTTP 408，随后清理强杀 -9，初始网关正常退出 0。目录均 uid1000/0700/非链接。公共回执现独立保留 installation/gateway_request_failed/408 与 gateway_cleanup_failed，模型未达。共享任务 2 已以 b5330b4d96 仅为精确 installed 路由设置 150 秒；本夹具只把该 GET 的客户端等待改为 180 秒，新增独立断言，实际 Python 31 例通过。等待后续 AMD64 产物含路由修复，不反复冲击旧 9ff 限制；ARM64 新摘要正式 MCP 等待合批产物。

ARM64 正式第四十轮已完成：1086d4184bb87e5225e93eed16a1724575e27753 三件套摘要/版本匹配，冻结 9dc3bbdd1 夹具、默认环境/正式发现，无 umask 或挂载覆盖。全部九个适用离线 phase passed，exit0、offline.passed=true、gateway_cleanup=passed，无 error；full 仅 cli_local/credential_unavailable 单列 blocked。首轮/续轮/取消/取消后继续/重启恢复实际 32.013/30.153/27.240/30.220/32.175 秒，两次挂载 40.935/40.615 秒。真实原生/所选技能读取、read_probe 和 execution_count 目录、四个不同原调用 ID 与独立受限 stdio 计数批准1/拒绝0全部通过。外层认证/正文前观测合计 19 模型 POST、2 目录 GET；审查禁用后 HTTP 增量0，恢复审查再删除模型 key 后 HTTP 增量0。完整原始回执、计时、事件、目录/进程元数据、HTTP计数与复现 bootstrap 已归档 evidence/auggie/2026-12-03-arm64-1086-*。AMD64 新共同产物及同样真实断言仍待完成，保留任务卡；未运行 Cargo，未使用供应商账号/付费模型。

ARM64 原回执已追加公共 check_candidate 严格字段核验，通过且未重跑供应商。取消阶段计时含受审启动，停止期限仍独立15秒。QEMU 新私有输入目录 /home/ubuntu/acp-acceptance/auggie-inputs-9dc3bbdd1 已准备完成，618 源码/16 双架构下载逐一 SHA 通过，目录0700、默认0002，未执行供应商、未激活新摘要到旧网关。冻结9dc夹具叠加ccd2fd03f164b734d3264d7f961bf528df1793e4公共runner，SHA a32a6dbe2c69de90fb01ba8a722b0d4d13e94864f771793e731801a7c9912f20，三次发现GET都覆盖服务端150秒；b533生效仍依赖新网关。run-acceptance.py 入口已解析帮助参数，等待 --binary-source 完整提交及 --binaries 新bin目录，先验全部输入/三件套再执行完整同断言与严格候选字段。无额外 Rust 或实机探针。

AMD64 第四十一轮固定 164831bcf17172c78591e72966876e83efa36f10 三件套 SHA/版本匹配，在完整 QEMU 默认0002、全新状态完成冷装及重发现、37成员全部SHA与权限（147断言/9请求/4效果），原生ACP initialize实际响应通过（launch 1断言/1效果）。随后 session_model 仅1个成功API即 driver/unexpected_failure，清理另记 failed，退出0/-9；不能补造原异常类型或把模型阶段算通过。严格精确argv/路径前缀复核后本轮网关/供应商/控制器均无存活，已释放QEMU给任务6，release回执保留。

按调度授权仅在独立VZ Rosetta容器做第四十二轮普通协议预检：同164三件套SHA，预置已审真实37成员，未重跑冷装/Native/沙箱/模型。GET defaults实际14.179秒成功、auggie键存在且命令精确匹配预置入口；同一PATCH /global/config 于30.040秒返回HTTP408，捕获GatewayError及固定函数/行号，运行时37成员前后无改变。此预检只定位配置边界，不替代完整x86内核验收，也不把42的异常类型冒认为41原错。

静态定位164版本两层热点：read_for_patch→decode_tenant_config，以及merge_global_config_patch均进入validate_config→validate_agent_profiles；后者只做两次后端名称成员校验，却构造built_in_agent_specs并触发大制品发现/全树校验。现有纯注册查询built_in_backend_for_profile/built_in_agent_display_name可维持同一注册键集合；安装、发现与launch的完整SHA必须保留。共享任务2独占修config_validate.rs，本任务未并写或增大PATCH客户端期限。41冷装/Native原回执、PID释放、42协议源码/回执及静态调用链SHA已归档 evidence/auggie/2026-12-03-x64-164-*、*-rosetta-config-42*、*-config-validation-hotspots.json。待共享修复新真实AMD64网关后，仅复查配置再推进完整模型/MCP，保留原权限/取消边界；无Cargo、无账号或付费模型。


AMD64 第四十三轮固定 2207df1a21bd0c74658f1923ac3215f6da6ea0d9 三件套 SHA/版本匹配，在完整 QEMU 默认0002、普通生产发现下复用同一受审37成员，新私有根重新发现及完整SHA核验；未重复第四十一轮冷装或原生initialize，两轮证据分别保留。GET defaults 19.885/20.080秒，PATCH /global/config 实际0.842秒成功，证明配置纯注册修复已消除第四十二轮30.040秒失败；连接创建/选择7.611/0.274秒，能力查询17.803秒成功。随后 PUT /session/{id}/acp-model-source 实际31.430秒返回HTTP408，尚未发送模型请求，不能计模型、多轮或MCP通过。gateway_cleanup=passed，两个网关实际退出0，精确本轮进程复核无存活，QEMU已释放。闭集API阶段/耗时、固定异常类型与函数行号、原始回执、bootstrap摘要及释放记录见 evidence/auggie/2026-12-03-x64-2207-production-43*，不包含请求正文、ID或凭据。

该PUT静态调用链为 gateway-session::acp_options::set_source → llm-runtime::acp::source_selection::select/validate → prepare_launch，选模预检仍必须完整核验受审入口与暂存来源，不能绕过SHA或审批。共享任务2已提交 ca3d2cf39e，去除重复入口探测并仅将精确选模PUT服务端期限设为150秒；本任务仅为对应选模PUT设置客户端180秒，建会话及其他普通调用不变，取消停止仍15秒。独立Python模块实际31例通过；未运行Cargo，等待含该共享修复的新AMD64三件套再继续同一完整后段。任务仍待回归，ARM64第四十轮通过与AMD64第四十一轮冷装成功保持独立，供应商账号授权继续单列。


AMD64 第四十四轮固定 a9c55b9331b884f5bf07e8708936300bd6d40e89，三件套及三份关键夹具源码SHA现场匹配，完整QEMU默认0002，新私有根同受审37成员正式发现/完整SHA，不重复第四十一轮冷装或原生initialize。初版bootstrap在启动任何产品前因旧健康循环替换断言失败；已改用该冻结版本公开的ready_timeout=180参数后启动正式运行，原失败原因与修正记录在provenance。此轮确实越过选模PUT（session_model九个成功API，未记录其独立耗时），首轮turn在181.081秒的180秒模型到达观察上限失败，AcceptanceError精确位于auggie_linux_acceptance.py:233；流为step_start/session_updated/cancelled_turn_persisted/error(cancelled)。外层仅一次认证目录GET，推理POST为0，不能计模型或实际取消阶段通过。网关末次累计495.28秒/CPU442.28秒，但无参数GDB因未安装而exit127，未取得栈，不能仅凭高CPU断言具体校验函数。

第四十四轮gateway_cleanup=passed，两个网关实际退出0，精确三件套路径所属进程复核为空，QEMU立即释放给调度。目录与进程元数据、原始严格候选报告、模型流/HTTP计数、失败函数边界、bootstrap及SHA、未成功的栈采集和释放证据独立归档 evidence/auggie/2026-12-03-x64-a9-production-44*。所有模型、多轮、恢复、批准/拒绝与撤权后段仍未通过；任务保持待回归，原15秒真实取消期限及SHA/审批/隔离均不降低。下一独占窗口需要先为完整x86模拟的受审启动设置有界观察并取得闭集阶段/成功API计时或无参数栈，再继续同一真实后段；本轮没有Cargo、供应商账号或付费调用。


第四十五轮夹具已在本机准备，尚未使用QEMU或启动产品：scripts/acp_skill_coexistence/probes/auggie_qemu45.py 是仅本轮的自足入口，固定a9三件套与五份关键源码/清单SHA，在新私有根预置同37成员后仍执行正式发现、逐文件完整SHA和严格候选检查；不重复第四十一轮冷装或原生initialize。因第四十四轮选模已过而首轮模型POST在180秒内未达，仅本轮把首次认证模型POST之前的观察设为600秒、HTTP流传输660秒；首次POST后挂载工具观察恢复原180秒，stop响应15秒、模型放开后完成30秒不变。之所以不能只等probe.started，是挂载探针会在整个原ID工具交互完成后才设置它；新纯Python用例明确验证首个模型POST后不能继续沿用600秒。

本轮新增成功/失败API闭集阶段与实际耗时、首次认证模型POST的相对时间及所属进程状态/NNP/seccomp、取消请求返回与流结局；不存正文、协议ID、动态路径或凭据，首个API错误单独保留。原批准1/拒绝0、原调用ID、恢复与两个撤权HTTP零断言沿用冻结a9完整驱动。独立Python回归实际5例通过，含模拟300秒前置启动成功但stop15/正常30不延长、首请求后180秒仍拒绝拖延、进程归属/闭集脱敏与摘要失败拒绝；--help纯脚本检查通过。准备证据见2026-12-03-qemu45-fixture-readiness.json。未运行Cargo或QEMU，窗口仍归任务6；本任务仍待回归。

静态与运行观察区分：a9的llm-runtime/src/acp/request.rs在prepare_launch或prepare_stdio_mcp_launch及后续投影准备周围使用tokio::select等待准备或取消；Auggie configure_linux调用verify_reviewed_agent_executable和bind_reviewed_linux_runtime，registry linux_profiles/auggie.rs的payload/verify_tree执行完整受审树校验。这是首请求前可能消耗CPU的源码路径，不是第四十四轮已取得的运行栈，也没有证明其中某函数就是实际热点。第四十四轮真实第一错误仍是夹具turn:233的180秒断言；没有生产HTTP408或供应商错误证据，不改生产期限、认证或核验。

待调度释放QEMU后，复制本夹具并执行（参数均指向已核验冻结输入，输出使用新私有目录）：

```sh
python3 -B /tmp/auggie_qemu45.py \
  --source /home/ubuntu/acp-acceptance/build/a9c55b9331b884f5bf07e8708936300bd6d40e89/shiju \
  --binaries /home/ubuntu/acp-acceptance/evidence/a9c55b9331b884f5bf07e8708936300bd6d40e89/x86_64-rosetta/bin \
  --candidate /home/ubuntu/acp-acceptance/auggie-followon-2207/candidate \
  --output /home/ubuntu/acp-acceptance/evidence/a9c55b9331b884f5bf07e8708936300bd6d40e89/x86_64-rosetta/auggie-round45
```

AMD64 第四十五轮已执行固定49cb639e7入口（实际SHA f8cf492e35f66d5f1ecd24117a5ecc442ab661c9a782cac04bbd875aab0e5de1）、同a9三件套及五源码/清单SHA、默认0002和新私有根同37成员正式发现/完整SHA，无挂载或umask覆盖，不重复冷装。安装defaults14.355秒、installed发现28.210秒；模型配置defaults12.346秒、PATCH0.357秒，连接创建/选择2.947/0.059秒，能力12.791秒、会话创建0.158秒；选模PUT实际124.434秒成功。真实initialize/session/new响应及session/prompt已发均有闭集协议标签。首轮并未触及600秒夹具上限：chat在544.251秒实际返回，turn544.291秒，流为step_start/model_recovery/session_updated/failed_turn_persisted/chat.error，闭集错误bridge_model_request_failed；因缺少实际回复，AcceptanceError位于complete(effect)。推理POST为0、认证目录GET为1，模型和所有后段仍未通过。

临近结束同一供应商PID/start的两次5秒间隔采样显示总CPU29.80→29.84秒，主线程ep_poll，其他线程futex等待，此时不是持续消耗CPU。供应商NNP=1、双层seccomp、协议队列已消费有实证，但无运行栈。gateway_cleanup=passed，两网关退出0；最终祖先关系快照为空，另外按精确a9三件套路径及本轮全部已观察PID复查均不存在，已先行释放QEMU。实际取消用例未到达，错误退出不算stop15通过。原始回执、成功API计时、流/协议闭集、线程/进程、SHA、清理及实际执行bootstrap见evidence/auggie/2026-12-03-x64-a9-production-45*。

固定session-model.mjs:124只在私有Unix fetch返回非2xx后抛出model request failed，故边界缩至中继HTTP失败、外层模型夹具尚无POST；当轮未保存具体数字状态码，不能推断401/403/429/503/504。a9共享中继handle在请求体/模型字段验证/后端execute周围有120秒预算，后端包含当前模型和凭据重验；这些只是静态候选路径。AcpLaunchProfile使用RelayBinding::for_prompt→issue(identity,None)，不能虚归为固定300秒令牌自然过期。未改生产超时、认证或SHA。专属诊断现仅补固定错误标记内100..599数值提取，不存正文；Python实际6例通过，未重跑QEMU/Cargo。原第45轮冻结字节和证据未被新诊断覆盖。状态仍待回归，下一独占窗口先取真实中继状态及最后处理边界，不继续单纯延长期限；供应商账号授权单列。

第46轮最窄诊断已取得实际中继HTTP403：固定08c77e63c夹具仅派生新输出作用域（执行SHA 6c060fbf16bcf0ee3478720be2785402e35ed8ba465fd78cb0f4d08a203409b6），同a9三件套/五源码清单SHA、默认0002、新私有根37成员正式发现/完整SHA。正式选模156.778秒成功，chat547.632秒实际返回，turn547.758秒；流含model_recovery、failed_turn_persisted与bridge_model_request_failed，数值状态明确403，推理POST0、认证目录GET1。真实session/new已响应、prompt已发；未触及600秒夹具上限，所有模型后段仍未到达。gateway_cleanup=passed、两网关exit0，另按精确a9路径及全部本轮观察PID独立复核remaining为空，已即时释放QEMU；无Cargo/供应商账号。

HTTP403不能冒称120秒中继deadline（其分支为504），普通model路由的坏Bearer为401、坏JSON/控制字段400、容量/速率429。剩余静态候选为server.rs请求模型与binding检查，ConnectionBackend的协议/当前tenant-project/provider-model检查、当前凭据拒绝及ProviderTransport::execute_bound。适配器源码把identity.model克隆为model_alias、写入model.json，再由toChatRequest使用c.model；apply_model不改alias，因此不能无证归因适配器模型名，也尚未证实与AionRS同根。已向调度提供最小共享诊断位置，建议只记录固定拒绝stage和数字status、不记录任何值/ID/路径/载荷；本任务未并写共享文件或放宽认证。原始回执、API时间、数字状态、闭集协议、精确清理及静态分支来源SHA见evidence/auggie/2026-12-03-x64-a9-production-46*。任务保持待回归，下一步需要实际403分支证据后再作最小修复，不重复加长等待。

下一正式8de产物到达前仅完成离线准备：专属start_gateway包装保留vw_acp::protocol_boundary=debug，只追加vw_agent::model_relay::transport=warn；收集器只输出credential/bound_model两个固定stage和100..599数字status，无匹配时attribution=unknown，不存正文、ID、动态路径或凭据。8项纯Python用例通过，含ANSI/JSON日志、未知状态和脱敏边界，未使用QEMU/Cargo。重要限制已校正：a9两条既有warn受identity.provider==openai控制，本夹具提供方固定auggie-linux-loopback，单独启用target并不能覆盖该条件；不会更换提供方来获取标签，无标签不能排除任何分支。执行前仍须审读新8de目标日志字段并冻结其准确源码/三件套SHA，不等新增Rust诊断，也不提前启动QEMU。

ARM40与AMD64回环目标离线比较：ARM40的9dc夹具与a9模型配置block及model_server函数逐字相同，均监听127.0.0.1随机端口、配置http://127.0.0.1:port/v1，openai-compatible/api-key、同自定义提供方；供应商内部均逻辑http://127.0.0.1:1经私有Unix中继。1086与a9的provider_transport.rs、credential.rs、routing_selection.rs及connections/relay.rs逐字相同，双架构五份供应商JS摘要相同。execute_bound核验精确model/provider/connection/revision，再选配置Chat、同origin/deployment、Models范围、Bearer；ApiKey分支接受该认证，未发现架构专属回环目标类型差别。实际差异为原生ABI、用户/目录、随机端口、源码批次与后来的启动期限；不能据此证明运行时endpoint grant相同或把403归为目标拒绝。SHA比较及限制见2026-12-03-arm40-amd64-loopback-static-comparison.json，日志准备/8用例见2026-12-03-existing-relay-warnings-python8.json。未新增网络授权，状态仍待回归。

第47轮入口已离线适配固定源码4ca8a49cf8fff916f39753ca6493449bfd571037：沿用专属auggie_qemu45.py历史文件名，实际输出production-47，脚本SHA冻结为01d4a3d6fc318722d482c7dc9737f74f9acf424cd4dc0442906d3be0013d3a34。保留protocol target，显式启用acp_model_relay_diagnostic=debug，按该提交relay_diagnostics.rs核对4种phase/14种reason，收集仅phase/reason/400..599数字status；未匹配或未知标签保持unknown。新target按session的:auggie后缀覆盖自定义提供方，不依赖旧openai warn gate。六份关键源码/清单SHA固定到4ca；新三件套尚待交付，因此入口强制--binary-sha256按shiju/acp/aionrs-acp顺序传入已审manifest的三个精确摘要，逐文件校验，格式错误或不匹配即拒绝，无a9回退，不需编辑已冻结脚本来换交付摘要。

现有8项与新标签/摘要边界用例合计11项纯Python通过，help通过；对照Rust实际label集合轻量检查一致。未运行QEMU/Cargo；同37成员、正式选模、完整生产断言及startup600/工具180/传输660/stop15/释放30不变。正式交付后复制脚本为/tmp/auggie_qemu47.py，使用4ca实际同源目录、三件套bin、既有auggie-followon-2207/candidate和新的auggie-round47输出目录，再传三个已核验摘要即可执行；首轮通过则继续完整原断言，失败保留精确闭集分支并清理释放。准备SHA和测试记录见2026-12-03-4ca-relay-diagnostic-readiness.json。尚未产生第47轮实机结果，不把AionRS的模型或工具会话结果合并为本任务通过。

第47轮实际结果：4ca三件套交付SHA、六源码/清单及e916脚本01d4摘要核对通过，默认0002、新私有根同37成员完整发现/校验。安装defaults21.633秒、installed28.645秒；模型defaults16.943秒、PATCH1.123秒、连接创建10.318秒/选择0.148秒、能力32.227秒、会话0.139秒，随后选模PUT在180.117秒发生客户端TimeoutError，栈停在HTTP响应状态行读取，没有HTTP状态码，真实模型turn尚未开始。闭集诊断unknown/events为空，上游认证目录GET1、推理POST0；本轮未额外查询模型目录刷新grant，不能证明TTL或403根因。实际观察的正式网关PID43708，末次elapsed375.33秒/CPU326.32秒；没有采集进程IO，退出后不可补造。两网关exit0、cleanup passed，精确4ca路径及全部观察PID独立remaining为空，已即时释放QEMU。原始首错、API时间、PID/CPU、路由边界、清理及来源证明见2026-12-03-x64-4ca-production-47*；重叠编译由调度报告，未据此证明因果。

授权专属去重已独立提交de725506b，未部署到4ca：drivers/mod.rs仅Auggie两个hunk，可用性使用函数内本次reviewed_agent_command生成的固定config，只查绝对/规范普通launcher、--acp与空env；实际launch仍完整verify_host。配置分支保留driver.verify对同一profile的完整检查，无await后仅Auggie进入pub(super)已验配置助手；原公开configure、直接configure_linux、其他适配器仍走原完整验证，布局派生和真实spawn的独立核验不删。新增两项独立Rust边界测试（发现不授权、重定向/参数/env拒绝、原公开入口及派生安全门保留），未运行Cargo/Rust测试。任务2提供的25遍持久树/2遍私有树与本改预计减少2+2遍均为静态调用链估算，绝非实机哈希计数。后续统一构建涉及llm-runtime及下游网关。

第48轮经调度确认无重型窗口后已独立启动：保持4ca/e916字节与三SHA不变，仅使用新auggie-round48输出目录，内部production-47文件名保留并在归档时区分轮次。附加观察器以实际fixture父PID/start为根，每2秒只读其网关/供应商后代CPU、进程IO数字、NNP/seccomp与等待状态，不访问API、不续grant、不更换身份或扩资源；观察器SHA c6789553ecc3b7b1d2ece35b3d1266cd569f27d6ea0d96f7c914348708ee4a98。仍保持选模180秒和原全部权限/期限；结果待实际取证，未抢跑下一编译或部署去重源码。

第48轮实际选模129.083秒成功，已即时报告调度；观察器根PID44720/ppid44719/start2417948、正式网关44834/start2429970。两次外部观察均见选模started，样本elapsed256.260→339.768秒，CPU105.11→189.22秒（+84.11），逻辑rchar增加6,866,789,652字节、物理read_bytes仅增加5,296,128字节，说明该观察段主要CPU受限，但不是具体函数栈或哈希遍数实测。原4ca与选模180门控不变，de725去重未部署。

首轮真正取得13条相同闭集拒绝：phase=before_credential、reason=provider_missing、status=403；session/new已响应、prompt已发，上游认证目录GET1、推理POST0。这把边界缩到当前provider目录缺失、读取凭据之前，不是upstream_target、请求模型字段或120秒deadline；TTL300具体因果仍交共享grant生命周期证据，不因相似现象与AionRS硬并。本轮没有额外模型目录GET/续grant。重复拒绝已足够完成诊断后，核对父PID/ppid/start完全相等，再只向本fixture发送SIGINT收束重试；操作记录独立保留，不冒认自然流完成。原夹具stop API0.293秒返回cancelled=true，chat447.029秒返回取消，turn447.069秒；最终report interrupted/blocked、exit130，不是原取消用例或模型通过。

两网关均exit0、gateway_cleanup passed，观察器身份剩余为空，另按精确4ca路径及全部观察PID复核remaining为空，已即时正式释放QEMU。340份2秒只读样本共6个归属身份完整压缩保存为observer.json.gz，原JSON SHA与两份选模样本见observer-summary；实际observer脚本、e916未改字节、API/闭集标签、操作中断及独立清理见evidence/auggie/2026-12-03-x64-4ca-production-48*。内部producer的47文件名/round字段按原字节保留，归档轮次48由外层目录和provenance明确区分。任务保持待回归，需共享当前provider/grant修复和统一重建后再验证完整模型/恢复/MCP；没有运行Cargo、使用账号或放宽权限。

de725合批的第49轮完整入口已离线冻结，仍沿用auggie_qemu45.py历史路径，实际输出production-49，固定源码de725506bb138fbee0a833681e4982598594f273和十份关键源码/清单SHA；脚本SHA为19778d79088d454bdf6a20cf4568cc718f3523655a1deb20858ec696ba640cc7。交付时仍强制显式传入三个已审manifest SHA，逐文件核验，无旧产物回退。同37成员、默认0002、正式选模180、首次POST前600/之后工具180、传输660、真实stop15及模型释放后30均不变；原模型多轮、恢复、真实工具/独立计数/原ID、两个撤权HTTP零与隔离/清理断言完整保留，旧冷装成功仍分轮引用。

新增纯被动HTTP时间线：只在既有认证models GET或推理POST实际到达时记闭集验收阶段、单调时间、到前次认证GET/成功完成GET及首次成功GET的间隔，并记录HTTP状态与响应是否完成。首个推理POST独立标记，覆盖选模、首轮、后续挂载选择/执行等阶段；原全部原始HTTP计数仍单独保留，未认证/其他路径不会伪造成功目录事件。仅当真实认证HTTP2xx完成且与前次成功目录GET间隔确实超过300秒，才写该观察标记；不主动GET刷新、不续grant、不人为等待超过300，也不把间隔或成功响应命名为TTL过期/续期归因。14项纯Python通过，help和实际Rust闭集标签比对通过；模拟305秒的单元数据不是实机证据。准备记录见2026-12-03-de725-passive-model-timing-readiness.json。未运行QEMU/Cargo，不占任务6旧4ca窗口，等待正式三件套交付后再运行，不以尚缺运行条件占用资源。

第49轮已真实执行de725/e916后续306冻结入口19778d及交付三SHA，默认0002、新私有根37成员完整发现/校验，无主动目录刷新或强制等待。选模115.834秒；首轮226.343、续轮359.476、取消425.542、取消后继续212.447、重启重放恢复218.590秒，相关原操作断言均完成。真实stop0.154秒返回cancelled=true且原15秒条件通过；取消模型响应未完整完成，在时间线中如实标记。两组实际工具交互481.005/440.216秒完成，原生/选中技能读取、两工具目录、独立受限stdio read_probe批准1/拒绝0、execution_count与四个不同原调用ID断言均有实际候选回执，不是模型文本推测。

被动时间线实际观察到自然目录GET在317.937、357.154等超过300秒间隔后认证HTTP200完整完成；首次推理POST在新GET后4.367秒到达并HTTP200完整完成，距最早成功GET322.304秒。没有因此声称唯一TTL机制归因。全轮模型端观测9 GET/19 POST，全部认证；但整轮在审查撤权零HTTP断言失败：原拒绝断言返回true、推理POST增量0，上游总HTTP增量却为1。新增请求明确为review_revocation阶段的models GET，elapsed2992.897秒，距前次成功GET344.486秒，认证HTTP200且响应完成；撤权chat126.719秒后返回error。原零HTTP要求保留，不把合法目录发现从计数中排除或偷偷续grant。模型key撤权因首错中止，未到达，不计通过。

标准回执error=approval/assertion_failed、exit1、offline.failed；驱动在后段异常前没有返回结果字典，所以标准phases将前段保留为blocked/not_run，不能将操作完成记录改写成正式全阶段passed，严格候选也不宣称通过。gateway_cleanup passed、三个网关exit0；精确de725路径及全部观察PID独立remaining为空，QEMU已即时正式释放。未使用供应商账户或Cargo。原始标准报告、候选物理计数、阶段时间、完整被动时间线、压缩API事件/原JSON SHA、源脚本、首错及清理见evidence/auggie/2026-12-03-x64-de725-production-49*。

已将最小共享顺序缺口交调度：固定de725的prompt.rs先resolve_model_for_options/Discover，再构造StreamInput；stream.rs的provider查询也在acp/request.rs的prepare_stdio_mcp_launch/current review验证之前。需要在已认证网关turn取得当前选中MCP审查后、任何可发网络的模型发现之前做复用的只读前置拒绝，原后续launch/request审查保留；本任务未并写共享入口。静态源码SHA和边界见static-ordering-boundary.json，不冒认运行函数栈。任务继续待回归，尚须该顺序修复及完整撤权/最终回归，不删除任务卡。


2026-12-04 静态核对了 f43022f7dd。Linux Auggie 的 `session_model` 请求进入通用 runner 前，先用当前会话、租户、项目和工作区解析受信的 agent 默认选择，并读取项目与已提交挂载的 MCP 审查。缺失、失效或撤权在进入模型目录发现前返回错误，后续配置、relay 和工具调用的当前审查仍生效。b9171ff44a 扩展到 AionRS 时保留 Auggie 分支。第49轮的审查撤权请求最终被拒绝，处理期间产生了一次认证目录 GET。已归档调用链和实机首错供对照。

第50轮入口沿用 `scripts/acp_skill_coexistence/probes/auggie_qemu45.py`，其 SHA 为 `0e1fefff7c66decfdd458cb6fcaf73c085382094a7c6a45652e415ccfcc4402a`。按现场交付的完整提交传 `--source-commit`，当前固定 f43022f7dde64ece1e38ab395d85c5704b0ac65b 和 b9171ff44aa258e2ce9c3022032138a7d49472a4，每版逐一核对14份源码或清单及 `--binary-sha256 SHIJU_SHA ACP_SHA AIONRS_SHA`。使用同37成员候选、全新私有输出目录、真实网关、默认0002、原有期限和被动HTTP观测。

可先用 `--scope review-first`。它执行正式发现、真实首轮和完整批准/拒绝工具回合，核对受限stdio计数1/0与四个不同原调用ID，再按原顺序禁用审查、确认拒绝和零总HTTP、恢复审查、删除模型key并再次确认拒绝和零总HTTP。两条撤权各记总数、GET和POST，结束验证网关清理及观察过的进程身份。定向回执 `production-50-review-first-result.json` 仅覆盖实际运行的阶段。随后用另一个新输出目录运行 `--scope full`，重跑同样的撤权并补齐续轮、取消、取消后继续和重启回放。第49轮的其他成功效果只作对照。离线16项Python测试、help和两份源码固定值核验通过。实际验收等待同源共享三件套及独占窗口，任务仍待回归。准备记录见 `evidence/auggie/2026-12-04-review-preflight-readiness.json`。

第50轮正式交付源已确定为 `4bdcabac7a0427475bb4d79d395e966e81106b68`，入口现仅接受该完整提交。逐一核对14份关键源码/清单，均与先前已审 b9171ff44a 完全一致。最终脚本 SHA 为 `1d85b2a4715b88e1e3e75ff16905ec243ceb1b5a22d6702f980e0360b916b9a4`，两个运行作用域及显式三制品摘要校验保持启用。16项定向Python测试及入口帮助检查通过，源码摘要见 `evidence/auggie/2026-12-04-4bd-final-regression-source.json`。实际运行等待三件套摘要和独占窗口。


第50轮定向实机退出1。4bd三件套由宿主、交付清单和客体实际摘要三方核对，夹具执行SHA为 `1d85b2a4715b88e1e3e75ff16905ec243ceb1b5a22d6702f980e0360b916b9a4`，客体默认0002。正式选模155.256秒成功。普通首轮 chat 在2.182秒返回 `chat.failed_turn_persisted` 和 `chat.error`，无 `chat.step_start`、ACP 协议边界、中继拒绝标签或推理POST。整轮唯一上游请求是选模期间完成的认证目录GET200。真实工具及两条撤权均未到达，完整模式仍待运行。标准回执首错维持 `session_model/assertion_failed`，冻结夹具只保存了 `unclassified_runtime_error`。两个网关退出0，正式清理通过，独立复核无所属进程、客体活动产品或Rust进程，也无本租户临时验收根。已正式释放QEMU。证据见 `evidence/auggie/2026-12-04-x64-4bd-production-50-review-first*`。

共享源码排查定位到上下文顺序。普通网关入口可能在没有继承或媒体认证工具上下文时进入 runner，f430 前置检查立即要求该 task-local 上下文。原 session-engine 路径在解析模型后才建立正常的 admitted context，并在执行 ACP 前安装它。此差异与第50轮的早期失败吻合，具体拒绝分支仍缺运行标签。已交共享所有者核对已授权会话/项目作用域的传递，维持目录发现前审查和未授权请求拒绝。专属夹具现从固定报错提取闭集标签，仍只保存标签。新增后17项Python通过，后续夹具SHA为 `eb3145f4728bf820ade11094527bd71e5d750f90e8bd4aa09c3724a1712b64bb`，第50轮归档仍保留实际执行字节。任务保持待回归。

第51轮已冻结 `19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2`，核对20份关键源码及清单。共享修复从网关已授权且预留的会话取项目范围，在模型目录发现前复核会话归属、规范工作区及当前 MCP 审查。新增闭集拒绝标签，18项夹具测试通过。等待同源三件套和独占时段。先用 `auggie-round51-review-first` 验证真实工具及两条撤权均为零上游 HTTP，再用 `auggie-round51-full` 补齐完整回归。两轮使用独立私有根。第50轮原始实机失败证据继续保留。

第51轮 AMD64 定向实机在临时根内选模及普通首轮成功。首个工具回合5个认证POST 200后出现9个422。第一个422发生在受审读结果返回与下一次计数工具调用之间，确切断言尚未捕获。第49轮同夹具的14个工具POST均成功。已用固定本地样本复现三种可见422差异，为下一轮增加首个拒绝的固定断言标签，20项Python测试通过。实际批准与拒绝的同ID完整验收及两条撤权仍待回归，未运行完整范围。网关和私有验收根清理已复核，QEMU已释放。

第52轮 AMD64 定向回归通过。使用同批19a2三件套复量、37份候选、默认0002及新私有根。普通首轮和实际批准、拒绝工具回合均完成，stdio计数1/0，四个不同原调用ID已核对。MCP撤审和恢复审查后的模型密钥撤销分别拒绝，实测总HTTP、GET和POST全部为0。两个网关退出0，复核18个身份及受管临时根已清理。原始第51轮失败回执继续保留。已启动独立新根的 `full` 回归覆盖续轮、取消、取消后继续与重启恢复，任务仍待该回执。

第52轮 AMD64 `full` 独立回执失败。普通首轮、续轮、停止0.928秒、取消后继续和重启回放均实际完成。随后挂载配置、建会话及挂载选模的目录GET200已观察到，选模PUT在客户端180.373秒未获HTTP状态，挂载工具和两种撤权未到达。网关最后中断超时退出-9，清理回执失败，独立检查17个进程身份和私有根均无残留，客体OOM计数0，QEMU已释放。定向通过回执和完整失败回执分别保留。静态可见双重完整树验证，旧进程时钟节流使失败区间缺CPU证据。第53轮夹具新增按身份的重启采样及选模前后CPU/IO快照，22项单测通过。待独占时段，在无重型构建重叠的新私有根按原150秒服务端、180秒客户端及15/30秒行为断言复验完整范围。
