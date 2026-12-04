# 任务 46 · VT Code Linux 深度接入（接续）

先遵守 [公共执行规则](plan.md)。批次 2，依赖批次 1。

状态：待回归

2026-12-03 用户授权从模型连接任务 56 扩展前序实施。本轮按 do-task-plans-speed 补齐源码准备、受管构建收据生成、安装消费和正式来源驱动接线，未运行 Cargo、单元测试或实机验收。

## 已实施

- 从实际准备的固定源码确认 ACP 开关默认关闭。Linux Bubblewrap 会清空环境，旧配置依赖 VT_ACP_* 将不能启动；已在 Linux 私有 TOML 显式开启 ACP/Zed stdio，补写配置解析单测，不传入宿主环境。

- `patches/acp-model-source/vtcode/prepare_linux.py`：准备固定 0.183.0 归档，核对锁文件与五个补丁，固定补丁后源码树；显式 build 子命令留待统一回归，核对 GNU 原生 host，通过现有 Cargo 槽位构建及在租约内复制，生成二进制和构建收据/摘要。
- `linux.json`：增加固定源码树摘要和双架构受管目录/三项审查摘要槽。摘要均为空，不凭本地收据放开生产能力。
- `managed_runtime/vtcode_managed.rs` 与 VT Code profile：原版仍走固定下载安装；只有仓库已固定受管二进制、构建和原生隔离回执摘要后，安装才消费可执行文件旁 `vtcode-linux-managed/<GNU triple>/` 的三个普通文件，私有暂存核验并原子发布。已装发现重新校验，破损目录拒绝。
- VT Code 专属模型驱动以已装受审入口为条件，通过固定 `acp` 参数和正式 executable 校验，继续使用现有只读虚拟配置、Unix relay 和 Bubblewrap 启动。原生技能/MCP 门槛保持不变。
- 编写 Python 准备脚本单测和 Rust 双架构身份/隔离/篡改/链接拒绝单测。未执行这些测试。

## 已执行的非 Cargo 制品准备

命令 `python3 patches/acp-model-source/vtcode/prepare_linux.py prepare target/acp-vtcode-linux-prepared-v1` 退出 0。固定归档和五个补丁已应用成功，锁文件摘要未变。实际输出为该目录下 `source/` 与 `source-receipt.json`，源码树 SHA-256 为 `917a718317a8422bec2d8435105e0d19b89338fe2cb415914127a07929adcdf2`。这是源码制品准备，不是 Linux 构建、ACP 会话或隔离验收。

## 统一回归与余下门槛

- 在非 root 原生 x86_64/aarch64 GNU 主机执行 README 的 prepare/build 子命令，生成各自 `vtcode` 和 `build-receipt.json`。本轮无二进制构建摘要，不伪造目标产物。
- 用现有 VT Code Linux 沙箱和真实网关验证原生隔离及会话，保留与目标、可执行文件和构建收据绑定的 `isolation-receipt.json`。仅依据实际证据固定 `managed_runtime.targets` 三项摘要，再经正式安装/发现和模型来源入口复验。构建收据不能替代原生隔离证据。
- `python3 -m unittest discover -s scripts/tests -p test_vtcode_linux_prepare.py`。
- `python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_vtcode_`，当前预期 6 项。
- `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_vtcode_`，当前预期 3 项。
- 模型连接回环命令、原生 `cli_local` 深度验收及生产支持边界见任务 56 和 `docs/dev/acp/mcp-acceptance/linux/vtcode.md`。受管 API key 正向与协议边界的实际验收须绑定审核后的制品，真实账户另行获授权取证。

本轮仅做 AST/格式读取和定向 diff 轻量检查；实际单元测试数 0，无 Cargo/实机退出码。待统一回归后收尾，不修改公共 plan.md/prompt.md。

## 正式分派登记已接通

2026-12-03 已重新核对共享差异，Windows Grok 的接线已由其所有者提交。本次仅在 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的 `linux_driver(agent)` match 增加：

```rust
"vtcode" => vtcode::linux_driver(),
```

分派调用前序提交 `78f596e703` 的专属函数：GNU 目标仍须经 `reviewed_agent_command("vtcode")` 核对当前架构已安装且完整受审的制品。当前 `linux.json` 双架构三项受审摘要均为空，工厂返回 None，来源能力仍拒绝 `session_model`；原版 `cli_local` 保留。不更改权限、隔离、发布或线上配置。来源拒绝与私有 TOML 单测已在前序提交中编写，本轮只做定向 diff 轻量检查，Cargo、单测与实机均未执行。共享入口阻塞解除，卡片转为待回归；后续按上述命令完成双架构构建和原生取证，审查后才固定摘要及复验正向会话。

## 双架构非编译准备已就绪

固定源码、原版归档及选模夹具已分别放入 ARM64 Lima 的 `$HOME/acp-acceptance/vtcode-46` 和 AMD64 VZ/Rosetta 的 `/work/vtcode-46`。已核对两处固定源码树、两份原版归档和 ELF、两套独立 Rust 1.100.0 的 GNU host 及构建依赖。修复槽位入口在错误目录运行 Cargo 的问题，并可复用调度指定的物理槽根。Python 5 项及非 Cargo 槽位探查 1 项通过。本轮未执行 Cargo 或启动网关，未占用 AMD64 QEMU。

