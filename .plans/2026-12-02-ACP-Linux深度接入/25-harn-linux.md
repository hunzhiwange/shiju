# 任务 25 · Harn Linux 前序接续

状态：ARM64 实验网关首轮及原读取 ID 已通过。低输出上限的 422 和续轮使用旧原生 ID 的首错已修正源码，待新网关验收低上限、可信文本续轮、取消和活动撤权。AMD64 独立双构建及完整内核 Worker 待验，生产门控关闭。

用户已允许从模型连接任务 60 扩到本前序。遵守现有公共计划和本轮 do-task-plans-speed：不执行 Cargo、单测或实机验收，不发布、不改线上配置。

## 本次交付

- 固定 `4914194ae9f56b0046210ca90ef6f927988e727e` 源码归档、锁文件与 Unix 转发补丁。`build_linux.py --prepare-only` 可独立准备源码，无 Cargo 或原生程序调用，失败不发布目录。
- 在已有 ARM64 Linux VM 上实际完成准备，退出 0。路径 `/tmp/shiju-harn-task60-prepared/source-v6`，包含源码与 `prepare-receipt.json`，明确 compiled=false。没有可执行引擎摘要或 Rust host 验收。
- 原生 HTTP 模型客户端限定私有 Unix socket、固定 origin，无代理/重定向/非法配置回退；原生启动在运行时前读取私有配置并同步锁住 exec。
- 安装/发现实现已落地，但引擎审查与原生安装审查列表保持空，正式 host discovery 不开放。不得从可编辑收据自授权。
- 独立只读 Worker API 复用现有 Bubblewrap/threads-only supervisor；宿主控制桥保留读请求 ID，限制会话、路径和取消，明确拒绝写入、恢复及 MCP。新 Worker 尚未接入 AcpClient 正式选模路径。
- 已写相关 Rust/Python 单测，未执行。新入口与固定摘要见 [详细证据](../../docs/dev/acp/model-connection-acceptance/linux/harn.md)。

## 后续实施与统一回归

1. 对受影响 `acp-agent-registry`、`acp-host-io`、`llm-runtime` 与网关验收目标执行槽位定向回归；Harn 源码的新增测试在固定源码工作目录另行串行执行。Python 准备事务与既有候选探针测试留到同一轮执行。
2. Cargo 获准后按固定配方生成两种 GNU 原生引擎，记录独立摘要、Rust host、退出码和实际断言数。通过 Worker 验收只读两轮、原工具 ID、取消、撤权与进程回收；完成冷安装和失败重试。
3. 将只读 Worker 接到正式 AcpClient/受管 profile 生命周期，禁止通用 spawn 绕行；按实际回执由共有所有者接入正式 Linux driver。恢复与批准写入分别实施后再回归；MCP 挂载继续独立审查。
4. 不以本次源码准备或编写的单测冒充原生回执，不填假引擎摘要，不提前提升生产支持。此卡与任务 60 保留到对应范围完成。

## 条件式正常入口接续

正式模型驱动与 ACP actor 已消费只读 Worker，先前第 3 项中的只读客户端接线现已实施。独立引擎摘要、安装审查、只读模型隔离审查必须同时满足，三张审查表仍为空，不提升生产能力。请求关闭及撤权由 actor runner 等待 Worker 清理后关闭私有转发并撤销绑定。只接受已绑定 Chat；写入、MCP、恢复继续拒绝。本轮只写实现与单测，不运行 Cargo、测试或实机验收；不重复前序制品准备。详见模型连接证据最新章节。

## 2026-12-03 排队接续

