# MiMo Code 0.1.17 Linux 验收

实现、验收驱动和单元测试已写齐。双架构运行留待统一回归，当前实际断言数为 0。历史 Darwin arm64 的网关验收另见 [MiMo Code 动态挂载记录](../mimo-code.md)。

## 制品与入口

| 目标 | 正式安装归档 | 归档 SHA-256 | 原生入口 SHA-256 |
| --- | --- | --- | --- |
| x86_64 GNU | `mimocode-linux-x64.tar.gz` | `0e08c70e20a67995f0da7ed32af28a8f3621e7269213db6f29fd26cb64cd52b0` | `b896793575de00328f636440bfc06c5c8067bdd713410afca8c3de165e3dd3e4` |
| aarch64 GNU | `mimocode-linux-arm64.tar.gz` | `c7685012abae6ab63e1b38ba52666ea8bac4a0fd33e2b86bd8ea2de726b80a43` | `f8cc140548b486f7eaa99ce5705df18c0676a458b08862582bf58817f51220c1` |

以上为固定合同值。正式网关经 Linux 安装注册表下载、校验并发布到 `acp-runtime/mimo-code-0.1.17-linux-cli-v1/mimo`，发现和启动使用同一文件及固定参数 `acp`。Linux 原生入口使用上游已编译制品。两架构候选使用固定源码提交 `3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564`、Bun `1.3.14`、锁文件和两个补丁，启动参数为 `acp --pure`。候选构建目录由验收夹具持有，正式发现路径无法选中候选。构建收据记录源码、锁文件、Bun、补丁和生成入口的 SHA-256。 [固定合同](../../../../../patches/acp-model-source/mimo-code/linux.json) [上游发行版](https://github.com/XiaomiMiMo/MiMo-Code/releases/tag/v0.1.17) [上游构建脚本](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/script/build.ts)

## 按来源和架构记录

| 架构 | `cli_local` 网关与回环模型 | `session_model` 网关 | 候选补丁及挂载 | 登录与供应商模型 |
| --- | --- | --- | --- | --- |
| x86_64 GNU | 待执行 | 生产门控保留，拒绝探针待执行 | 待构建、待执行 | 未执行 |
| aarch64 GNU | 待执行 | 生产门控保留，拒绝探针待执行 | 待构建、待执行 | 未执行 |

- 正式验收使用真实网关与固定上游进程。冷安装、重复安装、篡改后拒绝和恢复发现逐项断言。回环 Chat Completions 检查真实请求、流式终态、上一轮答复、会话间隔离、取消后续轮、网关重启后历史和模型来源回读。正式原生入口需要当前完整访问授权，撤销后继续请求须拒绝。
- 正式 `session_model` 能力查询、会话选模和显式聊天请求均设拒绝断言。正式选中 Skill 与请求内 STDIO MCP 也须拒绝。发布托管能力前，两架构均需补齐宿主文件和网络隔离、请求级凭证、会话绑定、策略撤销、受限子进程及重启恢复证据。候选运行仅证明供应商协议及补丁行为。
- 候选直接驱动 ACP，使用私有回环模型和 Streamable HTTP MCP。检查客户端从两个模型中选定目标、选中 Skill 与原生 Skill 可读、未选 Skill 不可见。批准一次须产生一次匹配参数和 call ID 的转发，模型须用相同 ID 收到结果。拒绝、取消及未提供的永久授权选项各预期零次转发。重启后加载原会话，并用清空挂载的配置检查续轮及新会话目录。需补正式挂载撤权、挂载恢复和分叉隔离证据。
- 清理探针检查网关、被测原生 ACP 进程及挂起审批。两架构的制品下载与失败重试、CPU 和 glibc 基线、实际摘要、独立 MCP 子进程清理仍待记录。供应商登录与授权单列，当前仅准备了回环模型合同。 [上游 ACP 合同](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/src/acp/agent.ts)

## 统一回归入口

在两个非 root GNU Linux 宿主分别运行。候选需要 `curl` 和 `git`，构建会访问固定 GitHub 源码与 npm 锁定依赖。验收工具会启动正式网关，关闭网关后构建并运行隔离候选。只要正式托管与挂载阶段仍受门控，总报告即应保留阻塞状态。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_mimo_code_
python3 -m unittest discover -s scripts/tests -p test_mimo_code_linux_acceptance.py
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent mimo-code --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/mimo-code.json"'
```

可单独构建候选并留存收据，用于归档实际生成入口的摘要。

```sh
mimo_stage=$(mktemp -d)
python3 patches/acp-model-source/mimo-code/build-linux-candidate.py "$mimo_stage/candidate"
```
