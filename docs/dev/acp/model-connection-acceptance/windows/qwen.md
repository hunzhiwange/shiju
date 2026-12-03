# Qwen Code Windows 模型连接

任务 134，2026-12-03。双架构受管运行树、私有配置、权限身份和正式启动接线已实施，状态为待回归。共有 API 消费任务 115 的 `a7638e51d0`，本机权限和 ARM64 制品消费任务 50；两个架构的 `session_model` 均已接通。本轮未运行 Cargo、单元测试、供应商程序或实机验收，原生有效用例数为 0。

## 双架构实施与制品

提交 `b39c8bdb5` 将原版安装推进为受管制品：官方 Qwen Code 0.26.7 ZIP 的 1,418 个运行文件保持完整固定，五个 JS 文件按已有受审 recipe 应用模型与认证锁。统一补丁由内置安装器消费，完整输入和输出均固定摘要。ARM64 使用 Node 官方 ZIP 加四个固定 npm 归档，同样固定五个补丁文件的原版输入与输出，共 1,403 文件。原版输入与受管运行时分目录，避免覆盖已安装的原版。安装、来源能力和已获原生回执分别记录。

| 对象 | 固定摘要或位置 |
| --- | --- |
| 官方 ZIP | SHA-256 `e833ff403912a7621cf12669fd5d2014af2f1f6198c07f259ee5d8fc46fc533d` |
| Node 22.23.4 x64 | SHA-256 `dccc52de28d8df2ee22d2062424f8c563070d95d8ad70c54c4bf01d590dec14f` |
| 受管 cli-entry.js | SHA-256 `89c392458627a27448ffaed32102554f0cb72a70f4ec1e60527fa56068afb387` |
| 生产 unified patch | SHA-256 `220d2f4856963a2e9b0bbb08e9aa6cebec552cb550e0f4d18a3d0a9bfc09590e` |
| 完整受管运行树权限指纹 | `40010e2b33815279b42595e4ede1f4c31713177e8afd1abfbfead88abec4ecf2` |
| ARM64 Node ZIP | SHA-256 `a8b8cd79cbbb3062435f449591d98dd63730bbbf30ce2d7cc3a6376c236cb111` |
| ARM64 Node 22.23.4 | SHA-256 `64d9f6e69b4703870e8cd30a3477127df8b683ea04feb03660e439396549042a` |
| ARM64 完整受管权限指纹 | `64e27560e97f3193b2bd6dc2c1e0c72f98153e18349b037cdab39a1d9123c08b` |
| ARM64 本机制备目录 | `/tmp/shiju-qwen-windows-managed-arm64-20261203`，包含 `runtime/` 和制备回执 |
| x64 持久缓存 | `/Users/xiangmin/.cache/shiju-acp-bound/task134-qwen-windows-x64-20261203`，由主调度独立核验完整 1,418 文件树 |
| x64 本机制备目录 | `/tmp/shiju-qwen-windows-managed-20261203-v2`，包含 `runtime/`、`contract.json`、`reviewed.patch`、`receipt.json` |
| 原版缓存 | `/tmp/shiju-qwen-win.2dJQQI/qwen-win-x64.zip` |

`prepare_windows.py` 校验固定 ZIP、完整白名单、recipe 输入和全部补丁输出。已用生产 `apply_reviewed_patch` 重新制造运行树，x64 的 1,418 文件和 ARM64 的 1,403 文件摘要分别全部匹配；没有执行供应商代码。生成 patch 使用一行上下文，避免旧补丁器对零上下文插入的偏移；这属于制品制备，不计作运行测试。

生产发现绑定绝对 Node、绝对 JS 和固定 `--acp --experimental-skills`。驱动在配置前再次核验完整安装身份，只使用私有中继令牌；`QWEN_HOME`、settings 和令牌随请求 profile 回收，历史在状态根下按租户/已认证用户/项目/会话散列分隔，跨模型修订保留。`TenantScope` 序列化不携带认证用户，因此历史散列显式加入 `tenant.user_id()`，拒绝共享旧的无用户目录；同用户跨 provider/model/generation 轮换仍可复用历史。主辅 generation 配置固定所选模型，供应商环境文件、外部认证/模型切换和更新路径不能替代受管配置。完整权限指纹包括 Node、脚本、权限实现和原生依赖。原生审批和会话回读沿用已有 Qwen 合同，不自动授予 yolo。