短命令、宿主入口、复用范围、待补回执见 [排队预检](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#2026-12-03-排队预检)。两架构各需 1 个串行槽位，AMD64 预计 `/work` 槽 1，ARM64 等分配。尚缺实际补丁 ELF、与制品绑定的原生隔离回执及正式安装和选模运行。保留本卡和受管生产门控。

## ARM64 首轮运行与交还槽位

fat LTO 遭内核 OOM。保留原始错误后按固定源码和 Rust 1.100.0 用 ThinLTO 完成 ARM64 候选与收据，并同槽编译薄启动器。槽 1 已释放，独立检查无编译或链接进程。原候选通过主机版本和 ELF 核对。只读挂载对照通过，候选因 `libstdc++.so.6` 闭包缺口在 `initialize` 前退出 127，模型请求 0。

已静态核对 GNU C++ 归档并准备单独的静态链接候选源码。下次分配槽位后按 [复验命令](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#下一次排队复验) 生成 ELF 和收据，核对闭包再复跑 ACP。当前仍待 ARM64 正向、AMD64 构建与隔离，以及正式安装和选模。生产门控保留，本轮未启动 AMD64 Cargo 或 QEMU。

## 2026-12-04 ARM64 静态闭包通过，ACP 启动仍待排查

Rust 1.100.0、ThinLTO 与 `-j 1` 在 ARM64 槽 1 产出静态 C++ 闭包候选，耗时 849.97 秒。已独立核对锁移除、编译进程退出和收据复制。ELF 的动态闭包完全落在既有沙箱集合内。只读探针通过，候选初始化前退出 1，模型请求 0。保持沙箱的非编译追踪确认 Tokio 信号驱动创建匿名 Unix 流对时收到 `EPERM`。见 [ARM64 实测](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#2026-12-04-arm64-静态闭包复验)。保留生产门控和任务卡。

薄启动器链接了任务 4 已有匿名流对规则。VT Code 正式 Unix relay 仍走默认模式。三轮均已复核只读成功与清理。已准备 VT Code 专属二阶段 exec 锁，固定源仅在私有准备目录，尚待编译。公共仅线程接线由任务 4 接续，原挂载范围保留。见 [交接与待验边界](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#匿名信号流对与任务-4-交接)。

任务 4 接线已提交 `53fac7dc44`。ARM64 和 AMD64 已准备同摘要的供应商源码及接线后的薄探针源码。复用两处工具链、槽位缓存和 ARM64 旧证据。各架构正向仍须生成新候选和薄启动器；本段未启动 Cargo 或 QEMU，保留生产门控和任务卡。[排期命令](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#执行锁双架构排期)

ARM64 执行锁候选已构建并核对 ELF 闭包。ACP 握手、只读隔离、两层 seccomp、两轮合成模型和一轮撤权拒绝均通过。已修复薄探针的编译问题和首轮清理问题，复跑最终残留为 0，独立复核槽锁与编译进程均已清理。AMD64 和生产入口验收待排期，门控继续保留。[ARM64 复验回执](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#2026-12-04-arm64-执行锁候选通过)

ARM64 制品与构建收据已独立复量。既有撤权证据限于薄探针夹具。七补丁合同已放入私有源码，现有生产审查槽为空。先排一次 ARM64 槽运行一个定向网关绑定测试，取得现用连接被删除后相同请求被拒、上游新增 0 和清理证据。独立审查隔离回执后再排一次正式网关构建，验证安装、默认发现、选模、篡改和清理。轻量制备检查 5 项通过，Rust 与实机待排期。AMD64 仍等独立构建、隔离和审查。[验收命令与证据顺序](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#arm64-网关撤权与正式入口排期)

ARM64 真实网关绑定定向用例已通过 1 项。删除连接返回 200，复用仍有效的旧 Unix 绑定重放返回 409，上游增量为 0，沙箱及 relay 目录已清理。槽 1 于 14:34:46 独立确认释放。当前待独立复核隔离回执、正式入口验收及 AMD64 排期，保留生产门控和本卡。[构建与实测回执](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#2026-12-04-arm64-网关绑定撤权通过)

已从原生隔离与真实网关绑定两份实测回执生成 ARM64 隔离合同。共享实验网关所需的七补丁 overlay 和三件套已放入任务 1 可复用的 ARM64 私有套件，客体摘要回读和 9 项轻量制备检查通过。当前等待独立复核与单次共享 `vw-cli/shiju` 构建，再跑 VT Code 正式入口；生产门控继续关闭。[共享实验网关交接](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#arm64-共享实验网关交接)

ARM64 共享实验网关已实测。冷安装、重装、默认发现以及打包态和已装态各三项篡改拒绝通过。默认选模因两个 ACP 环境键返回 400；显式已审入口的空环境选模和回读通过，聊天仍受现行全访问门控阻断，上游新增 0。公开删除连接后返回未找到模型，上游新增 0，网关和私有资源已清理。保留任务卡与生产门控，待修复正式启动并排 AMD64。[共享网关实测](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#2026-12-04-arm64-共享实验网关部分通过)

已修复 VT Code Linux 受审连接的默认规格环境冲突。新增默认、显式、拒绝自定义环境及篡改的定向用例。本轮未运行 Cargo 或 QEMU，等待与任务 4 独立完成的桌面只读接线一并复验正式安装、选模和首轮。生产门控与任务卡继续保留。[复验范围](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#默认选模修复待复验)

ARM64 共享实验网关的默认冷装、发现、选模、只读隔离首轮、六项篡改拒绝、公开撤权与清理均通过。撤权后上游新增 0，原活动 Unix `200/409` 回执保留。AMD64 最小探针归档已在宿主制备并回读，待分配槽 1 构建及随后独立 QEMU 验收。生产门控和本卡继续保留。[默认正向回执及 AMD64 排期](../../docs/dev/acp/mcp-acceptance/linux/vtcode.md#2026-12-04-arm64-共享实验网关默认路线通过)
