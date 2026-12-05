# VT Code Linux 深度验收

固定版本为 VT Code `0.183.0`。正式网关安装与发现使用 `linux.json` 的原版制品、`acp` 参数和两个 ACP 环境开关。安装校验归档和可执行文件摘要。发现复核当前架构的可执行文件摘要。原生工具路径要求当前会话已授权全访问。

| Linux GNU 架构 | 固定入口 | 原版网关回环验证 | 托管制品和隔离 |
| --- | --- | --- | --- |
| `x86_64` | 上游归档与可执行文件摘要均已固定 | 待回归 | 缺补丁制品摘要、原生 Bubblewrap 与会话验收 |
| `aarch64` | 上游归档与可执行文件摘要均已固定 | 待回归 | 缺补丁制品摘要、原生 Bubblewrap 与会话验收 |

正式验收驱动通过网关检查安装两次后的发现结果、摘要损坏时的拒绝和还原后的发现。原版 `cli_local` 通过私有回环模型检查请求模型、已安装进程身份、网关 SSE 多轮、取消后续轮、网关重启后的历史以及进程清理。模型夹具复用 VT Code 的非流式 Chat Completions 合同。供应商账户登录、实际授权及付费模型请求尚无 Linux 验收证据。

`linux.json` 的 `managed_source_candidate` 固定了候选源码、锁文件和五个补丁。Unix relay 补丁将固定 HTTP origin 送到私有 Unix socket，bearer 补丁从只读挂载的请求级 TOML 取凭据。审批补丁限制为单次批准，并为投影 MCP 转发保留原调用 ID。源码合同核对不构成发行物或宿主沙箱证据。原版入口的 `session_model`、选中技能和会话 MCP 仍由生产入口拒绝。验收驱动记录这些拒绝，以及原生会话撤回全访问后的拒绝。

每种架构需在非 root 原生 Linux GNU 宿主分别确认 Bubblewrap、用户命名空间和 seccomp 可用，并以补丁制品验证只读配置、Unix socket、单请求身份、工具实际批准与拒绝、撤权以及 socket、进程与挂载清理。补齐制品摘要和对应架构的正式路径证据后再调整生产门控。原版回环模型与拒绝路径的验收命令如下。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent vtcode --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/vtcode.json"'
```

本轮仅实施并编写测试。Cargo、单元测试、验收驱动及两架构实机验证留待统一回归。

[Linux 制品合同](../../../../../patches/acp-model-source/vtcode/linux.json) · [候选源码补丁](../../../../../patches/acp-model-source/vtcode/README.md) · [既有 VT Code 验收](../vtcode.md)

## 2026-12-03 制品链接续

已新增 `prepare_linux.py` 和受管安装 profile。非 Cargo 准备命令实际退出 0，产出 `target/acp-vtcode-linux-prepared-v1/source/` 与 `source-receipt.json`；归档、锁文件和五个补丁均按固定摘要核对，补丁后源码树 SHA-256 为 `917a718317a8422bec2d8435105e0d19b89338fe2cb415914127a07929adcdf2`。源码合同现固定该摘要，不能修改收据自报摘要来替换源码。

构建子命令在各自非 root GNU 主机核对 Rust host，通过现有槽位及同一租约复制产物，生成 `vtcode`、构建收据和摘要。该命令本轮未运行。安装消费路径是 ShiJu 可执行文件旁 `vtcode-linux-managed/<GNU triple>/{vtcode,build-receipt.json,isolation-receipt.json}`；核验后原子发布到 `config/acp-runtime/vtcode-0.183.0-linux-managed-v1/`，不覆盖原版目录。系统包可由 root 持有，安装只打开普通文件，复制到用户私有暂存再核验受审摘要与目标身份。

清单中双架构 `executable_sha256`、`build_receipt_sha256`、`isolation_receipt_sha256` 当前均为空。安装继续使用原版，受管能力不发布；构建成功或本地自行编写收据都不构成放行条件。后续须按 [制品说明](../../../../../patches/acp-model-source/vtcode/README.md) 获得两个架构的构建及原生隔离证据，审查后将摘要固定到仓库清单，再走正式安装、发现与来源选择验收。条件驱动复用已有 `spawn_vtcode_linux`、`vtcode_linux_command`、只读模型配置和 Unix relay；技能/MCP 的 Linux 门槛保持不变。

新增 5 项准备脚本单测和 5 项受管身份单测，覆盖源码/补丁篡改、GNU 架构、完整审查、回执损坏、隔离失败、链接、额外文件和可写制品。脚本仅做 AST 读取，Rust 新文件仅格式读取；单元测试、Cargo、适配器执行与实机验收均未运行，实际测试数 0。

2026-12-03 已完成共享驱动表登记：`drivers/mod.rs` 的 `linux_driver` match 调用 `"vtcode" => vtcode::linux_driver(),`，正式入口现已连接专属受审身份工厂。双架构三项受审摘要仍为空，未安装完整受审制品时工厂返回 None，当前 `session_model` 继续拒绝；原版 `cli_local` 保留。任务 46/56 转为待回归，不表示已通过构建或原生验收。本次未运行 Cargo、单测或实机，未更改权限、发布或线上配置。

## 2026-12-03 排队预检

ARM64 Lima 和 AMD64 VZ/Rosetta 均已放入同一固定源码树。目标宿主按准备脚本重新计算的树摘要一致，均为 `917a718317a8422bec2d8435105e0d19b89338fe2cb415914127a07929adcdf2`。两份 `source-receipt.json` 摘要均为 `70b0606d15f3a987aefaa39af6495464771bb4247492580cee8cabf8181f7b2b`。原版两个归档、取出的两个 ELF 及其目标架构均已校验，原版夹具放在各构建目录的 `stock/`，可以复用于绑定选模拒绝。归档校验未经过正式安装 API。

两处准备环境为 Ubuntu 22.04、glibc 2.35、普通用户，已确认 Python 3、C/C++ 编译器、CMake、Clang、pkg-config 和 OpenSSL 3.0.2。隔离目录内的两个 Rust 1.100.0 均用 `rustc -vV` 核对 host。AMD64 容器的第一次在线工具链安装因 DNS 失败，已用从官方清单校验的三份组件归档离线安装并复核。下述 AMD64 构建容器可以解析 crates.io 索引与下载域名，尚未执行依赖下载或 Cargo。

复用了 [双架构宿主记录](auggie.md#统一回归入口) 所指的两个 Ubuntu 客户机。本机记录 `/tmp/shiju-acp-lima-arm64/environment.txt` 和 `/tmp/shiju-acp-amd64.U9nv63u8/environment.txt` 分别记载普通用户的 userns、Bubblewrap 退出 0 与 `Seccomp: 2`。它们是宿主预检回执。当前未找到绑定 VT Code 补丁 ELF 的构建或原生隔离回执，也无本 key 的正式安装、选模请求回执。任务 56 的原版入口与拒绝夹具仍可复用。AMD64 QEMU 仍由其他任务优先使用，本轮未连接或启动。

准备脚本修正了槽位命令的工作目录。槽位脚本会从缓存根启动命令，构建命令现在在租约内进入 VT Code 源码。单次构建只编译 `vtcode` 发布二进制，两个架构各需一个获分配槽位，串行运行。AMD64 预计复用 `/work` 的物理槽 1。ARM64 用调度分配的物理槽根与槽号，避免在任务目录另造锁。以下命令仅在获得分配后执行。

ARM64 经 `/tmp/shiju-acp-lima-arm64/ssh-arm64` 进入 Lima，在 guest 内执行。已发现可复用的历史槽根为 `$HOME/acp-acceptance/build/f7f5d062ddfb04e8d6a379f58476caf836d73915/shiju`，实际以调度分配为准。

```sh
root="$HOME/acp-acceptance/vtcode-46"
export RUSTUP_HOME="$root/rustup" PATH="$HOME/.cargo/bin:$PATH"
python3 "$root/repo/patches/acp-model-source/vtcode/prepare_linux.py" build \
  "$root/acp-vtcode-linux-prepared-v1" "$root/candidate" \
  --slot-root "$ARM64_SLOT_ROOT" --slot "$ARM64_SLOT"
