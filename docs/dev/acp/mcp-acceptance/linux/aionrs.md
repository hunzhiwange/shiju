# AionRS Linux 验收记录

任务 6 已完成。ARM64 和 AMD64 均已通过当前配方的同根冷源码发布。两种架构在各自 Linux 内核上分别通过 67 项正式回环断言，含会话恢复、工具、宿主写回和两类撤权各自零 HTTP。ARM64 实测匹配安装 ID 取消两次，安装器、受管暂存和临时目录均清理。真实供应商账号和付费请求待单独授权后验证。

| 能力 | 实现合同 | 当前证据 |
| --- | --- | --- |
| 安装、发现、会话私有运行时 | `SourceBuiltDerived` 固定源码和补丁，注册表重算完整文件摘要后原子发布；会话换绑私有副本 | 双架构独立复现、空态安装、发现与幂等通过 |
| `session_model` | 真实 AionRS Chat 流式引擎，经当前网关模型连接授权、取消和撤权 | 双架构真实回环、取消和模型连接撤权零 HTTP 通过 |
| `cli_local` | 保留不支持；没有沙箱外原生凭据和网络回退 | 不宣称登录支持 |
| 原生技能、选中技能 | 真实技能扫描与激活，独占只读技能视图，固定沙箱路径 | 双架构均已实测 |
| Write / Edit | 原 call ID、名称和参数一次性审批，经当前 ACP Host FS 校验活动会话、权限、普通路径及 no-follow，成功后更新只读快照 | 双架构均实测宿主磁盘效果及拒绝 |
| RustCodeGraph | 固定 2.0.0 源码，真实独占源文件生成独立 SQLite 索引；禁网、源只读、索引和 HOME scratch 可写 | 双架构均实测源码结果、隔离及审查撤权零 HTTP |
| 恢复、取消、清理 | 网关文本回放；原生 session/load 和 fork 仍不支持；停止进程、broker、转发后删除私有树 | 两架构均已实测恢复、真实停止和进程回收 |

AionRS 固定上游 `8e61a90329fa9f67c4fdf7e97fe02c24dba33f75`（0.2.11），归档 SHA-256 `102f0682858a4f02b505b0413578a0de508a1837cd7b93e5626643d63dd06688`。RustCodeGraph 固定 `8c12a80fde2959486b97d8139f2abb5010a99935`（2.0.0），归档 SHA-256 `02677d6e37950f07cc9ed6d2bbd3d04bad957461ca6be1530642c3b0c0d23dce`。来源、锁文件、补丁、处理后完整源码树、工具链及实际 ELF 链接闭包进入构建回执。实际引擎版本另由 JSON Stream `ready.version` 校验。

构建固定 Rust 1.99.1、本机 GNU target、release / locked / 单 job；从账号数据库定位实际工具链文件，拒绝 root、可被其他用户写入的工具链及源码外 Cargo 配置。受管安装在注册表私有 Stage 内为两套构建分别创建私有 HOME、Cargo home、target 和临时目录，清除继承的 PATH、wrapper、target 和编译环境；不采用继承缓存或可执行路径。运行时的额外库名称必须先与 `extra_libraries` 精确对应。缺库或未知 ELF 闭包拒绝安装，不能改为加载任意宿主库。

桥接器包含源码合同，固定自身摘要会产生循环。独立审查固定引擎、图工具、图回执、许可证及库；另固定构建回执模板，模板仅将桥接器的两个摘要字段留空。注册表以当前 ShiJu 旁的真实打包 `aionrs-acp` sibling 补齐这两处，再计算完整回执摘要和完整文件图。不接受 PATH、环境路径、符号链接或磁盘自报回执作为审查锚。`review_linux_candidates.py` 重新量取两次独立构建的全部输出和来源，只有一致时才写入仓库审查数据；它不执行、安装或发布候选。独立测试覆盖该摘要闭环和本地回执伪造。

引擎和图入口在读取配置、接收请求前检查继承的 no-new-privs / seccomp，再以 TSYNC 安装禁止 execve / execveat 的全线程组过滤器；只允许返回 0，检查 x86_64 / x32 / aarch64 审计架构。第一阶段仍由共享启动器拒绝 fork / 非线程 clone，保留 Tokio 线程。无模型监听、缺制品审查或策略安装失败时直接拒绝。

引擎只读私有工作区、技能、配置与运行时，状态可写；通过 `/run/shiju/relay.sock` 接入当前请求的宿主模型回环，不接入宿主网络。真实供应商凭据留在网关；子进程配置文件只有所选模型和当前中继令牌，令牌不进 argv。快照拒绝链接、特殊文件，排除 `.git`、`.env` / `.env.*`、`.ssh`、`.aws`、`.gnupg`、`.aionrs.toml` 和宿主 `.rustcodegraph`，限制 64 MiB / 4096 项 / 64 层。图工作区是另一份不可变会话源快照，写回后不会自动重建 `--no-watch` 图索引，需新建会话读取新图。

Edit 必须有本会话成功 Read，宿主文件与快照基线不同则拒绝。明确拒绝保留原视图；取消导致宿主提交结果未知、或提交后快照刷新失败时退役视图，要求重建会话，不能报告为“宿主未修改”。已有 Host FS 原子写、路径校验和 no-follow 合同继续生效。

## 原生输出到正式回归的顺序

以下记录源码复现、制品审查和正式回归的顺序。构建按架构使用 GNU 工具链，运行与隔离在各自 Linux 内核上验收。先用槽位构建打包桥接器，把路径保存到固定私有目录，随后只用源码配方构建供应商与图工具。

```sh
mkdir -m 700 /tmp/aionrs-native-review
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-acp --bin aionrs-acp && install -m 700 "$CARGO_TARGET_DIR/debug/aionrs-acp" /tmp/aionrs-native-review/aionrs-acp'
mkdir -m 700 /tmp/aionrs-native-review/first /tmp/aionrs-native-review/second
python3 -I patches/acp-model-source/aionrs/install_linux.py --output /tmp/aionrs-native-review/first --bridge /tmp/aionrs-native-review/aionrs-acp
python3 -I patches/acp-model-source/aionrs/install_linux.py --output /tmp/aionrs-native-review/second --bridge /tmp/aionrs-native-review/aionrs-acp
python3 -I patches/acp-model-source/aionrs/review_linux_candidates.py --first /tmp/aionrs-native-review/first/aionrs-0.2.11-linux-managed-v2 --second /tmp/aionrs-native-review/second/aionrs-0.2.11-linux-managed-v2
```

审查构建日志与 ELF 闭包后，将两架构产生的 `reviewed_files`、`reviewed_receipts` 合并回同一源码合同；不同架构的输出不能互相替代。若实际额外库与预定布局不同，先审查并更新该架构 `extra_libraries`，重新构建两次；不得以删除校验的方式推进。随后重建正式入口，使编译进程携带审查锚，再依次验证：

```sh
python3 -m unittest discover -s scripts/tests -p 'test_aionrs_linux_*.py'
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib acp_linux_aionrs_
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-server --lib acp_linux_aionrs_
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-server --lib host_fs_
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-client --lib acp_linux_aionrs_
python3 scripts/cargo_slot.py cargo test -j 1 -p model-relay-http --lib acp_linux_aionrs_
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_aionrs_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib aionrs_linux_native_mcp_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent aionrs --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/aionrs.json"'
```

正式驱动使用真实安装/发现、ACP 桥、供应商引擎、技能文件、Host FS 和隔离图进程；只有模型上游为授权回环夹具。覆盖安装幂等、模型选择、流式续轮、取消后续轮、网关重启文本回放、原 call ID 工具结果、一次性批准与拒绝、审查撤权和清理。实测断言、上游请求和各原调用 ID 计数见两份 19a2 正式回归。单独的物理函数计数未采集。DEB/RPM sibling 实际分发仍由任务 47 覆盖。

轻量静态检查：两个归档摘要吻合，五个引擎补丁及图补丁在固定来源上无 fuzz 应用成功，完整源码树摘要已录入。此项不代表代码已编译或行为已通过。

2026-12-03 统一回归首轮：`python3 -m unittest discover -s scripts/tests -p 'test_aionrs_linux_*.py'` 实际执行 12 例，全通过（0.017s）。本轮没有使用 Cargo 或实机探针。图执行锁辅助模块放入原 CLI 子目录，避免被 Cargo 自动发现为额外二进制。

2026-12-03 验收准备修复：所有新会话先无标题保留，再持久选模，首轮才提交。HTTP 序列用例新增后定向 Python 合计 16 例通过（0.020s）；ARM64 供应商编译继续串行运行。

2026-12-03 ARM64 源构建：共享三件套 `7311106d7` 的摘要全部吻合。固定工具链已安装；首次在 Cargo 前拒绝 rustup 新建的 0775 目录，收紧所选工具链根/bin 权限后通过，没有放宽策略。AionRS 首轮 release 用时 7m03s，SHA-256 `4059889e2066fae5d26fb9c769a13904510724625a0e006b3edd4378dee39357`。图首次 build.rs 缺少语法生成源码，失败证据保存在 ARM64 `/home/xiangmin.guest/acp-acceptance/evidence/5ea8fd4f2/aarch64/aionrs-attempt2/`。

图配方现补齐固定 Git tree 的七个子模块归档与 SHA；固定 Node 22.21.1 和 tree-sitter-cli 0.25.10 的压缩包、可执行文件摘要及 ABI，Node 对照官方发布 SHASUMS。源码内原准备脚本仅将 npx 调用改为私有已审生成器，清空继承环境和 Git 配置，不采用全局 npm、PATH、Node 选项或既有 `.grammar-build`。完整处理树在两个全新 macOS 目录实际生成均为 `beb31ab4abf92e0384608c5a39a9a25c9d329266ff0641f00b230177576464af`。这是生成与静态证据，未宣称 ARM64 图或双次原生输出通过。源码配置、所有子模块、生成工具和最终处理树进入图回执；源构建仍需联网下载固定公开输入，运行时网络合同不变。

本轮新增校验拒绝错误归档摘要、路径越界/链接、已有语法缓存和错误目标工具。定向 Python 共 20 例通过（0.017s）。ARM64 槽位已释放给共享修复编译，完整候选双次重建待调度重新安排；当前两架构审查图仍为空。

2026-12-03 ARM64 续轮：`a794141f5` 的独立引擎仍为 `4059889e…`，说明两次实际引擎构建一致；但图 prepare 的 target 参数被解压路径覆盖而失败，故完整候选仍为零。已修复变量覆盖并新增外层调用链回归，完整 prepare 在 macOS 从网络固定输入实际执行通过，最终树仍为 `beb31ab4…`。Python 合计 23 例通过（0.022s）。安装配方改为先图依赖后大型引擎，语法/图失败会更早退出；安全门控、私有缓存及两个完整候选要求不变。ARM64 失败轮已退出并释放 slot 1，完整双构建待调度安排。

