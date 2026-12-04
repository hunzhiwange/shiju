# 任务 41 · siGit Linux 前序接续

先读 [公共计划](plan.md)。状态：待回归（v7 只读聊天实施）；v6 Skill/MCP 正式支持仍已阻塞。

2026-12-03 按用户扩围授权，从模型连接任务64接续：

- 已提供 `patches/acp-model-source/sigit/prepare_linux.py` 的独立 `prepare` / `build` 入口，以及 `linux-readonly.json`、`linux-readonly.patch`。固定1.7.10归档、原三补丁及新增只读补丁；锁文件、许可、NOTICE保持原摘要。制备过程隔离 Git 配置，校验路径、补丁和含执行位的完整源码树。
- 已在当前 Darwin 开发机只执行非 Cargo 源码制备：归档摘要 `088809cfc43ceda419913488390a65e830ac8ff66f1b5dd14a8d833d6b46369e`，最终源码树摘要 `a5c1145f067fc6b9ad5c38381f323b94ad30d473dc0d4a2fda450a2735051c21`；可用目录 `target/acp-sigit-inputs/readonly-v7-final/source`，制备命令退出码0。没有生成原生 ELF。
- 原生构建命令已写好：只接受非 root 双 GNU 原生主机及固定 Rust1.99.1；串行使用仓库槽位，不继承 Cargo 用户配置/包装器；`readelf` 收集实际动态库闭包，不运行候选。输出包含原生引擎、加载器、库、许可与候选收据。
- 生产注册表接入 `Profile::Derived`。编译内置 `reviewed_runtimes` 仍为空，因此安装、发现、选模能力保持关闭。收到逐架构独立受审的完整输出摘要及隔离回执后，安装端点才会从 `<gateway-config>/acp-runtime/candidates/sigit-1.7.10-linux-readonly-v7` 核验并原子发布；不读取候选自述作为信任根。
- 条件 Linux 驱动与 ACP 生产启动已接线：请求私有运行时、固定参数、0700状态/0600配置、按绑定持久化状态、只读空工作区、Unix模型中继、受限 supervisor和按子进程退出释放租约。原生入口在运行时线程前锁定re-exec，并拒绝改模型/端点/令牌及工具执行。Skill/MCP、全访问和CLI-local不随此路径启用。
- 已编写制备、注册身份、模型门控、私有配置、阶段互斥及原生配置测试。Cargo、单元测试和实机验收本轮执行0项；仅Python语法解析、修改文件格式化及差异检查。

## 统一回归与受审输入

制备/构建命令、合同字段见 [siGit说明](../../patches/acp-model-source/sigit/README.md)。先在两种非root GNU主机按脚本构建，核对ELF架构/加载器/库闭包及真正的隔离会话，独立审查全部输出摘要及隔离回执，再更新编译清单。不能把`build-receipt.json`的`candidate_only`改为假或复制其自述来授权生产。

统一回归保留槽位入口：

```sh
python3 -m unittest scripts.tests.test_sigit_linux_prepare
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib sigit_linux_
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-client --lib sigit_linux_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_sigit_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_sigit -- --ignored --exact --nocapture
```

受审表未补前，最后一项预期仍是两组零上游请求的选模拒绝。正向应在受审后验证正式安装/发现、两轮回复、取消后续轮、重启后恢复、撤权、错模型、工具拒绝和旁路会话不受影响。v6 Skill/MCP投影、供应商账号和正式网关挂载仍需分别验证，不属于v7只读聊天放行。

## 2026-12-03 低资源准备

两客体的源码制备和构建路径预检各一次通过。Python 定向 8 项通过。v7 已修复空选集环境和沙箱协议目录问题，新增 Rust 定向用例尚未运行。ARM64 固定 Rust 已就绪，AMD64 QEMU 缺固定工具链，构建可排队复用 Rosetta；详细宿主路径、复用槽位、命令、v7 正向缺口和 v6 挂载门控见 [双架构准备记录](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-03-双架构排队准备)。尚无候选 ELF 或隔离回执，保持待回归。