```

AMD64 经 `/tmp/shiju-acp-lima-rosetta-amd64/ssh-builder sudo -n nerdctl exec -it -u 10001:10001 shiju-aionrs-amd64-build-9ff sh` 进入构建环境。独立 x86_64 内核隔离与 ACP 验收在获分配后经 `/tmp/shiju-acp-amd64.U9nv63u8/ssh-amd64` 执行。VZ/Rosetta 只用来生成候选。

```sh
root=/work/vtcode-46
export RUSTUP_HOME="$root/rustup" CARGO_HOME="$root/cargo" PATH="$root/cargo/bin:$PATH"
python3 "$root/repo/patches/acp-model-source/vtcode/prepare_linux.py" build \
  "$root/acp-vtcode-linux-prepared-v1" "$root/candidate" --slot-root /work --slot 1
```

独立内核上优先复用同档源码的三件套执行 `scripts/verify_acp_linux_backend.py --agent vtcode`，无需为原版回环再构建一套。任务 56 原版对照使用 `SHIJU_ACP_BOUND_RUNTIME_ROOT="$root/stock"` 与 [定向选模命令](../../model-connection-acceptance/linux/vtcode.md#统一回归)。受管候选还需在原生内核按实际运行收集同一 ELF 的只读配置、Unix relay、请求身份、撤权及清理证据。现有 `acp-host-io` 的 `acp_platform_isolated_model_config_` 与 `acp_platform_isolated_unix_relay_` 过滤可先核对公共沙箱边界，之后仍须对候选实测。待审查并固定三项摘要后，再验正式受管安装、发现和正向选模。

本轮定向 Python 单测 5 项通过，另有 1 项真实槽位的非 Cargo 工作目录及释放探查通过。Cargo、实机网关、正式安装和选模执行数均为 0，双架构生产门控保持。

## 受管候选探针

候选未审查时可用 [薄启动器](../../../../../patches/acp-model-source/vtcode/probe_linux_sandbox.rs) 调用现有 `vtcode_linux_command`。在验收源码副本把该文件复制为 `crates/libs/acp-host-io/examples/vtcode_linux_candidate.rs`，用同一物理槽串行构建 `cargo +1.100.0 build --locked -j 1 -p acp-host-io --example vtcode_linux_candidate`。在槽位内复制 `$CARGO_TARGET_DIR/debug/examples/vtcode_linux_candidate`，然后释放槽位。验收回环仅绑定请求级 Unix socket，模型响应及撤权在夹具上实现。这个探针没有接入正式选模、网关的模型授权或生产安装发布。

```sh
PYTHONPATH=scripts python3 -B -m acp_skill_coexistence.vtcode_linux_candidate \
  --binary "$root/candidate/vtcode" --build-receipt "$root/candidate/build-receipt.json" \
  --launcher "$root/launcher" --output "$root/candidate-probe"
```

## ARM64 构建与当前首错

ARM64 物理槽 1 在普通用户 Lima/Jammy 上用 GNU Rust `1.100.0` 串行构建。首轮 fat LTO 用时 866.60 秒，最终 `rustc` 收到 SIGKILL，内核 `oom_kill` 由 0 增至 1。ThinLTO 重试实际 721.78 秒，退出 0，收据明确记录 `release_lto: "thin"`。薄启动器随后用同槽构建并复制，耗时 46.52 秒。北京时间 21:35:40 独立核对槽锁已移除，Cargo、rustc、链接器均无存活进程，三份产物已复制。21:37:06 复查一致。

| ARM64 实测项 | 结果 |
| --- | --- |
| 版本与文件 | `vtcode-core 0.183.0`，AArch64 ELF，56,994,688 字节，模式 `0700` |
| 可执行文件 SHA-256 | `2fb7e9d04a17f30b3d50cdf6317602a9288aa92c4ab49b506abe26329cb5a4be` |
| 构建收据 SHA-256 | `d63f1f26f78254d9fb587bb1ce7bd51a3cffbd203eef7dd46f48521c7584bbeb` |
| 薄启动器 SHA-256 | `f77b025a13a495ffdba7ee91b3ab4f1c6d239dcb70af62002e9f90df7190dbb2` |
| 许可声明与文本 | `MIT OR Apache-2.0`。MIT 文本 SHA-256 `d5be72fa65f676eb73d4f9499260dfc50ac4fa608ff09faa4a72ddf1e972484c`，Apache 文本 SHA-256 `c76cf47f9442b719d67c2cd7b064bfdf1e01920817259ad9b45bdb83e5585cee` |
| 动态闭包 | 宿主 `ldd -r` 成功。解释器 `/lib/ld-linux-aarch64.so.1`，最高所需 glibc 符号版本 `2.34`。直接依赖 `libstdc++.so.6`、`libgcc_s.so.1`、`libm.so.6`、`libc.so.6` 和解释器。沙箱现有集合缺 `libstdc++.so.6` |

受审 Bubblewrap `0.13.1` 上，薄探针读到请求 TOML，对 TOML 和工作区写入均收到 `EROFS`，能连接唯一 Unix socket。真实候选随后在 `initialize` 响应前退出 127，原错为 `/app/entry: error while loading shared libraries: libstdc++.so.6: cannot open shared object file: No such file or directory`。观察进程残留为 0。模型调用和撤权尚未发生。原始构建日志和产物在本机 `target/vtcode-linux-46-arm64/`，本轮结果见 [候选探针回执](evidence/vtcode/2026-12-03-arm64-candidate-probe.json)。

### 下一次排队复验

`simdutf` 的 C++ 归档在 ARM64 实测引用 `__gxx_personality_v0` 和 `std` 符号。GNU C++ 11.4.0 的 `libstdc++.a` 已核对含这些符号，SHA-256 为 `249064473604abf190bb4f30a39bbdd46183f6f54b035219d535959edf11b1df`。现有受管目录验收只接受二进制和两份回执。另一条既有的 `RestrictedStdioPaths::libraries` 可以挂载只读制品库，但接入 VT Code 还需要新增制品成员审查和启动接线。选用 GNU Linux 下在 vendored `simdutf` 固定静态链接 C++ 运行库，维持 VT Code 原沙箱入口与挂载范围。

[静态链接候选补丁](../../../../../patches/acp-model-source/vtcode/vtcode-0.183.0-linux-static-libstdcxx.patch) 已对固定源执行正向、反向应用检查，锁文件摘要一致。待验源码已准备到 ARM64 guest 的 `$HOME/acp-acceptance/vtcode-46/static-closure`，树摘要 `ff16349039e9fc66042c54e47ba0a1e667c10b0fe85ec41b8654617506d70115`，源码收据摘要 `bf5a54a79f4200d95a154c28ec8d536a44eaafcd6698dd6d869f32555a3ea641`。这份本地合同只固定源码。仓库合同的受审字段仍为空。

获得 ARM64 槽位后重新核对静态归档，再构建并先检查 ELF 闭包。该补丁及新候选当前均未编译或执行。

```sh
set -eu
root="$HOME/acp-acceptance/vtcode-46"
variant="$root/static-closure"
export RUSTUP_HOME="$root/rustup" PATH="$HOME/.cargo/bin:$PATH"
export CC=/usr/bin/gcc CXX=/usr/bin/g++
archive=$("$CXX" -print-file-name=libstdc++.a)
printf '%s  %s\n' 249064473604abf190bb4f30a39bbdd46183f6f54b035219d535959edf11b1df "$archive" | sha256sum -c -
python3 "$variant/repo/patches/acp-model-source/vtcode/prepare_linux.py" build \
  "$variant/prepared" "$variant/candidate" --slot-root "$ARM64_SLOT_ROOT" --slot "$ARM64_SLOT" --thin-lto
