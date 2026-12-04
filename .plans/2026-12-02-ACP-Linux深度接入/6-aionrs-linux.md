# 任务 6｜aionrs Linux 深度接入

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】　依赖：批次 1

状态：待回归

2026-12-03：以任务 53 只读 Chat 基线统一接入 `SourceBuiltDerived` 固定源码构建、原生 ELF/库闭包、双次构建独立审查和受信打包 sibling 回执模板，消除桥接器摘要自引用。GNU 双架构审查图为空时继续拒绝发布与发现，候选可自主生成，不再列为用户前置。

已补原生 Write/Edit → 当前 ACP Host FS 活动会话/授权/no-follow → 成功后快照刷新；Edit 的 Read 前置、并发宿主更改、拒绝、取消结果未知和刷新失败均有明确状态。RustCodeGraph 由固定源码在真实独占源快照生成私有索引，禁网、源只读、索引/scratch 可写，支持当前 host review、原 call ID 一次性审批和撤权。引擎及图入口在读配置前 TSYNC 禁止后续 exec，保留共享第一阶段进程限制。

正式模型、挂载生产接线与独立 Rust/Python 测试已编写。真实引擎 + 回环上游驱动覆盖安装幂等、模型/流式续轮、取消、网关重启文本回放、原生/选中技能、写回续读、真实图源读取、批准、拒绝、撤权与清理。原生 session/load、fork、cli_local 不宣称支持，图是不可变会话快照。

按 $do-task-plans-speed 未执行 Cargo、单元测试或实机探针。仅做固定来源摘要、补丁无 fuzz 应用、源码树摘要及语法/差异轻量检查；两架构的真实行为、物理执行计数和供应商账号模型证据均未取得。依调度最新要求保留此任务并标待回归。完整原生双次构建 → 审查录入 → 重建正式入口 → 定向测试/正式网关顺序见 [Linux 验收记录](../../docs/dev/acp/mcp-acceptance/linux/aionrs.md)。

2026-12-03 统一回归首轮：调度授权定向 Python 验证，`test_aionrs_linux_*.py` 实际 12 例全通过（0.017s）；未启动 Cargo、供应商重编或实机验收。图补丁辅助模块改入 CLI 子目录，避免额外 bin 自动发现。继续待双架构原生回归。

2026-12-03 ARM64 统一编译修复：Linux driver 误用仅 macOS 导出的 `verify_bound_model_executable`，改用 Linux 专用 `verify_reviewed_linux_host_entry` 校验完整命令/固定参数及活动 Derived lease，非 Linux 用编译条件排除该调用。补充无参数/无环境覆盖的未受审命令拒绝用例；未并行启动 Cargo，等待原任务 1 继续共享构建。

2026-12-03 ARM64 原生阶段：共享三件套 `7311106d7` 摘要均通过，安装固定 Rust 1.99.1。真实 ELF 的 DT_NEEDED 包含 ARM64 loader，而 ldd 直接路径行无箭头，已修复受审系统 loader 的闭包计量并保留未知解释器拒绝；定向 Python 14 例通过（0.021s）。供应商两次构建由本任务占用共享重型时段串行推进。

2026-12-03 验收顺序修复：Chat、挂载和拒绝用例均改为无标题保留会话 → 持久选模 → 首轮，避免标题提前提交导致选模 400；独立 HTTP 序列用例覆盖选模结果不符时拒绝首轮。定向 Python 16 例通过（0.020s），供应商 ARM64 编译未中断。

2026-12-03 图源码缺口修复：ARM64 首轮 AionRS 引擎 release 成功（7m03s，SHA-256 `4059889e2066fae5d26fb9c769a13904510724625a0e006b3edd4378dee39357`），图 build.rs 因 Git 归档缺少 `.grammar-build` 失败。已沿固定 graph Git tree 补七个子模块 commit/归档 SHA，固定 Node 22.21.1（官方 SHASUMS 对照）及 tree-sitter-cli 0.25.10 双 Linux 架构工具摘要；私有工具路径和 HOME 生成，不用 npm、不继承缓存或调用方工具路径。两个全新 macOS 源目录真实生成的完整树均为 `beb31ab4abf92e0384608c5a39a9a25c9d329266ff0641f00b230177576464af`，不代表 Rust/ARM64 构建已通过。独立 Python 合计 20 例通过（0.017s）。ARM64 slot 1 已自动释放且无 Cargo 遗留，等待调度重新排队后重建完整双候选；真实授权仍单列。