[Windows 前序回执](../../windows/qwen.md) · [固定合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/qwen.json) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qwen.rs) · [制备入口](../../../../../patches/acp-model-source/qwen/prepare_windows.py)

## 正式入口与回归范围

| 分支 | 当前回归目标 |
| --- | --- |
| 两架构，API key，`qwen3-coder-plus`，Chat → Chat | 正向两轮、glob 调用及同一 ID 结果回放、取消和撤权后零请求 |
| 两架构，API key，仅 Responses 路由 | 选模阶段明确协议拒绝，零推理请求 |
| Windows ChatGPT，`gpt-6.1-sol` | 当前本机连接方法仍在连接阶段拒绝；本机授权接通后另核 Qwen 原生 Chat 合同，不能借原生 Responses 绑定宣称已支持 |
| ARM64 | 固定 Node ZIP + npm 归档及受管补丁、完整权限树和握手回读均已齐，按同一 Chat 场景独立回归 |

预登记入口 `acp_bound_windows_qwen` 的两个分支均使用各自受审 Node 运行时和正向场景，不再依赖 `runtime:null` 拒绝占位。固定客户端协议为 Chat，不随上游配置静默变更。两个架构均声明同一受审补丁，完整树指纹分别固定。Windows 的 verified release/platform 元数据继续不公布，等待实际原生模型请求证据。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/qwen.json) · [Windows 配置测试](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qwen_windows_tests.rs) · [权限测试](../../../../../crates/libs/acp-access-policy/src/access_policy/qwen_windows_tests.rs)

## 准确补验命令

先在两个 Windows 原生目标分别确认 `rustc -vV`，保存实际 OS、Rust host、源码提交、CLI 版本与制品摘要。只使用私有网关与脱敏合成连接；真实账户另取获授权回执。以下命令本轮均未运行。

```powershell
py -3 patches/acp-model-source/qwen/prepare_windows.py --archive "$env:SHIJU_QWEN_FIXED_ZIP" --output "$env:SHIJU_QWEN_PRIVATE_OUTPUT"
# ARM64 使用对应 Node ZIP 与固定追加归档目录，输出目录必须未存在
py -3 patches/acp-model-source/qwen/prepare_windows.py --architecture aarch64 --archive "$env:SHIJU_QWEN_NODE_ARM64_ZIP" --archives "$env:SHIJU_QWEN_FIXED_ARCHIVES" --output "$env:SHIJU_QWEN_PRIVATE_OUTPUT"
py -3 -m unittest discover -s scripts/tests -p "test_qwen_windows*.py"
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --test acp_qwen_windows qwen_windows_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_qwen_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-access-policy windows_qwen_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry windows_qwen_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-client qwen_windows_
```

两个架构的原生静态安装/配置用例需先将受管树安装进专用私有网关根。完整权限树测试的 `SHIJU_QWEN_WINDOWS_REVIEWED_RUNTIME` 指向上述 `runtime/`。以下每条精确命令预期命中 1 项，必须记录实际命中数及退出码：

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib acp::model_source::drivers::qwen::windows_tests::windows_qwen_reviewed_installation_can_configure_managed_chat -- --ignored --exact --nocapture
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-access-policy access_policy::qwen::windows::tests::windows_qwen_permission_identity_matches_reviewed_tree -- --ignored --exact --nocapture
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --test acp_qwen_windows qwen_windows_installed_managed_chat_source_is_available -- --ignored --exact --nocapture
```

正式网关回环需将本架构 `runtime/` 内容放在专用根的 `config/acp-runtime/windows/qwen-0.26.7-<x86_64 或 aarch64>-model-source-220d2f485696/`，并将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向该专用根。不得指向生产账号目录。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qwen -- --ignored --exact --nocapture
```

每架构该入口预期命中 1 项，内部场景数另行记录。每个架构的正向场景必须得到真实 CLI 回复及工具 ID 往返；取消、撤权、错误来源必须记录零新增推理请求。深度脚本的安装、篡改和来源检查与该入口分别取证，技能挂载和完整 MCP 共存仍跟踪任务 50，不阻断本卡无挂载回归；不能用静态组装或握手替代实测。
