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
