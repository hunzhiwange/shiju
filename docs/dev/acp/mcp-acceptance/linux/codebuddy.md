# CodeBuddy 2.179.3 Linux 验收

| GNU 架构 | 制品合同 | 当前缺口 |
| --- | --- | --- |
| x86_64 | 固定 npm 包、x64 原生助手与依赖、托管入口 `codebuddy --acp` | 公共 Linux 安装/发现槽位未注册，未生成运行证据 |
| aarch64 | 同一固定 npm 包、arm64 原生助手与依赖、托管入口 `codebuddy --acp` | 公共 Linux 安装/发现槽位未注册，未生成运行证据 |

制品摘要、npm 完整性和执行位清单见 [Linux 制品合同](../../../../../patches/acp-model-source/codebuddy/linux-artifacts.json)。供应商安装器在私有暂存目录按清单安装并应用已有补丁，校验主入口、原生助手和依赖后才发布。它提供 `managed_runtime/codebuddy.rs::PROFILE`，待任务 2 在 `linux_profiles.rs` 声明供应商模块并注册 `codebuddy`。当前公共入口仍走既有原生分支，安装返回成功也不视为固定制品安装。

- 驱动核对冷装、重复安装、原生助手损坏后的拒绝和恢复发现。接通固定原生槽位后，当前共享策略仍会拒绝缺少当前全访问授权的原生工具会话。驱动记录此拒绝，回环模型请求、流式续轮、取消及重启恢复等待受限宿主证据。
- `session_model` 保持 Linux 门控。驱动核对能力查询和来源选择均拒绝。私有回环没有调用付费模型，未做供应商账号登录及授权验收。
- 驱动在私有原生进程回读 `default → plan → default`。正式网关受限会话通过启动边界后，驱动可分别核对临时文件写入的批准、拒绝及实际文件状态。退出计划的独立分类由单元测试覆盖，仍需原生计划确认与权限隔离证据。
- 选中 Skill 和 MCP 走正式拒绝校验。两种架构的选中与未选隔离、MCP 实际批准和拒绝、HTTP/SSE、撤权、分叉和进程清理尚无运行证据。原有共存探针使用同版本补丁，等待有证据的生产挂载路径后可复验；历史 macOS 结果见 [CodeBuddy 验收](../codebuddy.md)。

本轮只编写实现和测试。Cargo、单元测试及双架构实机验收留待统一回归。接上任务 2 的安装槽位后，在两台非 root Linux GNU 目标机分别运行：

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent codebuddy --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/codebuddy.json"'
```
