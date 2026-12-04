# Auggie 0.37.1 Linux 验收

2026-12-04 已完成 ARM64 和 AMD64 的 `session_model` 离线终验。双架构各通过九个适用阶段，均从真实 Auggie 和正式网关取证。需要供应商登录的 `cli_local` 仍记录为 `credential_unavailable`。

ARM64 正式第四十轮的 `exit_code=0`、`offline.passed=true`，清理通过。产物固定 `1086d4184bb87e5225e93eed16a1724575e27753`，三件套摘要逐一核验，夹具为冻结 `9dc3bbdd1`，使用正常环境与正式 Bubblewrap。实际首轮、续轮、取消、取消后继续、重启恢复及批准/拒绝挂载共七个 turn 均通过。19 个认证模型 POST、2 个模型目录 GET。原生及所选技能、两个真实 MCP 工具目录和原调用 ID 通过，独立受限 stdio 计数为批准 1、拒绝 0。禁用审查后所有模型 HTTP 增量为 0，恢复审查再撤模型 key 后 HTTP 增量仍为 0。计数发生在认证和正文处理之前。 [正式 ARM64 回执](evidence/auggie/2026-12-03-arm64-1086-production-40.json) · [来源与观测范围](evidence/auggie/2026-12-03-arm64-1086-production-40-provenance.json)

AMD64 正式第53轮的 `exit_code=0`、`offline.passed=true`，三个网关退出 0。固定产物 `19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2`。七个实际 turn 均完成，真实停止请求 0.261 秒返回。stdio 批准与拒绝计数为 1 和 0，四个不同原调用 ID 已核对。撤销 MCP 审查、恢复审查后撤销模型密钥，分别观察到零 GET、零 POST、零总 HTTP。本轮严格核对 37 个成员和生产发现，成员摘要与第41轮冷装及原生初始化所用制品完全相同。第41轮后续配置失败仍按原回执记录。 [正式 AMD64 回执](evidence/auggie/2026-12-04-x64-19a2-production-53-full.json) · [严格候选复核](evidence/auggie/2026-12-04-x64-19a2-production-53-full-strict-candidate.json) · [第41轮冷装回执](evidence/auggie/2026-12-03-x64-164-production-41.json)

已直接对保存的 ARM64 原始回执执行公共 `check_candidate`，严格候选字段全部通过，未重复供应商进程；[校验回执](evidence/auggie/2026-12-03-arm64-1086-production-40-strict-candidate.json) 绑定原始报告 SHA。阶段耗时包含受审启动，取消停止等待仍为独立 15 秒。

AMD64 新输入位于专用 QEMU 的 `/home/ubuntu/acp-acceptance/auggie-inputs-9dc3bbdd1`：618 个冻结源码文件、16 个双架构受审下载缓存均逐一 SHA 核验，目录所属用户且 0700，默认 umask 0002；未激活到旧网关。公共 runner 叠加 `ccd2fd03f164b734d3264d7f961bf528df1793e4`，SHA `a32a6dbe2c69de90fb01ba8a722b0d4d13e94864f771793e731801a7c9912f20`，第三次发现 GET 也等待 180 秒。b533 的服务端精确 GET 150 秒仍须新二进制生效。新三件套到达后入口为 `python3 -B /home/ubuntu/acp-acceptance/auggie-inputs-9dc3bbdd1/run-acceptance.py --binary-source <完整提交> --binaries <新bin目录>`；它先验冻结输入及三件套摘要，再执行同样完整断言和严格候选检查。

AMD64 `164831bcf17172c78591e72966876e83efa36f10` 第四十一轮已完成新私有根冷装/重发现、37 成员全部校验（147 断言/9 请求/4 效果）及原生 ACP initialize；随后配置准备失败，尚未到真实模型，清理也失败。[原回执](evidence/auggie/2026-12-03-x64-164-production-41.json) 与 [精确 PID 释放](evidence/auggie/2026-12-03-x64-164-production-41-release.json) 已保留，QEMU 已交还。独立 VZ Rosetta 第四十二轮仅做普通协议：相同三件套及真实37成员，GET defaults 14.179 秒成功，原样 PATCH config 30.040 秒 HTTP408，成员未改变；[定向回执](evidence/auggie/2026-12-03-x64-rosetta-config-42.json) 明确不是沙箱/模型或完整 x86 验收。配置代理名称校验重复触发运行时发现的 [静态调用链](evidence/auggie/2026-12-03-x64-config-validation-hotspots.json) 已交共享任务2修复；不降低安装/发现/启动摘要核验，不以延长客户端等待掩盖服务器408。修复后继续真实AMD64模型/MCP。

