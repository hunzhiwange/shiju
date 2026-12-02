# Employee ACP Linux 验收

| 环境 | 状态 | 待取证 |
| --- | --- | --- |
| Linux GNU x86_64 | 待回归 | 隔离回环和正式网关报告、制品版本与摘要 |
| Linux GNU aarch64 | 待回归 | 隔离回环和正式网关报告、制品版本与摘要 |
| 真实产品租户 | 待回归 | 两个授权测试账号、各自可用的私有员工、同一个可用的共享员工及受控 Worker |

本轮只编写验收驱动和定向测试。Cargo、单测、Linux 实机及真实账号路径均待统一回归。当前没有两架构的正式报告及通过断言数，生产门控沿用现有实现。

## 合同和证据

- 员工入口随 `shiju` 发布。正式驱动检查内置发现、供应商安装拒绝、随包子命令、内置诊断握手、命令覆盖拒绝及缺凭据拒绝。Linux 回环在产品轮次挂起时检查实际子进程的绝对入口、二进制身份和取消后的进程回收。
- 产品选择员工模型。驱动通过空会话的模型来源写入接口核对 `session_model` 被拒绝。报告中的 `cli_local` 对应员工请求通路，实际回复来自产品。网关对员工会话保持 `DenyAll`，忽略工具授权和挂载选项。定向网关测试给模拟 ACP 子进程提供允许和拒绝选项，核对客户端请求全访问时仍拒绝写入类工具审批。ACP 服务端原有定向测试覆盖直接提交 MCP 挂载时的协议拒绝。
- 回环由真实网关和员工 ACP 子进程访问测试 IAM 与产品服务。断言包括私有员工两轮 SSE 断线续接与正文去重、双账号私有和共享会话、重启后 IAM 身份重验及记录迁移、原提交键重试、产品确认停止和撤权后的拒绝。
- 正式驱动接收两个授权私有测试账号，验证两类会话的流式续轮、重启后的续接和交叉读取拒绝，并用原本地身份与另一账号凭据核对 IAM 绑定、员工目标变更拒绝和本地撤销。未提供账号文件时，账号阶段标为 `credential_unavailable`。正式驱动仍将取消、挂载和审批标为 `capability_unverified`，这些阶段需要实际 Worker 或相应受控测试证据。
- 真实产品验收需另在目标租户核对产品取消确认、Worker 实际停止以及产品端撤权后的既有会话拒绝。部署版本与账号准备见 [数字员工 ACP 接入与验收](../../../../shiju/数字员工-ACP-接入与验收.md)。

## 统一回归命令

从仓库根目录执行。在两种非 root Linux GNU 宿主分别运行，定向测试应实际执行 1 项。

```bash
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-cli --features employee-acp-test-support --test employee_acp_roundtrip employee_acp_gateway_roundtrip -- --exact
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib employee_acp_gateway_verifies_account_and_waits_for_product_stop
```

```bash
python3 scripts/cargo_slot.py sh -c '
  cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp &&
  python3 scripts/verify_acp_linux_backend.py --agent employee-acp \
    --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" \
    --acp-bin "$CARGO_TARGET_DIR/debug/acp" \
    --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" \
    --output "target/acp-linux-evidence/$(uname -m)/employee-acp.json"
'
```

用正式安装制品复验时，将三个二进制参数指向同一部署版本的绝对路径。正式账号场景将权限为 `0600` 的当前用户私有 JSON 文件重定向到该命令的标准输入。文件包含 `shared_employee_id` 和 `accounts`，其中 `accounts` 恰有两项，每项包含 `credential` 和 `private_employee_id`。测试须使用已获授权且有权新建测试会话的账号和员工。驱动只在请求头使用登录凭据，并在隔离网关中生成临时 SKey。使用的员工须能在多轮中按提示准确复述随机标记，并提供分段文本响应。报告仅保留共用验收器输出的阶段计数、版本与摘要。