2026-12-03 ARM64 续轮修复：新独立引擎再次得到相同 `4059889e…`，图准备因新增 target 参数被旧解压局部变量覆盖而失败；已重命名解压变量，新增外层 prepare → grammar 的目标传递、源码漂移拒绝及图依赖失败前不编引擎用例。完整 prepare（下载、补丁、七语法、固定生成器及完整树）在 macOS 实跑通过，Python 23 例通过（0.022s）。配方先构建图依赖再构建大型引擎，无新增缓存/路径回退。该轮 slot 1 已自动释放、无 Cargo 遗留；修复后仍需两份完整原生候选，不以两次局部 engine 观测抵扣。

2026-12-03 图补丁边界修复：ARM64 完整七语法与处理树校验已通过，图 Rust/C 编译发现补丁生成漏换行，`mod tests;--- /dev/null` 拼入 Rust 源。已分开文件标头，对补丁实际生成的四份 Rust 源逐个执行 rustfmt 非修改解析，并新增独立补丁新文件语法回归；Python 24 例通过（0.255s）。修复后 core 树 `e48b9505…`，完整图处理树 `fef61af905bc18ae83957490bbcd6cf7efd22c6cf10f8b69224ee0d576edcb68`。图前置使本轮未重新编译引擎；失败已退出、slot 1 自动释放，无 Cargo 遗留。仍待两完整原生候选，不将解析检查写成编译通过。

2026-12-03 复现边界修复：b6032 真实图编译成功（SHA `ce66e68e…`，仅基准四项系统依赖，无额外库）；ELF 预检发现 tree-sitter C 断言包含随机 Cargo home 源路径，不能独立复现，已保存完整图和预检 JSON，并核验 owner PID/命令后仅中断本轮任务 6，退出 130，slot 1 已释放。固定环境新增 CFLAGS/CXXFLAGS `-ffile-prefix-map` 与私有 TMPDIR，源码与缓存路径均归一；引擎/图输出若残留当前私有根立即拒绝。ARM64 两个独立最小 C 构建实测字节相同（SHA `08e1cc55…`），Python 25 例通过（0.303s）。该 C 证据不抵扣完整图/引擎双候选；两完整候选仍待重建。

2026-12-03 ARM64 制品阶段完成：固定源码 `424ae10677ef206bd21b8e2d991bf55bd290c1c6` 的两份完整候选均退出 0（469.779s / 468.748s），六文件 SHA 与独立回执模板全部一致；实际私有路径残留、ELF 与系统闭包验证通过。引擎 `69f598ad…`，图 `92a8e7da…`，复量后由审查脚本录入 aarch64 静态文件图/模板，配方摘要不变；AMD64 仍无审查图。slot 1 已释放，无新增 Cargo。Python 25 例通过（0.236s）。补齐无打包 companion 的单测条件、退役视图未知结果的中性提示；两项 Rust 变更待共享编译/定向测试。原生制品证据不替代正式网关安装/模型、技能、写回、图审批/撤权或供应商账号授权，故任务保留“待回归”。摘要与覆盖范围见 `docs/dev/acp/mcp-acceptance/linux/aionrs-arm64-source-review.json`。

2026-12-03 正式 ARM64 运行定位：`3e0055ac7` 三件套版本/摘要通过，使用已审 ARM64 engine/graph 和新 companion 重算回执（SHA `82212b2b…`），预置六文件的公开安装 POST 两次成功且字节不变；未跑空态安装/供应商重编。默认发现遇共享 `native=None` 回退，安装展示又误用 native 校验，已由调度协调任务 2。显式公开配置持久入口后，正式工厂成功换绑私有 Derived，但真实 Chat 在 ACP initialize 被通用 Derived 拒绝，上游 0 请求；没有将此失败记为模型通过。补 AionRS 专属受审 host bridge 启动器，仅活跃 Derived lease、当前 reference、私有路径、固定环境/参数可用，供应商/MCP 仍走原 Bubblewrap。新增 3 项独立 Rust 用例（未执行），Python 定向 34 项通过（新增实际 exe 摘要、当前网关祖先链、私有 user/net/pid 和双 seccomp 过滤器观测的 5 项独立用例）。拒绝写入用不同内容，实际宿主文件未变才算拒绝有效。等待与共享发现修复集中重编；现有失败证据 ARM64 `3e0055ac7…/aarch64/aionrs-preloaded/attempt10.json`。预置验收入口明确区分公开发现、显式公开配置诊断、幂等安装与空态安装，默认发现失败不伪报通过。