此前 ARM64 回归使用 `9ffed48cc9f5a81a3a9551c30ab07e60f4e57ce5`，三件套版本、摘要匹配，默认 umask 0002、正式 Bubblewrap 发现，无临时包装。旧 90 秒期限实际过短：无参数 GDB 栈停在受审树 SHA-256 校验，扩大启动等待的第三十一轮首轮/续轮实际为 94.840/105.256 秒，取消通过；第三十二轮重复普通续轮和取消通过，三个历史目录均 0700。取消后续轮已有 prompt 请求及响应，却没有新模型请求，仍失败。专属夹具改为启动等待 180 秒、传输 240 秒，取消停止 15 秒、模型释放后响应 30 秒保持独立；定向 Python 28 例通过。

MCP 缺失已定位并修复：供应商的 `PluginMcpConfigCLI.getPersistedServers()` 在存在 settings accessor 时重新读取空用户设置，覆盖此前从只读会话文件构造的服务器。固定 Linux 补丁仅在 restricted 分支移除该 accessor，保留只读投影，其他原生路径不变；不在 argv 传认证材料。双架构均从原固定归档及签名 Ubuntu 库重新装配，37 成员逐一匹配，新 `package/augment.mjs` SHA-256 为 `e50c003efb22ebd87b7c03b1b1a2e7d7af5dfa0a4f6ef39fca70dac1320d5597`。

AMD64 旧 9ff 网关第三十九轮仍在发现阶段失败，模型未达：真实安装成功耗时 211.474 秒，随后 installed 接口于 30.245 秒返回服务端 HTTP 408，清理强杀 -9；目录均 0700，内核 oom_kill=0。此处不是客户端等待或取消期限问题，原始 [请求边界](evidence/auggie/2026-12-03-x64-9ff-model-39-request-boundaries.json) 和 [独立首错/清理回执](evidence/auggie/2026-12-03-x64-9ff-model-39.json) 已保留。共享 b5330b4d96 对精确发现路由增加 150 秒预算；Auggie 夹具该 GET 客户端为 180 秒，定向 Python 31 例通过，实际网关验证等待下一批产物。

真实 ARM64 供应商独立 Unix 回环两轮均通过：工具目录两项均可见，各 3 个模型请求，批准读取 1 次、拒绝读取 0 次，计数读取各 1 次，实际 MCP 原调用 ID 匹配；核验私有 user/net/pid、双层 seccomp、Node 与执行锁映射摘要，无临时包装。该探针使用自有 Unix HTTP 计数夹具，不是正式宿主审批台账或网关验收，见 [独立回执](evidence/auggie/2026-12-03-arm64-mcp-settings-native.json)。正式 ARM/x86 MCP 仍需包含新固定补丁和清单的共享增量。可复用 `scripts/acp_skill_coexistence/probes/auggie_mcp_projection.py --candidate <候选> --launcher <受限薄入口> --output <回执>` 重现独立供应商路径。

第三十三轮独立 MCP 诊断实际 7 个认证模型请求，原生和选中技能读取通过；后续查明缺少下一工具的失败重试提前推进了夹具步骤，不能据此宣称 read_probe 获批执行通过，独立批准/拒绝计数与撤权仍未通过。诊断不替代完整验收，详情见 [阶段计时](evidence/auggie/2026-12-03-arm64-9ff-diagnostic-31-stage-timings.json)、[无参数 SHA 栈](evidence/auggie/2026-12-03-arm64-9ff-diagnostic-31-stage-stack.txt)、[取消续轮事件](evidence/auggie/2026-12-03-arm64-9ff-diagnostic-32-stream-events.json) 和 [MCP 失败位置](evidence/auggie/2026-12-03-arm64-9ff-independent-33-fixture-failure.json)。