## 2026-12-03 ARM64 构建

使用同一物理 slot 1 串行完成受管候选 release 构建与薄探针构建。引擎 869 秒、退出 0，8 个文件的 ELF、依赖、摘要及权限回读通过。已释放槽锁并确认编译进程为零，交还任务 46。两次候选实机均在 ACP 握手前退出。已修复薄探针的标准流接线，并保存失败回执。下一轮仅需编译修正后的薄探针，复用现成的候选 ELF。正式只读聊天、AMD64 与 v6 Skill/MCP 保持待验。详见 [ARM64 构建证据](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-03-arm64-v7-构建与首轮候选实测)。

## 2026-12-03 ARM64 标准流复验

修正后的薄探针在物理 slot 1 增量编译 1.13 秒，复制后锁与编译进程均已释放。复用八文件 v7 候选，两次均在 ACP 初始化结果之前因默认 reqwest 客户端加载不到沙箱系统 CA 而退出 101，计数夹具记录上游零 GET、零 POST，无残留候选进程，relay 已清理。固定客户端路径的源码定位及证据见 [ARM64 复验](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-03-标准流修正后的-arm64-复验)。修复需另排供应商编译，保留当前生产及 v6 门控。

## 2026-12-03 受管 Unix HTTP 修正

参照 Harn 已实测的空专用信任库，将 siGit 受管模式的聊天及压缩路径与默认 CA 客户端解耦。开发机和 ARM64 均从固定归档制备通过，Python 8 项通过。补丁和源码树新摘要与既有原生失败回执见 [siGit ARM64 构建证据](../../docs/dev/acp/mcp-acceptance/linux/sigit-arm64-v7-build.json)。待分配槽位重编供应商，旧候选不得替代修正后回执。

## 2026-12-03 ARM64 修正版私有候选验收

修正后的供应商候选在同一物理 slot 1 以 Rust 1.99.1 串行构建，1220 秒、退出 0。复制后确认槽锁和编译进程全部释放。复用已编译薄探针，修正 Python 对 Bubblewrap 父进程的误识别后，两次受限候选闭环通过，回执一致。每轮五次认证合成请求、四轮回复、取消后续轮、重启加载、MCP 拒绝、文件写调用抑制及进程和 socket 清理均有实测。生产审查表未更新，AMD64、正式网关、真实账号和 v6 Skill/MCP 待验。[ARM64 原生候选回执](../../docs/dev/acp/mcp-acceptance/linux/sigit-arm64-v7-native.json)

## 2026-12-04 最终回归预检

状态保持待回归。ARM64 候选八文件复核与追加原生轮通过，回执和前两轮一致。历史 ARM64 正式网关完成 9 项断言、3 个预期拒绝，实测修正了空参数 DTO、草稿与公开错误文案。AMD64 现有 Rosetta 容器准备了固定源码并核准 Rust 1.99.1，等待分配物理槽及独立内核。当前 HEAD 生产清单仍为空，ARM64 缺独立审批，AMD64 另缺候选和隔离回执。v6 挂载仍阻塞。本轮未启动 Cargo 或 QEMU。[双架构缺口与下一段正式入口](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-04-最终回归预检)。

## 2026-12-04 ARM64 验收专用审批输入

调度确认任务 2 已完成独立复核。只在 ARM64 客体的隔离实验源码树写入审批清单，八文件候选复验一致。生产清单留空，Python 制备测试 8 项通过。已准备正式 HTTP 探针，按冷态/篡改/链接拒绝、安装幂等、发现/选模、两轮、重启、撤权和清理执行。等待独占槽编译该实验网关，生产正向尚无回执。AMD64 固定源已就绪，v6 Skill/MCP 仍阻塞。[专用构建与验收入口](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-04-arm64-验收专用网关输入)。