2026-12-03 ARM64 5e23 正式复验：三件套版本/SHA 通过，严格默认发现已审持久绝对入口及 installed=true，预置六文件的公开安装 POST 两次成功且摘要不变（安装阶段 7 请求/7 断言/2 效果）。真实工厂换绑与 bridge 启动通过，发送 initialize 前宿主 actor 死锁；无参数 GDB 栈确定 event_client.rs 同一 struct literal 两次锁 Harn mutex，共享任务 4 唯一修复。相同 bridge 独立 initialize 即时成功。只向 exe inode 核验过的自有网关发 SIGINT，本轮 runner/网关/bridge 已退出，harness cleanup=passed。未触发 Cargo/供应商/空态构建；未将模型0请求或未运行工具记通过。证据 `docs/dev/acp/mcp-acceptance/linux/aionrs-arm64-preloaded-initialization.json`。继续待集中修复二进制后的正式回归。

2026-12-03 独立组件诊断：相同已审 bridge 的 session/new 在 fork 前拒绝，metadata-only strace 定位私有 home/快照根在实际 umask0002 下为0775；现改用显式0700 Builder，创建时即私有，不改全局umask，并补独立home/root与snapshot祖先权限断言；随后沿树检查补配置目录/文件、技能快照目录与MCP scratch在创建时固定0700/0600，新增整树私有模式与create_new拒绝复用断言（未跑Rust）。仅诊断子进程采用短私有/tmp和umask0077后越过该阶段，真实 bwrap/供应商exec发生，但Tokio1.52.3 signal/unix.rs:71 的 UnixStream 初始化被EPERM拒绝，exit101；已交共享任务4处理 AF_UNIX socketpair，继续禁止网络socket/fork/后续exec。长TMPDIR的Unix路径上限也交共享任务4处理。对照不计正式模型、工具或修复后默认环境通过。

2026-12-03 dc4e 默认环境：发现/幂等安装与initialize通过，session/new定位Aion自有MCP完整路径超过108字节；短私有TMPDIR、默认umask组件成功。长socket改用共享67d4无跟随目录FD接口，Broker/connector保持0700父目录、0600 socket、inode/UID/类型与撤权，补长路径/链接/替换/清理5项Rust用例（待跑）。短路径实际首轮模型1请求、预期文本/唯一done通过，在真实上游处理期间证明engine/bridge SHA、当前网关祖先、user/net/pid、NoNewPrivs与双seccomp；结束后观察时机误判已修。第二轮原生resume/load不支持保持如实声明，已沿既有Full纯文本机制补Linux受审SessionModel fresh-session；gateway在本轮append前按当前tenant查持久Info，校验原会话/项目/目录，复用可信history投影，客户端只提供最后当前user，不采其声称的历史。历史读取异常显式失败，无历史按首轮；历史工具为已执行文本、不恢复批准；fork原优先语义保留。新增6项Rust scope/replay/cancel用例待跑，Python34项通过。旧dc短路径+显式Full选项/公开UI历史读回继续诊断，不替代新默认正式证据。

2026-12-03 短路径分阶段收束：attempt8真实回环/第二轮/取消/取消后续轮/网关重启文本回放通过，属于显式Full+公开UI读回诊断，非新默认。attempt14-tools mounts/approval/cleanup均passed、gateway_cleanup=passed；宿主Edit/Write独立磁盘效果、拒绝内容未落盘，Graph真实源码nonce与原生/选中技能正文/引用均经实际工具返回，12原callID结果关联。两份不同Graph进程证明固定SHA、当前祖先、user/net/pid、双seccomp、ro源码/rw独占索引，记录身份并实际清理。物理函数counter未测；工具单跑跳过模型阶段，总退出incomplete属诊断范围而非产品清理失败。夹具修正cwd、技能目录和缓存Read范围；Python38项通过。新默认正式链路待e103aaf8b+585db1cec重编、空态安装/AMD64/授权仍未完成。分阶段JSON见aionrs-arm64-{loopback,tools}-diagnostic.json，保留待回归。