readelf -dW "$variant/candidate/vtcode"
```

确认新 ELF 闭包全部在原沙箱集合内后，用上一节同一薄启动器和新构建收据复跑初始化、两轮推理和撤权。正式网关复验、生产请求授权与 AMD64 另行排队。此轮未启动 AMD64 Cargo 或 QEMU。

## 2026-12-04 ARM64 静态闭包复验

固定源码树 `ff16349039e9fc66042c54e47ba0a1e667c10b0fe85ec41b8654617506d70115` 及 GCC 11.4.0 静态归档摘要通过预检。以 GNU Rust 1.100.0、`-j 1 --thin-lto`、`CC=/usr/bin/gcc`、`CXX=/usr/bin/g++` 在 ARM64 物理槽 1 构建，实际耗时 849.97 秒，退出 0。北京时间 00:26:34 独立确认输出已复制、槽锁已移除，构建进程组为空且无 Cargo、rustc 或链接进程。复用旧薄启动器 `f77b025a13a495ffdba7ee91b3ab4f1c6d239dcb70af62002e9f90df7190dbb2`。

| ARM64 实测项 | 结果 |
| --- | --- |
| 版本与文件 | `vtcode-core 0.183.0`，AArch64 ELF64 LSB PIE，已剥离符号，57,503,272 字节，模式 `0700` |
| ELF 标识 | Build ID `bd114d4bd777cce8907372def02e5a9146d21400`，解释器 `/lib/ld-linux-aarch64.so.1`，GNU ABI note `3.7.0`，最高所需 glibc 符号版本 `2.34` |
| 动态闭包 | 直接依赖仅 `libgcc_s.so.1`、`libm.so.6`、`libc.so.6` 和解释器，均在原沙箱集合内。`ldd -r` 通过，无 RPATH、RUNPATH 或 GLIBCXX 版本依赖 |
| 可执行文件 SHA-256 | `76768a60dd08df0ea4c069eca68539040fd2de962b9aefd38118131af1569826` |
| 构建收据 SHA-256 | `733963998e4b2e7039aded1991cce930d1227fd52d575bd6435fb3e1781ce00f` |
| 许可记录 | 固定源码声明 `MIT OR Apache-2.0`，两份许可文本摘要沿用上一轮。静态归档来自 `libstdc++-11-dev:arm64 11.4.0-1ubuntu1~22.04.3`。该包版权文件包含 GCC Runtime Library Exception，文件 SHA-256 为 `c2ff6bea4ff8eb81e93a10878e3a03db5015051b32272b363a6f23d3b86b11a2` |

现有薄探针再次通过只读 TOML、只读工作区及 Unix socket 连通检查。真实候选已越过动态装载，首次实测在 `initialize` 回应前触发 VT Code panic 并退出 1，观测进程残留为 0。合成上游模型请求 0，撤权未达。两次非编译定位沿用同一沙箱：进程内 `socketpair(AF_UNIX, SOCK_STREAM|SOCK_CLOEXEC|SOCK_NONBLOCK, 0, …)` 返回 `EPERM`；捕获的 panic 文本指向 Tokio 1.54.1 `src/signal/unix.rs:68`，原因为 `failed to create UnixStream: Os { code: 1, kind: PermissionDenied, message: "Operation not permitted" }`。

当轮 VT Code 固定 Unix relay 路径不启用 `threads_only`，因此命中禁止 `socketpair` 的规则。共享沙箱已有仅供 `threads_only` 路径使用的匿名 AF_UNIX 流对规则。下一轮需审查 VT Code 如何满足 Tokio 的信号驱动，同时保持网络、FD 传递及宿主挂载约束。当前 sandbox、生产 gate 和受审摘要保持原样。AMD64 Cargo、QEMU 与正式网关未运行。

原始构建、完整 ELF 记录和首轮日志已复制到本机 `target/vtcode-linux-46-arm64-static/`，跟踪回执为 [ARM64 静态候选首轮](evidence/vtcode/2026-12-04-arm64-static-candidate-probe.json)。后续诊断原始 trace 留在 guest 的 `static-closure/probe-arm64-trace/` 和 `static-closure/probe-arm64-panic/`。

### 匿名信号流对与任务 4 交接

当轮薄启动器链接的两个入口源码逐字匹配当时仓库版本。`acp-host-io/isolated_stdio.rs` 摘要为 `7a183da6578a91e927aa6f1dc8f5efbab480b7156dc2126874e6d4823ed8327e`，`process-sandbox/bubblewrap/isolated_stdio.rs` 摘要为 `ff4f8cedd8bd85b5eb3e05098f4ef1b304cb05ec447149d7ab8a27659211236f`。薄启动器调用生产 `vtcode_linux_command`。链接的策略包含任务 4 的 `dfb5485a9f`，该规则在 `threads_only` 模式接受的 domain、type、flags 及 protocol 与本轮 trace 完全相同。当轮 VT Code 的 Unix relay 入口使用默认模式。候选尚未带供应商二阶段 exec 锁。首错发生在 Tokio I/O runtime 启动，模型请求为零。三次运行的只读对照均退出 0，观察进程残留均为 0。[首错与三次复验](evidence/vtcode/2026-12-04-arm64-static-panic.json)

已准备 [VT Code 专属二阶段 exec 锁补丁](../../../../../patches/acp-model-source/vtcode/vtcode-0.183.0-linux-exec-lock.patch)。仅对固定 `isolated-unix-relay` 启动标记生效，在创建线程和解析请求前验证已有 seccomp 与 `no_new_privs`，叠加拒绝 `execve`、`execveat` 的同步过滤器。补丁已在静态源码上完成正反应用检查，锁文件未变。ARM64 私有源已准备至 `$HOME/acp-acceptance/vtcode-46/exec-lock/prepared`，源码树 `5093cbafb5a7fb2cae4b35d3ba8551ab67c35d8c4dbc2a64060bd0ecd39f98cd`，源码收据 `825056a44d2322000afad0118aa277e1f0047e567c8e4477d55ea59814bd1143`。本轮未重新编译。

共享接线交接要求 VT Code 产品入口保留空只读工作区、私有只读 TOML 和单 Unix relay，并复用既定仅线程策略。复验需覆盖匿名流对成功、外部网络和一般 socket 仍拒绝、禁止子进程及二阶段拒绝重执行，再跑 ACP 初始化、两轮合成上游及撤权。公共沙箱源码和受审制品清单保持原样，下一次编译另行分配。

### 执行锁双架构排期

任务 4 的生产启动接线已在 `53fac7dc44` 提交。两处构建环境的私有 `exec-lock/prepared` 已核对相同的源码树 `5093cbafb5a7fb2cae4b35d3ba8551ab67c35d8c4dbc2a64060bd0ecd39f98cd`、锁文件和源码收据 `825056a44d2322000afad0118aa277e1f0047e567c8e4477d55ea59814bd1143`。工具链沿用 GNU Rust 1.100.0。任务 4 的固定源码与更新后的探针在两处 `probe-source-53fac7dc44`。

ARM64 已有的静态闭包 ELF 和首错回执继续作为旧路径对照。旧薄启动器链接的是接线前策略。正向验收每架构各需构建一次带 exec 锁的 `vtcode` 和一次链接任务 4 产品入口的薄启动器。只读夹具增加实际系统调用探查，覆盖匿名流对、拒绝其他 socket/描述符传递、拒绝子进程及两种 exec。候选握手后核对其叠加过滤器。ARM64 普通用户实测目标关闭 dumpable 时，父进程读取 namespace 链接返回 `EACCES`，UID 映射和网络设备列表仍可读，探针据此进行核对。

先在已分配的构建宿主选择对应变量。AMD64 构建位置是 VZ/Rosetta 容器 `shiju-aionrs-amd64-build-9ff`，隔离运行仍用独立 QEMU 内核。

```sh
# ARM64 Lima
root="$HOME/acp-acceptance/vtcode-46"
slotroot="$HOME/acp-acceptance/build/f7f5d062ddfb04e8d6a379f58476caf836d73915/shiju"
cxx_sha=249064473604abf190bb4f30a39bbdd46183f6f54b035219d535959edf11b1df
export PATH="$HOME/.cargo/bin:$PATH"

