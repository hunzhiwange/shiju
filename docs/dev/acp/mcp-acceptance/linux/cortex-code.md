# Cortex Code Linux 验收

固定供应商版本为 `1.2.46+175654.6f8561fd271f`。Linux GNU 使用官方原生 `cortex acp serve` 处理 `cli_local`。网关安装校验发行归档和单独解出的原生程序，发布后按当前架构复核路径、参数和摘要。已有自定义命令沿用原有解析。归档 URL、原生 ELF 和私有 Provider 候选 ELF 的目标摘要见 [Linux 制品清单](../../../../../patches/acp-model-source/cortex-code/linux-artifacts.json)。

| 架构 | 原生账号 `cli_local` | 指定 Provider `session_model` | 技能与 MCP |
| --- | --- | --- | --- |
| GNU x86_64 | 安装及原生握手待回归。供应商登录、模型请求和后续会话行为待取证。 | 网关拒绝。候选已有 ELF 补丁，缺经验证的 Linux 启动器及隔离。 | 网关拒绝会话挂载。审批、续轮和撤销待取证。 |
| GNU aarch64 | 安装及原生握手待回归。供应商登录、模型请求和后续会话行为待取证。 | 网关拒绝。候选已有 ELF 补丁，缺经验证的 Linux 启动器及隔离。 | 网关拒绝会话挂载。审批、续轮和撤销待取证。 |

受管 Provider 的现有包装器和 MCP 桥使用 Darwin `sandbox-exec`。Linux Provider 候选只在私有验收目录生成并核对目标摘要。开放前需在两种架构分别证明工作区与写入范围、宿主凭据隔离、绑定中继网络、按次审批及结束时的进程清理。历史 Darwin 结果见 [Cortex Code 验收](../cortex-code.md)。

## 正式入口回归

在两种目标机器分别执行，文件按 `uname -m` 归档。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent cortex-code --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/cortex-code.json"'
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib cortex_linux_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_cortex_code_
```

验收驱动使用私有 HOME，覆盖首次安装、重复安装、损坏时发现拒绝、原生握手、Provider 选择拒绝、MCP 挂载拒绝及进程清理。供应商登录和授权须另行取证。取得授权后，登录验收应分别记录指定账号真实模型请求、多轮与取消、重启恢复、跨会话状态隔离及工具批准和拒绝后关联的续轮结果。两种架构均尚未执行 Cargo、单元测试或实机验收，无测试计数及运行证据。
