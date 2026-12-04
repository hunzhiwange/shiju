# siGit Code 1.7.10 Linux GNU 验收

| 架构 | 正式安装与发现 | 网关模型来源 | 会话、Skill 与 MCP |
| --- | --- | --- | --- |
| `x86_64` | 拒绝安装。缺本架构受审入口、制品摘要和安装回读。 | `cli_local` 和 `session_model` 均拒绝。缺网关启动和模型请求证据。 | Skill 与 MCP 门控关闭。缺同架构的恢复、审批及子进程清理证据。 |
| `aarch64` | 拒绝安装。缺本架构受审入口、制品摘要和安装回读。 | `cli_local` 和 `session_model` 均拒绝。缺网关启动和模型请求证据。 | Skill 与 MCP 门控关闭。缺同架构的恢复、审批及子进程清理证据。 |

内置 key 为 `sigit`。Linux 选择受管注册表的不可安装分支，默认命令为空。现有的宿主执行校验也会拒绝未经审查的手工入口。上游原包存在本地文件与终端回退路径，不能用来替代依赖宿主回调的构建。两种架构均未取得供应商账号登录、设备授权或真实付费模型证据。[历史宿主边界](../sigit.md) · [上游 ACP 会话实现](https://github.com/getsigit/sigit/blob/v1.7.10/crates/cli/src/main.rs)

## 私有候选

候选为 `sigit-1.7.10-model-source-v6/sigit --acp`。固定源码顺序应用 `host-boundary.patch`、`linux-skills.patch` 和 `linux-mcp.patch`。在相应 GNU 主机私下准备从固定源码按目标构建的 ELF。构建前核对归档和三个补丁的 SHA-256，保持上游 Cargo 锁文件并使用任务指定的槽位。将 ELF 和 `build-receipt.json` 放在仓库的 `target/acp-linux-evidence/<arch>/sigit-1.7.10-model-source-v6/`。收据须记录 `version`、`target`、`source_sha256`、`patch_sha256`（基础补丁）、`linux_patch_sha256`、`linux_mcp_patch_sha256` 和 ELF 的 `sha256`。在归档验收结果时保留这份脱敏收据。探针核对本机架构、版本、补丁摘要、ELF 摘要和固定参数，在独立临时目录启动候选。[固定源码及补丁清单](../../../../../patches/acp-model-source/sigit/linux.json)

公共验收驱动先向正式网关核对安装和模型来源拒绝。若准备了候选，驱动对同一个 ACP 会话执行流式多轮、取消后续轮和进程重启后的加载，并核对加载与分叉各自使用当前选集。回环模型验证原生 Skill 与显式 Skill 共存、未选条目及重定向文件不进入目录、选中附件经宿主读取，以及写入请求被宿主拒绝。MCP 夹具使用独立于模型的凭据，检查 SDK 发出的投影调用携带原调用 ID，批准一次执行一次，拒绝执行零次。关闭候选后核对各进程组已退出。候选阶段使用 ACP 测试宿主及回环 MCP 投影，正式网关的挂载、隔离、持续撤权和授权审批仍待取证。

## 统一回归

在两种非 root Linux GNU 主机分别执行。公共报告记录网关和 ACP 摘要，以及阶段请求、断言和拒绝计数。生产阶段仍标为阻塞，候选断言不能代替正式网关证据。本轮没有执行 Cargo、单元测试或实机验收。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_sigit_
python3 scripts/cargo_slot.py sh -c 'cargo build -j 1 -p vw-cli -p vw-acp --bin shiju --bin acp --bin aionrs-acp && mkdir -p "target/acp-linux-evidence/$(uname -m)" && python3 scripts/verify_acp_linux_backend.py --agent sigit --gateway-bin "$CARGO_TARGET_DIR/debug/shiju" --acp-bin "$CARGO_TARGET_DIR/debug/acp" --aionrs-bin "$CARGO_TARGET_DIR/debug/aionrs-acp" --output "target/acp-linux-evidence/$(uname -m)/sigit.json"'
```

## 2026-12-03 v7只读聊天前序接续

已提供独立的[制备与构建入口](../../../../../patches/acp-model-source/sigit/prepare_linux.py)和[固定只读合同](../../../../../patches/acp-model-source/sigit/linux-readonly.json)。固定归档与四补丁实际制备成功，Cargo.lock、许可与NOTICE摘要保持不变，源码树SHA-256为`a5c1145f067fc6b9ad5c38381f323b94ad30d473dc0d4a2fda450a2735051c21`。仅有源码，未构建Linux ELF。生产profile已接入受审表为空的`Derived`，上表正式拒绝结论保持。

v7通过现有受限supervisor启动完整核验的加载器、引擎和动态库，工作区为空且只读，配置仅含所选模型和中继令牌。原生补丁锁定re-exec，模型及压缩请求仅走固定Unix socket并检查模型、端点和令牌，工具请求拒绝。状态按会话绑定持久化，子进程退出前保持阶段、状态和中继租约。v6 Skill/MCP候选不变，不能用聊天接线代替投影验收。

受审字段和后续命令见[41号卡](../../../../../.plans/2026-12-02-ACP-Linux深度接入/41-sigit-linux.md)及[说明](../../../../../patches/acp-model-source/sigit/README.md)。构建候选放到网关配置目录的`acp-runtime/candidates/sigit-1.7.10-linux-readonly-v7`后，仍须独立审查完整输出摘要和隔离回执并更新编译清单，正式安装端点才会发布。候选自述收据不构成信任根。Cargo、单测和实机验收执行0项。

## 2026-12-03 双架构排队准备

两台现有非 root Ubuntu 22.04 客体已分别从同一缓存归档完成 v7 源码制备及 `check-source`。两次均退出 0，源码树摘要均为 `a5c1145f067fc6b9ad5c38381f323b94ad30d473dc0d4a2fda450a2735051c21`。本机定向 Python 预检 8 项通过。源码必须放在仓库外，避免继承仓库的 `.cargo/config.toml`。构建可显式指向调度分配的同一个物理槽位根，供应商 Cargo 仍在供应商源码目录启动。

| 环境 | 已检查的输入 | 排队条件 |
| --- | --- | --- |
| ARM64 Lima，`/tmp/shiju-acp-lima-arm64/ssh-arm64` | `/home/xiangmin.guest/acp-acceptance/sigit-task41.c0v2TW/prepared`。UID 502，glibc 2.35，内核 5.15.0-203-generic，Rust 1.99.1 已核对为 `aarch64-unknown-linux-gnu`。 | 等任务 1 释放物理槽位后复用现有缓存，预计 slot 1。 |
| AMD64 QEMU，`/tmp/shiju-acp-amd64.U9nv63u8/ssh-amd64` | `/home/ubuntu/acp-acceptance/sigit-task41.2Uf7jO/prepared`。UID 1000，glibc 2.35，内核 5.15.0-203-generic。固定 Rust 1.99.1 在登录用户标准工具链路径缺失。 | QEMU 优先留给 AionRS/Auggie。可按调度复用独立 Lima/Rosetta 已有的 1.99.1 AMD64 构建环境和 `/work` slot 1。AMD64 的内核隔离仍在 QEMU 验。 |

两客体可见 `cc`、`c++`、`cmake`、`make`、`readelf`、`git`、Python 3、Bubblewrap 和 `pkg-config`。未下载新工具链、占用槽位或启动网关。复用任务 1 按提交归档的 `binaries.sha256` 与相邻 `bin/{shiju,acp,aionrs-acp}` 做门控对照。既有三件套没有本轮修复，也没有未来的审查表。正向验收需复用同槽位编译带两者的三件套。

### v7 只读聊天

修复了空 Skill 选集注入沙箱不接受的环境项，以及 ACP 会话请求把宿主目录传给隔离进程的问题。现在仅映射受管 siGit 的协议目录为沙箱工作区，禁用宿主原生文件与终端回调。新增两项 Rust 定向用例，未执行。

分配后，在每个 GNU 构建环境把 `SIGIT_INPUT` 指向该机已制备目录的父级，把 `SHARED_SLOT_ROOT` 指向调度分配的现有缓存根。AMD64 若改在 Rosetta 构建，先把固定归档和制备脚本传到其私有目录并重跑制备。

```sh
python3 -B "$SIGIT_INPUT/patches/acp-model-source/sigit/prepare_linux.py" build \
  "$SIGIT_INPUT/prepared" "$SIGIT_INPUT/sigit-1.7.10-linux-readonly-v7" \
  --cargo-slot-root "$SHARED_SLOT_ROOT"
```

每架构先独立核验候选 ELF、加载器与所有依赖库，补原生隔离回执。只有把审查结果录入编译清单后，才能从全新私有配置根经正式安装端点发布和回读。正向验收需独立覆盖两次安装、真实回环选模、两轮流式请求、取消后续轮、重启恢复、错模型与撤权零请求、宿主文件及工具拒绝、旁路会话和清理。公共 `--agent sigit` 驱动目前覆盖未获审查的正式拒绝和私有 v6 探针，正向夹具仍缺。任务 64 的现有夹具可以用来验证 API key Chat 与 Responses 的选模拒绝，后续协议正向对照需要受审制品。

### v6 Skill/MCP

v6 源码只消费请求专属的回环 HTTP 投影和已验证 Skill 路径。它不负责生产投影的生命周期。当前 Linux Skill 分派没有 siGit 入口，ACP MCP 协议门控仍要求 macOS 受管会话，v7 宿主又明确拒绝非空 Skill 和 MCP。仅启动 v6 临时候选无法覆盖生产侧文件访问、投影绑定、逐次批准、撤权与回收，亦无法替代双架构制品摘要和正式回执。继续使用既有独立候选探针，并维持生产挂载门控。

## 2026-12-03 ARM64 v7 构建与首轮候选实测

ARM64 Lima 的 glibc 2.35 与 Rust 1.99.1 下，从已核验的固定源码以 `--locked --release -j 1` 构建。入口与文件复制使用任务 25 交还的物理 slot 1。供应商构建退出 0，墙钟 869 秒。薄探针随后在同一个槽位从隔离的 `b1f9146212` 源码编译并复制，退出 0。确认锁已消失且 Cargo、rustc、链接器相关进程为零后交还任务 46。

引擎是 57,124,936 字节 GNU AArch64 ELF，SHA-256 为 `67e35c2a2732bd9e0618ce2ec617767e463fd5daa1b1d1a8069f5719f57ea4f8`。实际 ELF interpreter 为 `/lib/ld-linux-aarch64.so.1`，闭包含该加载器及 `libc.so.6`、`libgcc_s.so.1`、`libm.so.6`，没有 RPATH 或 RUNPATH。许可、NOTICE、收据及闭包共 8 个文件，独立回读摘要、大小及权限均匹配。客体候选位于 `$HOME/acp-acceptance/sigit-task41.c0v2TW/sigit-1.7.10-linux-readonly-v7`，本机完整归档位于 `target/acp-sigit-inputs/arm64-v7-b1f9146212.tar`。[构建、闭包和失败回执](sigit-arm64-v7-build.json)

使用生产受限 supervisor 的私有候选探针共尝试两次，均在 `initialize` 返回 ACP 结果前失败，探针退出 1。第二次记录到沙箱子进程退出 101，未取得可用的模型、隔离或恢复结果。薄探针原先保留了 supervisor 默认的三个管道，未把驱动的 ACP 输入、输出和诊断接入候选进程。已修正源码以继承三路标准流，独立保留每次运行的 supervisor 日志供复查。修复后的探针尚未重编，候选 ELF 无需重编。现有失败无法说明 siGit 进程退出 101 的内部原因。

后续复用已复制的同一候选和物理 slot 1，先构建并复制修正后的薄探针，再用 Python 驱动。候选测试覆盖鉴权回环 Chat、同会话续轮、模型发出非请求写调用、取消后续轮、重启加载、MCP 拒绝及子进程和 socket 回收。受审表继续留空，正式网关仍缺独立正向验收；未启动 AMD64 或使用供应商账号。

```sh
python3 scripts/cargo_slot.py sh -c 'cargo build --locked -j 1 -p acp-host-io --example sigit_linux_candidate && install -m 700 "$CARGO_TARGET_DIR/debug/examples/sigit_linux_candidate" "$1"' sh "$SIGIT_INPUT/supervisor-v2"
python3 -B scripts/verify_sigit_linux_readonly_candidate.py \
  --supervisor "$SIGIT_INPUT/supervisor-v2" \
  --candidate "$SIGIT_INPUT/sigit-1.7.10-linux-readonly-v7" \
  --output "$SIGIT_INPUT/readonly-v7-native-receipt.json"
```

v6 Skill/MCP 本轮未构建、未实测。生产待补同架构受审制品、会话级投影、Skill 读路径、审批及撤权回收证据，继续维持原门控。

## 2026-12-03 标准流修正后的 ARM64 复验

用 `96fd0a3200` 在 ARM64 物理 slot 1 增量编译薄探针，耗时 1.13 秒，退出 0。复制产物后独立确认槽锁释放，Cargo、rustc、链接进程为零。后续只运行已复制的探针和原先八文件候选，未重编供应商或启动 AMD64。

修正标准流后，两次隔离启动均进入 siGit 1.7.10 的 ACP 服务启动代码，均在返回 `initialize` 结果前退出 101。首个错误为 `reqwest Client::new(): No CA certificates were loaded from the system`。第二次诊断独立计数，合成上游收到零 GET、零 POST，未进入 `session/new`、提示及拒绝用例。未发现残留候选进程，薄探针已执行 relay shutdown 并通过 socket 消失检查。诊断日志留在客体 `$HOME/acp-acceptance/sigit-task41.c0v2TW/arm64-native-v2-diagnostic.Gk0dLI`。[复验摘要](sigit-arm64-v7-build.json)

固定源码中的 `OpenAiBackend::new` 仍先构造需要系统根证书的默认客户端，只有模型请求和压缩阶段才尝试选用私有 Unix relay。当前该 Unix 客户端构造器也默认初始化同一证书验证器。后续供应商补丁应在受管构造阶段走可报告错误的专用 Unix 客户端，明确使用空的专用信任库，保留固定模型、令牌、HTTP origin 和禁止重定向的检查。让非受管分支继续使用默认客户端。此方案尚未编译实测。当前未给沙箱增加 CA 挂载、网络权限或生产审批，v6 Skill/MCP 门控保持关闭。

## 2026-12-03 v7 修正受管 Unix HTTP 初始客户端

受管模式创建推理后端时跳过默认系统证书客户端。流式聊天和历史压缩走同一客户端选择逻辑，私有 Unix HTTP 路径使用 Harn 已实测的 `tls_certs_only(std::iter::empty())`，并维持原先的固定 origin、模型、令牌、禁用代理和禁止重定向检查。原生 CLI 仍以原方式创建默认客户端和校验证书。沙箱权限、CA 挂载、上游账号及生产审批均无变更。

固定补丁 SHA-256 为 `824995db836a1851c4ce9ed6f2b5065992f77037383aefa5c28fd7125c9824a0`。本机与 ARM64 客体分别从固定源归档重新应用补丁，源码树一致为 `5952d70bd3321dfcb6ca7fbcb613b6d42a23ac455020ec124a7135802c24ea9e`。Python 制备测试 8 项通过，补丁后的 Rust 文件完成语法解析。ARM64 下次从 `$HOME/acp-acceptance/sigit-task41.c0v2TW/unix-client-prepared.dnoYWN/prepared` 构建到同一私有父目录下的新候选输出，可复用已编译的 v2 薄探针。修正后尚未执行 Cargo、候选运行、AMD64 或正式网关验收，旧八文件候选及其失败回执独立保留。

## 2026-12-03 ARM64 v7 私有 Unix 中继验收

从 `2c9735952` 的固定源码树用 Rust 1.99.1 在 ARM64 物理 slot 1 执行 `--locked -j 1 --release`。供应商构建及产物复制退出 0，墙钟 1220 秒。现有标准流已修正的薄探针直接复用。构建后独立确认槽锁已释放，Cargo、rustc 和链接进程为零，再执行候选实测。构建日志 SHA-256 为 `2f030243b8d31f720619f33bd312e481e12c0f1a593fd5ba1cbe13ebaeb6ce8a`。

首轮已收到 ACP `initialize` 结果，随后探针把命令行中包含候选参数的 Bubblewrap 父进程误认为负载。对祖先进程图的诊断显示两个 Bubblewrap 进程分别有零层和一层 seccomp，真实 `/app/entry` 负载有两层。探针改为锁定真实加载器的完整 argv 后，用原 ELF 和原薄探针运行两轮，均退出 0，回执字节一致。两轮未见旧系统 CA panic。每轮独立通过：

- ACP `initialize`、`session/new` 及五次认证的回环 Chat 请求。四轮流式回复成功，并核对同会话续轮和重启加载。
- 一次取消。取消后会话可继续，上游写尾帧时记录断管。一次显式 MCP 拒绝。模型未收到工具目录，主动返回的文件写调用被抑制，未产生宿主回调或文件。
- 真实负载的 `NoNewPrivs=1`、`CapEff=0`、`Seccomp=2` 与两层过滤。两次子进程退出和两个 relay socket 回收均已核对。

引擎 SHA-256 为 `b5fedbc8c154e38089e3f1428a702683f3ddc386abe8052d5180ccfb9e6951d0`。八文件归档已逐项回读摘要、权限和大小。归档保存于本机 `target/acp-sigit-inputs/arm64-v7-unix-client-2c9735952.tar`，SHA-256 为 `214dd9eac72661cff728d77361a3a12d6f7c2a0ed180704a882a9d36a9d1e8d0`。[双轮一致的原生回执](sigit-arm64-v7-native.json)

以上通过范围是 ARM64 私有候选和现有受限 supervisor。生产审查表继续留空，正式网关安装和正向选模、AMD64 原生回执、真实账号及 v6 Skill/MCP 保持独立待验。

## 2026-12-04 最终回归预检

按 `c14b7408b2` 复核正式注册、安装和来源门控。仍使用 `Profile::Derived`，`reviewed_runtimes` 为空。生产安装先从编译清单取目标合同，再检查私有候选树和固定参数，原子发布后重新发现。正式选模要求已发布的受审入口，进程启动再次要求请求归属的派生入口。每个架构的编译清单记录分别需要独立审查的 `isolation_receipt_sha256` 和完整 runtime 合同。候选提供待核对的文件与行为回执，仍缺独立审查记录。

| GNU 目标 | 已具备 | 正式正向验收前还缺 |
| --- | --- | --- |
| `aarch64-unknown-linux-gnu` | 已构建八文件 v7，独立静态回读和本轮 ARM64 薄探针复验通过。本轮回执与前两轮逐字节一致，为 `ff228c202dc80dc0bbed269eeee6337f43b50188e25b00daa9d847b97ea96837`。 | 对该 ELF、动态闭包及隔离行为作独立审查并固定审批输入。带该审批构建的正式网关产物待调度。 |
| `x86_64-unknown-linux-gnu` | Rosetta 联网构建容器内固定 Rust 1.99.1、编译工具与 glibc 2.35 已核对。固定源在容器内实测制备，树摘要仍为 `5952d70bd3321dfcb6ca7fbcb613b6d42a23ac455020ec124a7135802c24ea9e`。ARM64 实物作为 AMD64 输入时已被预检拒绝。 | 同架构 siGit ELF 和薄探针、独立 x86 内核隔离回执、同架构审批及带审批的正式网关。 |

正式负向对照复用 `df2b8ed2a0` 的 ARM64 三件套，三个二进制摘要均按原 `binaries.sha256` 校验。首次发包漏传共用 SQLite schema，补齐后发现探针把序列化省略的空参数当成缺字段，并因带标题的会话已离开草稿期而在选模检查前被拒。将探针对齐公开 DTO、草稿会话和当前公开拒绝文案后，正式接口得到 9 项断言、3 个预期拒绝（安装、`cli_local`、`session_model`），网关清理通过。整体验收退出 1、`incomplete_acceptance`，因为受审制品仍缺。这是历史网关上的负向回执，当前 HEAD 的网关未编译。[正式负向回执](sigit-arm64-v7-gateway-negative.json)

### 后续最短入口

1. AMD64 获调度后，在现有 VZ/Rosetta 的 `shiju-aionrs-amd64-build-9ff` 容器以 UID 10001 使用 `SIGIT_INPUT=/home/acceptance/sigit-task41-v7.sLTCoC` 和物理槽根 `/work`。实查容器共享卷 `shiju-acp-work-cache`，编译器 SHA-256 为 `b53b780f77f952062f8ca8a3b70aef2390b1e45ad91939be94afdc9543026853`，注册源 DNS 能解析，卷约 60 GiB 可用。盘点未发现 `/work/target/rust-slot-1` 的热缓存，历史固定 checkout 下有另一套槽目录。保持由调度分配物理槽，别用该历史目录冒充共享槽。构建透过现有入口：

   ```sh
   python3 -B "$SIGIT_INPUT/patches/acp-model-source/sigit/prepare_linux.py" build \
     "$SIGIT_INPUT/prepared" "$SIGIT_INPUT/sigit-1.7.10-linux-readonly-v7" \
     --cargo-slot-root /work
   ```

   用 `scripts/verify_sigit_linux_readonly_candidate.py --inspect-only --candidate <候选目录> --output <文件>` 检查目标架构及闭包，再将该候选与 AMD64 薄探针复制到独立 x86_64 内核执行同一脚本的 `--supervisor` 模式。薄探针目标为 `-p acp-host-io --example sigit_linux_candidate`，只在分配的物理槽串行构建。本轮未运行 Cargo、未启动 QEMU。

2. 单架构独立审查完成后，把审核的制品图和隔离回执摘要固化到该架构的编译清单。用包含该记录的正式网关与新的私有配置根，把同摘要的候选放到 `acp-runtime/candidates/sigit-1.7.10-linux-readonly-v7`。先发 `GET /desktop/acp-install/sigit` 和 `POST /desktop/acp-install/sigit?report=true`，回读发布入口、固定 `--acp` 参数和已安装状态，再建空草稿 `POST /session {}`。使用合成 API key Chat 模型，通过 `PUT /session/{id}/acp-model-source` 选 `session_model` 后走 `POST /chat/stream`。这条正式正向链路尚无回执。现有 `verify_acp_linux_backend.py --agent sigit` 负责受审表为空时的负向对照，任务 64 当前的绑定夹具也只有拒绝用例。

v6 仍缺双架构产物、生产 Skill 读路径、MCP 投影及逐次审批和撤权回收，v7 只读回执不覆盖这些能力。真实供应商授权也没有验收输入。

## 2026-12-04 ARM64 验收专用网关输入

调度确认任务 2 已独立复核同一个 ARM64 v7 候选的八文件、源码树、四补丁、完整 ELF 闭包和隔离回执 `ff228c202dc80dc0bbed269eeee6337f43b50188e25b00daa9d847b97ea96837`。实验合同只引用这份已经复核的回执及其文件图。生产 `linux-readonly.json` 的 `reviewed_runtimes` 为空。[验收专用审批输入](sigit-arm64-v7-experiment.json)

从 `2f3133398c33fd736c50e429340553b8790110f7` 导出的 ARM64 验收源码位于客体 `$HOME/acp-acceptance/sigit-task41.c0v2TW/reviewed-gateway.glHDV1/source`。原归档 SHA-256 为 `e23e215990f2efe6d5af4965929a94d09e18935678ad8f96393b54d45953dd24`，专用编译清单为 `b1c04f4ece2eea7b87ac32a165e5985fbfeb2f3e2d541f5502e5241702377c00`。客体回读确认只有 ARM64 审批记录，并逐项核对已有候选的 8 个文件。本机制备检查以仓库生产路径和重复写入验收清单为对照，均拒绝。Python 制备单测 8 项通过。准备后客体约剩 7.8 GiB，重型编译等待分配共享物理槽。

### 获得独占时段后的入口

只在单独源码树编译并复制 `shiju`，复用当前 v7 候选。以下命令假定调度给出 ARM64 物理槽根 `SHARED_SLOT_ROOT` 和槽号 `SHARED_SLOT`。

```sh
task="$HOME/acp-acceptance/sigit-task41.c0v2TW"
experiment="$task/reviewed-gateway.glHDV1"
source="$experiment/source"
. "$HOME/acp-acceptance/build-env.sh"
python3 -I - "$source" "$SHARED_SLOT_ROOT" "$SHARED_SLOT" "$experiment/shiju-review" <<'PY'
from pathlib import Path
import sys
source, root, slot, binary = sys.argv[1:]
sys.path.insert(0, str(Path(source) / "scripts"))
from cargo_slot import run
sys.exit(run(["sh", "-c", 'cd "$1" && cargo build --locked -j 1 -p vw-cli --bin shiju && install -m 700 "$CARGO_TARGET_DIR/debug/shiju" "$2"',
              "sh", source, binary], root=Path(root), number=int(slot)))
PY
sha256sum "$experiment/shiju-review" > "$experiment/gateway.sha256"
python3 -B "$source/scripts/verify_sigit_linux_reviewed_gateway.py" run \
  --gateway-bin "$experiment/shiju-review" \
  --gateway-sha256 "$(cut -d ' ' -f 1 "$experiment/gateway.sha256")" \
  --candidate "$task/unix-client-prepared.dnoYWN/sigit-1.7.10-linux-readonly-v7" \
  --output "$experiment/formal-receipt.json"
```

探针使用私有网关配置和正式 HTTP 路由。先核对空态与缺失候选拒绝，再测试篡改文件及符号链接拒绝，恢复原文件后正式安装、重复安装和发现。随后核对来源能力、草稿选模和两轮认证 Chat 请求，观察实际进程的命名空间及 ELF 映射，检查只读边界。最后重启网关并续轮，删除合成连接后核对上游零新增 GET/POST，检查网关和隔离子进程退出。此流程尚未运行，ARM64 正式正向验收继续待回归。本轮没有 Cargo 或 QEMU，AMD64 固定源码和 v6 Skill/MCP 状态沿用。

## 2026-12-04 v6 Skill/MCP 独立复核

当前工作区与运行中的 ARM64 构建客体的任务证据目录都没有 v6 ELF 或原生 Skill/MCP 回执，也未取得 AMD64 v6 制品。现有正式负向回执在安装和两种选模入口收到 3 次预期拒绝。ARM64 v7 原生回执另记录一次非空 MCP 拒绝。v6 本轮首次可复现的断点是候选制品缺失，未观察到 v6 ACP 握手或投影请求。[正式负向回执](sigit-arm64-v7-gateway-negative.json) · [v7 原生回执](sigit-arm64-v7-native.json)

固定 1.7.10 源码应用三补丁后，`session/new`、`session/load`、`session/fork` 都以本次请求的清单重新准备目录。供应商补丁在 `mcp/shiju_projection.rs` 的 `Scope::from_launch` 和 `Projection::prepare` 只接受 `OPENAI_BASE_URL` 同源的 `127.0.0.1:<端口>/shiju-vtcode-mcp/<服务>`，凭据须与模型令牌不同，调用附带 `_meta["shiju.sigit.toolCallId"]`。直接复用现有正式投影的路径也无法完成调用。`mimo_mcp::dispatch` 对须批准的调用按 `_meta["shijuCallId"]` 消费一次授权，Linux 受审所有者也没有 siGit。固定源码含会话入口，当前缺口在 Linux 私有传输、宿主投影和授权连接。[上游固定源码](https://github.com/getsigit/sigit/blob/v1.7.10/crates/cli/src/main.rs) · [v6 供应商补丁](../../../../../patches/acp-model-source/sigit/linux-mcp.patch) · [网关投影](../../../../../crates/vw-agent/src/session/llm/acp/model_source/mimo_mcp.rs)

Skill 扫描会无链接打开原生和宿主验证的选中条目，激活和附件读取依赖 ACP 文件回调。Linux 宿主目前在 `skill_mounts::sigit::configure` 拒绝非空选集，`validate_mcp_contract` 的 siGit 例外只接受 macOS 受管 stdio。现有 Linux v7 `sigit_linux::spawn` 进一步拒绝非空 Skill 或 MCP，仅挂载空工作区和私有模型 Unix 中继。直接注入宿主目录、转发原始 stdio 声明或给隔离进程开放 TCP 都无法提供当前要求的逐次授权和撤权边界。[Skill 分派](../../../../../crates/libs/llm-runtime/src/acp/skill_mounts/sigit.rs) · [ACP 协议门控](../../../../../crates/libs/acp-client/src/client/protocol.rs) · [Linux 启动门控](../../../../../crates/libs/acp-client/src/client/sigit_linux.rs)

可独立制备并复核 v6 源码输入。下列入口只解包、应用三个固定补丁和度量源码。v6 树为 `5acc90ab7926e1a80e74cbcc39d510e6d6ad9e767022e0e8ee9612dabef85ee6`，保持锁文件及许可证摘要。v6、v7 分别重放和复核通过，双向错版检查均拒绝，定向 Python 11 项通过。通用共存驱动在 Linux 提前指出专用驱动，避免用 macOS stdio 夹具验证只接受 HTTP 的 v6 候选。

```sh
python3 -B patches/acp-model-source/sigit/prepare_linux.py prepare --v6 "$SIGIT_V6_INPUT/source-pin" --archive "$SIGIT_ARCHIVE"
python3 -B patches/acp-model-source/sigit/prepare_linux.py check-source --v6 "$SIGIT_V6_INPUT/source-pin"
```

待分配各架构原生构建后，按本页私有候选约定放置固定 ELF 和构建回执，再用 `verify_acp_linux_backend.py --agent sigit` 执行直连合成夹具。正式挂载还需独立受审制品、只读 Skill 视图和受约束的文件回调、与沙箱兼容的私有 MCP 中继，以及宿主消费同一调用 ID、服务名、参数和当前租约的接线。验收须实测拒绝与撤权后服务零调用、加载和分叉只使用新选集、取消和退出回收工具及 socket。本轮未运行 Cargo、QEMU 或 v6 原生候选，生产门控保持关闭。

## 2026-12-04 v6 私有 Unix MCP 候选

新增独立候选 `sigit-1.7.10-model-source-v6-unix-mcp`。在已固定的 Linux 启动约束上叠加候选补丁。模型和 MCP 分别使用 `/run/shiju/relay.sock` 和 `/run/shiju/mcp.sock`。候选只在启动锁成功后从 0600 私有配置读取可选的独立 `mcp_token`，要求 64 位小写十六进制且不同于模型令牌。投影只接受 `http://127.0.0.1:1/shiju-vtcode-mcp/<service>` 和对应单一 Authorization，禁用代理、重定向和自动重试。受管模型只收到当前投影目录。执行沿用 ACP 逐次确认，携带相同的工具名、参数和 `_meta.shijuCallId`，投影缺失时直接失败。此候选的受管工具目录仅包含 MCP，Skill 文件回调、原生写入及终端仍关闭。[候选补丁](../../../../../patches/acp-model-source/sigit/linux-unix-mcp.patch)

```sh
python3 -B patches/acp-model-source/sigit/prepare_linux.py prepare --v6-unix-mcp "$SIGIT_V6_INPUT/unix-mcp" --archive "$SIGIT_ARCHIVE"
python3 -B patches/acp-model-source/sigit/prepare_linux.py check-source --v6-unix-mcp "$SIGIT_V6_INPUT/unix-mcp"
```

独立源码树为 `dcc7819501132bb40b9b0159b5b06438967ed5b638c4f1be3ae2e23206b0ee8c`。从固定归档重放并复核 3 套源码，3 项错版验证均拒绝。候选涉及的 7 个 Rust 文件语法解析通过，定向 Python 12 项通过。新增 Rust 用例覆盖固定 URL/令牌、调用 ID 和对象参数、模型与 MCP 令牌隔离，待原生槽位编译后执行。当前未启动 Cargo、QEMU 或候选，v7 验收输入与生产审批表保持原样。

### 共享接线交接

- **任务 3 · 模型和挂载分派** 在 `prepare_mcp_projection` 增加独立受审 siGit 所有者，复用 `prepare_linux_stdio_many` 的固定制品、目录和当前审查检查；只将 MCP 路由交给请求专属 Unix 监听。复用 `approval_config` 和 `managed_mcp_current`，逻辑 origin 固定为 `http://127.0.0.1:1`。共享投影已按服务、工具名、原调用 ID、精确参数和当前授权核销一次，现有工具别名 `mcp__<service>__<tool>` 与候选一致。文件回调和只读 Skill 视图仍需独立审查。[分派](../../../../../crates/vw-agent/src/session/llm/acp/model_source/mod.rs) · [共享投影](../../../../../crates/vw-agent/src/session/llm/acp/model_source/mimo_mcp.rs)
- **任务 4 · ACP 启动和协议** 在 `validate_mcp_contract` 只为明确受审的挂载候选识别上述固定 HTTP 声明，要求请求拥有审批回调、交互确认和当前租约。将两个不同的 socket 交给 `RestrictedStdioPaths`，MCP bearer 只写入该候选的私有配置。现有隔离实现已独立挂载两个路径并拒绝同一 inode。复用 `event_client` 的显式确认与绑定，确保撤权、取消、握手失败和退出同时收回投影、子进程及 socket。[协议门控](../../../../../crates/libs/acp-client/src/client/protocol.rs) · [MCP 审批](../../../../../crates/libs/acp-client/src/client/event_client.rs) · [隔离挂载](../../../../../crates/libs/process-sandbox/src/bubblewrap/isolated_stdio.rs)

以上共享文件本轮未修改。完成这些接线后，仍需分别取得 ARM64 和 AMD64 的受审制品及真实隔离回执，证明取消、错误 ID/参数、重复调用和撤权后均零服务调用，再考虑正式挂载。

## 2026-12-04 v6 正式与独立验收入口

共享投影、双 socket 启动、逐架构审批与活动租约校验已分别接入 `5dc307e42b`、`efece46056`、`e0512c0f58`、`c85b3a4be8`。静态回读确认安装从 v6 专属编译审批表取当前架构审批，选模用该制品派生请求目录，MCP 启动再次校验活动 v6 租约。审批绑定本轮工具名、原调用 ID、精确参数与当前会话，单次消费。审查撤除触发模型和投影租约失效，网关关闭 Unix 监听，ACP 清理阶段等待子进程退出。v6 批准记录须有独立的原生隔离与 Unix MCP 隔离回执摘要、固定源码树及完整文件清单。v6 与 v7 生产审批表均为空，Skill 文件回调仍关闭。[逐架构合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/sigit.rs) · [启动租约](../../../../../crates/libs/acp-client/src/client/sigit_linux.rs) · [共享投影](../../../../../crates/vw-agent/src/session/llm/acp/model_source/mimo_mcp.rs)

本机与运行中的 ARM64 客体均重放固定归档并核对源码树 `dcc7819501132bb40b9b0159b5b06438967ed5b638c4f1be3ae2e23206b0ee8c`。ARM64 输入在 `$HOME/acp-acceptance/sigit-task41.c0v2TW/v6-unix-acceptance.eODg82BR`，固定 Rust 1.99.1 确认为 GNU ARM64，回读时余约 32 GiB。v7 校验路径拒绝 v6 源。定向 Python 16 项通过，其中实际本地 Unix fixture 对照覆盖错 bearer、无批准、错调用 ID、错参数、批准后重复以及撤权，只发生一次执行。此记录为轻量验收准备，Cargo、QEMU、实物 v6 ACP 或正式网关未运行。

### 取得独占时段后构建与原生取证

在非 root GNU 目标用调度实际分配的 `SHARED_SLOT_ROOT` 和 `SHARED_SLOT`，从上述私有输入根构建独立 v6 制品。AMD64 仍需同架构固定源制备和独立内核。从含上述四个提交的源码编译双 socket 薄探针，在同一物理槽串行复制后释放槽位。以下命令在该网关源码根执行，沿用客体既有 Rust 环境。旧 v7 薄探针及其隔离回执继续用于 v7。

```sh
revision=sigit-1.7.10-model-source-v6-unix-mcp
python3 -B "$SIGIT_V6_INPUT/patches/acp-model-source/sigit/prepare_linux.py" build \
  --v6-unix-mcp "$SIGIT_V6_INPUT/prepared" "$SIGIT_V6_INPUT/$revision" \
  --cargo-slot-root "$SHARED_SLOT_ROOT" --cargo-slot "$SHARED_SLOT"
python3 -I - "$PWD" "$SHARED_SLOT_ROOT" "$SHARED_SLOT" "$SIGIT_V6_INPUT/supervisor" <<'PY'
from pathlib import Path
import sys
source, root, slot, output = sys.argv[1:]
sys.path.insert(0, str(Path(source) / "scripts"))
from cargo_slot import run
sys.exit(run(["sh", "-c", 'cd "$1" && cargo build --locked -j 1 -p acp-host-io --example sigit_linux_candidate && install -m 700 "$CARGO_TARGET_DIR/debug/examples/sigit_linux_candidate" "$2"',
              "sh", source, output], root=Path(root), number=int(slot)))
PY
python3 -B scripts/verify_sigit_linux_unix_mcp.py inspect \
  --candidate "$SIGIT_V6_INPUT/$revision" --output "$SIGIT_V6_INPUT/files.json"
python3 -B scripts/verify_sigit_linux_unix_mcp.py native \
  --supervisor "$SIGIT_V6_INPUT/supervisor" --candidate "$SIGIT_V6_INPUT/$revision" \
  --isolation "$SIGIT_V6_INPUT/native-isolation.json" --mcp "$SIGIT_V6_INPUT/native-mcp.json"
```

探针从私有目录使用真实 Bubblewrap 和双合成 Unix HTTP 监听。覆盖 ACP 握手与建会、按原 ID 批准一次、拒绝零请求、撤权零执行、重新加载后的空目录、子进程和两条 socket 清理。两份证据绑定同一架构、源码树、候选 ELF 与薄探针。记录只供独立审查引用。

### 同架构实验网关

在独立审查两份原生回执和完整输出文件图后，准备实验输入 `{"experimental_only": true, "reviewed_runtime": {...}}`。内层字段按逐架构合同填写，`runtime.files` 从独立回读时取得的完整文件图构成。将实验审批写入独立 `git archive` 源码树，使用调度槽构建 `-p vw-cli --bin shiju` 并复制，另存 SHA-256。仓库审批表及已冻结的 v7 实验源码与回执分别保留。

```sh
python3 -B scripts/verify_sigit_linux_unix_mcp.py prepare "$SIGIT_GATEWAY_SOURCE" \
  --review "$SIGIT_REVIEW" --isolation "$SIGIT_V6_INPUT/native-isolation.json" \
  --mcp "$SIGIT_V6_INPUT/native-mcp.json"
python3 -B scripts/verify_sigit_linux_unix_mcp.py formal \
  --gateway-bin "$SIGIT_GATEWAY_BIN" --gateway-sha256 "$SIGIT_GATEWAY_SHA256" \
  --candidate "$SIGIT_V6_INPUT/$revision" --review "$SIGIT_REVIEW" \
  --isolation "$SIGIT_V6_INPUT/native-isolation.json" --mcp "$SIGIT_V6_INPUT/native-mcp.json" \
  --output "$SIGIT_V6_INPUT/formal-mcp.json"
```

正式探针先查冷态、篡改与链接拒绝、幂等安装和发现，再选合成 Chat 模型与已审项目 MCP。检查批准和拒绝的关联 ID、已消费批准不可重放、待审批时撤除审查、撤权后模型零请求，以及移除选集后续轮只读、正式进程和隔离 socket 清理。准入前仍须两架构实测。v7 的早先只读回执所含工具拒绝仅约束 v7，v6 的新入口也仅用于 MCP，Skill 继续独立阻塞。

## 2026-12-04 ARM64 v6 构建因宿主 CPU 饱和中断

13:21:50 从已核对的 v6 固定源及 Rust 1.99.1 在 ARM64 原物理槽 1 启动 `--locked --release -j 1`，采用 nice 10 及空闲 IO 优先级。宿主 14 核后来连续两次无空闲 CPU，一分钟负载由 34.91 升至 57.0。内存可用比例仍约 60%，停止条件是持续 CPU 饱和。只向 siGit 本次槽位监督进程发送 SIGINT，供应商构建在 305.93 秒退出。日志有 331 条依赖编译开始记录，最后为 `gif 0.14.2`，尚无候选 ELF 或双 socket 薄探针。客体独立执行的轻量 Python 用例通过 16 项。[中断回执](sigit-arm64-v6-build-interrupted.json)

13:27:18 独立确认 ARM64 物理槽 1 已释放，客体 Cargo、rustc 和链接进程均为零。物理槽约 19 GiB、私有构建目录约 565 MiB Cargo 缓存均原地保留。准备目录为 `$HOME/acp-acceptance/sigit-task41.c0v2TW/v6-unix-acceptance.eODg82BR`，其中 `.sigit-build-8a5uzyfb/cargo-home` 为中断时的注册表缓存，`probe-source.pycjuWUs` 是固定 `830d2c5a61` 的薄探针源码。未启动 AMD64/QEMU。待宿主压力回落并重新分配窗口后先完成 v6 ELF 和薄探针，再取两个独立原生回执。生产表仍为空，既有 v7 ARM64 回执继续独立使用。

### 同槽离线续跑

确认宿主有持续余量、外部编译未挤满 CPU 且 ARM64 物理槽 1 空闲后，用 `--reuse-cargo-home` 复用同批保留的私有注册表。该入口复验源码，拒绝位于任务目录外、带 Cargo 配置、凭据或重定向目录的缓存，并以 `--offline` 构建。新运行使用独立输出暂存目录，保留上次中断日志和现场。

```sh
cd "$HOME/acp-acceptance/sigit-task41.c0v2TW/v6-unix-acceptance.eODg82BR"
slotroot="$HOME/acp-acceptance/build/f7f5d062ddfb04e8d6a379f58476caf836d73915/shiju"
timeout --signal=INT --kill-after=30s 26m nice -n 10 ionice -c 3 \
  python3 -B patches/acp-model-source/sigit/prepare_linux_retry.py build --v6-unix-mcp \
  "$PWD/prepared" "$PWD/sigit-1.7.10-model-source-v6-unix-mcp" \
  --cargo-slot-root "$slotroot" --cargo-slot 1 \
  --reuse-cargo-home "$PWD/.sigit-build-8a5uzyfb/cargo-home"
```

## 2026-12-04 ARM64 v6 Unix MCP 原生候选通过

13:31 至 13:32 首轮复测时宿主仍运行外部 Rust 编译，CPU 多次接近零空闲。13:33:21 与 13:34:06 两组采样分别回升到 62.69%–73.2% 和 56.95%–65.5% 空闲，换出计数稳定。ARM64 槽 1 空闲，源码树和旧中断日志摘要一致，原私有 Cargo 缓存的 691 个归档逐一通过 `Cargo.lock` 摘要校验。13:34:30 在同一物理槽低优先级离线恢复，从上次中断的 `gif 0.14.2` 续编。发行构建 636.90 秒退出 0，双 socket 薄探针构建和复制 8.98 秒退出 0。薄探针第一次 shell 命令在展开槽变量时提前退出，未启动编译。13:46:17 独立确认槽锁和编译进程均已释放。[构建与放槽回执](sigit-arm64-v6-build.json)

新版引擎为 57,301,080 字节的 GNU AArch64 ELF，SHA-256 为 `4ef03037089e063a2f5e8cf2acb88c7a943d487534d757d24006f96cd71e33fb`。加载器为 `/lib/ld-linux-aarch64.so.1`，动态闭包为加载器及 `libc.so.6`、`libgcc_s.so.1`、`libm.so.6`，无 RPATH/RUNPATH。归档在 `target/acp-sigit-inputs/arm64-v6-unix-mcp-7c199a3b9.tar`，主客体的归档摘要及开发机回读的全部八文件摘要、执行位、大小一致。归档保留薄探针、构建日志和两轮隔离及 MCP 回执。[原生隔离与文件图](sigit-arm64-v6-native-isolation.json)

在 ARM64 原生内核和真实 Bubblewrap 下，两个独立 Unix 监听提供合成模型及 MCP。两轮原生闭环均退出 0，隔离与 MCP 回执分别逐字节一致。每轮核对初始化、建会、流式提示和进入真实隔离进程；同一模型调用 ID 的一次性批准执行一次，拒绝轮零投影请求，撤权轮零服务执行。重新加载移除选集后得到空工具目录，进程和两条 Unix socket 已清理。正式网关、Skill 和 AMD64 仍待独立验收。ARM64 v6 接下来由独立审查者核对归档及两个原生回执，再准备同架构实验网关。v6、v7 生产审批表保持为空。[原生 MCP 回执](sigit-arm64-v6-native-mcp.json)

## 2026-12-04 ARM64 v6 实验网关审批

调度确认任务 2 已独立重算 ARM64 v6 的八个文件、固定源码树、原生隔离及 Unix MCP 回执。实验审批只适用于 `aarch64-unknown-linux-gnu`，绑定原生隔离 `35bf6e9402a5265c3a37de2be3c41ca1a0b413df9007e28e2604b460be306ef3`、Unix MCP 隔离 `0b4c282b237a14e6b9bf54cbca8a0831901ca455cf630e62dc8e3bd6f39dd2cd` 及八文件图。审批文件 SHA-256 为 `8cf553f7fa186688173e616f329b02245ea353723dec9f191eec2518438a40ce`。原生回执的范围是候选隔离和工具闭环，正式网关仍待实测。仓库两份生产审批表为空。[ARM64 v6 实验审批](sigit-arm64-v6-experiment.json)

ARM64 隔离源码位于 `$HOME/acp-acceptance/sigit-task41.c0v2TW/v6-unix-acceptance.eODg82BR/reviewed-gateway.MBahWULL/source`，从提交 `01de5b5a460f293619bf9c246bae82b7d79139da` 导出，归档 SHA-256 为 `98ff2adb5edb6ec4ae6a5b1aea45298cfb37bcd4342aac367c66dd83075124eb`。仅在该树写入实验编译清单 `5fa0bb8831f1dd0f6c89fb8e588b7c3a342e12fd12a36c24a35eaf0985782c29`，使用正式探针 `99632e642abf66e2f1fb3a4a64a3be677fd56a95dfeb1af10ff5ef12aa21f689`。客体回读确认当前 ARM64 审批和实际候选 8 文件吻合，v7 表为空，磁盘约余 25 GiB。开发机和客体的 Python 定向用例各 20 项通过。直接写工作区、重复写实验清单、错版源码和携带 v7 审批均已验证被拒绝。本轮未启动 Cargo、QEMU 或正式网关。

正式探针按冷安装、篡改、链接、幂等发现、草稿选模、批准与拒绝、禁止重放、待批准时撤除审查和清理执行。撤权零上游通过原会话核对。会话首次接纳会固定 MCP 默认值，结束时的空挂载对照使用同项目新草稿，重新选择同一模型。[正式探针](../../../../../scripts/verify_sigit_linux_unix_mcp.py) · [会话默认值冻结](../../../../../crates/libs/session-engine/src/admission.rs)

### ARM64 实验构建与实测

待分配物理槽后，只编译一个 `shiju`。复用既有 ARM64 v6 候选；同一槽位复制后先确认编译进程与槽锁退出，再执行正式探针。

```sh
bundle="$HOME/acp-acceptance/sigit-task41.c0v2TW/v6-unix-acceptance.eODg82BR"
experiment="$bundle/reviewed-gateway.MBahWULL"
source="$experiment/source"
. "$HOME/acp-acceptance/build-env.sh"
python3 -I - "$source" "$SHARED_SLOT_ROOT" "$SHARED_SLOT" "$experiment/shiju-v6" <<'PY'
from pathlib import Path
import sys
source, root, slot, output = sys.argv[1:]
sys.path.insert(0, str(Path(source) / "scripts"))
from cargo_slot import run
command = 'cd "$1" && cargo +stable build --offline --locked -j 1 -p vw-cli --bin shiju && install -m 700 "$CARGO_TARGET_DIR/debug/shiju" "$2"'
sys.exit(run(["sh", "-c", command, "sh", source, output], root=Path(root), number=int(slot)))
PY
sha256sum "$experiment/shiju-v6" > "$experiment/gateway.sha256"
python3 -B "$source/scripts/verify_sigit_linux_unix_mcp.py" formal \
  --gateway-bin "$experiment/shiju-v6" --gateway-sha256 "$(cut -d ' ' -f 1 "$experiment/gateway.sha256")" \
  --candidate "$bundle/sigit-1.7.10-model-source-v6-unix-mcp" \
  --review "$source/docs/dev/acp/mcp-acceptance/linux/sigit-arm64-v6-experiment.json" \
  --isolation "$bundle/native-isolation.json" --mcp "$bundle/native-mcp.json" \
  --output "$experiment/formal-mcp.json"
```

### ARM64 v6 Unix MCP 正式实验通过

使用提交 `3e464a0712` 的隔离网关 `0.7.10`，ELF SHA-256 为 `10c7c7de54bea0e6afa5962c112c198c50e33d7a2a7d4d39a0a76d3e0ba59022`。在原生 ARM64 Linux 5.15.0-204 客体复量网关、受审候选、两份原生回执及 v6 MCP 编译审查表 `5fa0bb8831f1dd0f6c89fb8e588b7c3a342e12fd12a36c24a35eaf0985782c29`。每轮使用独立 HOME、数据库、配置、回环端口和合成模型。

首轮通过冷装、缺件、篡改与链接拒绝、幂等和发现，并到达实际待批。旧探针在全局 `/tmp` 寻找 MCP socket，实际 MCP 监听位于该网关的私有 `TMPDIR`。该观察断言使审批未获回复，超过等待窗口后只向本轮实验网关进程组发出中断。已核对临时目录和进程退出。修正后的探针以原始挂载 inode 分别核对模型和 MCP socket，探针观察异常时拒绝未决审批以便结束请求。定向 Python 28 项通过。[首轮回执](sigit-arm64-v6-formal-probe-failure.json)

修正探针 SHA-256 为 `c3e6b630ac8ff46ef4bf560383249b94a1c93bf3fce884837085df8a87ccdb8a`。同一网关与候选重新冷装和选模后，真实 MCP 回调按原模型调用 ID 完成一次，另一次拒绝后返回失败。待批时撤除审查，该轮无模型续请求，原会话新提示的模型请求为零。三个原审批回复重放均获 HTTP 404，移除选集的新会话只读聊天通过。六条已观测私有 socket、网关进程树和本轮隔离目录均已清理。成功回执 SHA-256 为 `727a8ffe394dd2654dcd48b48243d61e051a918b7bf6ac283805a967bc535532`。[正式实验成功回执](sigit-arm64-v6-formal-mcp.json)

本轮未启动 Cargo 或 QEMU。三份生产审查表留空。当前回执范围为 ARM64 v6 Unix MCP 实验网关，AMD64、Skill 与 v7 使用各自的验收流程。

### Skill 只读视图与文件回调交接

- **供应商路径**。受审 v6 候选固定了空 `SIGIT_MANAGED_SKILL_DIRS`，受管模型工具表只取当前 MCP 投影。固定供应商的 `skills::activate_managed_skill` 先从本轮目录匹配名字，再经 ACP 主机回调读取 `SKILL.md` 并复核发现时的元数据。因此 Skill 需要单独固定的候选入口，以沙箱内快照路径选择本轮目录，按原审批激活并限制附件读取。现有 v6 候选和回执保持原样。[供应商 Skills 补丁](../../../../../patches/acp-model-source/sigit/linux-skills.patch) · [v6 受管工具目录](../../../../../patches/acp-model-source/sigit/linux-unix-mcp.patch)
- **任务 3 · 视图与租约**。`LinuxMounts` 中 siGit 的 `skills` 仍为 `None`，`skill_mounts::sigit::configure` 会拒绝非空 Linux 选集。可复用 `MountedSkills::snapshot` 从活跃会话租约复制选中树，绑定当前租户、会话与选择指纹并继续复验。向候选传递沙箱内相对目录和快照映射。macOS 的宿主链接与目标元组在隔离 Linux 中不可用。[分派与快照](../../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [siGit 选择门控](../../../../../crates/libs/llm-runtime/src/acp/skill_mounts/sigit.rs)
- **任务 4 · 挂载与回调**。`sigit_linux::spawn` 拒绝 Skill，`RestrictedStdioPaths.skills` 可把经验证的快照只读挂载到 `/run/shiju/skills`。当前 `initialize_connection` 对此沙箱上报 `fs.readTextFile=false`，`EventClient::read_text_file` 在进入通用文件处理前返回方法不存在。需要为受审 Skill 模式单独接入仅限当前提示和会话租约的回调，将命名空间路径解析为已持有的快照目录描述符下的有界相对读。验证活动租约、选中条目、批准及撤除，保持写入和终端关闭。通用工作区读授权或直接挂载宿主 Skill 目录都无法满足该边界。[只读挂载槽](../../../../../crates/libs/process-sandbox/src/bubblewrap/isolated_stdio.rs) · [ACP 能力](../../../../../crates/libs/acp-client/src/client/protocol.rs) · [回调拒绝](../../../../../crates/libs/acp-client/src/client/event_client.rs)

Skill 继续阻塞。验收至少要证明选中与原生 Skill 的预期目录、批准后正文与附件可读、未选条目及链接越界拒绝、撤权后零读取、加载/分叉选择和进程清理。ARM64 v6 MCP 与 v7 只读回执各自保留。

### 生产注册与正式验收

Unix MCP 选用独立的 [逐架构审查表](../../../../../patches/acp-model-source/sigit/linux-unix-mcp-reviewed.json)。每个 GNU 目标须登记固定的 v6 源码树摘要、两份独立的隔离审查回执摘要，以及同一修订、版本、目标、固定入口与参数的完整可安装文件清单。候选树内的构建回执只列入完整性清单。v7 继续由原只读审查表维护。

先对固定候选和隔离行为取得逐架构审查证据，再核对投影和宿主均按该次请求的 Unix MCP 运行时发放权限。宿主实际启动投影时调用 `verify_sigit_linux_unix_mcp_launch` 核验有效租约及两份文件树，`sigit_linux_unix_mcp_reviewed` 仅用于目标能力预判。完成独立证据和宿主接线后，才可登记相应目标并走公开安装、重发现、隔离启动及取消撤权回归。空表继续拒绝 Unix MCP。

## 2026-12-04 v6 Skill 快照候选

Skill 源码候选在已固定的 v6 Unix MCP 五补丁树上叠加第六个补丁。候选修订为 `sigit-1.7.10-model-source-v6-skill-snapshot`，树 SHA-256 为 `17de10b9594568b1fc771683ff739b1e9e6974e59b926e97d57259d3b5f8b34d`。供应商只在所选路径下读取有界的 YAML 前置元数据。模型激活 Skill 或读取附件时，正文由宿主通过审批后的 ACP 回调提供。受管模式拒绝通过提示的 `resource_link` 直接读取本地文件。仅接受符合 siGit 命名规则的小写 ASCII kebab-case 目录，且目录名须等于 `SKILL.md` 的 `name`。通用 Skill 快照若使用别名或其它命名，此候选会拒绝。正式接线时应先验证命名和 4 KiB 私有配置上限。[固定清单](../../../../../patches/acp-model-source/sigit/linux-skill-snapshot.json) · [供应商补丁与用例](../../../../../patches/acp-model-source/sigit/linux-skill-snapshot.patch)

用既有固定归档离线重放，Skill 与 Unix MCP 两份树的摘要各自吻合。Skill 树以 Unix MCP 或 v7 校验会拒绝，Unix MCP 树以 Skill 校验也会拒绝。定向 Python 22 项通过，7 个供应商 Rust 文件通过语法解析。Rust 用例、原生构建和真实 ACP Skill 回调仍待验证。本轮未启动 Cargo 或 QEMU。现有 v6 Unix MCP 和 v7 ARM64 回执的适用范围各自独立。

```sh
stage=$(mktemp -d /tmp/shiju-sigit-skill.XXXXXXXX)
stage=$(cd "$stage" && pwd -P)
python3 -B patches/acp-model-source/sigit/prepare_linux.py prepare --v6-skill-snapshot \
  "$stage/skill" --archive target/acp-sigit-inputs/source.tar.gz
python3 -B patches/acp-model-source/sigit/prepare_linux.py check-source --v6-skill-snapshot "$stage/skill"
```

### 任务 4 的 ACP 宿主接线

- **启动与能力**。从已审候选和当前请求的 `ReviewedSkillSnapshot` 取 `selected_sandbox_directories()`，核对其与私有 `sigit.json` 的 `skill_directories` 精确一致。将经复验的 `mount_source()` 接到 `RestrictedStdioPaths.skills`，挂载到 `/run/shiju/skills` 并维持空工作区。运行时准备与选集均用当前 `scoped_session`，现有 `launch_identity` 再追加 `:sigit`，应继续按这一完整身份核对。仅此受审模式在 `initialize.params.clientCapabilities` 发出 `fs.readTextFile=true`、`fs.writeTextFile=false`、`terminal=false`、`_meta["shiju.sigit.skillSnapshot.v1"]=true`。快照绑定到首个有效 ACP 原生会话，加载或分叉到不同原生会话须走对应的新进程及已授权租约。[快照及身份验证](../../../../../crates/libs/llm-runtime/src/acp/skill_mounts/reviewed_snapshot.rs) · [请求会话范围](../../../../../crates/libs/llm-runtime/src/acp/request.rs) · [siGit 启动和配置核验](../../../../../crates/libs/acp-client/src/client/sigit_linux.rs)
- **批准与消费**。`session/request_permission` 的 `toolCall.toolCallId` 必须是原模型调用 ID，最长 256 UTF-8 字节且无控制字符，选项只接受 `allow_once` 和 `reject_once`。根据精确的 `toolCall.title` 和完整 `toolCall.rawInput` 绑定审批路径。`skill` 接受 `{"name":"<selected>"}`，对应所选目录的 `SKILL.md`。`read_file` 接受 `{"path":"/run/shiju/skills/<selected>/..."}`，仅限所选目录下的附件。审批成功后，宿主在同一 ACP 会话和活动提示中只接受一次精确匹配的 `fs/read_text_file`。回调参数是 `sessionId`、绝对 `path`、`_meta.shijuCallId`，无 `line` 或 `limit`。缺 ID、原提示外、错租户、错会话、错路径、重放或者撤权一律拒绝。具体回调分支在现有沙箱通用 FS 拒绝之前分派，且须保留后者。[会话所有权与 FS 分派](../../../../../crates/libs/acp-client/src/client/event_client.rs) · [握手能力](../../../../../crates/libs/acp-client/src/client/protocol.rs)
- **读取与撤权**。在活动提示和租约下原子消费批准，确保并发回调至多一次。`resolve_read` 返回当前快照根描述符和相对路径，宿主须先比较原始路径的规范形式和原审批路径，再逐项以 `O_NOFOLLOW` 从描述符打开。只返回至多 64 KiB 的普通 UTF-8 文件，读前和返回前都复验提示、选集及租约。取消、关闭、撤权和进程退出须同时清空待批及未消费批准。带正负对照的原生与正式回归至少需覆盖所选扫描、正文及附件各一次批准、无选集、错 ID/会话/路径、符号链接、重放、撤权竞态以及进程和快照清理。[快照描述符入口](../../../../../crates/libs/llm-runtime/src/acp/skill_mounts/reviewed_snapshot.rs)

生产审批表仍关闭。当前缺口是共享宿主接线、独立 Skill 制品审查和双架构正式回执。

### Skill 快照注册与验收

[Skill 快照逐架构审查表](../../../../../patches/acp-model-source/sigit/linux-skill-snapshot-reviewed.json) 现为空。每个 GNU 目标须提供 `prepared_tree_sha256`、该 Skill 修订的 `isolation_receipt_sha256` 与 `skill_snapshot_isolation_receipt_sha256`，以及绑定版本、修订、架构、`package/sigit --acp` 和全部文件摘要及执行位的 `runtime`。原生回执与 Skill 回执须各自绑定相同制品。构建回执作为完整性清单成员，已有 v6 Unix MCP 与 v7 只读回执继续用于各自修订。

Skill 宿主启动复验该修订的已审持久文件树、派生文件树和活动租约。当前 Skill 与 Unix MCP 使用各自的启动审批，同一请求中的组合保持拒绝。只审 Skill 的实验网关可走公开安装和发现，再取只读 Skill 正负用例。已有 Unix MCP 审查时默认优先该修订，精确配置的 Skill 安装路径仍按自身合同核验。原生双架构制品和正式网关回执仍待取得。

### Skill 独立构建与回执入口

固定 `60e445ab92` 的供应商树 SHA-256 为 `17de10b9594568b1fc771683ff739b1e9e6974e59b926e97d57259d3b5f8b34d`。`build --v6-skill-snapshot` 在编译前后验整树，复用本机 GNU 1.99.1 和分配的物理槽串行构建。收据包含独立 Skill 修订、逐文件摘要、执行位、GNU ELF 目标和动态库闭包。27 项定向 Python 用例通过，固定源码从缓存归档离线重放吻合，既有 ARM64 v6 Unix MCP 和 v7 制品的构建回执均被 Skill 制品检查拒绝。薄探针已通过语法解析。本轮未运行 Cargo 或 QEMU，待实机验证以下两段。

在每个 GNU 目标取得独占时段后，从仓库根执行。变量 `SIGIT_RUN` 指向独立的私有目录，`source` 使用上节制备的固定源码，`SHARED_SLOT_ROOT` 与 `SHARED_SLOT` 由调度指定。

```sh
revision=sigit-1.7.10-model-source-v6-skill-snapshot
python3 -B patches/acp-model-source/sigit/prepare_linux.py build --v6-skill-snapshot \
  "$SIGIT_RUN/source" "$SIGIT_RUN/$revision" \
  --cargo-slot-root "$SHARED_SLOT_ROOT" --cargo-slot "$SHARED_SLOT"
python3 -I - "$PWD" "$SHARED_SLOT_ROOT" "$SHARED_SLOT" "$SIGIT_RUN/supervisor" <<'PY'
from pathlib import Path
import sys
source, root, slot, output = sys.argv[1:]
sys.path.insert(0, str(Path(source) / "scripts"))
from cargo_slot import run
command = 'cd "$1" && cargo build --locked -j 1 -p acp-host-io --example sigit_linux_candidate && install -m 700 "$CARGO_TARGET_DIR/debug/examples/sigit_linux_candidate" "$2"'
sys.exit(run(["sh", "-c", command, "sh", source, output], root=Path(root), number=int(slot)))
PY
```

构建和复制结束后先确认物理槽锁和编译进程退出，再运行原生验收。

```sh
python3 -B scripts/verify_sigit_linux_skill_snapshot.py inspect \
  --candidate "$SIGIT_RUN/$revision" --output "$SIGIT_RUN/inspect.json"
python3 -B scripts/verify_sigit_linux_skill_snapshot.py native \
  --candidate "$SIGIT_RUN/$revision" --supervisor "$SIGIT_RUN/supervisor" \
  --isolation "$SIGIT_RUN/native-isolation.json" --skill "$SIGIT_RUN/native-skill.json"
```

原生阶段运行真实供应商进程、Bubblewrap、私有模型 Unix socket 和 ACP 文件回调。合成宿主只向与原 ID、原路径匹配的单次批准返回文件。回执核对所选元数据、正文与附件、未选条目、拒绝、错误 ID 与路径、撤权、不接受 MCP 声明、空选集以及进程和 socket 清理。该阶段的审批核销由合成宿主提供。

独立审查者核对制品、两个原生回执及逐架构清单后，提交包含 `experimental_only=true` 和 `reviewed_runtime` 的审批文件。先用 `prepare` 只在隔离 Git 归档写入一个目标的 Skill 审批，再用分配的槽编译该实验网关的 `-p vw-cli --bin shiju`。生产表均为空。

```sh
python3 -B scripts/verify_sigit_linux_skill_snapshot.py prepare "$SIGIT_GATEWAY_SOURCE" \
  --approval "$SIGIT_RUN/experiment.json" \
  --isolation "$SIGIT_RUN/native-isolation.json" --skill "$SIGIT_RUN/native-skill.json"
python3 -I - "$SIGIT_GATEWAY_SOURCE" "$SHARED_SLOT_ROOT" "$SHARED_SLOT" "$SIGIT_RUN/shiju-skill" <<'PY'
from pathlib import Path
import sys
source, root, slot, output = sys.argv[1:]
sys.path.insert(0, str(Path(source) / "scripts"))
from cargo_slot import run
command = 'cd "$1" && cargo build --locked -j 1 -p vw-cli --bin shiju && install -m 700 "$CARGO_TARGET_DIR/debug/shiju" "$2"'
sys.exit(run(["sh", "-c", command, "sh", source, output], root=Path(root), number=int(slot)))
PY
SIGIT_GATEWAY_SHA256=$(sha256sum "$SIGIT_RUN/shiju-skill" | cut -d ' ' -f 1)
python3 -B scripts/verify_sigit_linux_skill_snapshot.py formal \
  --gateway-bin "$SIGIT_RUN/shiju-skill" --gateway-sha256 "$SIGIT_GATEWAY_SHA256" \
  --candidate "$SIGIT_RUN/$revision" --approval "$SIGIT_RUN/experiment.json" \
  --isolation "$SIGIT_RUN/native-isolation.json" --skill "$SIGIT_RUN/native-skill.json" \
  --output "$SIGIT_RUN/formal-skill.json"
```

正式阶段核对冷安装、篡改与链接拒绝、幂等、选模、活动私有挂载和真实宿主审批。仅在正文及附件分别批准后，模型可收到对应的合成正文标记。未选与拒绝的请求没有返回标记，批准回复不可重放。持久撤权在批准待处理时提交，随后同会话须在无挂载状态完成对话，停机后核对实际进程、Unix socket 和快照目录。共享宿主的错误回调及混挂继续由针对 `sigit_skill_callback_requires_original_approval_for_one_read` 和 `sigit_linux_skill_config_cannot_borrow_a_separate_mcp_review` 的 Rust 用例检验，待后续槽位执行。[验收入口](../../../../../scripts/verify_sigit_linux_skill_snapshot.py)

### 2026-12-04 ARM64 v6 Skill 原生候选通过

按 `2a9e131ba2` 制备独立 Skill 源码，核对源码树和 `Cargo.lock` 中的 691 个缓存归档。ARM64 物理槽 1 使用 Rust 1.99.1、离线和 `-j1` 构建供应商引擎，799.25 秒退出 0。薄探针首次在非登录 shell 未找到 Cargo，退出 127。修正该次 shell 的 PATH 后，复用槽 1 和 Rust 1.100.1 离线编译薄探针，9.99 秒退出 0。15:52:28 完成复制并释放物理槽，15:52:40 独立复核锁已移除且 Cargo、rustc 和链接进程为零。[构建及退出码](sigit-arm64-v6-skill-build.json)

引擎为 57,346,200 字节 GNU AArch64 ELF，SHA-256 为 `e3f0d57236af12db18e8104a0977209c2dc5488c9935a40a9d1c72f074cf8bb6`。动态闭包包含加载器 `/lib/ld-linux-aarch64.so.1`、`libc.so.6`、`libgcc_s.so.1` 和 `libm.so.6`，无 RPATH 或 RUNPATH。开发机从候选归档重算八文件摘要、模式、大小和 ELF 架构。归档 `target/acp-sigit-inputs/arm64-v6-skill-snapshot-2a9e131ba2.tar` 的主客体 SHA-256 均为 `ba1dc5153dbafb952d3a7ed4a61a611aca1ccf2732b10c4883e75ed947f12980`。[原生隔离与文件图](sigit-arm64-v6-skill-native-isolation.json)

原生 ARM64 内核和真实 Bubblewrap 下的两个独立实验都退出 0，两类回执逐字节一致。每轮核对所选 Skill 的目录和只读挂载，实际 ACP 进程经合成宿主按原调用 ID 与精确路径各批准一次正文和附件读取。未选 Skill 和附件均被拒绝，拒批、错 ID、错路径和撤权均未执行文件读取。组合 MCP 声明被拒绝，空选集没有工具。探针核对进程、私有模型 Unix socket 及快照夹具目录已清理。[原生 Skill 回调回执](sigit-arm64-v6-skill-native-skill.json)

下一步按该架构独立审查完整制品、文件图和原生双回执，再用隔离网关实测正式宿主的权限核销与撤权。三份生产审查表仍为空。AMD64 QEMU、本轮正式 Skill 网关和真实账号未运行。已通过的 v6 MCP ARM64 实验及 v7 回执各自保留。

### ARM64 v6 Skill 正式实验输入

任务 2 独立复量后，仅按 ARM64 Skill 修订生成实验审批。审批文件 SHA-256 为 `a16fc75a7f87813fd16ac39131fddab6cd6a7b5c3982f7aaded014707aa8075b`，绑定树 `17de10b9594568b1fc771683ff739b1e9e6974e59b926e97d57259d3b5f8b34d`、隔离回执 `b6a744f9c43d6fa796da0f1c812756d8115f84bff1a8e17cfc2596d52d69b38e`、Skill 回调回执 `bd015895cd6f428cc2070611816b52829d6bcf75b501166d6045b46b76476528` 及八文件。用真实 v7 和 v6 MCP 隔离回执替换 Skill 隔离回执均被拒绝。[实验审批](sigit-arm64-v6-skill-experiment.json)

便携归档 `target/acp-sigit-inputs/arm64-v6-skill-experiment-overlay.tar` 的 SHA-256 为 `3798e27728381fd1d62cdc2fc55df6e53638b19545e8831a1a16e2f29c2f1d4e`，仅含 `patches/acp-model-source/sigit/linux-skill-snapshot-reviewed.json`，文件 SHA-256 为 `74110d726101d3ef3e89639cc58747c806716dded108bb2e59592a60ae37cffa`。可叠加到含 Harn 和 VT Code 实验审查的隔离源码树。叠加前须复验两份相邻 siGit 表为空且 Skill 源码与补丁固定，叠加后复验只有 `aarch64-unknown-linux-gnu` 的 Skill 条目。保持 siGit v6 Unix MCP 与 v7 同架构审批空置，以便默认安装准确选到 Skill 制品。仓库三份生产表均为空。

ARM64 客体已备正式实验输入，`formal-inputs/skill-only-overlay.tar`、`experiment.json` 和通过正式验收的探针 `probe-v7.py` 均在以下目录。探针 SHA-256 为 `4a41b9b140f5651306ddf72b096f498113c18f1e87d9248ecc0a28d83125d417`，从该目录的固定源码加载辅助脚本。`SIGIT_GATEWAY_BIN` 和 `SIGIT_GATEWAY_SHA256` 取隔离实验网关及其实测摘要。

```sh
bundle="$HOME/acp-acceptance/sigit-task41.c0v2TW/v6-unix-acceptance.eODg82BR"
run="$bundle/skill-arm64.UeoU4b5F"
output=$(mktemp -d "$run/formal.XXXXXXXX")
PYTHONPATH="$run/shiju/scripts" python3 -B "$run/formal-inputs/probe-v7.py" formal \
  --gateway-bin "$SIGIT_GATEWAY_BIN" --gateway-sha256 "$SIGIT_GATEWAY_SHA256" \
  --candidate "$bundle/sigit-1.7.10-model-source-v6-skill-snapshot" \
  --approval "$run/formal-inputs/experiment.json" \
  --isolation "$run/native-isolation-1.json" --skill "$run/native-skill-1.json" \
  --output "$output/formal-skill.json" > "$output/formal.log" 2>&1
status=$?
printf '%s\n' "$status" > "$output/exit"
test "$status" -eq 0
```

正式流量验收要求正文和附件各自匹配原 ACP 模型调用 ID、审批参数和一次性结果。用 ACP 调用 ID 代替 HTTP 审批 ID、从另一工作区会话回复、持久化批准及重放均应拒绝，原批准应保持可用直到消费。链接对照建立另一草稿，短暂替换合成附件为链接，核对源选择拒绝且模型与审批均未收到请求，再恢复原文件。撤权在待审批时提交，并核对后续同会话无挂载及清理。直接传给 `fs/read_text_file` 的错调用 ID、错 ACP 会话和链接路径属于宿主回调测试 `sigit_skill_callback_requires_original_approval_for_one_read`，该用例需在分配的槽内另行运行。定向 Python 31 项通过，正式网关与 Rust 用例待跑，本轮未启动 Cargo 或 QEMU。

### 2026-12-04 ARM64 v6 Skill 正式实验通过

在 ARM64 复量隔离网关 `206f3f2a12`、Skill 审查、候选引擎和两份原生回执。网关 `0.7.10` 的 SHA-256 为 `0db852c5cbfd71decf76be3fb5e5508a9220df46bda3461c29fe5ee65dcf515f`。其 siGit 审查恰含一个 ARM64 Skill 条目，v6 MCP 和 v7 表为空。每轮使用独立 HOME、配置、回环端口和日志。[七轮退出码、探针摘要和首错](sigit-arm64-v6-skill-formal-observations.json)

冷安装、缺件/篡改/链接拒绝、幂等发现和选模均通过。已选正文和附件各批准一次，真实宿主返回相应内容，模型回传与终态各自匹配原 ACP 调用 ID。错审批 ID 和跨工作区回复各拒绝两次，持久批准拒绝两次，四次已消费或已撤除回复的重放均获 HTTP 404。未选正文和附件均拒绝，所选附件的拒批未返回文件内容，链接来源在零模型、零待批的条件下被拒绝。[正式实验成功回执](sigit-arm64-v6-skill-formal.json)

探针首轮误把桌面审批显示 ID 当作 ACP 调用 ID。撤权对照还需区分 `chat.done` 结束帧、`chat.step_finish=cancelled` 和历史重放。诊断轮发现两条内容只出现在此前已批准 ID 的历史 `chat.tool/start`。最后一轮用从未批准过的独立附件，在待审批时撤权。原调用终态为失败，步骤取消，无该附件内容、无模型续请求，同会话下一轮无挂载继续。七条 socket、六个请求快照和网关进程树均已清理，另查客体实验临时根和所属进程为零。

成功回执 SHA-256 为 `b4653a20067e48bed53eb70799740c71bf542d32099e17f66a50b87154450edf`。本机归档 `target/acp-sigit-inputs/arm64-v6-skill-formal-206f3f2a12.tar` 保存全部原始回执与日志。定向 Python 32 项通过。直接 ACP 错回调 ID、跨 ACP 会话与链接读取仍待宿主 Rust 测试。本轮无 Cargo 或 QEMU，三份生产表为空。v6 MCP、v7 和 AMD64 继续独立验收。

### AMD64 三修订构建与验收排队

宿主已从同一固定归档离线制备 v7、v6 Unix MCP 和 v6 Skill，三树的 `Cargo.lock` SHA-256 均为 `f1eb9ba4c4ed3bf26ef7004318ea74ab79de8bb61b263ea409315903822d70a0`。三树分别复验通过，六个交叉配方均被拒绝。可传输的已制备输入为 `target/acp-sigit-inputs/amd64-sigit-fixed-inputs.tar`，SHA-256 为 `aa409d5aeb3fedf6404ac8b1d02805e7b1f36092b74bff17f6a3d0e8ad8b1a02`，含三棵独立源码及未编译收据。35 项 Python 测试通过。本轮仅在宿主操作，未登入或启动客体，未执行 Cargo。当前未核验 AMD64 私有依赖缓存齐备，未发现任一 AMD64 siGit ELF 或正式回执。

| 制品 | 固定源码树 | AMD64 独立验收 |
| --- | --- | --- |
| v7 只读 | `5952d70bd3321dfcb6ca7fbcb613b6d42a23ac455020ec124a7135802c24ea9e` | 原生只读回执、AMD64 v7 审查、只启 v7 的实验网关 |
| v6 Unix MCP | `dcc7819501132bb40b9b0159b5b06438967ed5b638c4f1be3ae2e23206b0ee8c` | 原生隔离与双 Unix MCP 回执、AMD64 MCP 审查、只启 Unix MCP 的实验网关 |
| v6 Skill | `17de10b9594568b1fc771683ff739b1e9e6974e59b926e97d57259d3b5f8b34d` | 原生隔离与只读快照回执、AMD64 Skill 审查、只启 Skill 的实验网关 |

**构建窗口。** 排到独占时段后，使用曾验真的 Jammy VZ/Rosetta 构建容器 `shiju-aionrs-amd64-build-9ff`、非 root UID 10001 和固定 Rust 1.99.1。用调度当次回读的同一物理锁根和槽 1。历史合批根为 `/work/fixed/5e23f61fe10686bf096ab77f26e8947ee114891f/shiju`，早期 `/work/target` 是不同路径。启动前复核空锁、编译进程、宿主压力、可用空间以及目标编译器 SHA、GNU ABI 和工具。VT Code 仍使用当前 AMD64 重型时段。[既有工具链复量](aionrs-amd64-preflight.json)

三次构建可安全共用同一私有、无 Cargo 配置的 `cargo-home` 和物理 target 槽。可用时采用该任务已复量的缓存。缺依赖时，在分配的构建容器从固定锁文件只预取一次 AMD64 依赖，再顺序以 `--offline --locked -j 1` 构建三份。为提高 Cargo 指纹命中率，每轮用同一个规范的临时编译路径和单份私有缓存，从独立制备树复制时刷新源文件时间。每次检查该轮源码摘要，成功后保留单独的制品、源码和日志再进入下一轮。实际依赖编译命中率仍待 AMD64 构建量测。

```sh
# 在已分配的 AMD64 构建容器，SIGIT_RUN 是仓库外已建的规范 0700 目录。
# SIGIT_SOURCE 是包含本节配方的隔离 ShiJu 源码根。
set -eu
umask 077
tar -xf "$SIGIT_INPUTS" -C "$SIGIT_RUN"
cd "$SIGIT_RUN"
recipe="$SIGIT_SOURCE/patches/acp-model-source/sigit/prepare_linux.py"
tool="$HOME/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu/bin"
cache="$SIGIT_RUN/.sigit-build-deps/cargo-home"
# 仅当尚未备齐本任务私有缓存时，在构建窗口预取一次。
install -d -m 700 "$SIGIT_RUN/.sigit-build-deps" "$cache" "$cache/registry/src" "$SIGIT_RUN/fetch-home"
env -i PATH=/usr/bin:/bin HOME="$SIGIT_RUN/fetch-home" CARGO_HOME="$cache" RUSTC="$tool/rustc" \
  "$tool/cargo" fetch --locked --target x86_64-unknown-linux-gnu \
  --manifest-path "$SIGIT_RUN/readonly/source/Cargo.toml"
for recipe_name in readonly unix-mcp skill; do
  case "$recipe_name" in
    readonly) revision=sigit-1.7.10-linux-readonly-v7; set -- ;;
    unix-mcp) revision=sigit-1.7.10-model-source-v6-unix-mcp; set -- --v6-unix-mcp ;;
    skill) revision=sigit-1.7.10-model-source-v6-skill-snapshot; set -- --v6-skill-snapshot ;;
  esac
  active="$SIGIT_RUN/build-input"
  test ! -e "$active" && test ! -L "$active"
  cp -R --preserve=mode "$SIGIT_RUN/$recipe_name" "$active"
  find "$active/source" -type f -exec touch {} +
  python3 -B "$recipe" build "$@" "$active" "$SIGIT_RUN/$revision" \
    --cargo-slot-root "$SHARED_SLOT_ROOT" --cargo-slot 1 --reuse-cargo-home "$cache"
  python3 -B "$recipe" check-source "$@" "$active"
  mv "$active" "$SIGIT_RUN/built-$recipe_name"
done
```

同一个物理窗口只再编译一次 `-p acp-host-io --example sigit_linux_candidate`。`SIGIT_WS_TOOLBIN` 和 `SIGIT_WS_CARGO_HOME` 指向已经复核的工作区工具和离线缓存，历史路径为 `/work/toolchain/bin` 和 `/work/cargo-offline`。供应商 Rust 1.99.1 与这套工作区缓存独立。

```sh
PATH="$SIGIT_WS_TOOLBIN:/usr/bin:/bin" CARGO_HOME="$SIGIT_WS_CARGO_HOME" \
  python3 -I - "$SIGIT_SOURCE" "$SHARED_SLOT_ROOT" "$SIGIT_RUN/supervisor" <<'PY'
from pathlib import Path
import sys
source, root, output = sys.argv[1:]
sys.path.insert(0, str(Path(source) / "scripts"))
from cargo_slot import run
command = ('cd "$1" && cargo build --offline --locked -j 1 -p acp-host-io '
           '--example sigit_linux_candidate && '
           'install -m 700 "$CARGO_TARGET_DIR/debug/examples/sigit_linux_candidate" "$2"')
sys.exit(run(["sh", "-c", command, "sh", source, output], root=Path(root), number=1))
PY
```

复制后先确认槽锁和编译进程退出。Rosetta 构建只证明 x86_64 GNU ELF 和闭包，所有实际隔离和网关测试均在同一 AMD64 QEMU 客体的独立 x86_64 内核执行。

**两个 QEMU 窗口。** 第一个窗口连续运行以下三项原生入口。三次均核对候选、同架构薄探针和 GNU ELF 闭包，并在实际 Bubblewrap 下验证权限、进程及 socket 清理。v6 MCP 和 Skill 另回读实际命名空间及映射文件。每个脚本保留自己的输出目录与退出码，结束后释放 QEMU 供独立审查和实验网关编译。

```sh
python3 -B "$SIGIT_SOURCE/scripts/verify_sigit_linux_readonly_candidate.py" \
  --candidate "$SIGIT_QEMU/sigit-1.7.10-linux-readonly-v7" --supervisor "$SIGIT_QEMU/supervisor" \
  --output "$SIGIT_QEMU/v7-native.json"
python3 -B "$SIGIT_SOURCE/scripts/verify_sigit_linux_unix_mcp.py" native \
  --candidate "$SIGIT_QEMU/sigit-1.7.10-model-source-v6-unix-mcp" --supervisor "$SIGIT_QEMU/supervisor" \
  --isolation "$SIGIT_QEMU/mcp-isolation.json" --mcp "$SIGIT_QEMU/mcp-native.json"
python3 -B "$SIGIT_SOURCE/scripts/verify_sigit_linux_skill_snapshot.py" native \
  --candidate "$SIGIT_QEMU/sigit-1.7.10-model-source-v6-skill-snapshot" --supervisor "$SIGIT_QEMU/supervisor" \
  --isolation "$SIGIT_QEMU/skill-isolation.json" --skill "$SIGIT_QEMU/skill-native.json"
```

三份审查各绑定 AMD64 原生文件图和本修订回执。各自使用 `prepare` 写入独立的隔离 Git 归档，另两份 siGit 同架构条目留空。用同一个构建槽依次仅编译 `-p vw-cli --bin shiju`，逐份复制并记录网关摘要。默认安装优先 Unix MCP，其次 Skill，再到 v7。同架构的多个 siGit 审查会改变默认冷安装选择。三个网关安排在第二个 QEMU 窗口，以各自独立 HOME、配置、回环端口和日志串行运行。v7 入口是 `verify_sigit_linux_reviewed_gateway.py run --review <amd64-experiment.json> --isolation <v7-native.json>`。v6 Unix MCP 与 Skill 继续使用各自的 `formal` 入口及双回执参数。全部正式入口都必须提供对应实验网关实测 SHA 和独立输出。

```sh
cd "$SIGIT_QEMU"
python3 -B "$SIGIT_SOURCE/scripts/verify_sigit_linux_reviewed_gateway.py" run \
  --gateway-bin "$SIGIT_V7_GATEWAY" --gateway-sha256 "$SIGIT_V7_SHA256" \
  --candidate "$PWD/sigit-1.7.10-linux-readonly-v7" \
  --review v7-experiment.json --isolation v7-native.json --output v7-formal.json
python3 -B "$SIGIT_SOURCE/scripts/verify_sigit_linux_unix_mcp.py" formal \
  --gateway-bin "$SIGIT_MCP_GATEWAY" --gateway-sha256 "$SIGIT_MCP_SHA256" \
  --candidate "$PWD/sigit-1.7.10-model-source-v6-unix-mcp" \
  --review mcp-experiment.json --isolation mcp-isolation.json --mcp mcp-native.json --output mcp-formal.json
python3 -B "$SIGIT_SOURCE/scripts/verify_sigit_linux_skill_snapshot.py" formal \
  --gateway-bin "$SIGIT_SKILL_GATEWAY" --gateway-sha256 "$SIGIT_SKILL_SHA256" \
  --candidate "$PWD/sigit-1.7.10-model-source-v6-skill-snapshot" \
  --approval skill-experiment.json --isolation skill-isolation.json --skill skill-native.json --output skill-formal.json
```

**v7 正向缺口。** 现有 ARM64 v7 只到独立复核的八文件、两轮原生候选和正式负向。ARM64 审查输入已准备，可复用原 ELF，仍缺仅启 v7 的实验网关实测。AMD64 还缺构建和原生证据。现有正式正向探针可查冷装/拒绝/幂等发现、选模、两轮和写调用抑制、重启恢复、连接撤权零请求和清理，但正式取消后续轮、错模型与旁路会话仍无对应探针或通过证据。ARM64 v6 MCP 与 Skill 的正式正向回执各自有效，三份生产表保持空。
