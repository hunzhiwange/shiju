# 任务 123 · DeepAgents · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：前序任务 39 的双架构完整文件树、固定归档与正式安装合同已接入，安装及既有拒绝分支待统一回归。正向 Chat 会话仍缺 DeepAgents 专属 LPAC 只读运行树/私有状态投影和受控模型通道；现有沙箱环境及 session-pipe 合同不能直接承载当前 Node 回环模型路径。两架构原生回执亦未取得，模型能力继续关闭。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 39](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `deepagents` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/deepagents.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/deepagents.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/deepagents.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对宿主已审运行时、代理模型锁及取消。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_deepagents` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_deepagents -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_deepagents -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 快速实施交接

- `44ecd7582` 已提交双架构夹具、两项独立 Windows 单测和[脱敏静态记录](../../docs/dev/acp/model-connection-acceptance/windows/deepagents.md)。API key 的 Chat → Chat 选模拒绝与 ChatGPT 的连接拒绝分开覆盖。任务 6 的本机登录回执仅影响 ChatGPT 分支。
- 已核对夹具结构、预登记入口、制品合同摘要和文档链接。按快速执行要求，未运行 Cargo、单元测试、红灯、绿灯或实机验收，实际运行用例数为 0。
- 无制品拒绝路径已接入；在原生 MSVC x64 与 ARM64 分别运行 `py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_deepagents_` 和本卡精确过滤命令。取得生产受审制品后补验本协议两轮回复、工具结果回放、取消与撤权。

## 本轮接续核对

- 已排除旧阻塞：`20f8c0ed88` 的 `parse_card` 通过 `validate_prelaunch_rejections` 接受省略 `runtime` 的连接/选模拒绝；子进程不查找或复制制品，仍调用正式网关断言。现有双架构夹具均符合此边界，无需重写共享入口或重复添加测试。
- `16d86e170a` 已提供固定 ZIP 内 Node/JS 身份检查，不能再把“不支持 Node 脚本”列为绝对阻塞。它不运行 npm，也不为 DeepAgents 生成制品，启动仍要求完整固定 argv。前序任务 39 的两架构候选仍为 `pending`，尚无可消费的完整受审 ZIP 与文件树摘要；不能用 PATH shim、候选摘要或其他架构制品替代。
- 可独立推进：已有 API key 选模拒绝和 ChatGPT 连接拒绝进入待回归，两项 Windows 单测保留。ChatGPT 正向分支另依赖任务 6；即使本机登录可用，Chat → Responses 仍需按原生协议合同明确拒绝。
- 继续阻塞的仅为原生 Chat 正向会话及 `cli_local` 启动：需前序任务 39/53 交付双架构完整受审 Node/依赖 ZIP、逐文件与原生辅助件证据，并接入经批准的动态模型/工作区参数及原生隔离。固定 ZIP 方案已存在，但当前输入不能等价转换为受审可启动产物。
- 本轮只更新本卡和专属静态记录，未运行 Cargo、测试、安装、实机或真实账户验收；新增实际运行用例数为 0。上述定向命令留待统一回归，保留卡片以跟踪尚缺的实施输入。

- 提交受阻：`git add -- <本卡> docs/dev/acp/model-connection-acceptance/windows/deepagents.md` 多次等待重试仍返回 `index.lock: File exists`。`lsof .git/index.lock` 确认锁由其他 Git 进程持有，未删除锁或暂存其他任务内容。两份记录已保存，待锁释放后按本卡范围独立提交。

- 收尾重试：已核对本任务尚无接续提交；共享索引锁现已释放，仅提交本卡与专属静态记录。上轮持锁失败证据保留，验证仍留待统一回归。

## 扩展前序任务 39 的实际解阻

- 用户已授权扩大到前置实施。复用 `a7638e51d` 的固定归档组件入口，已下载并验证两架构 Node ZIP 与依赖锁全部 56 个 npm 归档的 SHA-512 SRI/来源，生成逐文件映射、精确 Windows 补丁及双架构 4856 文件运行树。没有供应商生命周期或原生代码执行。
- 生产安装合同已为 `reviewed`，版本 `0.1.42-win-5f9b601ab785`；正式入口 `POST /desktop/acp-install/deepagents?report=true`，非 Cargo 准备入口 `scripts/prepare_deepagents_windows.py`，产物摘要和安装/隔离细节见专属 Windows 记录。安装、发现与 Node/JS 二次身份校验沿用共享入口和私有 DACL/原子发布。
- 已实施 Windows 私有模型文件、固定 argv 和启动校验。驱动与 profile 只接受受审安装身份/空用户环境；CLI 校验绑定引用、工作区和回环中继，将运行状态落在私有目录。两种模型来源仍关闭，未把普通 Job 或静态组装当作 AppContainer/真实会话证据。
- 已补写组件/启动边界、合同路径和私有配置测试，更新正式安装探针与旧拒绝断言。保持拒绝夹具不启动供应商进程。新增单测未运行，Cargo、Windows 安装与实机均未执行；只实际运行了制品组装、摘要/PE 头读取、Python/JS 语法和差异检查。
- 当前可独立回归：两架构正式安装/幂等/发现/摘要/篡改拒绝，以及 API key 选模拒绝和 ChatGPT 连接拒绝。未完成的实施为 DeepAgents 专属只读运行树、私有状态及受控模型通道，现有 LPAC 无网络且不接收宿主环境，Stakpak session-pipe 不能直接充当本 key 协议；无等价安全启动路径，因此保留阻塞卡片。随后再取得原生隔离与 Chat 正向两轮、工具、取消撤权回执；不得直接开启能力字段。
- 补验命令：专属 Windows 文档列出的两个 Python unittest、`acp-agent-registry --lib windows_deepagents_`、`llm-runtime --lib windows_deepagents_`（3 项）及 `vw-acp --test onboarding_deepagents`，Rust 均使用 Windows 槽位入口并保持 `-j 1`。本卡精确集成过滤仍为 1 项、含两个拒绝场景。

- 本机审计产物：`/tmp/shiju-deepagents-windows-x64-v3/` 与 `/tmp/shiju-deepagents-windows-arm64-v3/`，各含完整 `runtime/`、确定性 ZIP 和 `review.json`；正式安装不依赖这些临时路径。
