# Qwen Code 0.26.7 Linux 验收记录

2026-12-02 接线与用例已编写。Cargo、单元测试和 Linux 实机验证留待统一回归。表内摘要来自仓库合同，尚无运行报告或断言计数。

| Linux GNU 目标 | 上游 npm tarball SHA-256 | Landlock、ripgrep 和 OpenTUI |
| --- | --- | --- |
| `x86_64` | `4cb0587ce0eb368230b128ffd4ff999e7b517865145a26fdab14b7e744c307f0` | 清单 `x86_64-unknown-linux-gnu` 段 |
| `aarch64` | `4cb0587ce0eb368230b128ffd4ff999e7b517865145a26fdab14b7e744c307f0` | 清单 `aarch64-unknown-linux-gnu` 段 |

[双架构制品清单](../../../../../patches/acp-model-source/qwen/linux.json) · [历史 macOS 验收](../qwen.md)

## 原生入口

- 正式安装在私有暂存目录使用固定 npm 完整性校验，依次应用 v2 补丁和 Linux 守卫补丁。发布前核验 JS/JSON 树、启动器和本架构原生文件。安装、发现和启动复用同一校验。已存在的损坏运行时会被拒绝。重试安装会重新检查当前发行目录。
- 固定入口为 `qwen-0.26.7-model-source-linux-v2/qwen-acp.mjs --acp`，使用 Node.js 22+。启动器将 npm 引导固定在已经核验的本地版本，沿用原生 Qwen 账号和 workspace trust。未安装固定发行物时仍可发现显式安装的原生命令。
- 统一脚本走正式网关，覆盖冷装、重复安装、篡改拒绝、恢复发现、ACP 身份、原生配置向回环 Chat Completions 发出实际请求、流式多轮、取消后续轮和网关重启后的会话续接。用例观察一次性批准后的文件效果，以及恢复会话的硬拒绝、原调用 ID 和拒绝后无写入。关闭网关后检查权限队列和专属子进程。

## 待补证据

- 两种架构均保持 `session_model` 和按会话投影技能、MCP 的生产门控。探针核对能力查询、正式选模、非空技能/MCP 选择的拒绝。Linux 补丁只在 managed 标记存在时要求私有父进程、已附加的宿主守卫及同一会话的 prompt 上下文。两种架构都缺宿主守卫接线、验证与制品运行证据。
- 两种架构都待验证原生审批计数、主动撤权、越界与符号链接、重启后拒绝、进程清理及空权限队列。原生配置的回环验证使用临时凭据。供应商登录、授权、真实付费上游、会话分叉和档位分别待验。
- 公共 JSON 报告记录架构、glibc、网关和探针摘要、阶段断言数及失败阶段。前述缺证阶段应维持 blocked，完整 Linux 支持声明待补证。

## 待运行

在原生 GNU x86_64、aarch64 的无 root 环境各执行一次。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_qwen_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_qwen_
python3 -m unittest discover -s scripts/tests -p test_qwen_linux_acceptance.py
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent qwen --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/qwen.json"'
```
