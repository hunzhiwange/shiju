# DimCode 0.5.28 Linux 验收

状态为待统一回归。当前记录来自源码和固定清单，实机断言数为零。历史 Darwin arm64 的验证单独记录。 [DimCode 历史验收](../dimcode.md)

## 安装与正式入口

| GNU 架构 | 固定 npm 平台包 | 归档 SHA-256 | 补丁输入 SHA-256 | 托管入口 SHA-256 |
| --- | --- | --- | --- | --- |
| x86_64 | `dimcode-linux-x64@0.5.28` | `95cfa37c3e6afaa32b8a23206937cf420622617922022e99984ae8638bbed0e8` | `a3aca1797626e0f09456fce733ce900073b622b170cbb869aa56488a4551e0af` | `7ea644d2cf48676875c57410be0febd00d6032a88d9b3b9cef4160a17afeb17b` |
| aarch64 | `dimcode-linux-arm64@0.5.28` | `b6e948e8f3809b906b62b6fe4c599f562445e3496a600e6c80210f9e3a184712` | `6548617feb40ffa6e0b0bc8d9790f3ad7112ef0fd4cef6f95d967e279a184de3` | `00cf1e75208939bee617753398f550ea4ff39c3cb569b1dce081f0bd3629ee25` |

正式安装通过网关下载与注册表固定 npm 版本对应的原生平台包，复用同版补丁和唯一锚点校验。应用补丁前后均校验摘要。安装在私有目录完成，原子发布到 `acp-runtime/dimcode-0.5.28-model-source-v3/dim`，复查并发安装的产物。发现和托管启动要求当前架构的摘要、普通可执行文件及固定参数 `acp`。其他 Linux 架构和 libc 拒绝托管安装。干净环境中，内置发现不会自动执行 `npx`。已有系统 `dim` 和用户配置的 CLI-local 命令沿用普通发现和解析规则。 [固定制品清单](../../../../../patches/acp-model-source/dimcode/linux-artifacts.json)

## 两种架构均待补的证据

- `cli_local` 验收驱动从正式安装入口冷装、重装和发现，检查版本、ELF 架构、篡改拒绝、恢复后的发现和真实进程路径。它使用私有 DimCode 配置和回环模型，检查流式响应、多轮历史、另一会话的历史隔离、取消后续轮、网关重启后的选模来源与续轮、子进程清理。仍需在非 root Ubuntu 22.04 GNU x86_64 和 aarch64 上执行，确认最低兼容 glibc、安装中断后重试及真实结果。
- `session_model` 的生产能力查询和选模继续拒绝。待补逐架构的本会话模型状态隔离、RelayBinding 凭据撤销、选模回读和进程重启后模型及历史一致性。
- 宿主选定技能与 MCP 继续关闭。驱动检查网关拒绝挂载且回环 MCP 无调用。本版本的 ACP stdio MCP 保留拒绝。Linux 仍缺原生工具与显式技能共存、HTTP/SSE 工具 ID 与回执关联、批准及拒绝计数、运行中撤权和恢复或分叉后按当前权限隔离的证据。现有能力门控保留到上述证据补齐。
- 供应商登录、设备或账号授权和真实供应商模型未执行，回环夹具只验证本地请求合同。未运行 Cargo、单元测试或实机验证。待记录每架构的实际断言数、失败阶段、权限计数及源码和构建产物摘要。

## 回归命令

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_dimcode_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent dimcode --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/dimcode.json"'
```
