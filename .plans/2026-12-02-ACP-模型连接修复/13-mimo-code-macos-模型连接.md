# 任务 13 · MiMo Code · macOS 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：待回归

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[现有模型来源支持记录](../../docs/shiju/acp-model-source/support-status.md)和正式驱动。

预计会话范围：只处理 `mimo-code` 在 macOS 的模型连接与会话链路。分别核对 Apple 芯片和 Intel 的制品与门控。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/macos/mimo-code.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/macos/mimo-code.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/mimo_code.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。
- 生产：若回执指向该适配器，修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/mimo_code.rs` 中对应分支。本卡负责本 key 的共有驱动修复。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对受管 Chat 及工具结果回放，沿用已有选集策略。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_macos_mimo_code` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_mimo_code -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_mimo_code -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-apple-darwin 与 aarch64-apple-darwin 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 实施进展

- 通过任务 8 已登记的 `acp_bound_macos_mimo_code` 接入 Apple 芯片静态夹具。原生 Chat 正向场景、ChatGPT 协议拒绝、工具结果回放、续轮、取消和撤权均已写入夹具。
- 任务 136 已接通无制品拒绝入口（`20f8c0ed88`），并在 `18026bb05c` 将 MiMo 的 HOME 与工作区分离。静态核对确认旧路径重叠阻塞已解除。
- Intel 的生产选模在准备启动前因平台门槛返回 `UnsupportedCli`。已补无制品的 API key 与 ChatGPT 零推理请求网关用例，以及同一选模能力校验的单元用例。Intel 可按拒绝合同单独复跑。
- ARM64 制品前置缺口现已解决：按生产固定输入在私有目录完成重建，实际可执行文件及收据位于 `$HOME/.cache/shiju-acp-bound/task13-mimo-code-macos-20261203/config/acp-runtime/mimo-code-0.1.17-model-source-v1/`。来源与实际摘要已接入专属夹具，详见下文新增实施记录；绑定连接仍待统一回归。
- Cargo、单元测试、红灯、绿灯及原生验收本轮均未执行。
- 具体路径、合同依据与补验命令见 [静态记录](../../docs/dev/acp/model-connection-acceptance/macos/mimo-code.md)。

## 前置复核与已解除事项

- 基线 `7478a8535b` 的正式驱动将 `mimo-code` 路由为 Chat，先做协议准入再配置私有中继，受审版本为 0.1.17。当前生产支持门槛保持不变。
- `273ec9adf7` 已写 Intel 来源能力拒绝单元用例；`20f8c0ed88` 已登记正式网关回归；`18026bb05c` 已分离 HOME/工作区并写入布局与环境合同断言。旧 HOME 重叠问题已解除，以上源码核对不是运行通过。
- 初次复核未找到完整 ARM64 制品对；该历史缺口已由下文私有制备交付解决，不再等待外部提供。Intel 无制品拒绝回归可独立运行；ARM64 可使用已交付缓存根。
- 按本轮指定的 `do-task-plans-speed` 不运行 Cargo、单元测试或实机验收；真实账户与 `cli_local` 对照留统一回归。遵循本轮明确要求保留待回归卡片。

## 2026-12-03 扩大前置范围后的实施

- 已按追加授权自行解决 ARM64 制品缺口，不再等待外部提供文件。新增 `build-macos-reviewed.py` 复用正式安装器，在仓库外空 HOME 下制备固定源码、原补丁、Bun 1.3.14 和锁文件的实际可执行文件。组装退出 0，内置版本元数据检查为 0.1.17；没有启动 ACP、运行 Cargo、单元测试或模型原生验收。
- 原始制备树：`/private/tmp/shiju-mimo-code-macos-task13-20261203`；可直接供统一回归消费的无凭据根：`$HOME/.cache/shiju-acp-bound/task13-mimo-code-macos-20261203`。其中相对路径仍为 `config/acp-runtime/mimo-code-0.1.17-model-source-v1/mimo` 及同目录收据。
- 新二进制 SHA-256 为 `499ce942e973c263c869953fb7fdc8fb6752aec29c670a78d9193adbd6c071b1`，检测到 7 处实际构建根绝对路径嵌入；历史二进制摘要仍是旧制品的信任根，新制品已独立复核并新增固定信任根。新增 MiMo 专属夹具来源校验模块，仅在 ARM64 隔离子进程中核对固定版本/源码/补丁/Bun/锁文件、Mach-O 架构、实际摘要及源码中固定的已复核摘要后更新该次夹具摘要；收据自报来源或自报摘要不能授权新二进制。继续调用原生产发现和身份校验，不修改生产合同或放宽门槛。
- 编写 Python 正向组装与来源/路径边界测试、7 项 Rust 来源校验测试，覆盖实际摘要接入、篡改来源与二进制、错误架构、错误卡片、逃逸路径；本轮均未运行。已有 Intel 合同与无制品拒绝分支保持可独立回归；当前没有 Intel 正向受审隔离依据，不由 ARM64 构建推断其能力。
- 状态仍为待回归，按本轮明确要求保留公共计划和卡片。准确的制备、ARM64 绑定连接、Intel 独立拒绝及新增单元回归命令见验收记录。真实账户和 `cli_local` 对照仍留统一原生回归。

## 固定制品信任根收紧

- 重新读取可用缓存制品并计算 SHA-256，仍为 `499ce942e973c263c869953fb7fdc8fb6752aec29c670a78d9193adbd6c071b1`，与本次独立复核值和交付收据一致。此项为文件摘要核验，没有执行二进制或测试。
- 夹具只接受源码固定的两个实际摘要：历史 `c086c1bd5c4ada962880f7636de5b07fc442db19edccf3e383887f6f3c47f7ae` 及本次 `499ce942e973c263c869953fb7fdc8fb6752aec29c670a78d9193adbd6c071b1`。继续核对版本、源码、补丁、原生架构、收据与实际二进制摘要。新制品另要求 Bun、锁文件和主机字段；历史制品保留原四字段收据入口，附加字段若存在也须匹配。
- 补写有效 ARM64 头、固定来源字段和匹配实际摘要的伪造收据拒绝用例，以及历史入口兼容用例。仅同源重建成功不会自动获得受审身份；其他新摘要必须独立复核后才能纳入，不能由可修改收据决定。
- 生产安装与 `session_model` 门槛未修改，模型协议、工具回放、撤权和原生回执仍待统一回归。