| 路径 | x86_64 / aarch64 GNU 实现 | 双架构离线验收 |
| --- | --- | --- |
| 正式安装和双入口发现 | 固定归档、签名 Ubuntu 库闭包、37 成员清单；私有原子安装、重发现和完整树校验 | 安装重试、native initialize |
| session_model | Derived 来源合同绑定每请求 launch/linux；当前授权 workspace 只读快照、私有 Unix 中继 | 真实供应商进程、模型流式多轮 |
| 技能与 MCP | SkillLease 快照、只读 HTTP 投影、原 call ID 严格审批消费 | 真实批准一次、拒绝零次、撤权 |
| 进程和历史 | threads-only 第一阶段、N-API 同步 TSYNC 禁 exec；确认回收后提交历史 | 命名空间、双层 seccomp、取消、恢复与清理 |
| cli_local | 固定 loader/native wrapper，完整安装来源校验 | 无授权时记录 credential_unavailable；授权验收另列 |

## 2026-12-03 专属脚本回归

Python 3.9.6 定向运行 `test_auggie_linux_runtime.py`、`test_auggie_node_guard.py`、`test_auggie_ubuntu_closure.py`、`test_auggie_linux_acceptance.py`，39 例通过，零失败/跳过。公共 runner/平台回执检查及 Rust 构建由任务 1 负责，本任务未重复执行。

两台 Ubuntu 22.04.5 分别用受审 Node 24.22.3 和私有 Ubuntu loader/libraries 执行四个 Node 文件（session-model、linux-http、linux-launch、linux-mcp），使用 `--test --test-isolation=none` 保证测试进程持续使用该受审 loader。x86_64 和 aarch64 均为 21 例通过，零失败、取消或跳过。macOS 首轮只有 10 例执行、9 例 Linux 跳过；该结果没有计作 Linux 通过。

两种架构首轮均复现活动响应取消返回通用 Error：Node IncomingMessage 的中断在 Readable.toWeb 后表现为 ECONNRESET。已在 Unix 响应体显式传递 AbortError 并销毁上游连接，补充 reader.cancel 断连和普通传输错误保持原语义的用例，修复后各 21 例全部通过。新模块 SHA-256 为 `41247b78956bb7db59e97e7c08ef8c6e3c1999183c05687fac7b0b0e58cc4aa7`，已更新双架构安装清单并重新离线装配。

原始日志、环境与来源摘要见 [脚本回执](evidence/auggie/2026-12-03-scripts.json)。候选已暂存在各自虚拟机 `/tmp/shiju-auggie-unit-8c4edabf27-{x64,arm64}-1/candidate-v2`，37 个成员逐一校验；宿主对应 `target/auggie-linux-runtime/{x64,arm64}-regression-v2`。这些是实物制品校验和脚本单元结果，尚不是供应商沙箱/网关回环通过。

下一步等待任务 1 提供包含本次模块/清单修复的同源码网关二进制，执行正式安装、供应商进程、模型多轮、MCP 审批/撤权、取消/恢复及清理。供应商付费授权仍单列，任务卡在这些回归全部通过后再删除。

## ARM64 正式网关首轮

三件二进制来自 `7311106d7a550dee416703efdad01f5a4abad296`，SHA-256 逐一匹配构建回执；独立源码快照的 harness/driver/runtime 清单摘要也匹配。首轮在原始 `umask 0002` 下装配成功，但共享 Stage 默认创建的运行时根为 0775，严格来源核验拒绝。见 [首轮回执](evidence/auggie/2026-12-03-arm64-attempt-1.json) 和 [安装诊断](evidence/auggie/2026-12-03-arm64-install-diagnostic.json)。这是本任务安装代码缺陷，旧驱动归类为 artifact_unavailable 不代表缺供应商制品；已将后续安装失败改为真实失败断言。

Auggie 安装入口现显式创建新受管根为 0700，立即复用 ancestry/owner 核验，不修复已有不安全或重定向路径；离线候选根也显式创建为 0700。独立 Rust 拒绝用例已补写，未运行 Cargo。Python 40 例复跑通过，ARM64 离线装配在 umask 0002 下得到 0700 根。

[旧二进制的私有 umask 诊断](evidence/auggie/2026-12-03-arm64-attempt-2-umask0077.json) 得到正式安装两次、37 成员摘要及 native initialize 的实际观察：安装 145 次断言/9 次 HTTP/4 个 effect，native initialize 1 个 effect。随后 session_model 选模 HTTP 400；模型请求与 MCP 计数均尚未发生，取消/恢复也未到达。异常中断前的部分观察不能视为整阶段 passed。独立请求追踪确认 400 为“changing a session model requires a new session”：带 title 创建会话会立即提交，现改用无标题预留会话并补独立测试，不放宽网关选模限制。继续后续诊断，同时等待包含安装根修复的同源码二进制，在原始 umask 下复验正式安装。

