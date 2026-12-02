# iFlow 0.5.19 Linux 验收

状态为待统一回归。正式安装、内置发现和显式托管会话均使用 [v4 清单](../../../../../patches/acp-model-source/iflow/linux-mcp-artifacts.json)、固定 npm 锁和 `--experimental-acp`。旧目录保留在原位置。发现入口检查锁文件、补丁后 bundle、当前架构的 ripgrep 和 `pty.node`，并拒绝被重定向的 npm `.bin` 目录。

| 目标 | 托管安装与发现 | 本地选模、会话选模 | 挂载与权限 |
| --- | --- | --- | --- |
| GNU x86_64 | v4 固定候选，待原生回归 | 本地选模与显式会话选模待验 | 同会话恢复、工具审批与撤权待验 |
| GNU aarch64 | v4 固定候选，待原生回归 | 本地选模与显式会话选模待验 | 同会话恢复、工具审批与撤权待验 |
| 其他 Linux 架构或 libc | 沿用供应商本机安装，v4 不适用 | 显式本机配置沿用原有规则，会话选模拒绝 | 托管 MCP 与选中 Skill 投影拒绝 |

`cli_local` 由 iFlow 的本机配置选模。Linux 公共能力查询和模型源选择接口继续拒绝 `session_model`，等待两种架构的正式证据。探针通过既有显式网关请求验证 v4 的 `session_model` 路径，并断言公共入口继续拒绝。`session_model` 与当前交互审批是 Linux 托管 MCP 和选中 Skill 的前置条件。项目 `.iflow/settings.json` 在托管会话中只提供服务名。未选服务禁止启动，选中服务经宿主审核投影和一次性工具审批。专项覆盖项目与会话来源共存、同 ID 移除会话挂载、执行中撤权和旧批准重放。原生读工具专项分别检查批准、拒绝及取消，并观察未选服务的启动标记与调用计数。

正式驱动从空配置经网关安装两次，验证 v4 发现、旧目录保留和篡改后的发现及能力拒绝，再启动真实 iFlow ACP。两个模型来源各自使用独立回环上游、鉴权与模型名并核对流式多轮、跨会话隔离、取消后继续、网关重启后恢复同一会话以及拒绝对已启动会话换源。MCP 服务和上游模型使用回环夹具。

## 待补证据

两种架构分别归档实际主机 glibc、Node 版本与摘要、网关与制品摘要、断言数、各来源模型请求、工具审批与执行计数、进程清理结果。当前未运行 Cargo、单元测试或 Linux 实机验收。供应商账号登录、授权和真实模型请求单独待验。分叉、档位、所有受限宿主隔离负例和 DEB/RPM 也缺本轮 Linux 实测。[历史 macOS 验收](../iflow.md) · [历史模型来源验收](../../../../shiju/acp-model-source/evidence/iflow.md)

## 统一回归

在两种 GNU 架构的非 root 环境运行。正式驱动在隔离网关安装 v4，并用该安装自动执行同 ID Skill 恢复、三种 MCP 挂载专项和 `--iflow-native-approval` 对应的原生权限阶段。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_iflow_
python3 -m unittest discover -s scripts/tests -p 'test_iflow_linux_acceptance.py'
python3 patches/acp-model-source/iflow/linux_mcp_contract_test.py

python3 scripts/cargo_slot.py sh -c '
  cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp || exit
  out="target/acp-linux-evidence/$(uname -m)/iflow"
  mkdir -p "$out" || exit
  python3 scripts/verify_acp_linux_backend.py --agent iflow \
    --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" \
    --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "$out/backend.json"
'
```

为分别归档专项 JSON，先经正式网关 `POST /v1/desktop/acp-install/iflow` 准备同架构 v4 安装，再将 `IFLOW_COEXISTENCE_RUNTIME` 指向该安装的绝对路径。

```sh
python3 scripts/cargo_slot.py sh -c '
  cargo build -j 1 -p vw-cli --bin shiju || exit
  out="target/acp-linux-evidence/$(uname -m)/iflow"
  mkdir -p "$out" || exit
  for mode in session-mount both-sources in-flight-revocation; do
    python3 scripts/verify_acp_linux_model_mounts.py --agent iflow \
      --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --output "$out/$mode.json" "--$mode" || exit
  done
  python3 scripts/verify_acp_skill_coexistence.py --agent iflow \
    --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --output "$out/native-approval.json" --iflow-native-approval
'
```