## 2026-12-04 v6 Skill/MCP 边界复核

v6 三补丁可独立制备，锁定源码树摘要，错用 v7 验证会拒绝。修正通用探针在 Linux 误用 stdio 夹具的入口，定向 Python 11 项通过。缺双架构 v6 ELF 及原生回执，正式 Linux 仍缺私有投影、调用 ID 对接和受管 Skill 文件回调。v6 保持阻塞，v7 继续待回归。本轮未启动 Cargo 或 QEMU。[断点及重验入口](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-04-v6-skillmcp-独立复核)。

## 2026-12-04 v6 私有 Unix MCP 候选

候选使用隔离的 MCP Unix socket、独立 bearer 和同一 `shijuCallId`，受管目录仅发布本次投影。固定候选树可重放，3 个错版对照拒绝，定向 Python 12 项通过。任务 3 需接入受审网关投影和撤权租约，任务 4 需接入专属启动、审批和第二个 socket。生产挂载继续阻塞，Skill 单独待审，v7 继续待回归。本轮未启动 Cargo 或 QEMU。[候选与共享接线](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-04-v6-私有-unix-mcp-候选)。

## 2026-12-04 v6 全链预检

已核对共享投影、隔离启动、独立逐架构登记及活动 v6 租约接线。补齐候选构建、双 Unix 原生隔离和实验网关入口。本机及 ARM64 客体源码复验通过，定向 Python 16 项通过。v6、v7 生产审批表留空，v6 待双架构原生制品、独立审查和正式网关回执，Skill 仍阻塞。v7 单独待回归。本轮未启动 Cargo 或 QEMU。[构建与验收入口](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-04-v6-正式与独立验收入口)。

## 2026-12-04 ARM64 v6 构建中断

原物理槽 1 已按低优先级串行开始固定 v6 供应商构建。宿主 14 核持续零空闲，负载从 34.91 升至 57.0，仅中断本任务。已核对槽锁消失及编译进程为零，保留原槽和注册表缓存。无 v6 ELF 或原生回执，待窗口重排。进程和资源中断不改变 v7 独立证据或生产门控。[构建中断回执](../../docs/dev/acp/mcp-acceptance/linux/sigit-arm64-v6-build-interrupted.json)。

## 2026-12-04 ARM64 v6 原生候选通过

宿主恢复余量后以同物理槽和已核验的私有缓存离线续编，供应商与薄探针均退出 0。13:46:17 核对槽锁及编译进程释放。八文件和 ELF 闭包回读通过；两轮原生双 Unix 隔离回执一致，覆盖按原调用 ID 批准一次、拒绝零请求、撤权零执行及清理。待独立审查后运行 ARM64 正式网关，AMD64 和 Skill 仍待验。v6/v7 生产审批均为空。[构建及原生回执](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-04-arm64-v6-unix-mcp-原生候选通过)。

## 2026-12-04 ARM64 v6 正式实验就绪

任务 2 独立复核的固定候选与两份原生回执已用于 ARM64 私有编译清单，两份生产表仍为空。探针按正式冷安装、篡改/链接拒绝、幂等、选模、批准、重放拒绝、撤权和清理执行。冻结旧会话后用同项目新草稿做无工具对照。开发机和客体各 20 项 Python 通过。待独占槽构建实验网关，未启动 Cargo 或 QEMU。Skill 需要独立受审入口、活跃只读快照和专用 ACP 文件回调，已写共享接线交接。[实验入口与 Skill 交接](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-04-arm64-v6-实验网关审批)。

## 2026-12-04 v6 Skill 受审快照源码