2026-12-03 图 Rust 编译修复：ARM64 `164f587fa` 已实际通过七语法生成和完整处理树校验；Rust/C 进入 bin 后发现补丁拼接缺换行，文件标头进入 `shiju_exec_native.rs`。修复文件边界后，对实际应用补丁产生的四份 Rust 文件逐个执行 rustfmt 非修改解析，24 个 Python 用例通过（0.255s，含三份新增 Rust 源的语法回归）。core 树更新为 `e48b9505410f7784d3f4fc70b44a1b136674e35e3b461a726e29d97e1c1e319d`，完整处理树为 `fef61af905bc18ae83957490bbcd6cf7efd22c6cf10f8b69224ee0d576edcb68`。该轮因图前置没有重编引擎，失败日志在 ARM64 `/home/xiangmin.guest/acp-acceptance/evidence/164f587fa/aarch64/aionrs/first.log`，slot 1 已释放，仍待完整双候选。语法回归在没有 rustfmt 的最小工具链环境会明确 skip，Rust 类型/链接仍由正式编译验证。

2026-12-03 复现预检：b6032 图 release 成功，SHA `ce66e68e7da597513a012280928669b62ca150fd8fb198ab633ab80c686d30c5`，仅 libc/libm/libgcc/loader，无额外库。但 ELF 的 tree-sitter C 断言带随机 Cargo home 路径，故该产物不能录入审查图。完整图及 `reproducibility-preflight.json` 已保存于 ARM64 b6032 证据根；核对任务 6 owner PID/命令后仅中断该轮，退出 130，slot 1 释放。

构建环境现同时固定 Rust、C、C++ 路径重映射和私有 TMPDIR，忽略继承的 CFLAGS/CXXFLAGS/TMPDIR；图和引擎输出中的实际私有根字节会在发布前拒绝，包含跨读取块的路径。ARM64 上两个独立最小 C 构建实测 __FILE__ 都为 `/build/shiju-aionrs/probe.c`，ELF SHA 均 `08e1cc5572a2f12ed32c573bcfc5b6e7f83c7fdbf135ba9be54012fa12a23d3b`。证据 `b6032a7e2/aarch64/cc-prefix-check/result.json` 另绑定固定 helper 摘要与实际 cc 摘要/版本。Python 25 例通过（0.303s）；这是原问题的局部验证，完整图和引擎仍需两次独立原生构建。

## ARM64 原生审查图

固定配方源码 `424ae10677ef206bd21b8e2d991bf55bd290c1c6`，普通用户、独立内核 Ubuntu 22.04、Rust 1.99.1。两个全新私有 HOME / Cargo home / target / TMPDIR 依次完成图和引擎构建，均退出 0，耗时 469.779s、468.748s。图和引擎的实际私有根残留门控通过；三份 ELF 实测 AArch64，系统闭包只有 libc、libm、libgcc 与 loader，没有额外库。六个输出文件的 SHA-256 全相同，完整构建回执模板相同。

| 受审输出 | SHA-256 |
| --- | --- |
| aionrs | `69f598addff9832df1b6f73a7130568a00f8fd6d359fc075a213e9404395643d` |
| rustcodegraph | `92a8e7da82835a70178a8e62f28d341280eb4ee1921f9be283d5138e5280d283` |
| rustcodegraph-receipt.json | `dc90caba1d99f35c31525dc0723005bc039f9eecf2b8fffa487670a61d911cc2` |
| rustcodegraph.LICENSE | `e6d98f98c666bebe065ac2492a0a19232cc318d4d67bac3ca42ffb77bacc8809` |

打包桥接器使用已核验的 c0f142 三件套（与 ed76 companion 字节一致）。桥接器及完整构建回执沿受信 sibling / 独立模板计算，不录入自引用固定值。审查录入后，配方摘要仍与两份原生回执相同；用实际桥接器摘要展开模板后的完整六文件图，精确匹配原生文件图。两份真实产物传回后另行重算摘要，再由 `review_linux_candidates.py` 复核来源/目标/ELF/文件图/工具链及两份输出，录入 `aarch64-unknown-linux-gnu`；没有录入 x86_64 数据。

可复核摘要与覆盖范围见 [ARM64 原生审查证据](aionrs-arm64-source-review.json)。完整日志、两份候选、逐 ELF 和文件计量在 ARM64 `evidence/424ae1067/aarch64/aionrs`；转回的证据归档 SHA 为 `64f7e6fa35a6a8f96940e472c344cf6b38bed3d653ba344a1fd4cb7e2d0c6e1d`。Cargo slot 1 已释放。源构建/复现通过尚不代表正式网关模型、权限、写回或供应商授权通过，仍由共同源码重编后执行这些用例。

同时校正退役视图的提示：宿主结果未知时不再断言“已提交”；成功写入后刷新失败仍保留上下文中的明确提交提示。Linux driver 单元用例不再假设独立测试二进制旁必有打包 companion；真实安装存在时仍断言安装入口可用。这两项 Rust 改动只完成定向格式/差异检查，留待共享 Rust 回归。

## ARM64 默认发现与初始化定位

`5e23f61fe10686bf096ab77f26e8947ee114891f` 正式三件套版本与 SHA 全通过。使用上述已审 ARM64 源输出，按该三件套真实 packaged companion 重新展开模板，预置私有六文件；未触发源码构建。严格默认公开发现返回已审持久绝对入口、空参数，公开 installed=true；两次安装 POST 成功且文件摘要未变。安装阶段实际 7 次 API 请求、7 次断言、2 项效果断言。它证明预置后的正式发现与幂等安装，不替代空态安装。

正式会话已通过无标题保留、持久选模，并由工厂换绑私有 Derived 入口。可信 bridge 实际启动，但宿主 actor 在发送 initialize 前死锁，供应商引擎与上游请求均未发生。关闭 frame arguments 的 GDB 栈定位 `Mutex<Option<HarnLinuxSession>>::lock → build_event_client(event_client.rs:139)`：同一结构体构造语句先在 `harn_read_only` 字段持临时 guard，再在 `desktop_workspace` 字段重锁。共享任务 4 唯一修复该文件，任务 6 未并写。相同 bridge 二进制独立无凭据 initialize 立即响应，排除协议解析器故障。

核对实际网关 PID 的 exe inode 后发送 SIGINT，本次 runner、网关与 bridge 均已退出，公共 harness 记录 gateway_cleanup=passed；这只是本轮未进入模型/工具时的清理，不冒充实际引擎/图清理通过。原始回执和无参数栈保留在 ARM64 验证环境，摘要及脱敏归因见 [预置初始化证据](aionrs-arm64-preloaded-initialization.json)。等待集中重编后从默认发现重跑；模型、续轮、取消、Host FS、图/技能、权限撤权及实工具清理仍待验证，真实供应商授权单列。

## ARM64 真实回环与工具分阶段诊断

`dc4e8ab5e56c317f981c5db836948db161b72804` 三件套摘要/版本通过，默认模式再次通过受审持久发现、幂等安装和 ACP initialize；自有 MCP state/m 的完整路径超过 Unix 地址上限，session/new 失败。socket 修复 `e103aaf8b` 使用现有逐段无跟随私有目录 FD 校验，以 `/proc/self/fd/<fd>/m` 完成 bind/connect，校验真实 socket 身份/0600/UID并保留撤权；清理只删除已绑定 inode。新增五项 Linux socket/链接/替换/撤权测试待共享 Rust 回归。

旧 dc 三件套使用明确短私有目录、默认 umask，首轮真实引擎通过 authenticated Chat 回环。观察移到上游请求处理期间，证明真实 engine/bridge 摘要、当前网关祖先、私有 user/net/pid、NoNewPrivs 和至少双 seccomp，而不是请求结束后比较安装 inode。原生 load 不支持仍如实声明。显式公开 Full 回放选项配合公开 UI 持久历史读回的诊断通过第二轮、取消后续轮及网关重启后的文本回放；这不替代新默认的可信历史链路。`585db1cec` 已让网关在本轮追加前读取当前租户的真实会话历史，检查原 session/project/directory，复用带锁历史投影；客户端仅提供最新 user。已执行工具只作文本、批准不继承，历史异常显式失败。六项独立 scope/replay/cancel 测试待 Rust 验证。见 [回环诊断](aionrs-arm64-loopback-diagnostic.json)。

工具单跑诊断 `attempt14-tools` 的 mounts/approval/cleanup 均 passed，gateway_cleanup=passed。原生和选中技能的正文/引用均真实读取；Edit/Write 经一次性审批写回，随后用不同 Read 范围绕过供应商 unchanged-cache stub，强制验证私有视图的新内容。独立宿主读盘分别匹配 AFTER/WRITTEN；拒绝回合使用另一份内容，未落盘。Graph 查询返回隔离真实源码 nonce，拒绝结果不含源码；审查撤权后上游零请求。批准十项及拒绝两项工具结果均保持原 call ID。此为十二个结果关联，独立 physical function counter 未测，不能据此声称物理函数计数。

两份不同 Graph PID/start-time 均证明固定可执行摘要、可信 bridge 祖先、私有命名空间、双 seccomp、只读 workspace 和可写独占索引，均记录到清理跟踪，网关与已记录后代实际回收。清理计数缺口已补为真实 GET permission=[]；工具单跑总退出 1 是跳过了模型生命周期阶段，整体 offline 未完成，产品清理没有失败。见 [工具与清理诊断](aionrs-arm64-tools-diagnostic.json)。夹具还修正 Linux review 不允许 cwd 和项目技能正式目录 `.shiju-harness/skills`；Python 定向 38 项通过。默认长路径/可信回放、空态安装、AMD64及供应商授权继续单列，未将这些诊断升级为全套通过。

## x86_64 非重型前置

固定源码 `9ffed48cc9f5a81a3a9551c30ab07e60f4e57ce5` 的准备隔离于 Jammy Rosetta 容器 `shiju-acp-amd64-rosetta-3e0055ac` 的 `/home/acceptance/aionrs-preflight/9ffed48cc`，普通用户 UID 10001。没有修改当前 `/work` 源或 1.100.1 编译器。官方 1.99.1 通道文件的独立 SHA 文件已核对，x86 cargo/rustc/std 归档摘要与既有 ARM64 通道清单中的 x86 项交叉一致；只在独立 `~/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu` 安装，没有更改 rustup default/override。根/bin/祖先目录权限已收紧，真实 Rust 版本/host 和工具 ELF machine=62 通过。只执行版本查询，没有 Cargo 构建或 fetch。

