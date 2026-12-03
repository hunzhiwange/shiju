# 任务 56 · VT Code · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：待回归

原因：固定制备、收据、安装 profile、Linux 私有 TOML、专属驱动和正式 Linux 分派登记均已实施。共享入口阻塞已消除；双架构构建、单测、原生隔离及模型会话验收留待统一回归，受审摘要仍为空，生产能力未提升。

已提交 `fd5436aec`，复用任务 8 已登记的入口。双架构夹具核对原版 0.183.0 安装身份，覆盖 API key Chat 和 ChatGPT Responses 在选模阶段被拒绝且推理请求为零的预期。静态记录含制品合同、已有 `cli_local` 对照入口及解阻后的补验要求。本轮未执行 Cargo、测试或实机验收，红绿灯命令均留待统一回归。

## 2026-12-03 扩展前序实施

已接续前序任务 46，源码准备实际退出 0，固定归档、锁文件和五个补丁已核对，生成 `target/acp-vtcode-linux-prepared-v1/source/` 与 `source-receipt.json`。补丁后源码树摘要固定为 `917a718317a8422bec2d8435105e0d19b89338fe2cb415914127a07929adcdf2`。构建子命令和正式安装消费已实现，不再缺生成制品和安装接线的实施路径。

新增正式 VT Code Linux profile 与条件驱动：必须具备仓库固定的当前架构二进制、构建收据和原生隔离回执摘要，并在安装/发现重新核对后才接受受管身份。未获原生验收前不提升支持；当前双架构摘要均为空，原有选模拒绝夹具仍适用。原版 `cli_local` 和拒绝分支待回归，受管 API key 正向与协议边界须在正式制品复验时确认。前轮“缺非流式夹具”和“无制品生成及安装消费路径”的实施阻塞已消除。

统一回归先完成 [前序任务 46](../2026-12-02-ACP-Linux深度接入/46-vtcode-linux.md) 的双架构 build 与原生隔离取证，再审查固定摘要并从正式入口补实际正向回执。编写了 5 项 Python 准备单测、5 项 Rust 受管制品单测，保留既有身份与来源拒绝单测。另修复 Linux 清空环境后 ACP 开关默认关闭的问题，私有 TOML 显式开启 ACP/Zed stdio，新增配置解析单测；llm-runtime 的 acp_linux_vtcode_ 过滤当前预期 3 项。本轮未运行 Cargo、单元测试或实机验收；原有红绿灯命令仍待统一执行。本卡保留待回归；正式分派已接通，不表示生产支持已通过。

## 前轮核对（历史）

- 重查当前 `linux.json`、正式 Linux 驱动、原版发现入口及 Linux 深度验收记录：原版双架构摘要齐全，受管候选仍只固定源码与五个补丁；无受管可执行文件摘要和对应原生隔离回执，正式驱动仍无 `vtcode`。因此受管正向链路保留已阻塞，不能以原版、macOS 制品或候选源码代替。
- 已消除的旧缺口：共有上游探针已支持非流式 JSON，运行器已有 VT Code 工具回放，不再将这两项作为阻塞。未修改任务 8/136 共有文件。
- 独立分支：双架构原版身份核对、API key/ChatGPT 选模拒绝与零推理夹具、原版 `cli_local` 回环已实施，均待统一回归。新增 Linux 专属单测 `acp_linux_vtcode_rejects_session_model_but_preserves_cli_local`，覆盖正式来源能力拒绝及本地来源保留；已有未受审启动无配置和沙箱副作用的单测继续保留。
- 所缺输入：两个 GNU 原生架构各自可获取的受审补丁制品、可执行文件 SHA-256、固定源码与补丁身份，以及非 root 宿主 Bubblewrap、用户命名空间、seccomp 和会话隔离回执。由前序平台任务完成受管安装发现与正式驱动登记后，本卡再补 API key 正向与协议边界断言。真实账户授权不阻断回环实现，另行取证。
- 统一补验：原卡 `acp_bound_linux_vtcode` 命令每架构预期 1 项、2 个选模场景；`python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_vtcode_` 每架构预期 2 项。原版 `cli_local` 按深度验收记录执行。所有 Cargo、测试、原生验收本轮均未运行，实际测试数 0。
- 本卡保留：实施仍受缺失受审制品与原生隔离输入阻塞；可独立分支已写齐并标明待回归，证据见 `docs/dev/acp/model-connection-acceptance/linux/vtcode.md`。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 46](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `vtcode` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/vtcode.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/vtcode.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/vtcode.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对目标平台专属中继和模型目录，工具对照沿既有审批。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_vtcode` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_vtcode -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_vtcode -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 正式分派登记已接通

2026-12-03 已重新核对共享差异，Windows Grok 的接线已由其所有者提交。本次仅在 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的 `linux_driver(agent)` match 增加：

```rust
"vtcode" => vtcode::linux_driver(),
```

分派调用前序提交 `78f596e703` 的专属函数：GNU 目标仍须经 `reviewed_agent_command("vtcode")` 核对当前架构已安装且完整受审的制品。当前 `linux.json` 双架构三项受审摘要均为空，工厂返回 None，来源能力仍拒绝 `session_model`；原版 `cli_local` 保留。不更改权限、隔离、发布或线上配置。来源拒绝与私有 TOML 单测已在前序提交中编写，本轮只做定向 diff 轻量检查，Cargo、单测与实机均未执行。共享入口阻塞解除，卡片转为待回归；后续按上述命令完成双架构构建和原生取证，审查后才固定摘要及复验正向会话。