# AMD64 VZ/Rosetta
root=/work/vtcode-46
slotroot=/work
cxx_sha=64f4ebe94c79ce30b6f184b1f557a58147a75d4c4179009b101472990032f7d2
export CARGO_HOME="$root/cargo" PATH="$root/cargo/bin:$PATH"
```

获准后只运行以下两个构建目标，均为物理槽 1 串行 `-j 1`。

```sh
set -eu
variant="$root/exec-lock"
probe="$root/probe-source-53fac7dc44"
export RUSTUP_HOME="$root/rustup" CC=/usr/bin/gcc CXX=/usr/bin/g++
archive=$("$CXX" -print-file-name=libstdc++.a)
printf '%s  %s\n' "$cxx_sha" "$archive" | sha256sum -c -
printf '%s  %s\n' 825056a44d2322000afad0118aa277e1f0047e567c8e4477d55ea59814bd1143 \
  "$variant/prepared/source-receipt.json" | sha256sum -c -
python3 "$variant/repo/patches/acp-model-source/vtcode/prepare_linux.py" build \
  "$variant/prepared" "$variant/candidate" --slot-root "$slotroot" --slot 1 --thin-lto
python3 -B - "$probe" "$slotroot" "$variant/launcher" <<'PY'
import runpy, sys
from pathlib import Path
source, slotroot, output = map(Path, sys.argv[1:])
run = runpy.run_path(str(source / "scripts/cargo_slot.py"))["run"]
command = """set -eu
cd "$1"
cargo +1.100.0 build --locked -j 1 -p acp-host-io --example vtcode_linux_candidate
install -m 0700 "$CARGO_TARGET_DIR/debug/examples/vtcode_linux_candidate" "$2"
"""
sys.exit(run(["sh", "-c", command, "_", str(source), str(output)], slotroot, 1))
PY
```

确认槽位释放并核对 `readelf -dW` 后，在 ARM64 Lima 直接运行下一段。AMD64 在 QEMU 获分配后复制 `exec-lock/candidate`、`exec-lock/launcher` 和 `probe-source-53fac7dc44/scripts` 至 QEMU 私有 `$root`，使用同一命令。

```sh
variant="$root/exec-lock"
probe="$root/probe-source-53fac7dc44"
PYTHONPATH="$probe/scripts" python3 -B -m acp_skill_coexistence.vtcode_linux_candidate \
  --binary "$variant/candidate/vtcode" --build-receipt "$variant/candidate/build-receipt.json" \
  --launcher "$variant/launcher" --expect-exec-lock --output "$variant/probe-exec-lock"