14 份固定源/工具归档均通过 SHA，465 份锁定 crate 归档全部按 Cargo.lock 校验和下载；另拉取锁定 tree-sitter-nix Git 对象 `3d0173d903e630b6e14d17f1cf79488791379ded` 并核对实际对象，导出归档 SHA `ba3914998edff1f46167f568fd4129df4b6d43a5cc13c9ffcc0a39877edbb292`。这些只是固定输入预热，不把缓存当生产信任来源，也不预填实际候选的私有 Cargo home/target。完整下载/锁文件计量、工具链身份与准备状态见 [AMD64 准备回执](aionrs-amd64-preflight.json)。

完全使用本地已校验归档的语法准备通过引擎补丁/处理树，以及图归档、补丁和七份语法源码前置；vbnet tree-sitter 生成被 SIGKILL，容器观察到 oom_kill=2。停止生成重试并保留失败日志/部分树，未将其录入候选或声明完整生成通过。只继续完成低内存归档下载。QEMU 独立内核环境当前停止，为避免共享内存压力没有重启；Rosetta 只承担构建，不替代独立 x86_64 内核验收。

已准备但未执行的双构建入口复用 `/work` 物理 slot 1；仅在调度明确释放后运行：

```sh
docker exec shiju-acp-amd64-rosetta-3e0055ac \
  python3 /home/acceptance/aionrs-preflight/9ffed48cc/run-two.py \
  /absolute/formal/bin/aionrs-acp EXPECTED_FORMAL_BRIDGE_SHA256 \
  /home/acceptance/aionrs-preflight/9ffed48cc/two-candidates
```

入口验证正式桥接器固定摘要与规范绝对路径，然后串行调用两次原配方；每次仍新建私有 HOME/Cargo home/target，保留日志、ELF/依赖检查与完整六文件图比对。语法生成先于大型引擎，必须在供应商独占内存时段重新生成并通过固定树摘要；当前准备不抵扣任一完整构建。两份输出一致后再独立审查/录入 x86_64 图，最后交 QEMU 执行真实 Linux 隔离与网关验收。当前没有 x86_64 供应商 ELF 产物，相关能力门控保持。


### 迁移至独立 Lima/VZ Rosetta

新环境入口 `/tmp/shiju-acp-lima-rosetta-amd64/ssh-builder` 使用 rootful `nerdctl`，容器名 `shiju-acp-amd64-lima`，不是 Docker CLI。只读盘点发现专属准备根和独立 1.99.1 已完整复制；逐文件流式 SHA、大小、类型、模式、UID/GID 比对共 5705 条目（5230 个普通文件、1968072124 字节），零差异、无符号链接。两份规范清单 SHA 均为 `c6101d9ea0471b1f15a1bb45944a890f573eab5741ec2e876f4b7cf29441210f`，根及已检查祖先 0700、UID/GID 10001。无需重复传输或覆盖现有副本。运行器 SHA `ddd66575ae13ba715e5d017ac64e9aa7ec923ec553c3e6ccea55555e6819fb6d`，其固定准备路径、源码 revision 和 `/work` slot 1 引用保持不变。

新的待执行命令（仍须重型时段放行）：

```sh
/tmp/shiju-acp-lima-rosetta-amd64/ssh-builder sudo -n nerdctl exec \
  shiju-acp-amd64-lima \
  python3 /home/acceptance/aionrs-preflight/9ffed48cc/run-two.py \
  /absolute/formal/bin/aionrs-acp EXPECTED_FORMAL_BRIDGE_SHA256 \
  /home/acceptance/aionrs-preflight/9ffed48cc/two-candidates
```

迁移核验没有执行 Rust、版本查询或语法生成，没有写 `/work` 或 1.100.1；旧 Docker 资料保留。原 vbnet SIGKILL 及不完整生成树原样保留，不冒充修复或完整候选。Lima Rosetta 仍只是构建环境，不能抵扣独立 x86_64 内核验收。


## ARM64 默认正式预置验收通过

正式三件套固定源码 `9ffed48cc9f5a81a3a9551c30ab07e60f4e57ce5` 的版本与 SHA 校验通过，取 `424ae1067` 第一份已审原生输出，按当前 companion 摘要重新展开受审模板。默认私有长目录、默认权限、默认发现；没有显式入口、Full 回放、短目录或 tools-only 开关。`attempt2` 离线退出 0、64 项断言，安装、真实启动、SessionModel、续轮、取消、恢复、挂载、审批与清理全部 passed；cli_local 如实 not_supported。详见 [默认预置证据](aionrs-arm64-default-preloaded.json)。

默认可信历史完成第二轮、真实停止后续轮及网关重启回放。HostFS Edit/Write 的独立宿主读盘匹配批准内容，拒绝内容未落盘；原生/选中技能的正文和引用、Graph 实际源码结果均经真实工具返回。十项批准与两项拒绝保留原 call ID；物理函数 counter 未测。审查撤权在到达上游前拒绝。两份 Graph worker 证明固定摘要、当前 bridge 祖先、私有 user/net/pid、双 seccomp、只读源码与可写独占索引；清理检查通过，随后独立确认 PID 131180、131964 已不存在。

首轮 `attempt1` 在取消请求尚未到达上游时触发夹具 15 秒启动等待；日志证明该次受审启动需约 39 秒。`681deefed` 只将启动等待改为 120 秒，保留 stop 后独立 15 秒期限及唯一 cancelled/无 done 断言；5 项定向测试通过。新报告包装器另有 6 项测试，明确离线通过不能算真实供应商授权或空态安装通过。归档保留原始报告 SHA，并只修正 scope 字段，不更改实测阶段、计数和制品/进程证据。

此为预置六文件后的公开发现与两次幂等安装，未执行全新空态源码安装；未使用真实付费供应商账号。AMD64 两完整候选和独立内核验收仍待执行，任务继续待回归。没有触发 Cargo。


### AMD64 首份候选与下载恢复

原共享 builder 为 `network=none`，首次供应商下载在 0.207 秒内失败，未编译。保留原环境，另起同镜像的本任务联网容器 `shiju-aionrs-amd64-build-9ff`，共享 `/work` 卷仅用于既有槽位与正式桥接器；两个专属根逐文件复核不变。`two-candidates-retry1/first` 完整构建退出 0，2063.165 秒，图/引擎 ELF、闭包与随机路径残留检查通过；六文件摘要见准备回执。第二份完成语法准备后，在 Cargo 下载 `tree-sitter-ruby/0.23.1` 时 TLS 重试耗尽并低速超时，118.261 秒退出，未进入图编译。运行器退出、槽 1 已释放，无遗留 Cargo/rustc。

保留首份完整候选。恢复仅使用两份固定摘要 Cargo.lock 中的 465 份未编译归档：逐项 checksum 重验后冻结为 0500/0400，正式 helper 创建第二份全新 Cargo home/target 后再复制并复验归档，Cargo 仍按锁校验；未复制任何 target。operator-only [恢复脚本](aionrs-amd64-second-cached.py) 不修改原配方文件，`--prepare` 实际通过且没有调用 Rust；缓存回执 SHA `7689ddbdcfba16e8af263b48dbda0338cae67479326a6a8bd7c6397820c762ef`。等待 ARM64 合编释放槽后只重做第二份：

```sh
/tmp/shiju-acp-lima-rosetta-amd64/ssh-builder sudo -n nerdctl exec \
  shiju-aionrs-amd64-build-9ff python3 \
  /home/acceptance/aionrs-preflight/9ffed48cc/second-cached.py --run \
  /work/build-evidence/9ffed48cc9f5a81a3a9551c30ab07e60f4e57ce5/bin/aionrs-acp \
  b8cb8b35b22767f318aa9ddc9b4358d02147e2ff15ce298ad37674e921858e31 \
  /home/acceptance/aionrs-preflight/9ffed48cc/second-cached-candidate
```

恢复成功后仍须独立比较完整六文件与 candidate-review，原始第一份不重做。x86 审查图尚未录入，Rosetta 构建不抵扣独立内核运行验收。


## AMD64 双候选审查完成

固定源码 `9ffed48cc9f5a81a3a9551c30ab07e60f4e57ce5` 的首份 2063.165 秒、第二份 1641.805 秒均退出 0。第二份只从 465 份逐次锁摘要重验的未编译归档填入原 helper 创建的新私有 Cargo home；图和引擎 target 均独立，未重做首份、未更改原配方文件。六文件的实际 SHA/map、candidate-review 模板及三份 `readelf -h/-d/-l` 报告逐字节一致，源码/编译器/图回执验证通过。三可执行的实际依赖闭包只包含受审系统 libc/libm/libgcc/loader，无额外库。完整摘要、编译器身份、耗时、原日志 SHA 和证据位置见 [AMD64 源审查](aionrs-amd64-source-review.json)。

`linux.json` 只录入 x86 静态四文件图和独立回执模板；bridge 与其自引用摘要仍由已审打包 sibling 展开，recipe SHA 仍为 `8935401c9d0276eaab12ca9a45448bea36c022df49559d68fe1b90d26d29191b`。候选审查 4 项及安装校验 4 项定向 Python 测试通过。第二份退出时已优先通知调度释放 slot 1，确认无 Cargo/rustc/tree-sitter 遗留。

已将六文件中的一致副本传至独立 QEMU x86_64 / Linux 5.15.0-203-generic，重新核对真实字节后，AionRS `0.2.11`、aionrs-acp `0.8.11`、RustCodeGraph `2.0.0` 的版本查询均退出 0、stderr 为空。这只是独立内核版本执行，不是正式网关模型或隔离合同验收。新 x86 审查图进入下一批正式三件套后，仍需默认公开预置发现、真实回环/多轮/取消/重启、HostFS/Graph 审批撤权与清理；全新空态源码安装与真实供应商授权单列。任务继续待回归。


## 真正空态 HTTP 安装验收入口（待独占时段执行）

`scripts/verify_aionrs_linux_empty_install.py` 不预置运行时，只使用正式三件套和当前公开安装路由。显式提供正式 `binaries.sha256`，逐个执行版本/ELF/SHA 检查并要求三件套为同目录 companion；固定 Rust 1.99.1 的 cargo/rustc 按受审 compiler 摘要和真实账号的可信祖先只读核验。新建专属 0700 根，启动前证明没有 `config/acp-runtime`，公开查询确认 installed=false，之后才允许源安装。脚本内部通过既有 `cargo_slot.slot(..., number=1)` 持有公共物理槽；必须传实际共享 checkout/缓存根，不能传新探针目录冒充同一槽。

现有合同为同步 `POST /v1/desktop/acp-install/aionrs?report=true&install_id=ID`，等待期间轮询同 ID `/progress`，并验证错 ID 无进度且 DELETE 不能取消当前作业。POST 的 success 才是结果，进度文本不替代成功。公开 installed/defaults 与独立磁盘六文件、权限/链接/ELF/回执模板摘要共同确认原子发布，随后真实再 POST 两次；字节必须不变，steps 不得再出现 `install_linux.py` /源码构建。冷安装 steps 必须实际绑定当前正式 companion。