修正预留会话后，[第四轮诊断](evidence/auggie/2026-12-03-arm64-attempt-4-reserved-diagnostic.json) 在选模返回“所选模型不可用或已禁用”。独立正式 provider API 观察确认：配置含 deepseek-v4.1-flash-1017，已选连接存在，但回环模型目录继承公共夹具 alpha/beta，使目标模型 status=unavailable。Auggie 专属回环 handler 现为经过 bearer 验证的 /v1/models 精确公布实际服务模型，非法路径/凭据拒绝；未改网关模型过滤。新增真实 HTTP 用例后 [Python 41 例通过](evidence/auggie/2026-12-03-python-gateway-fixture.txt)。后续复用公共 runner ed76be5454 的 --offline-only，离线退出与供应商账号授权结果单列。

模型目录修正后，[第五轮诊断](evidence/auggie/2026-12-03-arm64-attempt-5-catalog-diagnostic.json) 到达生产选模预检，[实际错误](evidence/auggie/2026-12-03-arm64-request-5-diagnostic.json) 为 Bound ACP launches require a gateway-owned model environment。预检沿 native 默认入口带 AUGMENT_DISABLE_AUTO_UPDATE=1，而严格入口转换此前仅在发消息入口调用。现于共享 prepare_profile 增加 Auggie Linux 单分支，复用 managed_entry：只接受固定参数与精确 builtin env，核对受审 wrapper/host Node 并清空环境，再执行通用 bound 环境门控；不加通用白名单。追加独立 Rust 覆盖拒绝用例，未执行 Cargo。此修复需纳入 llm-runtime 及下游网关最小重编，预检仍不执行供应商或开放额外内容。

第六轮为明确标注差异的[诊断配置](evidence/auggie/2026-12-03-arm64-attempt-6-diagnostic-scope.json)：旧 7311106d 二进制、私有 umask、已验摘要的下载缓存及精确受审 host Node/清空 builtin env，以继续定位而非替代新源码正式验收。[实际拒绝](evidence/auggie/2026-12-03-arm64-request-6-diagnostic.json) 为 ACP private config already exists。Auggie configure 先创建 model.json，再调用 MCP helper 重写同名文件，违反共享 persist_noclobber。已在首次序列化前合并当前受审 MCP 投影，仅发布一次；挂载阶段复核冻结投影及当前审查，不重写配置，保持共享防覆盖和权限规则。新增独立 Rust 一次发布/重复核验/篡改拒绝测试，未执行 Cargo。

[第六轮原始回执](evidence/auggie/2026-12-03-arm64-attempt-6-host-config-diagnostic.json) 的安装观察为 147 assertions / 9 HTTP / 4 effects，仍未到首个模型 turn、沙箱进程观察或 MCP/恢复阶段，不能宣称这些计数为通过。[同一 ARM64 环境 Python 41 例通过](evidence/auggie/2026-12-03-arm64-python-41.txt)。需要将配置一次发布修复与 202ac141f/40223edce 一起纳入最小下游重编，再以无诊断覆盖的标准入口复验。AMD64 继续保留完整 x86_64 内核入口及 37 成员候选，待同源码二进制；环境声明使用 system_emulation，ARM64 使用 native_host。

ed76be54542bd9f74815b102943dcd2ad5c91fcd 的 ARM64 新三件套再次逐项 sha256sum -c 通过。第七轮使用原始 umask 0002、无预置 runtime/cache、无命令/环境转换覆盖（只追加只读回执观察）：[两次正式安装成功且根均为 0700](evidence/auggie/2026-12-03-arm64-ed76-standard-install-receipts.json)，[37 成员和 native initialize 观察](evidence/auggie/2026-12-03-arm64-ed76-standard-attempt-7.json) 保留。安装根修复已在新二进制真实覆盖；整轮仍在选模被未纳入 ed76 的 builtin 环境预检拦住，没有模型或 MCP 通过声明。后续需包含 202ac141f 与 c0f142462 的最小下游增量，再以标准入口复验。

