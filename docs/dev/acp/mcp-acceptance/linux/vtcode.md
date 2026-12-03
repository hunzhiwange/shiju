# VT Code Linux 深度验收

固定版本为 VT Code `0.183.0`。正式网关安装与发现使用 `linux.json` 的原版制品、`acp` 参数和两个 ACP 环境开关。安装校验归档和可执行文件摘要。发现复核当前架构的可执行文件摘要。原生工具路径要求当前会话已授权全访问。

| Linux GNU 架构 | 固定入口 | 原版网关回环验证 | 托管制品和隔离 |
| --- | --- | --- | --- |
| `x86_64` | 上游归档与可执行文件摘要均已固定 | 待回归 | 缺补丁制品摘要、原生 Bubblewrap 与会话验收 |
| `aarch64` | 上游归档与可执行文件摘要均已固定 | 待回归 | 缺补丁制品摘要、原生 Bubblewrap 与会话验收 |

正式验收驱动通过网关检查安装两次后的发现结果、摘要损坏时的拒绝和还原后的发现。原版 `cli_local` 通过私有回环模型检查请求模型、已安装进程身份、网关 SSE 多轮、取消后续轮、网关重启后的历史以及进程清理。模型夹具复用 VT Code 的非流式 Chat Completions 合同。供应商账户登录、实际授权及付费模型请求尚无 Linux 验收证据。

`linux.json` 的 `managed_source_candidate` 固定了候选源码、锁文件和五个补丁。Unix relay 补丁将固定 HTTP origin 送到私有 Unix socket，bearer 补丁从只读挂载的请求级 TOML 取凭据。审批补丁限制为单次批准，并为投影 MCP 转发保留原调用 ID。源码合同核对不构成发行物或宿主沙箱证据。原版入口的 `session_model`、选中技能和会话 MCP 仍由生产入口拒绝。验收驱动记录这些拒绝，以及原生会话撤回全访问后的拒绝。

每种架构需在非 root 原生 Linux GNU 宿主分别确认 Bubblewrap、用户命名空间和 seccomp 可用，并以补丁制品验证只读配置、Unix socket、单请求身份、工具实际批准与拒绝、撤权以及 socket、进程与挂载清理。补齐制品摘要和对应架构的正式路径证据后再调整生产门控。原版回环模型与拒绝路径的验收命令如下。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent vtcode --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/vtcode.json"'
```

本轮仅实施并编写测试。Cargo、单元测试、验收驱动及两架构实机验证留待统一回归。

[Linux 制品合同](../../../../../patches/acp-model-source/vtcode/linux.json) · [候选源码补丁](../../../../../patches/acp-model-source/vtcode/README.md) · [既有 VT Code 验收](../vtcode.md)

## 2026-12-03 制品链接续

已新增 `prepare_linux.py` 和受管安装 profile。非 Cargo 准备命令实际退出 0，产出 `target/acp-vtcode-linux-prepared-v1/source/` 与 `source-receipt.json`；归档、锁文件和五个补丁均按固定摘要核对，补丁后源码树 SHA-256 为 `917a718317a8422bec2d8435105e0d19b89338fe2cb415914127a07929adcdf2`。源码合同现固定该摘要，不能修改收据自报摘要来替换源码。

构建子命令在各自非 root GNU 主机核对 Rust host，通过现有槽位及同一租约复制产物，生成 `vtcode`、构建收据和摘要。该命令本轮未运行。安装消费路径是 ShiJu 可执行文件旁 `vtcode-linux-managed/<GNU triple>/{vtcode,build-receipt.json,isolation-receipt.json}`；核验后原子发布到 `config/acp-runtime/vtcode-0.183.0-linux-managed-v1/`，不覆盖原版目录。系统包可由 root 持有，安装只打开普通文件，复制到用户私有暂存再核验受审摘要与目标身份。

清单中双架构 `executable_sha256`、`build_receipt_sha256`、`isolation_receipt_sha256` 当前均为空。安装继续使用原版，受管能力不发布；构建成功或本地自行编写收据都不构成放行条件。后续须按 [制品说明](../../../../../patches/acp-model-source/vtcode/README.md) 获得两个架构的构建及原生隔离证据，审查后将摘要固定到仓库清单，再走正式安装、发现与来源选择验收。条件驱动复用已有 `spawn_vtcode_linux`、`vtcode_linux_command`、只读模型配置和 Unix relay；技能/MCP 的 Linux 门槛保持不变。

新增 5 项准备脚本单测和 5 项受管身份单测，覆盖源码/补丁篡改、GNU 架构、完整审查、回执损坏、隔离失败、链接、额外文件和可写制品。脚本仅做 AST 读取，Rust 新文件仅格式读取；单元测试、Cargo、适配器执行与实机验收均未运行，实际测试数 0。

2026-12-03 已完成共享驱动表登记：`drivers/mod.rs` 的 `linux_driver` match 调用 `"vtcode" => vtcode::linux_driver(),`，正式入口现已连接专属受审身份工厂。双架构三项受审摘要仍为空，未安装完整受审制品时工厂返回 None，当前 `session_model` 继续拒绝；原版 `cli_local` 保留。任务 46/56 转为待回归，不表示已通过构建或原生验收。本次未运行 Cargo、单测或实机，未更改权限、发布或线上配置。