ARM64 配方实测约 469 秒，公共服务端安装期限 910 秒，夹具客户端为 960 秒。AMD64 首份实测 2063 秒，`164831bcf1` 将精确 AionRS 源安装 POST 服务端期限改为 2700 秒，夹具为 2800 秒；AMD 空态须使用包含该路由的正式二进制。每次 POST 有界、实时观察进度；错误/超时尝试当前 ID 取消，再由既有网关进程清理核验回收。

以下仅准备命令，目前没有运行空态构建：

```sh
python3 scripts/verify_aionrs_linux_empty_install.py \
  --gateway-bin /absolute/formal/bin/shiju \
  --acp-bin /absolute/formal/bin/acp \
  --aionrs-bin /absolute/formal/bin/aionrs-acp \
  --binary-manifest /absolute/formal/binaries.sha256 \
  --source-revision FULL_FORMAL_SOURCE_SHA \
  --cargo-slot-root /absolute/shared/checkout \
  --state-root /absolute/private-evidence/empty-aionrs-run
```

证据父目录需已存在且规范；脚本创建新根，失败不删根、不删数据库或构建日志，不把残缺目录录入。相同参数加 `--resume` 可保留原三件套/源版本/架构与根绑定重试，每次 attempts、POST 报告和变化的进度快照均写 0600 原子日志；原失败不会被新结果覆盖，旧 gateway.log 会先归档到对应尝试，根锁拒绝并发重试。重试若已原子发布，也仍要公开复核及两次幂等。空态安装成功不会声称模型/工具或真实供应商账号已验收。独立用例覆盖进度不可提升失败、同 ID 取消、失败记录保留、两次幂等、私有日志及正式摘要拒绝；本轮只写用例和 AST 检查，未运行测试或 Cargo。AMD 默认模型链路优先用已审预置另行取证。

统一回归定向执行 `python3 -m unittest discover -s scripts/tests -p 'test_aionrs_linux_empty_install.py'`：实际 7 项，0.004 秒全部通过。未触发 Cargo、真实空态安装或源码构建；仍等待独占时段。


## ARM64 真正空态安装分阶段诊断

固定 9ff 三件套摘要再验通过，原 evidence 专用根初始没有受管树。默认夹具在 POST 前保留失败：公开 installed=true，但磁盘无 runtime；默认项仅指本次 PATH 中的正式 bridge 别名。新增显式 `--bridge-installed-diagnostic` 只允许继续取证，原始布尔值和 defaults 原样保存，完成也保持 passed=false/exit=1。9 项定向 Python 测试通过（0.005 秒），覆盖默认拒绝及诊断不可提升通过。

同根第二次正式 POST 返回 success=false / `Insecure Linux runtime directory ancestry`，尚未源码编译。实测共享 `acp-acceptance` 祖先 0775，以及旧安装器本任务 `config/acp-runtime` 新建为 0775；自有 state/config 均0700。没有改共享祖先或放宽校验。原根、两次错误与原日志完整保留，公共任务 2 负责已安装判定和 Stage 根的创建模式。

随后在 HOME 直属0700专用父的新绝对根，明确以进程 umask0077进行诊断，不能称同根重试或默认环境证据。真实公开 source POST 从空磁盘运行固定配方，源构建进度及错 ID 读/取消拒绝经实请求校验；读取真实 Cargo SHA、私有HOME/target、到物理slot owner的进程祖先链。源码实际新编译、受审六文件原子发布、权限/链接/ELF/模板摘要及公开 installed/defaults 均通过；两次真实重复 POST 只返回平台检查步骤，没有重编，磁盘摘要不变。engine Cargo 日志报告4m15s，POST墙钟未另测，不将此前469秒复现构建冒充本轮HTTP耗时。该请求在现有910秒服务端期限内成功返回。

网关清理通过，退出后slot1已释放并优先通知调度。`cold_installation_effects=passed`，整体仍明确 false/exit1。错ID DELETE=false不等于真正取消，匹配ID的安装取消尚未执行。原始回执SHA、实际编译进程证据、两次幂等和完整文件图见 [空态诊断](aionrs-arm64-empty-install-diagnostic.json)。默认环境冷装、初始安装状态合同、匹配ID取消仍待公共修复后复验；QEMU暂留任务8，不并发模型请求。


## ARM64 默认真正空态安装通过

新正式三件套 `df2b8ed2a03377f32a11749df6cea0d34eefc1c6` 摘要全通过。HOME直属新0700父下的全新根，没有任何预置运行时；普通进程 umask0002、无 bridge/路径/umask 诊断开关。起始公开 installed=false、磁盘无 runtime，公开 source POST 真正新编译并原子发布；实际新建 acp-runtime 为0700。六文件、权限/链接/ELF/动态桥接回执及公开发现全部通过，两次真实重复POST没有源码构建步骤、字节不变。整体 passed=true/exit0，网关清理通过，物理slot1已释放。见 [默认空态证据](aionrs-arm64-empty-install.json)。

本轮 engine Cargo日志报告4m57s，POST墙钟未另测；请求在现有910秒服务端契约内成功。此前初始状态与0775诊断保留为历史失败，没有覆盖或升级。错ID的GET/DELETE拒绝已实测，匹配ID的安装取消未跑；模型与工具另由默认9ff预置证据覆盖，真实供应商授权单列。

QEMU 164网关的同根组件，使用标准租户health请求后在58.632秒以内就绪并正常退出，活跃进程持续读约5.14GB，末样本RSS约79MB。首版组件缺标准health请求头，其180秒false不作产品失败。共享helper `920090202` 与Aion包装器 `ed7aae0ae` 将有界gateway readiness单独暴露，明确传180秒，不改模型或真实stop期限；8项定向Python通过（0.046s）。AMD完整默认预置仍继续，前两次探针缺依赖/SQL不算产品运行失败。


## AMD64 预置发现与配置请求边界

完整164源码树、普通0002、默认长路径和回放，叠加已审公共readiness helper及180秒启动等待后，`attempt4` 已完成受审持久发现、两次幂等及原CLI不支持校验：安装7请求/7断言/2效果，后续异常使原始阶段状态未最终收束，未改写原回执。首个session_model请求收到服务端HTTP408，尚未到达chat/stream，网关清理通过。按已记录该阶段唯一请求及固定驱动cd0fad68控制流，该请求为 `PATCH /global/config`；当时未测其精确墙钟，不编造30秒实测。见 [原始边界归档](aionrs-amd64-preloaded-initial.json) 与 [标准health组件](aionrs-amd64-startup-component.json)。QEMU已确认无后端进程并释放，不再重跑旧164整套。

新包装器只记录首错的阶段、方法、去query路径、耗时和HTTP状态，不记录请求/响应载荷或密钥。`--configuration-only-diagnostic` 先执行同一公开PATCH并独立GET读回当前ACP、代理backend和回环provider地址，然后在任何连接凭据/会话/模型/工具操作前结束，整体保持未完成。等待新优化二进制后用此模式只复验配置，再去掉该flag跑默认完整预置；readiness180与真实stop期限继续分开。11项包装器用例（0.052s）和5项驱动用例（0.002s）均通过，未运行Cargo。

## AMD64 真正空态的执行准备

独立12GiB VZ/Rosetta中的本任务联网容器仍为 `shiju-aionrs-amd64-build-9ff`，UID/GID10001；真实HOME `/home/acceptance` 为0750，独立1.99.1根0700，cargo/rustc SHA仍为a670e02c…/b53b780f…。完整固定源为 `/work/fixed/2207df1a21bd0c74658f1923ac3215f6da6ea0d9/shiju`，其中空态脚本 SHA `ca194fa27fb8f792960607c260cb679bae8aeb8eae3831281192814c5e214b67`、slot脚本 `5dc3c1cf720d2414a086c0d2b06ec152d3381c94da14bc1cc9bbd0cd3801f92f`、完整schema均已只读核对。正式三件套待发布到 `/work/build-evidence/2207df1a21bd0c74658f1923ac3215f6da6ea0d9/bin`；必须等发布摘要与独占时段再运行。

物理槽根传 `/work`，不是fixed源目录；两个容器共享该卷，不能从本容器PID空间推断任务1是否退出。新状态放HOME直属0700父 `.shiju-aionrs-empty-default` 下，普通0002、source POST2700/client2800，沿正式HTTP验证真正冷装与发布。不会改变/work源码或1.100.1，也不会把编译移到慢QEMU。此环境只证明x86源码构建/公开安装，内核隔离和模型工具由独立QEMU预置另证。

已审465归档仍冻结在专属preflight目录；原正式HTTP配方没有外部缓存参数，仍自行新建HOME/target并核验下载，不通过环境或编译产物注入替代。若后续确需离线输入，必须另经受审输入合同接线；当前准备不冒称这些归档已被正式HTTP消费。以上仅路径与只读身份准备，尚未开始AMD空态构建。


## AMD64 默认真正空态安装通过

正式2207三件套摘要、1.99.1工具链与完整固定源全部核对，独立VZ/Rosetta本任务容器在HOME直属新0700父下，以普通0002、无任何诊断开关执行真正空态。初始公开installed=false且无受管树，正式POST2700/client2800沿固定配方重新下载校验输入、独立HOME/target编译，真实进度与错ID读取/取消拒绝均通过；公开发布六文件、权限/链接/ELF/回执与发现通过，全部字节与此前两份独立候选一致。两次真实重复POST均无源码步骤且字节不变。整体passed=true/exit0、网关清理通过、物理/work slot1释放。见[AMD默认空态证据](aionrs-amd64-empty-install.json)。

engine Cargo日志报告18m12s，整POST墙钟未另测；请求在2700秒服务端期限内成功。实际Cargo1.99.1 SHA、独立构建环境及到slot owner17524的进程链另已观察；未注入继承target或既有编译产物。该VZ证据只证明x86源码构建和公开安装，不代替完整QEMU内核隔离。匹配ID的安装取消未跑，真实供应商授权单列。

## QEMU 2207 精确选模边界

2207正式三件套、完整源码树与41f5b7ce2验收脚本，在普通0002、默认长路径与可信回放、gateway readiness180秒下执行完整默认预置。受审发现和两次幂等安装完成7请求/7断言/2效果，CLI拒绝完成1断言；后续异常使原始phase没有最终收束，完整保留其状态。配置PATCH /global/config成功0.246秒；随后精确PUT /session/{id}/acp-model-source在40.237秒返回服务端408，客户端单独180秒，没有chat/stream请求。首错仅记录路由、方法、状态和耗时，无敏感载荷；真实stop15秒不变。见[选模边界原始归档](aionrs-amd64-preloaded-selection.json)。

