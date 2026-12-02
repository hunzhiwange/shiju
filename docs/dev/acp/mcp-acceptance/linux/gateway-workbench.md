# ACP CLI 与网关跨平台回归

本轮补齐版本入口和工作台回归断言。Linux GNU x86_64、Linux GNU aarch64 和 macOS arm64 均待统一运行。当前无实测报告、有效测试数、退出码或制品摘要。

## 已接入的回归断言

- 默认构建的 `acp --version` 和 `acp -V` 在缺少 npm 和软件包文件的环境下报告 Cargo 包版本。`acp --build-version` 始终报告编译时版本，供 [Linux 单适配器验收入口](../../../../../scripts/verify_acp_linux_backend.py) 核对 ELF 制品。
- 工作台保留 ACP 启动校验的状态码和错误体。缺失 profile 返回 404，被拒绝的来源返回 400，未获本地恢复授权的请求返回 503。定向测试覆盖模型引用格式、跨项目提交、审批与停止拒绝、取消后旧授权失效、相同请求 ID 在不同项目各自执行，以及同一项目拒绝重放。
- macOS 恢复测试经恢复处理器触发自动恢复，核对原工作台和 ACP 会话 ID、同一恢复轮次重复请求、待审批轮中断与旧授权失效、后续新轮次，以及原适配器报告不支持恢复时的反馈。

## Linux GNU x86_64 与 aarch64

两种架构分别在非 root 的 GNU 环境中从同一提交构建并运行。保留 `results.json` 和 `platform-results.json`，记录架构、源码提交和制品摘要、命令退出码与实际断言结果。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp && python3 scripts/verify_acp_integration.py --shiju "$CARGO_TARGET_DIR/debug/shiju" --acp "$CARGO_TARGET_DIR/debug/acp" && python3 scripts/verify_acp_integration.py --linux-platform --shiju "$CARGO_TARGET_DIR/debug/shiju"'
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-cli-model --lib resolve_vwacp_version_without_package_metadata
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-acp --test version acp_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib cli_workbench_acp_
```

公共脚本覆盖真实 `acp` 与 `shiju acp` 的离线闭环。还需复用前序任务通过的受审原生和 `session_model` 制品，经工作台和网关确认安装发现、认证失败、模型不存在、取消、重连和候选制品替换后的旧入口。工作台自动恢复当前仅对 macOS 直连本地网关开放，两种 Linux 架构均应确认拒绝路径。缺少受审制品或运行证据的模型、挂载和恢复能力继续遵守现有生产门控。

## macOS arm64

同一提交下记录工作台恢复与平台分发具名测试数。持有受审 Gemini 制品时运行宿主挂载探针并保留报告，另核对托管安装发现、模型来源、拒绝和恢复。使用隔离的回环模型可以提供离线证据，供应商账号和付费模型另记。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib workbench_recovery_acp_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib cli_workbench_acp_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_platform_dispatch_contract
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli --bin shiju && out=$(mktemp -d) && python3 scripts/verify_acp_skill_coexistence.py --agent gemini --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --output "$out/gemini.json"'
```
