# 任务 48｜回归 CLI 工作台、网关及 macOS

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

批次：【批次 3】　依赖：批次 2

状态：未开始

目的：验证 ACP 经真实客户端与网关的跨任务行为，防止 Linux 适配改动破坏原有平台。

来源：`scripts/verify_acp_integration.py` 与 `cli_workbench/recovery_acp.rs`

会话范围：补跨入口集成证据和实际发现的共享调用方问题。每个供应商的实现及单测仍由自身任务负责。

## 文件

- 修改范围为 `crates/vw-agent/src/gateway/api/handlers/{cli_workbench.rs,cli_workbench_tests.rs,cli_workbench/recovery_acp.rs,cli_workbench/recovery_acp_tests.rs}` 的集成差异。
- 复用 `scripts/verify_acp_integration.py`；新增调用方集成断言需写独立测试文件。新建 `docs/dev/acp/mcp-acceptance/linux/gateway-workbench.md`。
- 任务 47 拥有发行包与桌面 UI。任务 48 只使用构建出的 CLI 与网关，也可并行使用已验候选包。

## 步骤

1. 在两架构让真实 `acp` 调用 `shiju acp`，走网关的会话建立、流式多轮、取消、自动恢复与被禁用能力。使用前序任务通过的原生和 session_model 代表适配器验证 CLI 工作台登记、调度、断线重连、原 ID 恢复和已有会话不重复执行。
2. 用两个项目验证关联的会话、工具审批和取消不会串线。确认旧能力设置、错误模型和过期授权在网关与客户端反馈一致。替换候选制品后重连仍按任务 2、3 合同验证旧入口。
3. 在 macOS arm64 用同一提交复验既有托管代表和拒绝项，覆盖安装发现、模型来源、挂载与恢复。无额外 SDK/账号时优先用仓库离线边界。对非本次共享代码问题，注明验证结果与归属任务。

## 测试计划

- 双架构运行
  `python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp && python3 scripts/verify_acp_integration.py --shiju "$CARGO_TARGET_DIR/debug/shiju" --acp "$CARGO_TARGET_DIR/debug/acp" && python3 scripts/verify_acp_integration.py --linux-platform --shiju "$CARGO_TARGET_DIR/debug/shiju"'`。
- 工作台调用方先扩展定向失败测试再复跑 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib workbench_recovery_acp_` 和 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib cli_workbench_acp_routes_isolate_projects_and_correlate_approved_turns`。需运行实际具名测试。
- macOS arm64 运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_platform_dispatch_contract`，再用 `python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli --bin shiju && out=$(mktemp -d) && python3 scripts/verify_acp_skill_coexistence.py --agent gemini --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --output "$out/gemini.json"'` 验证具备受审制品的实际宿主流程。
- 完成证据含 Linux 两架构的 CLI/网关报告、有效测试数和 macOS 实测结论。已有且未变的逐适配器测试由本批前序证据覆盖。