2026-12-03 x86_64非重型准备：专用Jammy Rosetta容器独立目录`/home/acceptance/aionrs-preflight/9ffed48cc`备齐14固定源/工具归档、官方通道与独立1.99.1 x86工具链（版本/host/ELF62/权限通过）、465锁定crate及1个锁定Git对象。未改/work或正在编译的1.100.1，未启动Cargo构建/fetch。离线语法准备在vbnet被SIGKILL，oom_kill=2，遵调度停止重试，只完成低内存下载；部分生成树不作完整候选。QEMU已停止，未为准备重启。双构建入口run-two.py已写好，复用/work slot1，但尚未执行，等待供应商独占时段及正式桥接器。最小命令与回执见Linux验收记录/aionrs-amd64-preflight.json。ARM64新9ff三件套仍待调度产出，不重复旧版诊断。

2026-12-03 x86准备迁移核验：新独立Lima/VZ的rootful nerdctl容器shiju-acp-amd64-lima已有同路径准备包和1.99.1。逐文件SHA/类型/大小/模式/UID/GID共5705条目完全一致（5230文件、1968072124字节），清单SHA c6101d9e…；根与祖先0700/10001，无链接，run-two.py固定路径/摘要未变。无需覆盖或重复传输，未启动Rust/语法生成、未写/work或1.100.1。旧Docker资料保留，新的待执行命令及完整迁移量记录于AMD64准备回执；仍待独占时段两完整候选和独立内核验收。

2026-12-03 ARM64默认正式预置验收通过：9ff三件套版本/SHA通过，固定原生候选按新桥模板重算，默认长目录/权限/发现，无任何诊断开关。attempt2离线退出0、64断言，模型首轮/默认续轮/真实取消后续轮/重启可信回放、HostFS批准磁盘效果与拒绝、技能/Graph、撤权和清理全部通过，cli_local如实不支持。两Graph worker隔离与摘要取证并清理，独立复核PID已不存在；12项原callID结果关联，物理counter未测。修夹具启动等待15→120秒，stop后仍独立15秒，5测试通过；预置报告明确full因真实供应商授权/空态安装未跑而blocked，6测试通过。原始报告SHA及scope纠正单独记录于aionrs-arm64-default-preloaded.json。未Cargo；AMD64/空态安装/真实授权仍待，保留待回归。

2026-12-03 AMD64首份完整候选通过：本任务联网Lima容器shiju-aionrs-amd64-build-9ff保持原离线builder不变，第一份exit0/2063.165s、六文件/ELF/闭包/路径检查通过。第二份图依赖下载TLS超时，118.261s退出，未编图；slot自动释放、无残留，当前让给ARM64合编。保留首份，465个锁定归档逐项复验并冻结0500/0400；只给原helper新建的私有Cargo home填未编译输入，原recipe文件/target独立性不变。恢复脚本及命令已归档，--prepare通过且未Rust；等调度释放再只重做第二份，不把首份当双构建证据，x86审查图仍空。

2026-12-03 AMD64双完整候选审查完成：首份2063.165s、第二份1641.805s均exit0；第二份仅锁定未编译输入，新graph/engine HOME/target，原配方文件未变。实测六文件map、candidate-review和三份ELF报告全部一致，源码/版本/编译器/闭包/随机路径检查通过；x86四文件pins+独立receipt模板录入，recipe仍8935401c…，不影响ARM。独立QEMU x86_64内核再验SHA并执行三版本均exit0。候选4与安装4定向Python通过。slot1已释放并抢先通知，无Cargo残留；新三件套需含x86图才能做默认正式链路，AMD64网关模型/工具/清理、双架构空态安装和真实授权仍待，不删除任务卡。证据aionrs-amd64-source-review.json。

2026-12-03 真正空态验收准备：新增独立HTTP脚本，绑定正式三件套manifest/companion及受审1.99.1字节，专属根起始无受管树+public installed=false，同ID进度、错ID不可读/不可取消、源码steps当前bridge、原子发布六文件/权限/ELF/回执/公开发现及两次不重编幂等。失败/取消保留根/DB/日志与attempt历史，同绑定--resume重试；公共物理slot1覆盖实际安装。时限沿910/2700服务端，客户端960/2800，对应469s ARM/2063s AMD实测，AMD空态需含164831bcf1。7个独立用例已写，只AST解析，未运行测试/版本/安装/Cargo；待调度给ARM独占空态时段，AMD新三件套先预置模型验收。

2026-12-03 空态脚本定向回归：获调度放行后只执行test_aionrs_linux_empty_install.py，实际7项/0.004s全部通过，无失败需修；未运行Cargo、版本进程、真实空态安装或源码构建。66717558b脚本及断言已准备到ARM，等待独占时段。