仍为待回归。已重读任务 60 的 ARM64 真实准备收据，并核对固定归档、锁文件和 3 个补丁摘要。轻量定向 Python 6 项通过，实际准备树的 4 个 Rust 文件只读语法检查通过。未运行 Cargo、原生引擎、QEMU 或实机网关。现有 ShiJu 三件套可用于闭门的负向诊断，两架构 v6 引擎仍需独立新编和审查。预计 ARM64 热 slot 1，AMD64 独立构建资源和 QEMU 按安排申请。具体宿主、依赖、命令及未验的批准写入、MCP 和恢复门槛见 [双架构回归准备](../../docs/dev/acp/mcp-acceptance/linux/harn.md#2026-12-03-双架构回归准备)。

## 2026-12-03 ARM64 重型时段

修复前 v6 固定源编译退出 0，原生版本、ELF、动态库闭包、权限及摘要实测通过。Worker 目标编译退出 0，20:50:25 独立核对 ARM64 槽 1 释放。独立 Worker 启动、隔离与拒绝边界已观察，首模型请求前 reqwest 初始化 panic，4 次各命中 1 项均退出 101。固定 Unix HTTP 客户端已修为显式空 TLS 信任根，补丁重计 SHA；ARM64 修复配方实际准备退出 0，Python 6 项通过。修复后引擎未编译，等待新时段复跑。AMD64、正式网关与账号均未运行。保留任务卡和生产门控。[ARM64 证据及命令](../../docs/dev/acp/mcp-acceptance/linux/harn.md#2026-12-03-arm64-原生构建与-worker-首错)

## 2026-12-03 ARM64 修复后复验

ARM64 v6 修复版构建和引擎/ELF/库闭包核验通过。第一次复用探针实测进入模型，旧 TLS panic 消失，第二轮因缺完成确认的夹具回应而超时。增量补齐探针后，同一 ELF 通过 1/1 测试，5 次认证 Chat、两轮、原工具 ID、取消和进程/中继清理均实测。引擎和探针编译结束分别于 22:24:53、22:27:13 确认物理槽 1 可用。仍待独立制品审查、正式网关与 AMD64 验收，生产门控保持。 [复验记录](../../docs/dev/acp/mcp-acceptance/linux/harn.md#2026-12-03-arm64-tls-修复复验)

## AMD64 准备与三项独立审查证据

AMD64 仅准备。使用现有联网 Rosetta 容器和已核验的 x86_64 GNU Rust 1.99.1，独立源码、许可、审查及空 Cargo home 均已就绪，未运行 Cargo、QEMU、网关或供应商账号。获配时唯一构建入口及实际输入收据见 [AMD64 构建前准备](../../docs/dev/acp/mcp-acceptance/linux/harn.md#amd64-v6-构建前准备)。本轮 ARM64 已实测的是独立受限 Worker，双架构正式网关验收均未开始。保留以下相互独立的回执要求：

1. **原生引擎摘要 `reviewed_engine_sha256`**。逐 GNU 架构冻结源码、锁文件、补丁和工具链摘要，完成独立构建与计量。记录引擎 SHA、实际版本、ELF 架构与解释器、所需 GLIBC、完整依赖闭包、归档成员、权限与链接数。独立复量必须与拟授权制品一致，保留构建及计量原始回执。可编辑 build receipt 或另外一个架构的 ELF 无法单独授权。
2. **宿主安装 `reviewed_install_targets`**。使用正式安装路由在全新、非 root 原生宿主核对公开冷安装、私有暂存与原子发布、实际默认发现及入口再次校验。包含一次中断或失败重试、幂等安装，以及改动摘要、错误架构和链接重定向拒绝。安装后独立回读全部制品摘要，对照独立计量和该次正式安装回执。
3. **只读模型 `reviewed_model_targets`**。从正式网关的能力查询、固定入口发现和绑定 Chat 选模进入 AcpClient/Worker，实测两轮流式、审批范围内读取的原 call ID、取消、撤权中止和进程/relay 清理。核对错误来源、错模型/绑定、Responses、创建带 MCP 会话、写入和恢复在各自边界拒绝。每架构分别记录真实请求/回执计数、隔离观测和清理。ARM64 的 5 个合成 Chat 请求是这一步的 Worker 层证据。

门控当前要求同一目标三项审查同时满足。正式链路先由调度配给专用验收环境及对应候选审查输入，核对完整独立回执后再决定是否登记生产锚。AMD64 暂无 ELF，完整 QEMU 原生内核验收与正式网关继续排队。

## 2026-12-04 AMD64 候选与正式闭门回归

AMD64 Rosetta 固定 v6 构建退出 0，实际版本、ELF、库闭包、归档及权限检查通过。Worker 探针编译退出 0，登记 1 项，未启动 QEMU 或执行测试体。AMD64 `/work` 槽 1 于 10:21:32 确认最终释放，无活跃构建进程。两架构归档正式网关各完成 12 项断言与 3 次预期拒绝，清理通过。整体报告仍未完成，正向安装、选模及模型流均未进入。ARM64 直接 Worker 已有合格回执，本轮复用。实际候选 ELF 含私有构建路径，须消除差异并独立重建确认一致后才能登记生产摘要。保留任务文件，等待 AMD64 QEMU、独立摘要及正式正向网关，不开放任何生产门控。 [候选与正式闭门证据](../../docs/dev/acp/mcp-acceptance/linux/harn.md#2026-12-04-amd64-固定-v6-候选)

## 可复现制品与公开安装接续

原 ARM64 冷候选编译耗时 746 秒，公开安装路由的预算为 310 秒。新入口改为校验同架构受审预构建目录的七个文件，并以不覆盖目标的原子重命名发布。候选收据、许可均需逐文件独立摘要，原生引擎、宿主安装和只读模型三项审查仍须具备。独立构建配方固定 Rust 1.99.1、清理环境并映射源码、缓存和中间产物路径，遇到输出仍含私有构建目录即停止。候选文件显式落 0600 或 0700。

定向 Python 12 项通过。ARM64 在 `umask 0002` 下完成真实固定归档准备和 `rustc -vV` 核对。新增 Rust 安装用例已写，Cargo、Rust 测试、新候选 ELF、QEMU 和正式正向网关本轮 0 项。下次获配槽位后，每架构先做两次隔离构建并逐文件复量，再用同架构复量的制品补宿主安装与 Worker、网关绑定回执。生产表继续为空，写入、MCP 和恢复继续独立卡门。 [实际记录和待执行命令](../../docs/dev/acp/mcp-acceptance/linux/harn.md#2026-12-04-可复现预构建安装)

## AMD64 QEMU 短窗口

北京时间 11:05 宿主内存压力连续两次为 WARN，按调度要求立即让位。未启动 QEMU、未传输制品或运行探针，本轮 AMD64 内核断言 0 项。下次宿主恢复正常且获配独占窗口后，复用原 v6 ELF 与已编译 Worker 探针，单项有界执行。 [资源检查记录](../../docs/dev/acp/mcp-acceptance/linux/harn.md#2026-12-04-amd64-qemu-短窗口预检)

## AMD64 QEMU Worker 对照

宿主恢复正常后，在完整 x86_64 内核验证两个候选文件摘要。首轮单项退出 101，Worker 拒绝 0775 祖先。迁入可信主目录后的有效复测命中 1 项、通过 0 项，47.27 秒退出 101，首错为 Worker 断开。独立观察到 Bubblewrap 两层 PID 命名空间及 `NoNewPrivs=1`，未观测到 Harn 原生进程或双层 seccomp。进程和中继均清理，12:09:42 已交回 QEMU。仍待原生首错取证、成功的 AMD64 Worker 回执、新配方双架构复现与正式正向验收。 [内核对照与回收记录](../../docs/dev/acp/mcp-acceptance/linux/harn-amd64-worker-qemu.json)

离线核对后，优先验证旧 892.82 MiB ELF 在 `-m 1792` 客户机被整份复制进 Bubblewrap 默认 tmpfs 的容量边界。现场只有 Worker 读端 EOF，缺实际 `MemTotal` 与 Bubblewrap stderr，容量原因还需小文件和原 ELF 装载对照。两种装载均使用不存在的执行标记，保留 stderr、退出码和实际内存读数，之后才视结果重跑原 Worker。未再借用 QEMU 或启动编译。 [精确复验命令](../../docs/dev/acp/mcp-acceptance/linux/harn.md#退出-101-的离线判读与复验命令)

## 候选调试信息剥离

Harn 专属配方升级到 `harn-v6-remapped-2`，使用固定 Rust dev 配方禁用生成调试信息并剥离残留调试节。旧 AMD64 ELF 调试节占 35.50%，离线诊断副本由 892.82 MiB 降到 572.21 MiB。原 ELF、新诊断副本和两次 QEMU 日志均保留。定向 Python 13 项通过，本轮无 Cargo 或原生运行。新配方双架构独立复现、原生版本与库闭包、AMD64 Worker 及正式正向门控仍待回归。 [离线剥离收据](../../docs/dev/acp/mcp-acceptance/linux/harn-amd64-debug-strip-offline.json)

## AMD64 tmpfs 与剥离 Worker 对照

旧 ELF 复制在同一 AMD64 QEMU 的默认 tmpfs 实报 `ENOSPC`，小文件到达执行标记。同源剥离诊断 ELF 通过原生启动隔离，实测两层 PID 命名空间及双 seccomp，Worker 单项 120.90 秒超时退出 101，具体 ACP 阶段未记录。物料继续单独留档，进程与 relay 均回收，12:26:36 已交回 QEMU。待新配方双架构独立重建，并补足单项流程分阶段回执及正式正向验收。 [QEMU 原生对照](../../docs/dev/acp/mcp-acceptance/linux/harn-amd64-tmpfs-control.json)

## Worker 分阶段定位接续

原单项 Worker 探针增加固定启动、ACP 请求与回复、relay 连接及认证请求、读取回调、取消和清理事件。默认预算仍为 120 秒，慢 VM 可由宿主显式选择 120 至 300 秒。超时仍失败并进入有界清理。未运行 Cargo 或 QEMU，旧 ELF 的 `ENOSPC` 结论和剥离版超时尚未定位的状态保持。 [阶段与复验命令](../../docs/dev/acp/mcp-acceptance/linux/harn.md#harn-worker-分阶段定位入口)

## ARM64 新配方独立复现

固定 `harn-v6-remapped-2` 在 ARM64 物理槽 1 低优先级串行独立构建，两次退出 0，七文件和运行库闭包摘要一致，引擎通过逐字节比较。用既有 ARM64 Worker 对新 ELF 实测，8.60 秒通过 1/1，两轮 5 次认证 Chat、原读取 ID、取消和清理均通过。14:10:30 已独立确认槽锁和构建进程消失并交回。生产签核仍需正式宿主与只读网关回执，AMD64 新配方与分阶段诊断另行排队。 [复现与验收回执](../../docs/dev/acp/mcp-acceptance/linux/harn-arm64-remapped-repro.json)

## ARM64 隔离网关正向准备

用独立复量的 ARM64 七成员和 1/1 Worker 回执制备单架构实验清单与完整固定快照。运行器覆盖公开冷安装、默认发现、幂等、缺包和篡改及链接拒绝，以及真实绑定的两轮、原读取 ID、取消、活动撤权与进程和 relay 清理。定向 Python 18 项通过，网关实验尚未编译或运行，生产表保留关闭。AMD64 待独立双构建及完整内核复验，沿现有分阶段入口接续。 [实验快照和复验命令](../../docs/dev/acp/mcp-acceptance/linux/harn.md#arm64-隔离网关正向准备)

## ARM64 隔离网关正式路径实跑

复量实验网关及三份内嵌清单。在独立 HOME、回环端口与配置下，正式闭门对照 9/9，实验冷安装 16/16、绑定选模 2/2。七个文件摘要、原目录 inode 原子发布、默认发现、幂等与四类拒绝均通过。修正标题导致会话提前提交的夹具后，选模 PUT 及读回通过。定向 Python 19/19。

首轮 SSE 报 ACP 初始化要求 Harn Linux 当前 full-access grant，合成端点收到 0 次 Chat POST。进程与目录扫描确认实验网关退出，未到达可观察 Worker、第二轮、取消或活动撤权。后续先接入经宿主身份与制品审查验证的受限 Worker 正式入口，再用同一 `approve_reads` 夹具复跑。普通原生启动、写入、MCP、恢复与生产审批继续分别卡门。未运行 Cargo、QEMU 或付费请求。 [首错与断言回执](../../docs/dev/acp/mcp-acceptance/linux/harn-arm64-gateway-experiment-result.json)

## ARM64 只读首轮复验接续

静态确认 `a545026427` 延后原始通用门控，并在客户端前核对活动模型身份、私有 relay、制品与 `ApproveReads`。另发现成品配置会把通用 relay 标记和技能根带到只接受启动引用的 Harn 专用客户端，已在 `c3d45446e` 修正并补定向用例。复用七文件制品与同一实验清单字节，快照已固定至修复提交。先按公开空草稿路线运行 `--first-turn-only`，要求认证 Chat、原读取 ID、只读绑定与清理。定向用例和新网关本轮未运行，生产审查保持关闭。 [固定快照和复验命令](../../docs/dev/acp/mcp-acceptance/linux/harn.md#arm64-只读首轮复验准备)

## AMD64 双复现与内核接续

现有配方归档的 SHA 与 ARM64 双复现回执一致。沿联网 Rosetta 使用已测的原生 1.99.1 工具链，只复用不可变输入和调度确认的物理锁。两次引擎编译独立准备和落盘，工作区缓存只给定向 Worker 探针。Rosetta 暂估峰值新增磁盘 12–18 GiB，首轮实测后重估。双份七文件一致后，完整 x86_64 QEMU 仅收新 ELF 和新探针，逐段记录启动隔离、ACP、认证 Chat、工具 ID、取消与清理。旧 `ENOSPC` 和剥离版 120 秒超时保留为对照。本轮未启动 Rosetta、Cargo 或 QEMU，AMD64 实测 0 项。 [现场命令与取证边界](../../docs/dev/acp/mcp-acceptance/linux/harn.md#amd64-双复现与完整内核验收接续)

## ARM64 修复版实验网关首轮实跑

复量交付网关和三份内嵌审批后，三次均从私有空根运行 `--first-turn-only`。末次安装 16/16、选模 2/2，另行观测到具有双 seccomp 的原生 Harn 与私有 relay，三条进程身份和 relay 均已清理。首轮一次 `chat.error`，Harn agent loop 返回 `provider_error`，合成端只有一次非 Chat HTTP，Chat POST 为 0，完成轮数为 0。私有 HTTP 拒绝细节仍未知，原读取 ID、两轮、在途取消及活动撤权未执行。未运行 Cargo、Rosetta、QEMU 或付费请求。 [固定实跑回执](../../docs/dev/acp/mcp-acceptance/linux/harn-arm64-gateway-readonly-runtime.json)

## ARM64 私有 relay 422 定位与首轮通过

仅回环的独立命名空间复现私有 `/v1/chat/completions` POST 返回 422，合成端只收到目录 GET。只把合成模型输出上限由 1024 改为现有 Harn 夹具的 16384 后，两次认证 POST 均为 200，原读取 ID 和首轮清理通过。已让 Harn 私有配置接收当前绑定模型的输出上限，共享 relay 校验照旧。未重建低上限修正版。完整实验的续轮请求命中原生 `session/resume` 与 `session/load` 的恢复拒绝，取消和活动撤权未执行。Python 20/20，未运行 Cargo、Rosetta 或 QEMU。 [闭集 HTTP 与续轮回执](../../docs/dev/acp/mcp-acceptance/linux/harn-arm64-relay-422.json)

## ARM64 同一网关会话可信文本续轮

独立进程观测确认首轮 Worker 已回收，续轮启用了另一 Worker，通用 ACP 层却取到旧原生 ID，按回执先试 `session/resume` 再试 `session/load`。正式只读 Harn 现复用网关持久历史和现有文本回放。每轮创建原生新会话，保持同一网关 ID 及当前模型绑定。旧原生记录仅退役元数据，避免按历史 PID 发信号。用例覆盖伪造历史拒绝、历史工具只作文本和保留原调用 ID。原生恢复和生产门控保持关闭，新增 Rust 用例待运行。 [接线与正式复验](../../docs/dev/acp/mcp-acceptance/linux/harn.md#arm64-同一网关会话可信文本续轮)

## ARM64 合批交接

隔离实验冻结至 `129c3c7fc65d2bd733a8196aa779d7724324b84b`，46 个源码路径及两个旧版本拒绝对照通过。独立 Worker 原回执和七文件继续复用，实验清单携带新源码修订并通过与 siGit v7 合批的制备对照。获配后编译一个含两份清单的 ARM64 实验网关，先跑 1024 输出上限首轮，再从新根跑完整两轮、取消、活动撤权和清理。网关、Cargo 与实机本轮均未运行，生产门控仍闭。 [审查接口与运行命令](../../docs/dev/acp/mcp-acceptance/linux/harn.md#arm64-续轮实验快照与-sigit-v7-合批)