独立供应商候选已固定，支持所选目录的元数据扫描、按原 ACP 调用 ID 一次性批准的激活和附件回调。离线源码核验通过，三组错版拒绝，22 项 Python 通过。Cargo、Rust 用例、QEMU 和真实 Skill 回调未运行。任务 4 仍须接专属启动、活动提示批准核销、快照描述符读取及撤权清理。生产门控关闭，v6 MCP 与 v7 证据各自独立。[候选摘要及任务 4 接口](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-04-v6-skill-快照候选)。

## 2026-12-04 v6 Skill 独立构建与验收就绪

共享宿主回调与独立架构审查已由任务 4 和任务 2 接入。补齐固定源码的串行构建、原生双回执及独立实验网关入口。定向 Python 27 项通过，v6 MCP 与 v7 的既有 ARM64 构建回执均被 Skill 验证拒绝。三份生产审查表为空，待分配重型槽取得 Skill 原生制品及正式回执。本轮未运行 Cargo 或 QEMU。[构建及验收入口](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#skill-独立构建与回执入口)。

## 2026-12-04 ARM64 v6 Unix MCP 正式实验通过

复量隔离网关与候选后完成冷装、篡改与链接拒绝、幂等发现和选模。首轮已到待批，因探针查错 MCP socket 所在目录而中断。修正后以同一网关复验通过，原 ID 批准和拒绝各一次，重放拒绝三次，撤权后零模型请求，六条私有 socket 和进程已清理。定向 Python 28 项通过。生产审查均为空，本轮未运行 Cargo 或 QEMU。AMD64、Skill、v7 继续独立验收。[ARM64 正式实验回执](../../docs/dev/acp/mcp-acceptance/linux/sigit-arm64-v6-formal-mcp.json)。

## 2026-12-04 ARM64 v6 Skill 原生候选通过

固定源、691 个缓存归档和八文件制品均复验通过。原生 ARM64 两轮退出 0，双回执一致。已选正文和附件按各自原调用 ID 获准，未选、拒绝、错 ID、错路径和撤权无读取，进程与 socket 无残留。15:52:40 独立核对物理槽 1 释放。待独立制品审查和正式 Skill 网关实验，生产表为空，未触碰 AMD64 QEMU。[构建及验收结果](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#2026-12-04-arm64-v6-skill-原生候选通过)。

## 2026-12-04 ARM64 v6 Skill 正式实验输入就绪

任务 2 已独立复量八文件和双回执。仅为 ARM64 Skill 生成可叠加审批，客体已复验。正式探针补错审批 ID、另一工作区会话、链接来源、待审批撤权和清理。Python 31 项通过。三份生产表空，未启动 Cargo 或 QEMU。待共享实验网关构建后执行。[实验清单及客体命令](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#arm64-v6-skill-正式实验输入)。

## 2026-12-04 ARM64 v6 Skill 正式实验通过

真实宿主正文与附件均按原 ACP ID 核销。错审批、跨工作区、持久回复、重放、未选和链接来源均拒绝。待批撤权取消原调用，未返回新附件及模型续请求，同会话取消挂载后续轮通过。七 socket、六快照及进程已清理。初轮探针断点见回执。Python 32 项通过，生产表为空。本轮未启 Cargo 或 QEMU，直接 ACP 回调负向 Rust 用例仍待回归。[正式成功回执](../../docs/dev/acp/mcp-acceptance/linux/sigit-arm64-v6-skill-formal.json)。

## 2026-12-04 AMD64 三修订宿主离线制备

三树独立验真，共用固定锁文件，六组错版拒绝，35 项 Python 通过。补齐 v7 AMD64 正式探针入参。已备可传源码归档，待独占物理槽串行构建，薄探针只编一次。三个原生验收共用一段 QEMU，审查和分别编译网关后，第二段 QEMU 串行正式验收。ARM64 v7 正式正向仍待跑，生产表为空。本轮未登入或启动任何客体、Cargo 或 QEMU。[AMD64 排队及命令](../../docs/dev/acp/mcp-acceptance/linux/sigit.md#amd64-三修订构建与验收排队)。