验收退出1、gateway_cleanup=passed；独立进程表确认shiju/acp/aionrs/bwrap/rustcodegraph及runner全部退出，QEMU已释放。此轮不将未运行的模型、工具或取消记通过，不重跑旧2207；等待含ca3d2cf39e精确路由修复的新正式x86三件套后继续默认预置。此前164配置408证据保持原样。


## QEMU a9 真实首轮与续轮通过，取消尚未触发

完整固定a9c55b9331b884f5bf07e8708936300bd6d40e89源码、同组三件套SHA验证通过，仅叠加41f5的两个已审Python文件。普通0002、默认长路径/可信回放、无诊断降级，ready180、选模客户端180。PATCH成功0.642秒，正式选模PUT成功106.644秒；真实首轮Chat203.917秒、第二轮217.832秒均得到回环上游与唯一chat.done，第二轮可信历史完整。真实上游处理期间独立验证bridge/engine摘要、当前网关祖先、user/net/pid隔离与双seccomp。原始phase因后续异常未最终收束，未将其blocked/not_run改成passed。见[AMD默认模型证据](aionrs-amd64-default-model.json)。

首次失败为取消夹具等待upstream-started120秒的断言；没有发送stop，不是stop15失败。该候选流最终用时156.972秒，未单独计量上游实际到达时刻，不能把157秒称为精确上游启动实测。恢复、挂载、审批与撤权随后未执行。整体exit1，cleanup=passed；10秒闭集观测91份，主网关最大累计rchar约59.93GB，首次bridge采样在519.078秒；采样可能错过短生命供应商，因此隔离证明来自真实上游回调，不只靠进程名。最后采样为空，另以完整ps精确comm集合确认所有后端退出，runner/观测器均退出并释放QEMU。

已提交9fbd90dbc复用同次companion测量，935eab7ff仅在Aion availability消费同栈受审registry发现后验证固定配置，避免立即重发现；其他后端与真正launch前完整registry/profile/active lease校验不变。两项独立Rust测试已写，仅格式化修改文件和静态检查，未Cargo/未运行Rust测试。公共installed/selected去重由任务2独占，不并写。

慢QEMU下一轮显式使用`--gateway-ready-timeout 180 --cancellation-startup-timeout 300 --timeout 3600`，仅夹具启动等待与总上限；默认启动等待仍120，总上限默认240不变。300秒依据真实203.917/217.832秒首/续轮与取消流156.972秒留有界余量，不改生产期限。只有真实上游已到达才发stop；stop HTTP响应与流结束共享独立15秒预算，并记录启动和stop各自耗时。798488f06的安全实时API起止日志也保留，不含query、载荷或凭据。新包装器SHA `15d4135d29193ee00f337166d54fc27566db05a6a333e3268b7a2552ed3ea31e`、驱动SHA `4a9660eadcb2475261a537c807786f5bec82824062f7d1d85977d052eaecc03e`；包装器15项/0.034s、驱动10项/0.021s定向Python通过。下一实机轮尚未执行，不能据此声称取消/工具通过。


## QEMU 第二轮：选模成功，首模型协议失败

独立新运行源码根完整复制a9树，只叠加15d4135d/4a9660ea夹具；原固定目录与前轮证据未改。同组三件套本轮摘要一致。普通0002、默认长路径与可信历史，无诊断开关，ready180/startup300/总3600。安装7请求完成，两次幂等POST20.337/13.803秒；PATCH1.525、PUT113.673秒成功，首Chat315.485秒后返回SSE chat.error统一协议失败，整体exit1。未运行续轮、取消、恢复、工具或撤权，不借前轮通过填补。见[第二轮证据](aionrs-amd64-protocol-failure.json)。

10秒采样明确捕获host bridge36178及网关祖先34931，未捕获engine/bwrap；不能据此说从未执行，也不能给本轮独立隔离通过。特定错误出自start_prompt异步循环，Process::spawn先检查ready再建会话，因此初始握手已过仅为源码推断，不是独立PID/退出码证明。ChatProbe只在路径/认证/请求体验证后计数，本轮0且fixture.failure为空；认证前HTTP/GET未计，不能冒称原始POST=0或认证通过。旧适配器抹除底层原因，无法区分EOF、帧错误、超时、供应商错误或中继拒绝，不与Auggie非2xx推定共因。vmstat累计oom_kill=0，内核日志不可读，退出信号未观测。

20个关键API起止事件保留；采集前历史不虚构墙钟下界，之后是10秒检测区间。cleanup通过，最终采样空、完整ps精确comm无后端，另按34761/34931/36178和原start_ticks确认/proc不存在。runner与全部观测器已退出，QEMU已释放。

5b5d21363只补固定无载荷协议错误分类和认证前闭集fixture计数；任何动态诊断仍默认抹除，读取180秒、终止与权限不变。记录method/route枚举、认证匹配布尔值、状态码与相对时间，不采headers/query/body。驱动12项Python通过0.024秒，3项独立Rust测试未执行，无Cargo或新QEMU运行。下一驱动SHA951567e734f94847befbcb4f201089161b3d9e37f537a60f75e4054cd53d0583，包装器仍15d4135d。此变更提供下一轮判别依据，不声称已经修复未知根因。


## 8de 第三轮：真实取消与恢复通过，工具前模型目录回验失败

同组8de正式三件套、本轮完整独立源码和指定15d4135d/951567e7夹具，普通0002、默认长路径/可信历史、ready180/startup300/总3600。实际37项断言，整套exit1，原始phase因后错未收束，保留原值。见[第三轮证据](aionrs-amd64-cancellation-recovery.json)。

| 固定版 | 选模PUT | 首Chat | 第二Chat | 真正stop | 网关重启恢复 |
| --- | --- | --- | --- | --- | --- |
| a9第一轮 | 106.644s | 203.917s | 217.832s | 未发出，startup120先失败 | 未执行 |
| a9第二轮 | 113.673s | 315.485s后协议失败 | 未执行 | 未执行 | 未执行 |
| 8de第三轮 | 65.922s | 132.853s | 113.285s | HTTP0.024s，HTTP与流结束合并0.479s | 144.412s |

8de取消候选真实上游在101.071秒到达，之后才发送stop，独立15秒全精度预算通过；取消后续轮139.688秒通过。首轮、续轮、取消后续轮与重启恢复均实时确认engine/bridge SHA、当前网关祖先、私有user/net/pid及至少双seccomp。对照是同QEMU独立根实测，不是控制所有负载因素的性能基准。模型夹具认证前记录GET models3次、POST chat5次，全部认证匹配、handler状态200；取消fixture的200不代表被取消输出已送达客户端。

工具会话选模74.544秒成功，但其首次Chat89.087秒后返回ACP model connection is unavailable；有效上游0、工具步骤0、审批0，没有进入HostFS写回/图函数/拒绝或撤权。Graph42221仅证明目录发现进程出现，不能算真实图函数通过。唯一报错来自8de的prepare_with_mounts，在任何profile/MCP/模型relay构建前，get_provider_for_connection回验后找不到filtered provider/model，与此前通用供应商协议失败区分。

只读正确HOME数据库：首模型与工具会话Info.directory都等于规范workspace，tenant/user/project相同，workspace非链接且resolve不变；持久fixture模型仍active、tool_call=true，项目配置只有mcpServers。运行时task-local解析目录没有直接落盘，不伪造该层观测。最后models GET到工具Chat完成的检测下界304.028秒，实际cache finish时刻未测。固定8de源码GRANT_TTL=300，api_key_catalog过期后返回空snapshot，get_provider_for_connection只做Read不续查；这与失败时序吻合，但仍须同scope独立回归，不冒称根因已最终证明。当前工作区仅订阅profile续查的新逻辑不属于已运行8de，已交公共所有者核对manual-api-key，未并写共享文件；不延长TTL或接受旧授权。

cleanup通过，17个采样PID及start_ticks逐一确认原进程不存在，完整ps产品集合为空，runner与统一观测器退出，QEMU已释放。8de不含5b5d21363 Rust错误分类；无Cargo、真实账号或新运行，工具与撤权仍待修复后补验。


## 续期修复到达后的离线执行准备

当前只准备代码与纯Python单测，不启动QEMU/Cargo，也不预判b982与c0df4bbde1实编成功。待正式manifest/窗口后，在新0700私有HOME和独立完整冻结源码副本覆盖四文件：verify_aionrs_linux_preloaded.py（de94c631171806a94150aed20f9208a5b6f4c07a25aaec3f438bb4220933f444）、aionrs_linux_acceptance.py（951567e734f94847befbcb4f201089161b3d9e37f537a60f75e4054cd53d0583）、aionrs_linux_tools_acceptance.py（8380c274c671a3fa497b244ffd78fbf7c7cdf35b1beaf324c333d1943588dc16）、新增aionrs_linux_expiry.py（62e41fb38005cb009b12dbb616838477b2175f08bff3b69d655c654d847735a2）。三件套使用新正式manifest实际摘要，已审engine/graph不重编，桥接回执仍走公开受管验证。

先正常默认发现/幂等/建模型连接/挂载/选模，只加--tools-only-diagnostic，保持ready180、cancellation startup300、总3600、0002和默认长路径。它执行原工具回合、独立HostFS磁盘结果、原call IDs、Graph、批准/拒绝和MCP选择撤权。新增tools_diagnostic.passed只汇总mounts/approval/cleanup，complete_backend_acceptance始终false，整套状态和退出码不改；不能因工具通过就声称模型生命周期/凭据撤权全套通过。

被动catalog_expiry_probe记录正常挂载完成时距上次成功目录GET的时间、新GET和首模型POST的先后、认证匹配及目录GET间隔；不发任何额外目录请求，不读改授权/数据库，不强制工作目录。没有跨300秒或没有授权续查证据时只标tools_regression_only，不冒称过期路径通过。

需要独立复现时，另用全新HOME加--tools-only-diagnostic --catalog-expiry-diagnostic。正常公开挂载/选模完成后静默305秒，不发诊断GET；真实后台成功GET会重置静默窗口，总等待最多660秒，单次sleep最多1秒。随后要求同授权新目录GET成功先于第一个模型POST，工具原断言全部保留；不能先用旧授权POST再靠后续GET补成通过。失败时保存原工具首错，不由诊断断言覆盖。该等待仅显式工具诊断可用，默认整套/CI不等待，过期诊断仍不等于完整验收。

最窄工具验证通过后，在另一独立根去掉tools-only与expiry标志重跑适用完整验收，实际验证模型续轮/取消/重启及凭据撤权，不搬用前卷结果。当前包装器17项0.053s、独立expiry8项0.002s通过；全部等待使用假时钟，未实机/实等，未Cargo。产品续期和真实新GET/POST仍待正式产物验证。