固定 Node 24.22.3/Ubuntu loader 下实际加载原生执行锁：[x64](evidence/auggie/2026-12-03-x64-guard-negative.json)、[arm64](evidence/auggie/2026-12-03-arm64-guard-negative.json) 均成功解析 N-API，随后在 NoNewPrivs=0/Seccomp=0 时同步抛出 SHIJU_EXEC_LOCK，前后策略状态不变。仅证明双架构 ABI 和缺边界时拒绝；不能替代沙箱内全线程组 TSYNC 正向回执。

c0f142462 ARM64 三件套摘要再次匹配。第八轮标准入口已通过选模/配置并进入受限启动，但 Bubblewrap 0.6.1 不识别公共启动器传入的 --disable-userns，子进程 exit 1；两种架构均以独立命令复现，见 [拒绝记录](evidence/auggie/2026-12-03-bwrap-061-refusal.json)。未删除限制或改用宽松策略。确认原因后仅向 UID/argv 匹配的本轮 runner 发送 SIGINT，保存[中断原始回执](evidence/auggie/2026-12-03-arm64-c0-attempt-8-interrupted.json)，gateway_cleanup=passed；中断不记作整轮通过，模型、MCP 与 TSYNC 正向均未取得证据。

该失败还暴露验收脚本 ThreadPoolExecutor 退出会等待未结束 SSE：首次观察超时后，未来对象可能因网关 keepalive 一直未结束。失败路径现先释放夹具、取消原 request-ID 对应流；5 秒仍未退出或取消失败时关闭自有网关，再传播原失败。新增取消定位、取消失败/未释放、已完成无需取消独立用例，[Python 共 44 例通过](evidence/auggie/2026-12-03-python-failure-cleanup-44.txt)。这只约束失败清理，不跳过正文成功、原 call ID、工具计数或沙箱检查。

共享任务 4 正准备摘要固定的严格 Bubblewrap 0.13.1，待提供受审入口后复用现有 c0 三件套继续验收，不重新编译网关。现成受限入口同受旧 flag 阻塞，因此未通过自制宽松 seccomp/文件系统来制造独立正向锁回执；双架构负向 ABI 结果与已有脚本结果保留。

## 来源和完整性

[linux-runtime.json](../../../../../patches/acp-model-source/auggie/linux-runtime.json) 固定 Node 24.22.3、Auggie 0.37.1、node-pty 1.2.0-beta.14，以及双架构的全部 37 个发布成员，覆盖 Node、patched bundle、session-model、linux-http、linux-mcp、launcher、原生执行锁、PTY JavaScript/ELF、许可证及八个系统库/loader。每个文件含 SHA-256 与 executable 位，不接受额外文件、链接或可写成员。

Ubuntu 输入固定为 `https://snapshot.ubuntu.com/ubuntu/20261203T000000Z/` 的 jammy/jammy-updates，根公钥指纹 `F6ECB3762474EDA9D21B7022871920D1991BC93C`。仓库冻结 InRelease、公钥及 [ubuntu-closure.json](../../../../../patches/acp-model-source/auggie/ubuntu-closure.json)（SHA-256 `4aad0a85dc551656ef2926cabebbee54126e146ab99761c4f3c0bbde30df88d4`）。装配器核对 RSA 签名、Packages 摘要、ubuntu-keyring 包和公钥一致性，再核对 libc6 `2.35-0ubuntu3.18`、libgcc-s1/libstdc++6 `12.3.0-1ubuntu1~22.04.3` 的归档及成员。递归检查 DT_NEEDED、SONAME、版本依赖和强导入符号，并检查 Node 对执行锁五个 N-API 导入的导出。不会借用宿主任意 libraries 目录。

执行锁使用固定 Node 头文件、N-API 8 和无动态依赖 ELF，x64 SHA-256 为 `254abd4ae08dc634e1f48615e1e21f81e0602882f2e48ec5bb44389812522e12`，arm64 为 `d6e254884f64831b150e0412fa1f1ab6dbc31709041c09d292b3a2751fb5c6cf`。[native/README.md](../../../../../patches/acp-model-source/auggie/native/README.md) 记录构建方法；仅在继承 NNP=1、FILTER=2 且 TSYNC 成功后返回 0，失败不得加载供应商代码。

已静态下载、校验、交叉生成锁制品，并成功执行两种架构的离线装配；产物位于忽略目录 `target/auggie-linux-runtime/{x64,arm64}-v1`。首次提取因宿主 bsdtar 缺 zstd helper 失败，改为有界 libzstd 数据解码后完成，不执行发行包脚本、Node/npm 或供应商代码。Node/PTy 归档与已有 Auggie 包摘要仍完整保留在清单。不能据此断言 PTY、动态库或供应商 ACP 已在真实 Linux 运行。