```

本段准备未启动 Cargo 或 QEMU，双架构正向和生产回执继续待验。

## 2026-12-04 ARM64 执行锁候选通过

固定源码 `5093cbafb5a7fb2cae4b35d3ba8551ab67c35d8c4dbc2a64060bd0ecd39f98cd` 及源码收据 `825056a44d2322000afad0118aa277e1f0047e567c8e4477d55ea59814bd1143` 已重核。构建前两次采样间隔 20 秒，宿主内存压力级别均为 1，CPU 总使用量低于 14 个逻辑核心容量。ARM64 客户机有约 7.7 GB 可用内存，物理槽 1 空闲。候选复用原槽缓存，按 Rust 1.100.0、ThinLTO、`nice 15` 和 `-j 1` 构建，实际 417.77 秒，退出 0。已交付的 `19a2fcc6316c` 三件套没有独立候选探针，验收只另编接入同一共享策略的 `acp-host-io` 薄启动器。首编的 `execveat` 指针类型错误已修复并保留日志，缓存内重编耗时 1.03 秒。

北京时间 13:15:25 确认二进制、收据、薄启动器均已复制，槽锁已移除，构建进程组为空。13:17:40 再次确认两轮的沙箱进程已退出，槽锁与 Cargo、rustc、链接进程均已清理。采样期间宿主内存压力保持正常，ARM64 内核未新增 OOM。未运行 AMD64 或 QEMU。

| ARM64 实测项 | 结果 |
| --- | --- |
| 版本与制品 | `vtcode-core 0.183.0`，AArch64 ELF64 LSB PIE，57,511,464 字节，模式 `0700` |
| ELF 闭包 | Build ID `e532e9fedd34debfdd809a7a2821451108ad7a88`，解释器 `/lib/ld-linux-aarch64.so.1`，最高所需 glibc 符号版本 2.34。直接依赖仅 `libgcc_s.so.1`、`libm.so.6`、`libc.so.6` 和解释器。`ldd -r` 通过，无 RPATH、RUNPATH 或 GLIBCXX 版本依赖 |
| 候选 SHA-256 | `f42a9ca7b753df69ccc7619083c2565175219ae392f2bec71ba6a50200ee5679` |
| 构建收据 SHA-256 | `01e572cd09fa2dc94f7437ad30318d6e9b53e96a7672453439406bfecc5cddd9` |
| 薄启动器 SHA-256 | `7a9b98adf09916d26eba6676023e34b79d5261a8bf17fa48296b8b9bfaee54b0` |

同一真实候选完成 ACP 0.183.0 握手和两轮带历史的非流式合成模型请求。夹具在撤权后拒绝 1 次认证请求。仅线程及执行锁夹具、只读配置、用户及网络隔离均通过，实际候选内核状态报告叠加了两层 seccomp。首轮旧退出逻辑只关闭 stdin，超时杀死薄启动器时仍观察到两个沙箱进程。随后独立查验两者均已退出。探针改用产品的 EOF、TERM、KILL 顺序，通过 pidfd 只向本次沙箱后代发信号。复跑经 SIGTERM 收敛，无需 SIGKILL，最终观察进程残留为 0。[首轮回执](evidence/vtcode/2026-12-04-arm64-exec-lock-first.json) · [完整候选回执](evidence/vtcode/2026-12-04-arm64-exec-lock-candidate.json)

## ARM64 网关撤权与正式入口排期

独立复量已覆盖上述 ELF 与构建收据。薄探针回执的 `fixture_revocation` 来自合成 Unix 上游，正式隔离合同仍缺 `checks.revocation`。下一轮先取实际连接撤权证据，随后由独立审查绑定隔离回执，最后验证公开安装和选模。

ARM64 客户机私有源码已落盘于 `$HOME/acp-acceptance/vtcode-46/gateway-713a8f71cb-AxzXdn/source`。基础 Git 修订为 `713a8f71cb496e1ff57221d4e50fdc99051bd3ac`，归档 SHA-256 为 `47c9f465f1b6d624dc1612f817391326afda78c7a4c265cd4707aa865b26dd78`。验收入口叠加归档 SHA-256 为 `e54a3bfd5104f266e24e6a304b12e13a26412ba37d8dbd6f2cc7a97b98c602cd`。私有 `linux.json` 的 SHA-256 为 `9127bf6b483e9ed4eedc05f31e2642018b88d23c3716546330a1678f2c4fc3be`。其 `managed_source_candidate` 直接取自独立复量的构建收据。七补丁顺序逐项核验，在原五个补丁后追加静态 libstdc++ 和二阶段 exec 锁，将补丁后源码树由 `917a7183…` 固定到 `5093cbaf…`。ARM64 和 AMD64 的三个审查摘要均为空，仓库生产合同继续固定旧五补丁与空审查表。

### 第一次槽位只编译连接撤权测试

测试通过真实网关新增、选定与删除私有合成连接，从同一租户和项目解析当前连接及模型，调用正式 `managed_model_backend` 和 `start_vtcode_unix`。已核验的固定 ARM64 候选通过原薄启动器完成真实隔离握手和一次模型请求。同一 Unix socket 与请求令牌上用完全相同的请求做撤权前后对照。删除后令牌和 socket 仍有效，现有连接校验须返回 403 或 409，上游 GET 和 POST 增量须为 0。退出须验证薄启动器及沙箱无残留、relay 目录移除。这个测试入口位于发布发现之后的内部传输边界，正式发现和选模仍受空审查表约束。

分配 ARM64 物理槽 1 后，从已冻结目录运行以下两个阶段。导出仓库源码时还须导出 `skills/create-task-plan-skills` 的 Git 锁定版本 `d86da306e3ac6c4ad6638a6994b498bbaac54c4f` 到私有树。当前客体已装入该子模块，归档 SHA-256 为 `3dbb9829d700305355f98f65240329a20f22e70283634f597b7f521211298101`。网关目标复用共同构建缓存的 Rust 1.100.1 和 LLD，供应商候选仍是原 Rust 1.100.0 制品。运行发生在制品复制并释放槽位之后。

```sh
set -eu
umask 077
task="$HOME/acp-acceptance/vtcode-46"
gate="$task/gateway-713a8f71cb-AxzXdn"
source="$gate/source"
slotroot="$HOME/acp-acceptance/build/f7f5d062ddfb04e8d6a379f58476caf836d73915/shiju"
export PATH="$HOME/.cargo/bin:$PATH" RUSTUP_HOME="$HOME/.rustup" CARGO_INCREMENTAL=0
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS='-C link-arg=-fuse-ld=lld'
rustc +stable -V | grep '^rustc 1\.100\.1 '
nice -n 15 python3 -B - "$source" "$slotroot" "$gate" <<'PY'
import runpy, sys
from pathlib import Path
source, slotroot, gate = map(Path, sys.argv[1:])
run = runpy.run_path(str(source / "scripts/cargo_slot.py"))["run"]
command = '''set -eu
cd "$1"
cargo +stable test --locked -j 1 -p vw-agent --features model-connection-test-support \
  --test model_connections_end_to_end --no-run --message-format=json-render-diagnostics > "$2/test-artifacts.jsonl"
python3 - "$2" <<'COPY'
import json, os, shutil, sys
from pathlib import Path
gate = Path(sys.argv[1])
with (gate / "test-artifacts.jsonl").open() as stream:
    rows = [json.loads(line) for line in stream if line.startswith("{")]
matches = [row["executable"] for row in rows if row.get("reason") == "compiler-artifact"
           and row.get("executable") and row["target"]["kind"] == ["test"]
           and row["target"]["name"] == "model_connections_end_to_end"]
assert len(matches) == 1, matches
os.chmod(shutil.copyfile(matches[0], gate / "binding-test"), 0o700)
COPY
'''
sys.exit(run(["sh", "-c", command, "_", str(source), str(gate)], slotroot, 1))
PY
PYTHONPATH="$source/scripts" python3 -B -m acp_skill_coexistence.vtcode_linux_reviewed revocation \
  --test-bin "$gate/binding-test" --payload "$task/exec-lock/candidate" \
  --launcher "$task/exec-lock/launcher" --output "$gate/binding-evidence.json"