## 旧4ca冷工具过期对照与独立启动预算

[旧版对照原始证据](aionrs-amd64-old-expiry-control.json)来自固定4ca完整独立源码、3bbc四文件夹具、新0700 HOME、普通0002和默认长路径。只运行显式tools-only/expiry，不能等同8de完整多轮、取消、重启后的mounts生命周期，也不能算完整验收。正常挂载后静默305.001秒，后台GET重置0，无额外诊断GET。工具入口时前次GET已过425.353秒；+1.653秒出现同授权新GET，GET间隔427.006秒，+234.499秒首个合法POST。旧版确实已合法发现并请求模型，不能当作续期失败的负样本。

固定4ca的get_provider_for_connection使用Read，尚无新定向续查；但现有resolve_model/list/get_model经catalog_state(false)走AmbientAccounts::Discover，足以解释旧发现调用族。没有运行时堆栈/入口标签，无法唯一确认+1.653秒GET来自其中哪一调用，更不能归因于尚不存在的新修复。

整套诊断exit1、15断言，工具流请求376.392秒；原始首错只保存AssertionError，具体断言字面量已丢失。没有证据把它写成HTTP过期、非2xx或socket TimeoutError；原240秒总工具预算距首次POST仅5.501秒，与实时身份观测及审批前耗尽一致，但仅为源码时序假设。审批回复断言0、工具结果摘要未到达。engine和Graph worker实时SHA/命名空间/双seccomp观测成立，Graph进程存在不等于图函数结果。闭集产品日志标签计数为0，也不能据此补出丢失的首错。cleanup通过，8个采样PID/start_ticks和额外Graph48086/2619821均不存在，完整ps产品集为空，runner/观测器结束，QEMU已释放。

夹具新增可选--tools-startup-timeout 300，只从工具回合开始等待首个匹配model/stream的真实POST；POST在实时隔离观测之前记时，之后仍独立240秒工具执行预算，原socket read240和真实stop15不变。无此选项的ARM/CI继续原240秒总工具预算；缺失或超过启动预算才到达的POST不能重置预算。真实HTTP/socket错误优先于之后的轮询截止，首错立即保存固定类别/状态/计数/时间，不存动态消息或载荷。失败时先退休本次私有网关再等待reader，清理错误不覆盖首错。

新五文件夹具仅本地准备，未部署旧对照、未启动新QEMU/Cargo：

- `scripts/verify_aionrs_linux_preloaded.py`: `d2dec21a5a0c19a7b555817640563d1cf37f7a41109f34828fa7f93fc6216c41`
- `scripts/acp_skill_coexistence/aionrs_linux_acceptance.py`: `951567e734f94847befbcb4f201089161b3d9e37f537a60f75e4054cd53d0583`
- `scripts/acp_skill_coexistence/aionrs_linux_tools_acceptance.py`: `f0da0dea6b200e665ca23eb9cffdbd426b3a9c88f4e3a8f633f81c79838668ef`
- `scripts/acp_skill_coexistence/aionrs_linux_expiry.py`: `62e41fb38005cb009b12dbb616838477b2175f08bff3b69d655c654d847735a2`
- `scripts/acp_skill_coexistence/aionrs_linux_tool_timing.py`: `788bd0182b5de4ff88b578cd13f8f2d4cebf7a8eec852de633d68d3ba2aa4b76`

纯Python定向验证：独立计时9、包装器19、模型驱动12，共40项通过。下一正式新产物窗口优先完整同8de生命周期，显式ready180/cancellation-startup300/tools-startup300/total3600，真实stop15不变；去掉tools-only与expiry。未取得工具、写回/Graph/拒绝/撤权完整AMD实证前保持待回归。

## de725 交付预检与撤权断言

交付快照 `de725506bb138fbee0a833681e4982598594f273` 含手动模型目录续期及外发前连接重验。Rosetta 构建与槽位均退出 0。已交付 QEMU 的清单与构建清单一致，宿主从交付归档独立复算 `shiju` 为 `364da220f8ff1f56f151619aaae282e28e270cb93bbcc1edfa71d1a3ed22da32`、`acp` 为 `0da74e85b1b5f724b7139edea16a54ca2d5108ee59db9deb97a1a75c680a79a8`、`aionrs-acp` 为 `e65a8c6c45992eaeb4793fe5f004783c03445b06050ea64a1b1330d03bbe2cb7`。本轮预检仅在宿主完成。

该版本上 Auggie 实测在 MCP 审查撤权后仍向上游发送了一次目录 GET。AionRS 也经过共享模型解析，且原 `prepare_with_mounts` 在 AionRS 专属 MCP 审查前调用可续查的 `get_provider_for_bound_model`。AionRS 自身是否发生外发仍待实测。两个撤权回合现均以撤权请求完成后到 Chat 返回间的上游 HTTP 入口计数为准。任何新增 HTTP 都会使断言失败，包括目录 GET 和认证失败的请求。原网关拒绝和匹配推理 POST 为零的断言仍同时检查。报告保存各回合所对应的闭集请求索引与计数，不保存凭据或载荷。模型驱动 15、计时 9、包装器 19，共 43 项定向 Python 测试通过。

下一完整预置运行在新私有 HOME 下复制完整冻结树，重验三件套和候选，然后以默认长路径、默认历史和 umask 0002 执行 `verify_aionrs_linux_preloaded.py`，参数为 `--gateway-ready-timeout 180 --cancellation-startup-timeout 300 --tools-startup-timeout 300 --timeout 3600`。de725 可用作生命周期和工具对照，MCP 撤权的正式回归使用包含共享前置审查修复的合批。两架构均有默认空态成功及错安装 ID 拒绝证据，匹配 ID 的取消及失败后同根重试待独立资源窗口。AionRS 引擎以当前绑定的 Chat 模型运行。付费上游的实际请求仍需明确授权的连接和费用范围。

## 4bdcabac 双架构正式回归预检

固定源 `4bdcabac7a0427475bb4d79d395e966e81106b68` 包含前置审查 `b9171ff44a`、撤权断言 `1b0265b5e` 和手动模型目录续期重验 `c0df4bbde1`。核对冻结源码确认桌面 Chat 走 `desktop` runner，AionRS 带选中 MCP 的会话在模型发现前先查当前审查，同时保留绑定启动前和实际 MCP 请求时的检查。全量首轮、续轮、取消和重启也覆盖无挂载分支。

源码归档实际 SHA-256 为 `6f51e8f0f635236052c81c4b592532689943644613a2acbd33dc9e6ef6d4ab84`。由固定 Git 对象冻结的 [15 份关键夹具及合同摘要](aionrs-4bdcabac-fixtures.sha256) 整表 SHA-256 为 `72fd5f8fc5ff87b966ddfed804ad02aa2adae9423c6b127bfb212dea792a8bd1`，14 份 Python 已解析。两架构直接使用同一冻结树的夹具。二进制按本批交付清单现场重验，清单及三件套尚待交付。

| 执行环境 | 冻结源码和受审候选 | 运行参数 |
| --- | --- | --- |
| AMD64 Ubuntu 22.04 QEMU | 交付的 `/home/ubuntu/acp-acceptance/build/4bdcabac7a0427475bb4d79d395e966e81106b68/shiju`，候选 `/home/ubuntu/acp-acceptance/aionrs-source-review-9ff/aionrs-0.2.11-linux-managed-v2` | `--gateway-ready-timeout 180 --cancellation-startup-timeout 300 --tools-startup-timeout 300 --timeout 3600` |
| ARM64 Ubuntu 22.04 Lima | `/home/xiangmin.guest/acp-acceptance/build/4bdcabac7a0427475bb4d79d395e966e81106b68/shiju`，候选 `/home/xiangmin.guest/acp-acceptance/evidence/424ae1067/aarch64/aionrs/first/aionrs-0.2.11-linux-managed-v2` | 默认 readiness、取消启动和工具预算，整轮 `--timeout 900` |

`linux.json` 与 de725 字节一致，两架构四项固定文件均同时匹配双候选审查和已通过的空态安装记录。ARM64 两份留存候选实际六文件重新量测一致。AMD64 交接后从目标机复量候选。预置只复用独立受审的引擎、图工具、图回执和许可证。相邻 `aionrs-acp` 取本组合批实际制品，`build-receipt.json` 用当前 bridge SHA 从受审模板展开，再走公开发现和两次幂等安装。两架构这一轮均复用已有的独立源码复现和空态安装证据。

每架构先检查交付三件套和 15 项摘要，复制完整冻结源码到独立运行根。使用新的 0700 HOME、umask 0002、默认目录和默认可信历史。`source`、`bin`、`reviewed`、`run_home`、`evidence` 和 `fixture_sha256` 为该架构本次的绝对路径。以下使用 AMD64 参数，ARM64 换用表中的参数。

```sh
cd "$source" && sha256sum -c "$fixture_sha256" || exit
umask 0002
env HOME="$run_home" PYTHONDONTWRITEBYTECODE=1 python3 scripts/verify_aionrs_linux_preloaded.py \
  --gateway-bin "$bin/shiju" --acp-bin "$bin/acp" --aionrs-bin "$bin/aionrs-acp" \
  --reviewed-runtime "$reviewed" --output "$evidence/full.json" \
  --gateway-ready-timeout 180 --cancellation-startup-timeout 300 --tools-startup-timeout 300 --timeout 3600
```

一轮依次覆盖正式发现与选模、首轮和续轮、真实上游到达后 15 秒取消、取消后续轮、重启后历史、原生/选中技能、宿主磁盘 Edit/Write、图源码结果及隔离、批准/拒绝原 call ID、MCP 审查撤权、模型连接撤权和清理。两种撤权分别读取 `candidate.revocation_upstream` 的 `mcp_review` 和 `model_connection`。另以原始 `candidate.fixture_http.requests` 对各自索引区间复量，要求区间为空、网关拒绝、验证过的推理 POST 为零，前段应实测成功的 GET 和 POST。索引顺序、原始 JSON SHA 和两个独立结果随归档保存。缺少任一记录即标未达该阶段。活跃进程和退出后 PID/start_ticks 另行取证，按实机环境记录 QEMU 或 Lima。AMD64 整轮预计 25–40 分钟，3600 秒封顶，ARM64 的 900 秒只约束整轮。此预检未运行 Cargo、QEMU 或实机，任务仍待回归。

## 19a2 ARM64 正式预置回归通过