2026-12-03 ARM64空态实跑与诊断：原根首次在POST前证实无runtime但public installed=true，后续同根POST精确返回祖先不安全，均未源码编译且完整保留。实测共享acp-acceptance0775不修改，旧Stage新建自有acp-runtime0775；任务2处理公共判定/0700。显式诊断新根在HOME0700父+进程0077，真实公开冷source编译/发布/六文件与ELF/模板/权限/发现均通过，两次POST不重编且字节不变，Cargo实际身份/私有target/slot祖先取证、网关清理通过，slot已释放。engine日志4m15s，POST墙钟未单测，910s期限内成功。诊断保持false/exit1不冒称默认，错ID不可取消不等于真取消。9项Python/0.005s通过。证据aionrs-arm64-empty-install-diagnostic.json；待公共修复后默认冷装/真取消及AMD正式预置，不删除任务卡。

2026-12-03 ARM64默认真正空态通过：df2三件套SHA通过，HOME新0700父的全新根、普通0002、无诊断开关；初始public false/磁盘无runtime，公开真实source新编译与原子发布/root0700/六文件权限ELF模板/发现均通过，两次POST不重编且字节不变，passed=true/exit0、网关清理通过，slot已优先释放。engine日志4m57s，POST墙钟未单测，在910契约内成功。证据aionrs-arm64-empty-install.json。QEMU组件标准health约58.632s就绪正常退，8Python通过后仅ready_timeout=180接入ed7aae0ae/共享920，保留stop期限；164默认preloaded attempt4进行中。匹配ID安装取消、AMD模型工具与真实授权仍单列待证，不删卡。

2026-12-03 AMD64预置首错归档与后续准备：164完整源码+正常0002+ready180，安装7请求/7断言/2效果及CLI拒绝完成，原phase因后续异常未收束不改写；首个session_model PATCH/global/config收到服务端408，未chat/stream，精确请求耗时未测，cleanup通过。无后端进程已释放QEMU，停止旧164重跑，2207先配置单步/首错无载荷边界再默认全跑。包装器11与驱动5定向Python通过。AMD空态只读核对本任务VZ容器UID10001/1.99.1/SHA、完整/work/fixed/2207源及同/work物理槽；HOME新0700根0002/2700合同待正式三件套与独占时段。归档465仍只读，HTTP现无缓存参数不注入target；不把VZ当QEMU隔离证明，不删卡。

目的：打通 `aionrs` 的 Linux 正式安装、会话、适用模型来源及工具链路。

来源：内置 key `aionrs`，历史受审版本 `0.2.11`，对照 `docs/dev/acp/mcp-acceptance/aionrs.md`。

会话范围：只处理该适配器的发行物、配置与 Linux 行为。公共接线使用批次 1 的入口。

## 文件

- 实现与定位文件为 `crates/libs/llm-runtime/src/acp/model_source/drivers/aionrs.rs`、`crates/libs/llm-runtime/src/acp/skill_mounts/aionrs.rs`、任务 2 预接的 `crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/aionrs.rs`（需变更安装行为时）。
- 复用 `patches/acp-model-source/aionrs/` 和 `scripts/acp_skill_coexistence/aionrs.py`。修改适配器专属补丁与测试。
- 配套二进制文件为 `crates/vw-acp/src/bin/aionrs_acp.rs`。
- 新建 `scripts/acp_skill_coexistence/aionrs_linux_acceptance.py` 与 `docs/dev/acp/mcp-acceptance/linux/aionrs.md`。修改 Rust 行为时在对应 driver 下独立声明同目录 `aionrs_linux_tests.rs`。

## 实施重点

1. 核对仓库的 aionrs-acp 配套二进制与原生引擎身份，复用 `linux-mcp-call-id.patch` 和只读技能补丁。
2. 验证网关发现、技能只读、MCP 获批准后同 ID 续轮。任务 47 负责验证 DEB/RPM 实际分发该入口。
3. 用批次 1 的入口连接供应商实现，使安装或发现、正式网关创建会话和能力查询选择同一受审入口。贴合公共验收覆盖模型、流式续轮、恢复与取消、适用挂载和权限。逐架构缺证的组合明确拒绝，记录具体缺口。

## 测试计划

- 用下方单 key 验收先定位缺失阶段并复跑。修改驱动时先新增 `acp_linux_aionrs_` 用例，失败及通过运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_aionrs_`。若变化在供应商补丁或配置，用真实进程及本任务专属断言比较修改前后。已有行为直接复验。
- 两种目标架构各执行一次，输出按架构归档。

  `python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent aionrs --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/aionrs.json"'`