## 正式入口与会话边界

注册表采用 `Profile::Derived`，`discover` 返回受审 native wrapper，`discover_host` 返回持久 Node 和固定 `--acp`。`stage_reviewed_linux_runtime` 及 `AcpLaunchProfile::bind_reviewed_linux_runtime` 证明会话暂存来源，工厂不另行复制执行树。发现、发布和启动均校验来源与完整成员；任务 2 的双入口核验为 `724392f50e`。

Auggie 专属工厂只接受当前安装命令及固定参数。Linux session_model 必须是当前认证会话/租户工作区、ApproveReads、无完全访问授权和启用工具；请求 cwd 不是授权。工作区经 descriptor/O_NOFOLLOW 快照，排除凭据/配置目录，拒绝链接、特殊文件、预算越界和变化源；不写回源工作区。选中技能通过 SkillLease.snapshot 发布，空选择保持空。config/state/workspace/skills 不与运行时重叠。私有历史以会话 reference 隔离，带锁和 DIRTY 标记，只有确认进程退出后原子保存；不能确认回收则拒绝恢复。

沙箱运行固定 Ubuntu loader，使用 `--inhibit-cache --library-path /app/libraries /app/package/node /app/package/linux-launch.mjs --acp`，不使用宿主库缓存。第一阶段只许线程；launcher 在读取配置或动态导入供应商之前，同步加载已审原生扩展并安装全线程组 exec 锁（共享任务 4 `d510ee01c`）。固定挂载为 `/tmp/work`、`/tmp/home`、`/run/shiju/config`、`/run/shiju/skills`、`/app/package`、`/app/libraries`。模型/MCP 共用 `/run/shiju/relay.sock`，独立网络命名空间不开放 TCP/DNS。

共享任务 3/4 的 `0586d21e5a`、`2a52c649e` 已接当前会话 HTTP 投影和 Unix socket。模型文件仅允许逻辑原点 `http://127.0.0.1:1` 和批准服务路径、独立 bearer。launcher 从同一宿主 tools/list 获取当前目录，按共享别名规则生成 ask-user；不执行工具来发现目录。供应商 transport 保留 `_meta.shijuCallId`，宿主核对原 ID、工具、参数与撤权状态，只消费一次。拒绝项目/用户 MCP、直接 STDIO、SSE、重定向及网络回退。

## 真实回环验收入口

[scripts/acp_skill_coexistence/auggie_linux_acceptance.py](../../../../../scripts/acp_skill_coexistence/auggie_linux_acceptance.py) 由单 key runner 调用：正式安装两次、完整清单、native initialize、正式网关与回环模型流式多轮、取消后继续、重启恢复、技能、受审 MCP 批准/拒绝、连接撤权与清理。回环仅替代模型上游和 MCP 服务，供应商仍是真实固定进程。

公共观察接口从当前网关 PID/starttime 的后代链找到同 UID 的真实供应商；核对独立 user/net/pid namespace、NNP、至少双层 seccomp、固定 loader/node/guard 摘要及执行映射。MCP 使用唯一 nonce、精确受审 dash 命令和独立 0600 计数文件，核对真实子进程与模型原 call ID 的续轮，批准应一次、拒绝应零次。观察不到不能填 passed。独立 SID 工作者也必须确认清理。Linux /proc 可见性、供应商权限提示标题及取消/恢复具体行为都留给实机回归，不作静态通过声明。

## 统一回归入口

已就绪环境：`/tmp/shiju-acp-amd64.U9nv63u8/ssh-amd64` 为完整 x86_64 Ubuntu 22.04；`/tmp/shiju-acp-lima-arm64/ssh-arm64` 为 ARM64 Ubuntu 22.04。环境说明 `/tmp/shiju-acp-amd64.U9nv63u8/acceptance-environments.md`。将提交后的源码传入各自 `$HOME/acp-acceptance/workspace`，分别在虚拟机内执行：

```sh
cd "$HOME/acp-acceptance/workspace"
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent auggie --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/auggie.json"'
```