固定版本 `19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2` 在 ARM64 Ubuntu 22.04 Lima 原生客户机完成。三件套实际 SHA 与交付清单一致，四个复用文件和 15 项冻结夹具摘要在目标机复量通过。独立源码副本、新私有 HOME(0700)、普通 umask 0002，使用默认入口、历史和预算。预置按本批 bridge SHA `7fff413e426b7d79667b834469a6e878c698ee27324a82a491a43363c2127419` 展开绑定回执，实际回执 SHA 为 `7e1350cc2399fa4e983aa641dd171b94fb027530e082eef9ce7d63bf20076160`。公开发现与两次幂等安装成功。

完整离线回归退出 0，67 项断言，全部适用阶段通过。`cli_local` 按版本合同拒绝。首轮、续轮、取消后继续和重启恢复分别耗时 5.057、4.665、4.438 和 4.943 秒。取消候选在 4.258 秒到达真实回环上游，发 stop 到流结束共 0.013 秒。宿主磁盘 Edit/Write、拒绝内容未落盘、原生和选中技能、Graph 实际源码及隔离均通过。批准回合 11 个上游 POST、10 项工具结果，拒绝回合 3 个 POST、2 项拒绝结果，12 个不同原调用 ID 均关联成功。物理函数计数未单独测量。

两个正式撤权回合均被网关拒绝。独立复查原始 HTTP 记录，两段索引都是 `[21, 21)`，各为零目录 GET、零推理 POST、零其他 HTTP。前段 2 个 GET 和 19 个 POST 全部认证匹配且 HTTP 200。属于普通完整生命周期，未人为等待到 300 秒授权过期。清理通过，56 次进程采样，21 个实际 PID/start 身份均确认退出，最终按进程名复查为空。runner 与独立观察器均退出 0，无首错。本轮复用先前真实空态证据，真实供应商付费源未请求。见 [原始结果和独立证据](aionrs-arm64-19a2-regression.json)。AMD64 同批工具和撤权仍待正式验收。

## 19a2 AMD64 正式预置回归通过

固定版本 `19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2` 在 AMD64 Ubuntu 22.04 QEMU 独立 x86_64 内核完成。客体复量正式三件套、四个受审文件和 15 项冻结夹具摘要。新私有 HOME、umask 0002、默认路径与可信历史，使用已审预算启动正式网关。预置按本批 bridge SHA `3128036b140ba40904daf7de508e30e83db73d50869e4fd508f6acf4cd9d78c6` 重算绑定回执，实际回执 SHA `011b742b78d94aca89d5113b2363337ee5f8923057465244413cbb0b1d3250f0`。公开发现及两次幂等安装通过。

独立 AMD64 完整离线回归退出 0、67 项断言、全部适用阶段通过，`cli_local` 按合同拒绝。首轮、续轮、取消后续轮和重启恢复分别为 132.652、114.224、112.918 和 129.898 秒。真实取消请求在 121.117 秒到达回环上游后才发 stop，stop HTTP 0.082 秒、stop 加流结束合计 0.809 秒，满足 15 秒断言。正式工具批准和拒绝回合耗时 252.343、230.857 秒。批准回合首 POST 约 216.058 秒到达，此后 36.290 秒完成。拒绝回合对应为 205.582、25.300 秒。11 和 3 个实际 POST 分别关联 10 个批准与 2 个拒绝原调用 ID。独立宿主 Edit/Write、拒绝内容未落盘、原生和选中技能、Graph 源码结果及独占读写视图均通过。物理函数计数未测。

两个撤权后续 Chat 均被网关拒绝。独立复查原始上游 HTTP 记录，两段区间分别为 `[24,24)`，均为零目录 GET、零推理 POST、零其他请求。前段 5 个 GET 和 19 个 POST 均认证匹配并返回 HTTP 200。普通挂载批准回合自然观测到成功目录 GET 间隔 317.400 秒，新的 GET 先于该回合首 POST。未人为等待过期，未测授权缓存完成时刻或唯一续查来源。301 次进程采样，独立检查全部 32 个 PID/start 原身份及按进程名的结果均为空，runner 和观察器退出 0。本轮无首错，实机窗口已释放。见 [AMD64 原始结果和独立证据](aionrs-amd64-19a2-regression.json)。

ARM64 同版另有独立 67 项通过证据。两架构预置回归与之前的真实空态安装分别归档。真实供应商 Chat 需已获授权的连接和费用范围；本轮使用私有回环夹具。

## ARM64 正式安装取消与同根重试

使用 ARM64 Lima 上已验的 `19a2fcc6316c0fe36d07f8d17a5aab5bef3250c2` 网关三件套。独立网络只开启回环，临时挂载只绑定本次专用 `/tmp`。正式网关和安装器以原非 root UID 502 运行。仅在私有命名空间准备时使用现有管理员权限，宿主文件权限和网络保持原样。回环代理等待固定 Graph 源的首个 CONNECT，分别挂起或返回 503，始终不给源归档。这条路径在编译之前结束，未使用构建槽、QEMU 或供应商账号。第一次外层 Bubblewrap 试探因宿主 UID 0 在用户命名空间显示为 65534，被正式目录祖先校验拒绝。该回执作为环境对照保留。

使用 [定向入口](../../../../../scripts/verify_aionrs_linux_install_interruptions.py)，SHA-256 `c195515bdbe31cff11d161e77e0881af1f24279e1fb18049bc6b3dbdb3cce2ac`。以下为实际执行的命令形状。变量均指目标机已核验绝对路径，`fixture_root` 是本次所有者私有 0700 根，`sandbox-tmp` 是它的 0700 子目录。

```sh
sudo -n /usr/bin/unshare --mount --propagation private --net /bin/sh -c '
  set -eu
  /usr/sbin/ip link set lo up
  /usr/bin/mount --bind "$3/sandbox-tmp" /tmp
  exec /usr/bin/setpriv --reuid "$1" --regid "$2" --clear-groups --no-new-privs \
    --inh-caps=-all --ambient-caps=-all --bounding-set=-all \
    /usr/bin/env -i PATH=/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 PYTHONDONTWRITEBYTECODE=1 PYTHONPATH="$4/scripts" \
    /usr/bin/python3 "$5" --state-root "$3/state" --private-tmp "$3/sandbox-tmp" \
    --bin-dir "$6/bin" --binary-manifest "$6/binaries.sha256" --source-revision "$7" --reviewed-runtime "$8"
' installer-fixture "$(id -u)" "$(id -g)" "$fixture_root" "$frozen_source" "$probe" "$artifacts" "$revision" "$reviewed"
```

真实回执中，匹配 ID 能读取进度并收到 DELETE `true`，异 ID 的进度为空且 DELETE 为 `false`。原 POST 回执为 `success=false` 和 `ACP 安装已取消`，代理连接断开，安装器 PID/start 已退出。没有发布，操作锁和受管暂存已释放。随后依次发生一次真实固定源 503 失败和同根新 ID 再次到达源下载，后者也通过匹配 ID 实际取消。最后在同根装入已审候选并复算本批 bridge 回执，两个正式幂等 POST 和默认公开发现均通过。冷重试后从源码构建到发布仍待独占构建时段。

两次匹配取消各遗留两棵私有临时目录，前缀是 `shiju-aionrs-build-` 和 `shiju-graph-build-`。普通 503 失败没有新增目录。网关的取消会中止进程组，Python 的临时目录上下文来不及退出；这些目录目前在受管发布暂存树之外。此轮的进程和受管阶段清理通过，临时构建目录清理失败。暂存实物保留在本次隔离根供复核。范围、原始回执和散列见 [ARM64 安装取消证据](aionrs-arm64-install-interruptions.json)。真实供应商账号与付费请求按公共计划仅在已授权后验证，作为独立覆盖，不阻止关闭离线接入工作。

## 安装取消的构建临时目录修复

安装器将 AionRS 工作根建在当前注册表的私有 Stage 中，受管 Graph 工作根再建在本次 AionRS 工作根内。正常异常由 Python 上下文清理，强制取消后由注册表既有 Stage 清理。独立 Graph 命令仍保留原临时目录行为。受管入口在开始构建前拒绝符号链接、非规范路径、非当前 UID 或权限非 0700 的工作根，Graph 的受管输出也必须位于本次工作根内。两套工具链缓存、目标目录和临时目录仍独立，它们各自的绝对构建根仍映射到原来的虚拟路径。Cargo 父目录配置检查按原规则拒绝环境中已有的非信任构建配置。

三个 helper 的真实 SHA 已重算。配方由 `8935401c9d0276eaab12ca9a45448bea36c022df49559d68fe1b90d26d29191b` 变为 `22e5eec056586ca2e7347feb2d6342320915443af844a8b03c3dd502ceba93f8`。两架构的预期回执模板只更新配方字段。原料、源码补丁、编译器、四项受审文件摘要和实际发布字节校验保持一致。ARM64 两份留存候选均已重新实测四项摘要。AMD64 的四项摘要与之前独立 QEMU 验收记录一致，本轮未进入该客体。每架构原有 `aionrs`、`rustcodegraph`、图回执及许可证的字节，可在重新量测后复用作预置回归输入。正式三件套中的桥接及 AionRS 总回执使用新批次生成。新配方冷构建若与原四项摘要不同，发布仍失败并需重新审查。旧原生候选的原始回执仍只证明旧配方的构建。

56 项定向 Python 用例通过。其中一个测试在真实的两层目录已建立、下载尚未执行时对独立 Python 进程发 SIGKILL，核查两棵工作目录均位于同一个受管 Stage，移除 Stage 后同时消失。正常失败、路径跳转、目录权限及预期回执均有回归。此轮未运行 Cargo 或 QEMU。新正式三件套交付后，仍须用前节同一公开接口实验复验匹配 ID 取消后的实际私有临时目录和受管 Stage 均为空。新配方真正的冷重试发布另取证。

## ARM64 正式取消零残留复验

复验固定版本 `931f85e1b34be302242c87b7064b14f00ea0c04d`。在目标机重算正式三件套、冻结清单和四个既有受审候选字节。沿用前节的网络命名空间、专用临时挂载、普通 umask 0002 和真实 Graph 源的首个 CONNECT 边界。没有给安装器源归档。首次运行已取得两次正式取消回执，独立观察器读取正在消失的 `/proc/<pid>/stat` 时触发 `ProcessLookupError`。将该情形与路径已消失同等处理后在另一个空根重跑。更新的实际夹具 SHA-256 为 `1e978f1a9128c9da7bcb1e3852e72234792aaf2e96cd5f9f9e490248a7798e02`，下载、取消和判定的其余操作保持一致。

完整复验退出 0。两次匹配 ID 均在真正下载前收到 `ACP 安装已取消`，原安装器及连接退出，活动进度清空，均无发布、无受管 Stage、无新增临时内容。中间一次实际 503 失败也没有暂存残留。失败后的新 ID 在同一个配置根重新进入源工序。最终独立复核两个安装器的 PID/start、网关 PID、Stage 及私有 `/tmp` 均清空，配置根设备号和 inode 一致。四个复量候选只用于最后的预置恢复，当前桥接及展开回执重新计算后，正式发现与两次幂等 POST 通过。见 [原始回执及独立清理](aionrs-arm64-install-interruptions-931f.json)。