```

### 第二次槽位编译带独立审查合同的正式网关

独立审查应将实际连接撤权、目标、ELF 和构建收据与既有原生隔离及清理交叉复核，再交付对应 `isolation-receipt.json` 和三项摘要。仅把审核交付的 ARM64 三项摘要写到另一私有源码副本的 `managed_runtime.targets.aarch64-unknown-linux-gnu`。该副本保留已核对的七补丁源码合同。包目录包含获审的 `vtcode`、`build-receipt.json`、`isolation-receipt.json`。保留第一轮源码及绑定回执。取得审查交付后，在 ARM64 物理槽 1 复用同一缓存，运行以下命令。`source` 指带独立审查摘要的私有源码副本，`payload` 指三件套绝对路径。

```sh
nice -n 15 python3 -B - "$source" "$slotroot" "$gate" <<'PY'
import runpy, sys
from pathlib import Path
source, slotroot, gate = map(Path, sys.argv[1:])
run = runpy.run_path(str(source / "scripts/cargo_slot.py"))["run"]
command = '''set -eu
cd "$1"
cargo +stable build --locked -j 1 -p vw-cli --bin shiju
install -m 0700 "$CARGO_TARGET_DIR/debug/shiju" "$2/reviewed-shiju"
'''
sys.exit(run(["sh", "-c", command, "_", str(source), str(gate)], slotroot, 1))
PY
PYTHONPATH="$source/scripts" python3 -B -m acp_skill_coexistence.vtcode_linux_reviewed public \
  --gateway-bin "$gate/reviewed-shiju" --payload "$payload" --output "$gate/public-evidence.json"
```

正式入口先核验内嵌合同与三件套身份。新 HOME 中通过公开入口验证三个打包成员各自改动一字节后均安装失败，且没有发布目录或遗留暂存。恢复后验证原子安装、同 inode 重装、`vtcode acp` 默认发现、三个已装成员篡改分别阻断发现与选模、选择回读、真实 ACP 合成首轮。退出前验证撤权之后原会话拒绝模型请求，上游新增 0，最后核对实际沙箱后代 PID 及启动时间、Unix socket 和只读配置目录清理。

本轮通过 5 项制备检查，客体已回读源码合同，剩余约 30 GiB。撤权测试目标与正式网关各需一次串行构建，实耗待排期。AMD64 客体处于停止状态。已复核原版 x86_64 归档 SHA-256 为 `83be7b4ba9b8e44e7991195cf56c33aec9f058b9bf54bfc916ffdf6699e435e6`，固定准备仍按 [双架构排期](#执行锁双架构排期) 使用 `/work` 槽 1 和 `--thin-lto`。获分配后应先把 `713a8f71cb` 的修订探针及薄启动器源码同步到 AMD64 私有构建树。AMD64 候选构建、QEMU 实测及独立审查待分配。

## 2026-12-04 ARM64 网关绑定撤权通过

14:12 起在 ARM64 物理槽 1 构建单个 `model_connections_end_to_end` 测试目标。首轮 Rust 1.100.0 未命中既有网关缓存，主动中断，退出 130。切换到该槽已有网关制品使用的 Rust 1.100.1、LLD 和 `CARGO_INCREMENTAL=0`，首个实际编译错误是冻结归档缺少 Git 子模块，`skill-core` 构建脚本退出 101。补入同一 Git 锁定修订后在原槽串行 `-j 1`、`nice 15` 续编。成功轮 Cargo 耗时 15 分 12 秒，退出 0。14:34:42 制品已复制，14:34:46 独立确认槽锁移除、Cargo、rustc 和链接进程为 0，宿主内存压力正常。首两轮日志及子模块收据保留在 `target/vtcode-linux-46-official.AxzXdn/binding-build-attempts.tar.gz`，最终构建日志保留在客体私有验收目录。

14:34:54 从槽外运行已复制测试，14:34:56 退出 0，实际运行 1 项。真实网关选定合成连接后，复用 ARM64 候选 `f42a9ca7…` 和构建收据 `01e572cd…`。候选在 Bubblewrap 中完成实际 ACP 握手、只读挂载核对、两层 seccomp 和一次合成模型答复。同一 Unix relay 直接重放请求也成功，撤权前上游已收到 2 次 Chat POST。网关删除连接返回 200。旧 socket 和请求令牌仍有效，完全相同的请求返回 409，删除后上游新增请求为 0。沙箱经 SIGTERM 收敛，观察进程残留为 0，relay 目录移除。客体另行核对用例进程、VT Code 进程及 `vt46-bind-*` 私有运行目录均已清理。[原始运行回执](evidence/vtcode/2026-12-04-arm64-gateway-binding-revocation.json)

回执 SHA-256 为 `c929cd35183476de727764686e06f1ad1678d84dc4697a9b94f877657062b8fc`。它与此前的原生隔离、ELF 及构建收据共同交独立审查。当前生产审批表仍为空，正式安装、发现、篡改和选模以独立隔离回执为前提。AMD64 与 QEMU 仍按原排期。

## ARM64 共享实验网关交接

两份原始实测回执已合成 ARM64 隔离合同。`bubblewrap`、`user_namespace`、`seccomp`、`readonly_config` 和 `unix_relay` 取自原生沙箱回执。`revocation` 取自实际网关删除连接 200、同一有效 Unix 绑定重放 409、上游新增 0。`cleanup` 核对两次观察进程均为 0 及网关绑定 relay 目录已移除。回执内保存两份原始文件摘要、共同的 ELF、构建收据与薄启动器身份，以及实际网关绑定测试 ELF 摘要，供独立复核。隔离回执 SHA-256 为 `776a07d9b7f13e8bd8490977c7ee6110b0f99abd692867e17e562fa3411f05ad`。[隔离回执](evidence/vtcode/2026-12-04-arm64-isolation-receipt.json)

任务 1 可从 ARM64 客体 `/home/xiangmin.guest/acp-acceptance/vtcode-46/shared-arm64-gateway-776a07d9` 复用 `payload/` 与 `reference/`。`payload/` 内固定三件套已复量，`vtcode-linux.reviewed.json` 是经制备入口实际输出的合同，SHA-256 为 `fae513987076787a6b8f4ba672aca26270958d26156a08d2161b2343a9608ef5`。该合同采用固定七补丁、源码树 `5093cbaf…`，仅含 ARM64 实验摘要。实验输入绑定闭门的生产合同、制品摘要和三个 VT Code 相关的编译源码文件。4 项客体摘要回读通过。9 项轻量制备检查包含原始回执篡改拒绝、撤权后上游有请求时拒绝、七补丁摘要拒绝、工作树拒绝与重复写入拒绝。仓库生产合同与双架构空审批表已回读。[实验输入](vtcode-arm64-gateway-experiment.json)

将 `$source` 设为任务 1 与 siGit、Harn 共用的绝对路径归档源码树。VT Code 准备入口只写该归档的 VT Code 清单，支持其他两个实验清单独立叠加。确认独立复核结果与调度许可后，共享网关只构建一次 `-p vw-cli --bin shiju --locked -j 1`，沿用 ARM64 物理槽、Rust 1.100.1 和 LLD。复用已有 VT Code ELF、薄启动器和绑定测试数据。将 `$gateway_bin` 设为构建后复制出的共享 `shiju` 绝对路径。复制并确认槽释放后，各实验分别从独立临时 HOME 运行。下列 VT Code 公共入口验证走打包安装、默认发现、篡改拒绝、选模、首轮、撤权和清理。

```sh
set -eu
kit="$HOME/acp-acceptance/vtcode-46/shared-arm64-gateway-776a07d9"
(cd "$kit" && sha256sum -c SHA256SUMS)
PYTHONPATH="$kit/reference/scripts" python3 -B -m acp_skill_coexistence.vtcode_linux_experiment prepare \
  --checkout "$source" --payload "$kit/payload"
