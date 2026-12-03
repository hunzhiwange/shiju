# VT Code 0.183.0 会话 MCP 补丁原型

适用于 VT Code 0.183.0（`4fd8e47a885c`）。在私有源码副本应用补丁，再使用发行版指定的 Rust 1.100.0 构建 CLI。

```sh
git apply --unidiff-zero /absolute/path/vtcode-0.183.0-session-mcp.patch
cargo +1.100.0 build --locked -j 1 -p vtcode --bin vtcode
```

受管安装在 Darwin arm64 接收与 ShiJu 可执行文件同目录的 `vtcode-acp`。打包时使用经过验收且摘要与仓库清单一致的产物。安装将文件复制到 VT Code v2 运行时目录并回读校验。缺少该制品时，仍可下载或使用经校验的原版 v1，用于无挂载会话。

补丁让原生 `session/new` 从带宿主令牌的字面回环 HTTP 地址发现工具，将模型可见目录保存在该会话中。模型发出的调用仍经过 ACP 工具审批和 VT Code 权限检查，使用现有 MCP 客户端执行，沿用原生工具事件和同一模型调用 ID 回传结果。stdio 和 SSE 挂载显式拒绝。带 MCP 的重新挂载、加载和恢复需要新会话。

本地诊断使用和模型共用的沙箱已授权端口转发真实 RustCodeGraph，宿主按工具名及参数消费一次批准。受管路径复用同端口投影，令牌与请求的租户及会话绑定。转发只接受当前目录中的工具，调用还须消费与名称和参数绑定的一次 ACP 批准。官方工具继续使用现有的 VT Code 中继白名单。

运行聚焦探针时传入 VT Code 可执行文件、RustCodeGraph 可执行文件和已建索引的 RueJS 私有副本。探针覆盖无挂载、批准、拒绝、撤除，以及 MCP 令牌错误和重复提交已消费授权。批准轮先获准执行官方 `list_files`，再验证三个挂载工具的实际调用和回传。

```sh
python3 probe.py /absolute/path/vtcode /absolute/path/rustcodegraph /absolute/path/indexed-ruejs
```

可在末尾加 `allow` 单跑挂载。原版 0.183.0 在首次模型调用缺少三种 MCP 工具声明时失败，无挂载和撤除两个对照通过。

Rust 1.100.0 的 Darwin arm64 本地构建已通过，三类真实图谱工具都完成了原生回传。聚焦的批准、拒绝、无挂载、撤除四项通过。受管安装和中继使用同一受审产物。详细轮次见[验收记录](../../../docs/dev/acp/mcp-acceptance/vtcode.md)。

## ACP 只读技能源码补丁

在同一个 0.183.0 源码副本按顺序应用两个补丁，再用固定 Rust 工具链和锁文件构建。

```sh
git apply --unidiff-zero /absolute/path/vtcode-0.183.0-session-mcp.patch
git apply /absolute/path/vtcode-0.183.0-read-only-skills.patch
cargo +1.100.0 build --locked -j 1 -p vtcode --bin vtcode
```

只读技能补丁复用原生技能元数据扫描、清单解析和相对资源路径校验。受管启动启用后，会话扫描项目与私有 HOME 的 `.agents/skills`，再追加宿主提供的选中技能快照。同名技能沿原生先发现优先。模型先获得元数据，经 ACP 读权限加载正文，再使用已激活技能名读取相对资源。技能激活仅在当前会话记录状态，资源文件受目录边界和大小限制。加载过程不注册技能衍生工具。

两个新增工具以读取类型走 ACP 权限请求和供应商读路径策略。现有四项工作区工具、会话 MCP、首轮工具审批和回环约束沿用原路径。v1 原包和 v2 MCP 制品继续使用各自已审能力。

## GNU Linux 受管制品

`linux.json` 固定原版双架构安装和受管候选源码、锁文件、五个有序补丁及补丁后源码树摘要。源码准备不调用 Cargo，也不执行适配器：

```sh
python3 patches/acp-model-source/vtcode/prepare_linux.py prepare target/acp-vtcode-linux-prepared-v1
```

`--archive /absolute/path/source.tar.gz` 可使用已有归档，仍须通过固定摘要。脚本拒绝链接、特殊文件、越界路径、被替换补丁和重复输出目录。准备目录含 `source/` 和 `source-receipt.json`。源码收据中的自报摘要不能替代清单固定的源码树摘要。

以下构建命令留待统一回归，在各自非 root 原生 GNU Linux 主机执行。它核对 Rust host 和工具链，通过现有 `scripts/cargo_slot.py` 获取串行缓存槽位，在同一租约内复制二进制，输出 `vtcode` 和 `build-receipt.json`。构建不执行适配器，不安装、不提升生产支持。

```sh
python3 patches/acp-model-source/vtcode/prepare_linux.py build target/acp-vtcode-linux-prepared-v1 target/vtcode-linux-candidate
```

若获分配的构建宿主在上游发布配置的 fat LTO 阶段内存不足，保留失败日志后可加 `--thin-lto` 重试。构建仍使用同一源码、锁文件、工具链和发布目标，收据会记录 `release_lto: "thin"`。

候选收据记录固定源码合同、补丁后源码树摘要、目标、`rustc -vV` 和可执行文件 SHA-256；标准输出给出可执行文件及构建收据摘要。每种架构必须另外获得原生隔离回执 `isolation-receipt.json`，与同一目标、二进制和构建收据摘要绑定。该回执记录 `non_root: true` 以及 `checks` 中实际通过的 `bubblewrap`、`user_namespace`、`seccomp`、`readonly_config`、`unix_relay`、`revocation`、`cleanup`，并附实际命令、退出码和证据位置。不得用构建成功填充隔离成功值。

审核真实回执后，才将该架构的三个 SHA-256 固定到 `linux.json` 的 `managed_runtime.targets`。这些字段当前均为 `null`，因此只发布原版安装，`session_model` 仍拒绝。安装不采信本地收据自行声明的可信摘要。将审查对应的三个文件放到 ShiJu 可执行文件旁的 `vtcode-linux-managed/<GNU triple>/`；正式安装会打开普通文件复制到私有暂存，核验摘要、来源、架构和隔离回执，再原子发布到 `config/acp-runtime/vtcode-0.183.0-linux-managed-v1/` 并回读。已装发现和启动身份校验继续核对该受管目录；原版安装不被覆盖。

来源能力只在完整受审制品已装并复核成功时通过。受管模型启动复用 `spawn_vtcode_linux`、`vtcode_linux_command`、只读虚拟配置和私有 Unix relay，不增加新的沙箱或权限开关。当前 Linux 技能和 MCP 门槛保持不变。原生隔离与模型会话验收仍见 [Linux 记录](../../../docs/dev/acp/mcp-acceptance/linux/vtcode.md)。

2026-12-03 已完成共享驱动表登记：`drivers/mod.rs` 的 `linux_driver` match 调用 `"vtcode" => vtcode::linux_driver(),`，正式入口现已连接专属受审身份工厂。双架构三项受审摘要仍为空，未安装完整受审制品时工厂返回 None，当前 `session_model` 继续拒绝；原版 `cli_local` 保留。任务 46/56 转为待回归，不表示已通过构建或原生验收。本次未运行 Cargo、单测或实机，未更改权限、发布或线上配置。
