# 任务 8｜auggie Linux 深度接入

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 2】　依赖：批次 1

状态：已阻塞

2026-12-03 续接共享提交：任务 3 `0586d21e5a` 已接 Auggie 严格投影、逻辑原点和私有 Unix 中继；任务 4 `2a52c649e` 已直接挂载该 socket，并提供 threads-only 启动和清理。旧的“缺 Linux 宿主边界/缺严格审批消费者”不再是当前阻塞。

任务 8 已补写供应商侧合同：configure 从当前 profile.managed_mcp 写只读 HTTP 声明与独立 bearer，Linux 保持 --acp 固定参数，不追加宿主认证/路径环境；launcher 通过宿主 tools/list 无副作用地发现当前批准目录，按共享别名规则生成 ask-user 权限。原生 MCP config/HTTP transport 在受限 Linux 改用只读声明和同一 Unix socket，原 call ID 交给严格台账，不继承用户/项目 MCP，不回退 TCP/DNS。技能通过 SkillLease.snapshot 发布无 symlink 快照，空选集保持空，home/history 与共享暂存路径对齐。已补写独立 Rust、Python、Node 测试，未运行。

制品查证有静态结果：复核已有 Auggie 固定归档；下载并校验官方 Node 24.22.3 双架构归档、精确 node-pty@1.2.0-beta.14 归档，记录两种预编译 PTY/Node 的 SHA-256、ELF machine、DT_NEEDED 和版本字符串。上游 PTY 制品确实存在，不能再写“缺双架构 PTY 发行物”。源码存在延迟 require 和 daemon pty_unsupported 处理，但没有据此宣称 ACP 无 PTY 全路径已经验证。详见 patches/acp-model-source/auggie/linux-runtime.json。新增 prepare-linux.py 离线装配器和边界测试；未运行装配器或供应商代码。

当前实质代码缺口：正式安装槽位仍为 Unavailable；尚无系统动态库递归和来源/摘要合同，也没有将候选、库与当前授权 workspace/state 快照组装为 launch/linux 并绑定受审 node 的正式工厂。新增 linux-mcp.mjs 还需与现有 launcher/HTTP 模块一起纳入共享启动/安装摘要合同。这些缺口不能只靠未来测试弥补，故维持已阻塞并保留安全门控。

安装接口复核：现有 Stage/publish_linux_runtime 与 Reviewed.install/discover 可复用，但正式安装必须完整受审并成功重发现，没有候选暂存注册路由。独立 prepare-linux.py 已覆盖包/成员/架构校验、原子暂存和 Node/package/node_modules/node-pty 布局，不运行装配器取证。未增加空实现或误标 Reviewed。

明确前置项：Ubuntu 22.04 官方 libc6、libstdc++6、libgcc-s1 是库来源候选，尚缺逐架构签名索引、包/SONAME 文件摘要和递归兼容闭包（linux-runtime.json 已标未审）。持久安装 discover 返回全局入口，而共享 AuggieSandbox 要求 profile.directory()/linux/node；profile.config 私有且没有经核验的命令换绑接口。需任务 2 定义会话派生入口的 verify_launch 来源证明，任务 3/会话工厂核验后构建命令和当前授权 workspace/state 快照；不能放松注册表或仅复制 Node 绕过。该共享契约明确后可继续实现任务 8 的独占正式安装。

外部证据：需要 x86_64 GNU 与 aarch64 GNU 目标的实际 loader/libstdc++/libutil 等库闭包、正式安装/发现与供应商会话、模型多轮/审批/撤权/取消/恢复/清理证据。登录和付费模型另需供应商授权。本轮按 speed 只做实现、源码/归档静态查证与局部格式化，未运行 Cargo、单元测试、Node/Auggie 进程或实机探针。后续命令见 [Linux 验收记录](../../docs/dev/acp/mcp-acceptance/linux/auggie.md)。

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