独立测试亦留待统一回归，Rust 串行复用槽位，不重复已通过的目标编译：

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_auggie_
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-client --lib auggie_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_auggie_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib auggie_workspace
python3 -m unittest discover -s scripts/tests -p 'test_auggie_*.py'
node --test patches/acp-model-source/auggie/linux-http.test.mjs patches/acp-model-source/auggie/linux-launch.test.mjs patches/acp-model-source/auggie/linux-mcp.test.mjs
```

确认实际测试数，并按架构归档真实回执。原生供应商账号授权模型另列；未提供授权时不访问付费模型。发布/安装支持结论仍以真实回执为准。

### 严格 Bubblewrap 下的独立正向证据

生产发现已由任务 4 提交 `b724ec723`。c0 三件套的第九/十轮仅用经授权的临时私有只读装载诊断，系统工具未被替换；首次模型请求仍未到达，失败后取消原请求并回收网关。配置形状核对排除了模型名、输出上限、空 token、session token 不一致和文件模式问题。记录见 `evidence/auggie/2026-12-03-arm64-c0-attempt-9-*.json` 与 `2026-12-03-arm64-c0-config-shape.json`。这些记录未通过完整离线验收。

`2026-12-03-arm64-guard-positive.json` 证明同一实际 execve 在锁前 exit 0、锁后 EPERM；已有 Worker 和锁后新 Worker 均存活，8 个既有线程全部增加一层 seccomp，新线程继承双层。`2026-12-03-arm64-direct-vendor-prompt.json` 记录固定真实供应商经私有 Unix socket 完成一次模型请求、native view 工具目录和正常 end_turn。两项均为 ARM64 独立诊断，不是网关验收通过。

可复用执行锁探针位于 `scripts/acp_skill_coexistence/probes/auggie_exec_lock.{rs,py,cjs}`。Rust 薄入口链接已有同架构 `process_sandbox` rlib；不自行运行 Cargo。Python 调用 `--candidate <37成员候选根> --launcher <薄入口二进制> --output <已有私有目录内回执>`；仅旧固定发现二进制的诊断额外传 `--bwrap-wrapper <已核验的私有装载包装>`。回执记录薄入口、源文件和 Node 探针摘要。正式回归使用生产发现逻辑，不依赖该临时包装。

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

第51轮仅接受 `19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2`。静态核对确认网关把预留会话的项目范围交给前置审查，审查在模型目录发现前校验租户、会话、项目、规范工作区及当前 MCP 审查。夹具新增闭集标签区分项目不符、归属不可确认和归属不符。逐一核对20份固定源码及清单，18项定向 Python 测试通过。夹具 SHA 为 `49fb756594121a45b759789fd80683489a4814fd319f4358e7149d86ea069575`，固定记录见 `evidence/auggie/2026-12-04-19a2-final-regression-source.json`。

三件套交付并获独占时段后，以交付清单的三个独立 SHA 和同37成员候选，在新根 `auggie-round51-review-first` 执行 `--scope review-first`。真实工具批准计数为1、拒绝增量为0且原调用 ID 对应，请求撤销 MCP 审查和撤销模型密钥分别要求总 HTTP、GET、POST 均为0。两项撤权及清理均通过后，在另一个新根 `auggie-round51-full` 执行 `--scope full`，补齐续轮、取消、取消后继续和重启回放。本轮仅完成离线核对。

第51轮 AMD64 定向实机用 `19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2`、原冻结夹具和默认0002。选模113.193秒返回，普通首轮197.437秒完成并产生认证推理POST 200和 `chat.done`。首个工具回合先得到5个认证POST 200和10条工具事件，第6个POST是首个422，距上一成功POST 9.683秒，随后共9个422。中继实际标签为 `request/upstream_http/422`，拒绝来自回环模型夹具。真实停请求在0.718秒返回，只用于收束工具观测到期的失败。两条撤权均未到达，完整范围仍待运行。网关均退出0，复核11个进程身份、制品进程和私有验收根均已清理，QEMU已释放。原始回执和摘要见 `evidence/auggie/2026-12-04-x64-19a2-production-51-review-first*`。

第49轮相同模型夹具有两组各7个成功工具POST，实际同调用ID计数批准1、拒绝0。对照工具顺序，第51轮第6个POST落在首个受审 `read_probe` 返回与申请 `execution_count` 之间。现场单独观察到值0和1的私有计数文件，尚无同ID完成回执。固定本地实验复现了三类相同422：原ID不匹配、批准读结果不符、后续工具未公布。原回执未保存具体夹具断言，现已为后续首个422增加预期批准结果、固定工具阶段及固定断言标签。20项Python测试通过。本轮未再次启动实机。

第52轮 AMD64 `review-first` 通过。同批 `19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2` 三件套在客体复量与交付清单相符，核对20份固定源码和37份候选成员。普通首轮251.737秒，真实批准与拒绝回合407.475秒和465.967秒。实际 stdio 执行计数为1和0，四个不同原调用 ID 通过核对。15个认证推理POST和5个认证目录GET均收到200。MCP审查撤销返回 `review_denied`，恢复审查后单独撤销模型密钥也被拒绝，两项的总HTTP、GET、POST分别为0。定向入口退出0，网关均退出0，独立核对18个身份及受管临时根均已清理。续轮、取消和重启回放随后在独立新根执行。第51轮原失败回执保留，具体夹具断言仍未知。第52轮定向回执见 `evidence/auggie/2026-12-04-x64-19a2-production-52-review-first*`。

第52轮 `full` 在独立新根完成普通首轮、续轮、真实取消、取消后继续和重启回放。停止请求0.928秒返回 `cancelled=true`，后续请求和回放均出现真实推理响应。首次选模168.474秒返回。重启后，挂载配置PATCH和新会话创建已返回，挂载选模期间认证目录GET完成200。对应 `PUT /v1/session/{session_id}/acp-model-source` 在180.373秒停于客户端读取HTTP状态行，未获得状态码。随后工具和两条撤权均未进入。正式回执失败，末个网关未响应中断并被强制回收，退出码为-9。独立检查17个已观察身份、三个交付路径和临时根均无残留，客体OOM计数为0，QEMU已释放。完整范围回执见 `evidence/auggie/2026-12-04-x64-19a2-production-52-full*`。

网关该路由的150秒是服务端异步期限，180秒是QEMU夹具客户端的套接字保护上限，真实停止响应15秒与释放模型后完成30秒是行为验收断言。此次只观测到客户端上限。静态路径中，Auggie `discover_host` 和通用 `installed` 均核对完整树；尚无本次失败区间的栈、CPU/IO取样或哈希遍数。旧CPU采样用上一网关进程的运行时长节流，因此在网关重启后丢失样本。第53轮夹具现按PID与启动时刻取样，选模PUT前后保存同一身份的CPU及固定IO计数。22项定向Python通过。下一次可在独占且无重型构建重叠的AMD64 QEMU窗口，用同一 `19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2`、显式三个交付摘要、默认0002和新私有根 `auggie-round53-full` 执行 `--scope full`。保留全部时间和安全断言。本轮未再次启动QEMU或Cargo，入口固定记录见 `evidence/auggie/2026-12-04-19a2-round53-observer-readiness.json`。

第53轮在宿主内存压力正常且连续两组 CPU 采样有余量后恢复专用 AMD64 容器。确认客体无残留、默认0002、三个交付摘要及20份固定源码匹配后启动。运行后期宿主出现内存预警，客体 OOM 计数仍为0。三个选模 PUT 分别为111.911、116.496和102.554秒。重启后的两次 PUT 均获得同 PID 和启动时刻的 CPU/IO 取样，每次约7.12 GB逻辑读取。静态19遍持久树与2遍私有树仅用于解释候选调用路径，观测计数也含复制及其他读取。独立复核31个身份、交付二进制和私有根均无残留，QEMU已释放。第52轮定向通过和完整超时原回执均保留。 [第53轮来源、计数与清理](evidence/auggie/2026-12-04-x64-19a2-production-53-full-provenance.json)

复跑时使用同批冻结源码、复量三件套和已审候选，`PRIVATE_OUTPUT` 指向新的私有目录。固定夹具 SHA-256 为 `4149d88f8da28cc6d6b2f5f167bbc1ccd02e1c75dd6706044fd03a149a3d1bc7`。 [实际执行的夹具](evidence/auggie/2026-12-04-x64-19a2-production-53-full-bootstrap.py)

```sh
python3 -B scripts/acp_skill_coexistence/probes/auggie_qemu45.py \
  --source-commit 19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2 \
  --source "$FROZEN_SOURCE" --binaries "$BIN_DIR" --candidate "$REVIEWED_CANDIDATE" \
  --output "$PRIVATE_OUTPUT" --scope full --binary-sha256 "$SHIJU_SHA" "$ACP_SHA" "$AIONRS_SHA"
```