- 完成证据按架构和来源包含安装/发现、制品摘要、真实模型请求、多轮与恢复、工具批准与拒绝计数、子进程清理及明确不支持项。回环只替代模型上游和 MCP 服务。单列登录或授权验收结果。


2026-12-03 AMD64正式空态通过：2207三件套/工具链SHA核对，新0700根普通0002无诊断，初始public false/无runtime；真实固定源码HTTP构建、进度/错ID拒绝、六文件原子发布/权限ELF回执/发现、两次无重编幂等与清理全部通过，passed=true/exit0。engine Cargo18m12s，非整POST墙钟，在2700合同内成功；独立VZ仅证x86构建安装，不冒称QEMU隔离。物理/work slot1已释放。证据aionrs-amd64-empty-install.json。QEMU2207默认完整预置PATCH成功0.246s，精确选模PUT40.237s服务端408（客户端单独180s），未chat；清理通过并独立确认所有后端退出，QEMU释放。证据aionrs-amd64-preloaded-selection.json。等待ca3新二进制继续模型/工具/真实取消；匹配ID安装取消与真实供应商授权仍单列，保留待回归。


2026-12-03 QEMU a9默认真实两轮：同组三件套与完整源/41f5脚本SHA通过，0002/长路径/可信回放无诊断；PATCH0.642s、PUT106.644s成功，首Chat203.917s和续轮217.832s真实上游/唯一done/可信历史及engine/bridge SHA、祖先/隔离/双seccomp通过。原phase因后续取消异常未收束，保留原值。取消startup120断言失败，stop根本未发；该流156.972s不冒称精确upstream到达，恢复/工具/撤权未跑。exit1/cleanup通过，91份闭集进程采样最终空、独立完整ps精确筛选无后端，QEMU已交回任务8。证据aionrs-amd64-default-model.json。自有9fbd90dbc companion同次测量复用、935eab7ff availability最小专属hook均已提交，保留实际launch/活动lease完整验证；2 Rust用例未跑。慢QEMU夹具显式startup300/总3600，ARM默认120不变，只有真实上游后stop且HTTP+流结束共15独立计时；包装器15+驱动10 Python通过，无Cargo/未新实机，保留待回归。


2026-12-03 QEMU a9第二轮独立全套退出1：新完整源与固定夹具，0002/长路径/可信回放、ready180/startup300/总3600；安装7请求、两POST20.337/13.803s，PATCH1.525/PUT113.673成功，首Chat315.485s统一协议失败，有效上游计数0、fixture无错，认证前原始HTTP未计。仅采到bridge36178及网关34931，engine未采样不等于未执行；ready仅源码推断，本轮不计隔离通过。未后续/取消/工具，不挪前轮结果。cleanup通过，采样/独立ps为空，三个PID及start_ticks原进程均不存在，runner/观测器退出，QEMU已释放。20事件与完整来源见aionrs-amd64-protocol-failure.json。旧错误抹除无法确定根因，不与Auggie非2xx推定共因；vmstat OOM0，内核日志不可读。5b5d21363补无载荷分类与认证前fixture计数，12 Python通过、3 Rust用例未跑，无Cargo/新QEMU；新驱动951567e7，待新正式二进制继续，保留待回归。


2026-12-03 8de第三轮默认完整预置：实际37断言，因mounts首错exit1，保留原phase。首Chat132.853/第二113.285s通过；取消startup101.071s后真stop HTTP0.024、合并0.479s满足15秒，取消后139.688s、重启恢复144.412s及4次实时隔离检查通过。认证前GET3+POST5均匹配/status200。工具选模74.544后首Chat89.087s报ACP model connection is unavailable，上游/步骤/审批均0，Graph仅目录发现，写回/图函数/拒绝/撤权未到。17个PID/start_ticks与完整ps清空，cleanup通过，runner/观测器退出，QEMU已释放。见aionrs-amd64-cancellation-recovery.json。规范workspace与两个会话持久tenant/user/project/directory一致、模型active；内部task-local目录未观测。最后models GET到失败检测至少304.028s，8de的300秒grant过期空snapshot且Read不续查与时序吻合，待公共所有者同scope回归；未并写共享文件、不延长TTL/用旧grant。8de缺5b Rust分类，未Cargo/账号/新运行，保留待回归。


