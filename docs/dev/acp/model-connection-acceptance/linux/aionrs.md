# aionrs Linux 绑定连接记录

2026-12-03：只读 `session_model` Chat 正向路径已实施，待统一回归。未运行 Cargo、单元测试或原生验收，没有成功请求或真实账户回执。

## 本轮交付

Linux 专属安装 profile 现在通过正式安装路由使用固定源码构建引擎，复制当前 ShiJu 包配套的 `aionrs-acp`，在私有暂存目录核验后原子发布。发现和启动重新核对两个 ELF 的架构、摘要、四补丁组合、完整源码树摘要及桥接与当前配套二进制的一致性。版本目录为 `aionrs-0.2.11-linux-readonly-v1`，与旧 macOS v3 合同分离，不使用 PATH 中的任意引擎或旧构建回执。

[安装 profile](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/aionrs.rs) · [制备与构建入口](../../../../../patches/acp-model-source/aionrs/install_linux.py) · [固定合同](../../../../../patches/acp-model-source/aionrs/linux.json)

Linux 专属驱动注册 Chat，复用既有私有模型中继配置。正式模型来源能力只有发现到受审安装后才能发布；每次选模和启动重查身份、空参数及无额外环境覆盖。Linux 桥接拒绝无私有绑定的原生 fallback。宿主网络不可用，模型仅经请求私有 Unix 转发进入现有授权中继；写回、技能、外部 MCP 和索引能力分别保持自己的门槛。

[Linux 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/linux/aionrs.rs) · [启动](../../../../../crates/libs/acp-server/src/aionrs/process.rs)

新增 `linux-readonly-entry.patch` 修复此前候选的直接依赖和锁文件缺项，并在引擎创建 Tokio 线程、读取绑定配置前安装第二阶段 seccomp exec 锁。它验证继承的 no_new_privs 和 seccomp filter，以 TSYNC 叠加禁止 execve/execveat 的过滤器，拒绝非本机 ABI 和 x32；失败即退出。共享启动器继续限制线程/进程与文件、网络边界。外部 MCP 原生入口尚未具备同等启动审查，因此本轮在 broker 启动前独立拒绝，不能因模型接线一并放行。

共有驱动文件本轮未修改。唯一待串行整合的最小 patch 为 [linux-model-integration.patch](../../../../../patches/acp-model-source/aionrs/linux-model-integration.patch)：在 `non_windows_model_sources` 中停止声明 Linux aionrs 的 `cli_local`。实际原生 fallback 已被桥接拒绝；此 patch 将公开能力与执行边界对齐。现有 `linux_driver` 已注册 aionrs 专属槽，不需再改共有路由或 Kilo 入口。

## 制备产物与范围

可信上游固定为 aionrs 0.2.11，提交 `8e61a90329fa9f67c4fdf7e97fe02c24dba33f75`，归档 SHA-256 `102f0682858a4f02b505b0413578a0de508a1837cd7b93e5626643d63dd06688`。四补丁按 `linux.json` 顺序以 `patch --batch --forward --fuzz=0 -p1` 应用，最终树摘要 `1bc92144b114c5bed99271a9249e6f1bed5ff7e47a362d9c4fe67d90184767eb`。

本地已制备并复核的源码位于仓库 `target/acp-linux-candidates/aionrs-0.2.11-readonly-v1-verified/source/aionrs-8e61a90329fa9f67c4fdf7e97fe02c24dba33f75/`，同级上层的 `source-receipt.json` 保存源码与补丁摘要。此目录是可构建源码，**不是 ELF 制品**。两架构引擎和配套桥接仍待原生统一构建，不能虚填二进制摘要。

| 原生 Rust host | 安装与 Chat 实施 | 行为证据 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 固定源安装/发现、只读 Chat 接线已写齐 | 待回归 |
| `aarch64-unknown-linux-gnu` | 固定源安装/发现、只读 Chat 接线已写齐 | 待回归 |

独立 Linux 验收驱动已改为真实正式安装、发现、API key 连接创建与选择、模型来源选择和 Chat 流入口；回环仅替代远端推理。编写的正向流程检查两轮历史、取消及取消后续轮、撤权零上游请求，并观察网关所属桥接进程及认证/模型记录。原生安装失败返回缺制品，能力和实机结果均不预设通过。当前仍没有工具 ID 往返、辅助请求、恢复、写回或挂载的正向验收；这些分支不可随文本 Chat 宣称成功。另一组并行写回候选不属于本次固定四补丁安装合同，也未纳入本次提交。

原 `acp_bound_linux_aionrs` 双架构夹具仍保留无安装时的 API key Chat/ChatGPT Responses 选模拒绝分支。安装后的正向回归使用上述 Linux 验收入口，避免给共有 JSON 夹具填造 ELF 摘要。ChatGPT Responses 仍不在 Chat 驱动的同协议合同中；其真实拒绝回执待统一回归。

## 回归命令

以下命令本轮均未执行。先由共享所有者串行应用最小能力 patch，再分别在两个非 root GNU 原生主机上核对 `rustc -vV`。配套 `aionrs-acp` 必须位于 `shiju` 同目录，安装器将核对其 ELF 架构。安装器复用槽位环境中的同一 Cargo 目标目录。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_aionrs_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_aionrs_
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-server --lib acp_linux_aionrs_
python3 -m unittest discover -s scripts/tests -p test_aionrs_linux_install.py
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && python3 scripts/verify_acp_linux_backend.py --agent aionrs --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/aionrs-model.json"'
```

重新制备源码不执行 Cargo、测试或原生验收，使用未存在的输出目录：

```sh
python3 -I patches/acp-model-source/aionrs/install_linux.py --prepare-only --output target/acp-linux-candidates/aionrs-readonly-reprepared
```