cmp "$source/patches/acp-model-source/vtcode/linux.json" "$kit/vtcode-linux.reviewed.json"

# 共用 shiju 已生成、复制并释放共享槽位后运行。
PYTHONPATH="$source/scripts" python3 -B -m acp_skill_coexistence.vtcode_linux_reviewed public \
  --gateway-bin "$gateway_bin" --payload "$kit/payload" --output "$kit/public-vtcode-arm64.json"
```

实测套件占用约 62 MiB，其中三件套约 55 MiB。ARM64 物理槽 1 缓存约 23 GiB，客体当时剩约 22 GiB。旧 VT Code 见证测试和冻结树另占约 1.6 GiB。本轮完成制备与客体回读，正式构建、正式网关运行和 AMD64 QEMU 继续按统一排期。

## 2026-12-04 ARM64 共享实验网关部分通过

复量共享网关 SHA-256 `10c7c7de54bea0e6afa5962c112c198c50e33d7a2a7d4d39a0a76d3e0ba59022`。交付文件为 AArch64 ELF64 PIE，1,041,538,568 字节，模式 `0700`。逐字确认 VT Code、siGit 和 Harn 三份实验合同均嵌入该 ELF。VT Code 只使用前述已审三件套。本轮使用独立 HOME、SQLite 配置、工作区、回环地址与日志，复用交付 ELF，无新增构建。首个夹具启动缺少 `agent-config` 的 SQLite schema，补入同一归档源码中的文件后网关启动。

| 公开入口 | ARM64 实测 |
| --- | --- |
| 冷安装与默认发现 | 冷安装发布三件套，重装保留每个成员的摘要和 inode，默认发现返回固定已审路径和 `acp`。 |
| 篡改 | 打包态和已安装态逐件变更 ELF、构建收据、隔离回执。三次打包安装拒绝且无遗留暂存。三次已装篡改均拒绝发现与选模，恢复后显式配置的正向选模和回读通过。 |
| 默认选模 | `PUT /session/{id}/acp-model-source` 返回 400 `Bound ACP launches require a gateway-owned model environment`。默认规格仍带 `VT_ACP_ENABLED=1` 和 `VT_ACP_ZED_ENABLED=1`，绑定前的环境校验拒绝这两个键。 |
| 显式已审入口 | 通过公开配置使用相同的已审命令和 `acp` 参数，环境为空。选模和回读通过。保持无全访问授权时，首轮返回 `vtcode on Linux requires a current full access grant for native tools`，上游新增 0，未进入沙箱。 |
| 撤权与清理 | 首轮受阻后，通过公开入口删除连接，再请求原会话收到“未找到模型”，上游新增 0。网关进程退出，私有请求资源残留为 0。另查回环监听和 `vt46-api-*` 目录均已释放。 |

15:26 的默认失败与 15:30 的显式入口诊断分别使用回环端口 `36853` 和 `32971`。两份原始结果、夹具重试与脱敏日志保存在 `target/vtcode-linux-46-official.AxzXdn/public-gateway-evidence/runs.tar.gz`，归档 SHA-256 为 `04f85ae8f2ccb16ccd4d106e9e0bf86d759dd6e054d8e9a5f981581daa43dffd`。脱敏日志可由验收入口 `--gateway-log` 另存。`--configured-entry` 先保留默认选模拒绝，再显式验证同一已审入口。 [默认选模回执](evidence/vtcode/2026-12-04-arm64-public-default-selection-blocked.json) · [显式入口回执](evidence/vtcode/2026-12-04-arm64-public-configured-chat-blocked.json)

后续需让已审核的 VT Code Linux 会话模型路径使用网关自有环境，并打通桌面请求到只读请求级沙箱的接线。当前 `bind_desktop_access` 总是保留 `desktop_workspace`，VT Code 的 Linux 沙箱启动入口拒绝此字段。首轮 ACP 聊天与沙箱生命周期仍待修复后实测。先前 `200/409` 的活动 Unix 绑定撤权回执继续有效，本轮公开撤权是在首轮受阻后的目录拒绝证据。生产审批表仍为空，AMD64 验收待排期。

## 默认选模修复待复验

Linux GNU 的 VT Code 已绑定模型请求在创建启动配置前消化默认规格中的完整 `VT_ACP_ENABLED=1` 和 `VT_ACP_ZED_ENABLED=1` 组合。匹配条件包括固定 `acp` 参数。请求仍校验受审命令、参数和制品，ACP 改由已有只读 TOML 启用。显式空环境使用相同的校验。任意额外键、替换值、缺失开关或用户提供的启动引用仍由原环境校验拒绝。原生 CLI 继续使用发现规格的环境开关，其他平台沿用原逻辑。

新增三项运行时定向用例，覆盖默认与显式环境等价、拒绝任意环境或错误参数，以及两种配置同样无法启动未审核文件。注册表新增一项逐个篡改已安装 ELF、构建回执和隔离回执的用例。下一轮用槽位分别运行 `llm-runtime --lib acp_linux_vtcode_`（预计 6 项）和 `acp-agent-registry --lib acp_linux_vtcode_`（预计 7 项），并以共享实验网关复验默认冷安装、选模和首轮。本轮只做定向静态检查，生产审批表仍为空。

## 2026-12-04 ARM64 共享实验网关默认路线通过

复量冻结修订 `206f3f2a12f90db3d38f1dd8cf34e43372da7743` 的网关 `0db852c5cbfd71decf76be3fb5e5508a9220df46bda3461c29fe5ee65dcf515f` 及原 ARM64 三件套。17:33:19 至 17:33:28 从独立 HOME、配置、工作区和回环端口 `53897` 跑 `public` 默认模式，退出 0。

- 冷装发布、同 inode 重装和默认发现通过。打包态及已安装态各自逐一篡改 ELF、构建收据和隔离回执，六项均拒绝。还原后三件套重新通过发现。
- 默认 `session_model` 选择和回读通过。只读隔离首轮收到一次已认证的非流式合成模型请求，网关返回 `chat.delta` 和 `chat.done`。实际进程链深度为 3，观察到只读挂载、私有 Unix socket 和两层 seccomp。
- 公开删除连接后，原会话再次请求返回“未找到模型”，上游新增 0。3 个已观察进程和 2 处私有请求资源均已清理，独立确认回环监听释放，验收临时目录和 VT Code 进程无残留。原活动 Unix 绑定 `200/409` 回执逐字一致。

原始结果 SHA-256 为 `6522821d6943775170ce1b92e977a68b7c6b05270878be7b806e5385fe458861`。ARM64 客体记录位于 `/home/xiangmin.guest/acp-acceptance/vtcode-46/shared-arm64-gateway-776a07d9/public-fixed.9Ybm1e`，脱敏网关日志 SHA-256 为 `427dca57fd899785ca4b401ece4da68994885c5796a04f64799743a42d8990a7`。仓库生产审批仍为空。[默认路线正向回执](evidence/vtcode/2026-12-04-arm64-public-default-passed.json)

### AMD64 候选排期输入

宿主已制备最小探针叠加归档 `target/vtcode-linux-46-amd64-probe-713a8f71cb/probe-overlay.tar`，SHA-256 `d6a1fc6792a5ecb7402f03a510aca32618b1e80cfaded5fe3649bc5e04a4e3b8`。归档取自实际通过 ARM64 候选测试的 `713a8f71cb496e1ff57221d4e50fdc99051bd3ac`，含修正 `execveat` 类型的薄启动器、EOF/TERM/KILL 清理探针及各文件摘要。AMD64 原版归档回读仍为 `83be7b4ba9b8e44e7991195cf56c33aec9f058b9bf54bfc916ffdf6699e435e6`。Rosetta 构建 VM 当前停止。待分配后将归档传到 AMD64 构建容器的任务私有路径，局部叠加到已有 `/work/vtcode-46/probe-source-53fac7dc44`。

```sh
set -eu
probe=/work/vtcode-46/probe-source-53fac7dc44
overlay=/work/vtcode-46/probe-overlay.tar
printf '%s  %s\n' d6a1fc6792a5ecb7402f03a510aca32618b1e80cfaded5fe3649bc5e04a4e3b8 "$overlay" | sha256sum -c -
tar -xf "$overlay" -C "$probe"
(cd "$probe" && sha256sum -c VT46-PROBE-SHA256SUMS)
```

复用 [双架构命令](#执行锁双架构排期)，在 `/work` 槽 1 以 Rust 1.100.0、`-j 1` 串行构建固定 `vtcode`（ThinLTO）及 `acp-host-io --example vtcode_linux_candidate` 两个目标。获分配后先复验七补丁源码收据、GNU 工具链及固定 C++ 静态库，再构建与复制。释放构建槽后核对 AMD64 ELF、动态依赖闭包、许可证和收据。独立 QEMU 时段只运行已复制的候选及薄启动器，随后按该架构证据独立审查。此阶段只准备输入，候选构建与 QEMU 实测待分配。

ARM64 候选原始日志、完整 ELF 审查和候选制品在本机 `target/vtcode-linux-46-arm64-exec-lock/`。生产发布与 AMD64 回归仍待分配。

## 2026-12-04 AMD64 执行锁候选

AMD64 供应商候选使用七补丁源码树 `5093cbafb5a7fb2cae4b35d3ba8551ab67c35d8c4dbc2a64060bd0ecd39f98cd`，源码收据 SHA-256 为 `825056a44d2322000afad0118aa277e1f0047e567c8e4477d55ea59814bd1143`。GNU 构建在专用 Rosetta 客体的 `/work` 物理槽 1 以 Rust 1.100.0、ThinLTO、静态 libstdc++、`nice -n 15` 和 `-j 1` 串行执行。薄启动器使用冻结的 `713a8f71cb` 最小叠加与同一槽位。

17:39 首次准备因私有构建脚本版本过旧，解析 `--thin-lto` 退出 2。换成已固定的 `713a8f71cb` 脚本后开始编译。17:52 宿主连续出现内存压力告警，只向本任务已核验的槽位进程发送 SIGINT，保留原槽缓存及日志。确认 ARM64 客体无验收进程、借用者或槽锁后正常停止，保留盘和证据。连续复查宿主恢复后，17:56:17 在原槽续编。原始两次尝试归档保存在本机 `target/vtcode-linux-46-amd64-acceptance/initial-attempts.tar.gz`，SHA-256 `1503424733505775c54c6882c50fbcf723dc787329a15708f98c41b23af602b9`。

候选续编 2,336 秒，薄启动器另编 253 秒，均退出 0。北京时间 18:39:36 独立确认三件文件已生成、两处 AMD64 槽锁均不存在，且 Rosetta 客体无 Cargo、rustc 或链接子进程。三件文件在宿主上重新回读，随后于 18:40:26 确认 Rosetta 已正常关机。正式构建和 ELF 原始日志归档为 `target/vtcode-linux-46-amd64-acceptance/final-build.tar.gz`，SHA-256 `7b7ef672ba264bd11e778531a5080274c13fce01f40f6f1d1bb13950f5018ce7`。

| AMD64 制品 | 实测 |
| --- | --- |
| VT Code | `vtcode-core 0.183.0`，x86-64 ELF64 PIE，69,868,680 字节，Build ID `530fffb4b875acbf4bc4239d973d7476162b6e2d`，SHA-256 `e8c18b6bb26bd40ab39d434cba145a685b0234617ea2eb3ca06f56603fc237ed` |
| 构建收据 | Rust 1.100.0、ThinLTO、七补丁固定源码，SHA-256 `3be01303ccb1b32bbe6103885f6d8160ddf93194f6edd7177c7b92ea38bbed24` |
| 薄启动器 | x86-64 ELF64 PIE，15,850,856 字节，Build ID `c91b5f176285fd3d2af93f94d60b661c34ddfa3c`，SHA-256 `aaa8400f5631e459b87caee630d1d1ee4d2b14c903f5f94755c22121f14b6661` |
| 动态闭包 | 解释器 `/lib64/ld-linux-x86-64.so.2`，最高需要 glibc 2.34。直接依赖为解释器及 `libc.so.6`、`libgcc_s.so.1`、`libm.so.6`。`ldd -r` 通过，无 RPATH、RUNPATH、GLIBCXX、CXXABI 或 GLIBC_PRIVATE 引用。 |
| 文件权属和许可 | 构建容器 UID/GID 均为 10001，三件文件均为单硬链接普通文件。两件 ELF 为 `0700`，收据 `0600`。复量 MIT/Apache-2.0 文件及静态 libstdc++ 发行包的版权文件。 |

[构建收据](evidence/vtcode/2026-12-04-amd64-exec-lock-build-receipt.json) · [六项制品核验](evidence/vtcode/2026-12-04-amd64-exec-lock-elf-review.json)

独立 QEMU 容器在 18:29:23 因 OOM 退出（Docker `OOMKilled=true`，退出码 137）。AMD64 制品复制完成后，宿主压力连续采样均为 1。首次排队期间宿主有 Rust 编译。宿主编译退出后，18:49:59 检查到 ARM64 客体已有 Cargo 和 rustc，QEMU 保持停止，等待下一段无重型编译窗口。生产审批表仍为空。AMD64 的真实网关绑定撤权、独立隔离审查与正式安装选模仍待验收。