2026-12-03 续期修复后离线准备：新增只读闭集catalog窗口观测和显式tools-only expiry选项，原工具/HostFS/Graph/call IDs/批准拒绝/MCP撤权断言不变。正常只工具回归，不跨300秒不冒称过期通过；独立显式模式在正常公开挂载后静默305秒，真实后台GET重置窗口、总660秒，要求同授权新GET在首POST前，不发诊断GET、不改DB/授权/目录。默认整套及CI不等待，tools_diagnostic永不改写完整验收/退出码；工具通过后新根重跑整套及凭据撤权。四文件SHA与命令旗标见Linux记录，包装器17+expiry8纯Python通过，假时钟无实等/无QEMU/Cargo。等待b982+c0df4bbde1正式产物和窗口，未预判修复，保留待回归。


2026-12-04 旧4ca冷tools-only过期对照：静默305.001秒后工具入口+1.653秒合法新GET、+234.499秒首POST，不能当负续期样本，也不等于8de完整重启生命周期。现有Discover调用族已定位，精确调用堆栈未知。exit1/15断言，原首错AssertionError字面量丢失；376.392秒请求及240秒预算只支持待证时序假设，不冒称HTTP/socket失败。engine/Graph实时隔离只证身份，图函数/审批结果未到；cleanup与所有精确PID清空，QEMU释放。归档aionrs-amd64-old-expiry-control.json。新增可选工具首POST启动预算300，之后工具240/socket240/真实stop15不变，默认ARM/CI原240总预算不变；安全分类与先清理后等待保留首错。计时9+包装器19+驱动12=40纯Python通过，未新QEMU/Cargo。下一de725正式产物先完整同8de生命周期，不借旧对照填通过，保留待回归。

2026-12-04 de725 合批预检通过：实际发布归档三件套 SHA 与现场交付及构建清单一致，固定源码含模型目录续期和外发前连接重验。Auggie 同版已观察到审查撤权后额外目录 GET。AionRS 经过同一共享模型解析，且专属 MCP 审查晚于可能续查模型目录的步骤。专属夹具现在要求 MCP 审查和模型连接两个撤权回合都拒绝且上游任何 HTTP 为零，闭集索引与计数可从报告复核。模型驱动 15、计时 9、包装器 19 项 Python 测试通过。宿主预检未启动 QEMU 或 Cargo。de725 可验证生命周期及工具正向链路，严格撤权终验待共享修复合批。ARM64 已实测 64 项旧版默认完整回环断言及真实默认空态，待补共享变更后的定向撤权。匹配安装 ID 取消、失败后同根重试待独占资源，真实 Chat 供应商需要另获授权的连接与费用范围。保留待回归。

2026-12-04 正式复验固定为 `4bdcabac7a0427475bb4d79d395e966e81106b68`，包含 AionRS 前置审查及两种撤权零 HTTP 断言。源码归档已复算，15 项夹具与合同 SHA 清单已冻结。两架构四项受审输入与冷装回执一致，ARM64 两份留存候选实际六文件已重验，AMD64 接管 QEMU 后复量目标机文件。每架构按当前 bridge 重新展开模板，用完整预置入口一次覆盖工具、两种撤权及生命周期。各撤权独立复验原 HTTP 闭集索引、真实拒绝和零推理，保留原始 JSON 与进程清理证据。命令和参数见 Linux 验收记录。当前仅主机轻量预检，待本批三件套交付和独占窗口。

2026-12-04 共享修复 `19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2` 的 ARM64 正式完整预置通过。三件套、四候选、15 夹具摘要重新测量，用当前 bridge 展开回执。新 0700 HOME、0002 和所有默认预算，离线 exit0、67 断言。真实首轮、续轮、stop15 内实际 0.013 秒、取消后续轮、恢复、技能、实盘写回与拒绝、图函数及隔离、12 原 call ID 均通过。MCP 审查与连接两次正式拒绝，从原 HTTP 记录各独立核对 `[21,21)` 零请求，前段 GET2/POST19 全匹配 200。56 次采样，独立 21 个 PID/start 清空，runner/观察器退出0，无首错，ARM64 窗口即刻释放。归档 `aionrs-arm64-19a2-regression.json`。AMD64 同批工具和撤权待实测，真实供应商授权单列，任务保留待回归。