任务卡仍需双架构当前配方的真实冷源码发布证据。新配方移动了实际构建路径，发布时必须看到当前产物复量仍匹配之前的架构专属受审摘要。旧配方的两架构冷安装和本次预置均不能代替。各目标在专属构建时段用 `verify_aionrs_linux_empty_install.py` 建立真实空根。第一轮在仅回环命名空间让固定源请求失败并保留该脚本的报告。再以相同正式三件套、源版本、架构、工具链和私有根，在正常网络上加 `--resume` 调用。记录当次新源码构建、六文件发布、公开发现与幂等。各架构原受审输出全部命中时无需重新做两份独立审查。任一输出漂移时保持拒绝并重新审查。ARM64 取消清理已复验，本轮未运行 Cargo 或 QEMU。

## 双架构同根冷发布的执行入口

以下入口已用于两架构的串行冷发布，实测见后两节。输入固定为 `931f85e1b34be302242c87b7064b14f00ea0c04d` 和配方 `22e5eec056586ca2e7347feb2d6342320915443af844a8b03c3dd502ceba93f8`。前节 `96865b1be` 的真实 ARM64 取消和零残留证据继续独立归档。

| 架构 | 后续目标与资源 |
| --- | --- |
| ARM64 | 原生 AArch64 Lima，源 `/home/xiangmin.guest/acp-acceptance/build/931f85e1b34be302242c87b7064b14f00ea0c04d/shiju`，制品基准 `/home/xiangmin.guest/acp-acceptance/evidence/931f85e1b34be302242c87b7064b14f00ea0c04d/aarch64`，原物理槽根 `/home/xiangmin.guest/acp-acceptance/build/f7f5d062ddfb04e8d6a379f58476caf836d73915/shiju`。正式三件套已交付。交付时客体根盘约余 19 GiB，开跑前复测。 |
| AMD64 | 既有联网的 VZ/Rosetta Jammy 专用容器 `shiju-aionrs-amd64-build-9ff`，沿其非 root UID 10001。固定源码位于 `/work/fixed/931f85e1b34be302242c87b7064b14f00ea0c04d/shiju`，正式三件套位于 `/work/build-evidence/931f85e1b34be302242c87b7064b14f00ea0c04d/bin`。既有合批槽根是 `/work/fixed/5e23f61fe10686bf096ab77f26e8947ee114891f/shiju`。以当次调度回读的物理锁位置为准，不用另一个 `/work/target` 代替。QEMU 的旧证据不用于这次源码构建。 |

获配独占时段后，到相应目标以普通用户复查 `uname -m`、`df -hP`（状态根候选、正式源和物理槽卷）、`free -h`、实际重型进程和同一物理槽的 `slot-1.lock`。空间要覆盖下载、多份展开树和新私有 Cargo 目标。本次运行的构建工作树现在位于状态根的文件系统，所以不能用只有旧 `/tmp` 或缓存卷的可用空间判断。首次提交使用固定 Graph 归档主机的回环 503 注入，第二次恢复默认网络，须允许固定来源和 Cargo.lock 所列依赖的正常下载。协议、源和工具的摘要仍由原配方校验。禁止给两轮复制已有受审 ELF 或复用编译缓存。1.99.1 工具链从真实账号的固定路径量测。已有未编译归档留存，但正式入口仍用每次构建单独的 HOME、注册目录、目标和临时目录，避免继承用户 Cargo 配置。已有父目录 Cargo 配置时在启动前停止，保留原配置。

只需把 [两阶段入口](../../../../../scripts/verify_aionrs_linux_cold_resume.py) 传到目标的私有工具目录。冻结树中的正式验收器保持原样。下面命令中的 `frozen_source`、`release_dir`、`physical_slot_root` 和 `probe` 均为目标机已核验绝对路径，`release_dir` 包含交付的 `bin/` 与 `binaries.sha256`。从正常具备固定来源下载连通的目标环境执行。

```sh
run_parent=$(mktemp -d "$HOME/.shiju-aionrs-cold-931f.XXXXXX") &&
umask 0002 &&
PYTHONDONTWRITEBYTECODE=1 python3 "$probe" \
  --source-root "$frozen_source" --artifacts "$release_dir" \
  --cargo-slot-root "$physical_slot_root" --state-root "$run_parent/state"
```

入口在同一个物理槽 1 租约内执行两次原验收器。首轮从真实空配置根开始，仅对该网关进程设置回环下载代理，在实际固定 Graph 源 CONNECT 上返回一次 503。必须有正式 POST 的实际失败回执、公开未安装、没有 Stage 或发布、网关和安装子进程已退。失败原 JSON 原样另存为 `state/cold-original-failure.json`，并记录 SHA。第二轮关闭代理，保持 state 与 config 的设备号和 inode，使用相同二进制、源、工具链和状态根调用正式 `--resume`。两架构原 POST 预算分别为服务端 910/2700 秒、客户端 960/2800 秒。断连和中断走原取消、网关清理和槽租约机制，实际发现仍有归属进程时保留槽而不是并行开新编译。

成功条件是恢复前仍无 runtime，真实源码工序有可见进度和正确 ID 隔离，正式发布六件套独立实测符合当前配方、当前 bridge 与四个受审旧文件摘要。随后正式发现与两次无编译 POST 成功，旧失败仍在报告，状态根 inode 一致，进程和 Stage 清空。证明入口保存 `state.cold-resume.json`、`state/empty-install-report.json`，旧网关日志由原夹具归档。异常保留原根和回执。摘要漂移时立即停止在原发布门控，单列重新审查，旧构建回执不重标。

## ARM64 931f 同根失败后冷源码发布通过

ARM64 Lima 实际运行 `1f04eade1` 的两阶段入口，正式网关三件套与冻结源码均为 `931f85e1b34be302242c87b7064b14f00ea0c04d`。开跑前宿主 CPU 约 56.6% 空闲，客体可用内存 7.3 GiB，物理槽 1 可用，状态卷有 17,018,150,912 字节可用。对固定 Graph、引擎、Node、Tree-sitter 和 Cargo 索引及归档的连通探测均收到 HTTP 200。以普通用户、umask 0002、nice 15 和固定 `--locked --release -j 1` 运行。没有预置任何受审制品或继承编译缓存。

第一次正式安装发出一次到固定 Graph 源的 CONNECT，收到注入的 503 并返回 `success=false`。第一轮真实回执逐字保留，SHA-256 为 `5e36b1f347fe79239afe89c6614ab2170a5d8686f5eccd623ef6e4d9461c28d3`。确认空态和第一网关清理后关闭代理，相同 state、config 设备号和 inode 通过正式 `--resume`。独立观测到 RustCodeGraph 与 AionRS 两个实际 Cargo 进程，engine 构建日志为 4 分 48 秒。第二轮原 HTTP 回执有真实安装进度，异 ID 仍无法读取或取消。发布后独立量测六文件，四个架构受审摘要全部命中，使用本批桥接及回执 `5fc3482877d0ddfe430a718bbe562c28e40b8e752bc09b720fc404043888c180`。正式默认发现和两次不重编幂等 POST 全部通过。

整个观察窗口约 526.001 秒，采样 106 份，最低可用 14,837,329,920 字节。两个入口退出 0，所见后代的 PID/start 均无残留，正式网关清理通过，原物理槽 1 已释放。没有启动 AMD64，也没有干预另外的 ARM64 验收实例。[冷源码发布和独立证据](aionrs-arm64-cold-resume-931f.json)保存原失败及恢复报告、计数和产物摘要。

## AMD64 931f 同根失败后冷源码发布通过

在联网的专用 Ubuntu 22.04 Lima/VZ Rosetta 容器中，以 UID 10001、umask 0002 和 nice 15 运行 x86_64 GNU 正式入口。冻结源和三件套均为 `931f85e1b34be302242c87b7064b14f00ea0c04d`，固定 Rust 1.99.1。复量三件套和工具链 SHA，核对 GNU AMD64 ELF、物理槽 1 与六项固定源连通探测。测试状态位于用户 HOME 下新建的 0700 专用根。

首次正式 POST 在 Graph 固定来源的一次代理 CONNECT 收到 503，真实回执返回 `success=false`，未发布。原 JSON SHA-256 为 `6444d7ffca01ee20aec820696c6b747b5b6741df5e3f7fe9d3cea4a2d469c443`。关闭本轮下载代理后，保留原 state 与 config 两个目录的设备号和 inode，经同一网关版本的正式 `--resume` 从空态构建。独立采样捕获 `rustcodegraph` 与 `aionrs` 两个实际 Cargo 目标，均用 `--locked --release -j 1 --target x86_64-unknown-linux-gnu`。AionRS 引擎的 release 编译用时 26 分 58 秒。正式安装报告确认活动进度，异 ID 无法查看或取消。产物发布后独立复量更新后的六文件图，原四项 AMD64 受审摘要全部命中，本批总回执 SHA-256 为 `94e18b8026edf4100cb6f06daa002bc6e8e4f98f81c1fc9804e9e64c26ffa02b`。随后默认发现规范绝对入口，连续两次正式 POST 幂等且没有重编。

观察窗口 2188.148 秒，共 437 份采样和 354 个后代 PID/start 身份。网关、安装和编译进程均清理，唯一受管发布目录保留，物理槽 1 已释放。执行入口和独立观察器均退出 0。本轮的 VZ/Rosetta 证据覆盖构建与安装。独立 x86_64 内核运行证据沿用 19a2 的 QEMU 正式回归。[AMD64 冷发布和独立证据](aionrs-amd64-cold-resume-931f.json)。

## 任务 6 验收汇总

| 验收 | ARM64 | AMD64 |
| --- | --- | --- |
| 931f 同根失败后冷源码发布、默认发现、两次幂等及六文件摘要 | [原生 Lima](aionrs-arm64-cold-resume-931f.json) | [GNU VZ/Rosetta](aionrs-amd64-cold-resume-931f.json) |
| 19a2 正式模型和工具全链路，含两类撤权各自零 HTTP | [原生 Lima，67 项通过](aionrs-arm64-19a2-regression.json) | [独立 x86_64 QEMU，67 项通过](aionrs-amd64-19a2-regression.json) |

931f 在 ARM64 上另经两次真实匹配安装 ID 取消验证，均无残留。AMD64 确认相同受管构建清理配方能够同根恢复并冷发布。真实供应商付费源需另外授权。当前平台合同不声明 `cli_local` 或原生 `session/load`、`fork` 支持。[ARM64 真实取消记录](aionrs-arm64-install-interruptions-931f.json)。
