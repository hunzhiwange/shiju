# Poolside 1.0.16 Linux 验收记录

2026-12-02 完成静态核对并补充正式网关验收探针。此次未运行 Cargo、单元测试、Linux 实机或 Docker。下表摘要来自仓库固定制品清单。双架构运行断言计数、进程退出码和实测摘要待统一回归采集。

| Linux GNU 目标 | 上游 tar.gz SHA-256 | 正式入口 `pool` 的固定 SHA-256 | 候选 Docker 子清单 |
| --- | --- | --- | --- |
| `x86_64` | `e86aa8c9feef003540673ab494e91bfadc273218d531c43d662cafb69e464146` | `db70340b41c8bd76dbe2b5926a6e46cda804789b9774b3d4cfba3591f0de02f2` | `sha256:94c973596a8581a87ba42746ceb0b0e0b5246d098de45b1ce04dcc967cfc5dfb` |
| `aarch64` | `466343b66b03ee4e66476fcc69be1eb5bf8e9155a4ab73e0e72a232d1f8d2a12` | `0c06c4f5a20f092193b9968172dc6c19fd90c1b2e22f53adebaeb97d6ac550d2` | `sha256:a288699fc0f9676950742fae6efcd015180aa7ef2bf8a6477e4b0a8cc0ab1b3f` |

## 正式入口

- 两种 GNU 架构沿用 `poolside-1.0.16-linux-cli-v1/pool acp`。安装器验证归档成员及原生入口摘要，暂存校验后原子发布。安装、默认命令发现及启动共用固定入口。探针覆盖冷装、重复安装、ELF 架构、摘要篡改拒绝、恢复发现及网关重启后的入口回读。
- `cli_local` 的桌面网关路由要求当前会话已授权全访问。探针在私有工作区用回环 Chat Completions 观察选定模型、流式 SSE、同会话多轮、取消后续轮以及网关和 ACP 子进程重启后的会话历史。关闭网关后按固定绝对路径核对 Poolside 进程退出。供应商登录、授权和真实付费模型分别待验。
- 两种架构均拒绝 `session_model`、按会话投影技能和选中 MCP。探针核对能力查询、正式选模及聊天请求的拒绝，确认没有模型请求、MCP 调用或残留审批队列。挂载、审批和托管模型阶段继续报告缺证。会话分叉、档位及真实登录同样待验。

## Docker 候选

`poolside-1.0.16-model-source-v4` 预探针只读取指定候选目录，逐文件对照仓库启动器、MCP 桥及当前架构原生制品。验证使用明确指定的原生同架构 rootless Docker 套接字，要求固定镜像、非特权容器、工作区与技能视图的同路径只读绑定，拒绝写入别名和套接字透传。退出后如仍有绑定探针私有工作区的容器，探针清理这些容器并报告失败。

候选启动器的技能发现与复用的 stdio worker 均调用 Darwin Seatbelt。worker 校验绝对命令路径、普通文件及空环境后规范化路径。Linux 尚缺等价宿主进程隔离，以及所选可执行文件归属和审批绑定的正式证明。历史 Darwin 桥把容器暂存写入交给主机 ACP 文件回调。Linux 两种架构均待验证写回路径和审批归属、允许与拒绝计数、取消后的撤权、MCP 原调用 ID 续轮、镜像实际子清单、跨会话隔离和正常及异常退出后的容器回收。正式生产入口继续采用原生 `cli_local` 门控。 [历史 macOS 验收](../poolside.md)

## 待运行

在原生 Linux GNU x86_64 和 aarch64 的独立无 root 环境各执行一次。安装器需要 Python 3 与 `/usr/bin/curl`。由统一回归记录实际制品、网关和探针摘要、权限断言数及失败阶段。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_poolside_
python3 -m unittest discover -s scripts/tests -p test_poolside_linux_acceptance.py
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent poolside --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/poolside.json"'
```