2026-12-04 AMD64 同版 `19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2` 正式完整预置通过。客体重验三件套、四候选和 15 项夹具，用本批 bridge 重算回执。实际 exit0、67 断言，首轮、续轮、真实 stop 0.809 秒、取消后续轮与重启恢复均通过。工具 10 批准和 2 拒绝保留原调用 ID，磁盘效果与真实 Graph 隔离结果通过。两条撤权均正式拒绝，原 HTTP 各 `[24,24)` 零次，前段 GET5/POST19 均认证 200。自然观测相邻成功 GET 间隔 317.4 秒且新 GET 早于挂载首 POST，未强制过期。301 样本、32 个独立 PID/start 清空，窗口释放，无首错。见 `aionrs-amd64-19a2-regression.json`。双架构离线正式预置及先前空态成功均已有独立实证，匹配安装 ID 取消与失败后同根重试待单独资源；真实供应商授权单列。

2026-12-04 ARM64 19a2 正式安装取消与同根重试已实测到源码下载边界。专属网络和临时目录允许回环代理挂起或拒绝首个固定 Graph CONNECT，网关和安装器仍是原非 root UID。两次匹配 ID 真实取消均收到官方取消回执，异 ID 不能查看或取消，安装器 PID/start 与连接已结束，公开状态未安装、受管暂存和活动锁已释放。一次独立 503 实际失败后同根新 ID 再次进入源流程。受审候选按当前桥接回执预置后，同根两个正式幂等 POST 和公开发现通过；未跑冷源码重试到发布。关键缺口是两次取消各遗留两棵构建临时目录，正常503失败未残留。保留原回执及命令，待处理临时目录归属、再复验；AMD64 安装取消和冷重试另排窗口。未启动本任务 Cargo 或 QEMU，未触 Harn 运行。供应商实测仅在授权后纳入单列证据，离线接入收尾不以付费授权为前置。

2026-12-04 修复取消时的安装临时目录归属。AionRS 和受管 Graph 的实工作根改入当前 Registry Stage，原缓存隔离、源码校验及构建路径归一保留，拒绝不安全 Stage 或 Graph 输出越界。配方 22e5eec0… 已按真实 helper 和两架构模板重算，四项既有受审摘要均未改；ARM64 两份旧候选四项实物复量一致，AMD64 与独立 19a2 实测记录交叉校验。本轮 56 项定向 Python 通过，含真实 SIGKILL 及父 Stage 清理、自然失败、路径拒绝。待新合批三件套用同一公开接口复验真实取消零残留，未启动 Cargo 或 QEMU。冷重试发布仍待单独时段。

2026-12-04 ARM64 931f 正式安装取消修复复验通过。真实首个 Graph 请求处两次匹配取消均为官方回执，受管 Stage、私有临时目录和安装器均无残留。实际 503 后同根新 ID 再入源流程，同一配置根设备号和 inode 没变。独立进程复查网关及两安装器均退出。只为预置恢复复用四项旧制品字节，配新 bridge 和新回执，两个正式幂等 POST 及发现通过。观察器处理 /proc 读时进程恰好退出的 ESRCH 后完成严格复验，原回执及失败观测均已归档。卡片保留待回归：新配方移动编译路径，仍需 ARM64 和 AMD64 各一次真实失败后同根冷源码发布，实测当前四项产物继续命中原受审摘要。若漂移则依法拒绝并复审。未启动 Cargo、QEMU 或付费模型。

2026-12-04 已准备 931f 双架构同根冷发布入口。固定源的原正式空态验收器保持原样。新入口持同一物理槽 1，先从实际固定 Graph CONNECT 收到回环 503 并保留原 HTTP 回执，退出清理、无发布后关闭代理，再原 state/config 设备号与 inode、同产物及工具链调用 `--resume`。六件套仍按当前桥接和原受审四摘要复量，差异按旧门控拒绝。ARM64 有正式三件套，AMD64 仍须同配方产物和 VZ 联网容器交付。独占时段重新核对目标盘、内存、槽及目标网络。只完成 AST、冻结八项 SHA 和历史回执核对，未运行入口、编译、Rosetta 或 QEMU。

2026-12-04 ARM64 931f 同根冷源码发布已实测通过。固定 Graph 源首次实际返回 503，原失败 JSON 保留。关闭代理后同 state/config inode 正式 `--resume`，真实 Graph 与引擎分别 nice15、`--locked --release -j1`，无预置。发布后独立复量六文件、原四受审摘要和当前桥接回执均匹配，默认发现、真实进度、异 ID 隔离及两次不重编 POST 均通过。总体 exit0，106 样本，原槽 1 与观测进程全部清理，未触 AMD64。归档 `aionrs-arm64-cold-resume-931f.json`。剩 AMD64 同配方独立冷发布后收尾。
