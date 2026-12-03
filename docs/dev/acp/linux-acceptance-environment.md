# ACP Linux 双架构验收环境

Ubuntu 22.04 GNU 为仓库 CI 基线。验收进程使用普通用户，网关和模型、MCP 夹具绑定回环地址。每个架构、每个 key 单独存放 JSON，记录源码提交及输入二进制摘要。

| 路径 | 报告参数 | 可验收范围 |
| --- | --- | --- |
| 原生 Ubuntu x86_64 或 aarch64 主机 | `native_host` | 对应架构的制品、网关、工具和内核隔离 |
| Docker Desktop 的原生 ARM64 Linux | `native_container` | aarch64 制品和网关闭环，内核功能以实际容器限制为准 |
| ARM64 Docker 上的 linux/amd64 | `userspace_emulation` | 初筛 x86_64 ELF、动态链接及用户态路径 |
| ARM64 Docker 内的 QEMU x86_64 Ubuntu | `system_emulation` | x86_64 客户机内核，可检查 BPF、Bubblewrap 和会话进程边界 |

在 QEMU 客户机中仍需实际验证所需内核功能。若 Docker 默认策略或 QEMU 客户机内核缺少能力，记录受阻。内核隔离和发行结论按实际执行环境归档。

## Jammy 网关的受限进程依赖

ACP 的受限启动同时要求禁用嵌套用户命名空间、按文件描述符绑定挂载和安装 seccomp。Jammy ARM64 的系统 Bubblewrap 自报 `0.6.1`，实际保留了发行版回移的 FD 挂载参数，但运行下列命令仍以退出码 1 结束，回报 `bwrap: Unknown option --disable-userns`。

```sh
/usr/bin/bwrap --unshare-user --disable-userns -- /usr/bin/true
```

现有入口过滤器的仅线程模式限制 fork 和 clone；其他策略允许正常创建子进程。要用 seccomp 单独替代命名空间约束，需要覆盖两类策略的 clone、clone3、unshare 和 setns。网关继续使用 Bubblewrap 在受限入口执行前关闭嵌套用户命名空间的原有配置。

新网关优先发现 `/opt/shiju/libexec/bubblewrap-0.13.1/bwrap` 的固定 0.13.1，再检查系统 `/usr/bin/bwrap`。系统版本须为 0.13.1 或更新的稳定版，且提供所需参数。可执行文件及其上级目录须由 root 控制，可执行文件须无 setuid、setgid 和文件 capabilities。桌面与 CLI 的受限 ACP 会话由网关执行该检查，失败时启动错误会列出检查路径和版本要求。

运维可在对应架构的 Jammy 构建机准备固定依赖。构建脚本从官方 v0.13.1 Release 获取源码，校验发布资产 SHA-256 `0e85c8702248b8dd64144f594147553650cdd0e4c951690345faace79c217c4d` 后才解包。也可提供同一份已下载归档。构建保留 SELinux 支持，产物由网关管理员安装到独立目录。[Bubblewrap v0.13.1 发布资产](https://github.com/containers/bubblewrap/releases/tag/v0.13.1)

```sh
sudo apt-get install --no-install-recommends gcc libc6-dev meson ninja-build pkg-config libcap-dev libselinux1-dev
work=$(mktemp -d)
sh scripts/acp-linux/prepare_bubblewrap.sh "$work/bwrap"
sh scripts/acp-linux/probe_bubblewrap.sh "$work/bwrap"
dest=/opt/shiju/libexec/bubblewrap-0.13.1
sudo install -d -o root -g root -m 0755 "$dest"
sudo install -o root -g root -m 0755 "$work/bwrap" "$dest/bwrap"
sh scripts/acp-linux/probe_bubblewrap.sh "$dest/bwrap"
```

探针在普通用户下验证只读及可写 FD 挂载，并要求在隔离入口内的 `clone(CLONE_NEWUSER)` 和 `unshare(CLONE_NEWUSER)` 均被拒绝。ACP 会话回归使用同一已安装工具。保留系统软件包，安装步骤只发布版本专用路径中的普通可执行文件。

2026-12-03 在两个专用 Ubuntu 22.04.5 客户机完成取证。内核均为 `5.15.0-203-generic`，GNU libc 均为 2.35。两台客户机的系统 0.6.1 均对 `--disable-userns` 返回退出码 1。用上述同一源码归档串行构建后，以普通用户运行探针，并从版本专用安装路径复跑。

| 客户机 | 已安装二进制 SHA-256 | 探针 |
| --- | --- | --- |
| ARM64 原生虚拟化 | `4f6f8c604e6640bebb98e49aa823b3dbb272bce3d8e54a1beb66818b8bab5c61` | 只读和可写 FD 挂载通过，嵌套 clone 与 unshare 均被拒绝 |
| AMD64 QEMU 系统模拟 | `b4a951a519c1d32e9a47400755366eac8c206118e1fc6897f63041e043f6dca3` | 只读和可写 FD 挂载通过，嵌套 clone 与 unshare 均被拒绝 |

ARM64 的错误源码摘要对照在解包前退出，未产出工具。旧网关诊断另在临时私有挂载命名空间中只读绑定 0.13.1，降为原普通用户后通过同一探针。包装退出后，外层仍报告系统 0.6.1。两机用独立 Rust 小程序调用发现模块，均选中版本专用路径；AMD64 额外确认系统 0.6.1 返回明确版本错误。Rust 工作区编译与完整网关会话留待网关回归。

## 镜像准备

下列命令只构建本地镜像。运行镜像安装无界面验收依赖，用于运行已构建制品。另行编译时按 [CI 清单](../../../.github/workflows/test.yml) 安装对应构建依赖。Node 用于需要 npm 的驱动。跨架构容器由当前 Docker builder 的平台列表决定。

```sh
docker buildx ls
for arch in arm64 amd64; do
  docker buildx build --load --platform "linux/$arch" --target acceptance \
    -t "shiju-acp-linux-env:ubuntu22-$arch" \
    -f scripts/acp-linux/Dockerfile scripts/acp-linux
done
docker buildx build --load --target qemu-host -t shiju-acp-linux-env:qemu-host \
  -f scripts/acp-linux/Dockerfile scripts/acp-linux
```

准备只包含受审输入的目录。源码通过 `git archive <提交>` 导出到绝对路径 `source_dir`。将同一源码构建出的 `shiju`、`acp`、`aionrs-acp` 及该驱动的公开候选制品放在 `input_dir`。源码和制品分开挂载，仓库外凭据目录保持在容器外。Rust 构建留到回归，在目标 GNU 环境使用仓库槽位入口。

## 容器回归

以下命令留到统一回归。用容器名和退出清理限定进程与临时文件的归属。默认关闭容器外部网络，回环模型和 MCP 仍可通信。若该 key 必须验证正式在线安装，在独立容器中使用默认网络访问已审公开制品源，并保留单独的安装证据。需要登录或不能离线验证的能力记录受阻。

```sh
# 在子 shell 中运行。预先设置 key、source_dir、input_dir 和 evidence_dir。
# amd64 用户态初筛改为 arch=amd64、kind=userspace_emulation。
(
  arch=arm64
  kind=native_container
  container="shiju-acp-$arch-$key-$$"
  trap 'docker rm -f "$container" >/dev/null 2>&1 || true' EXIT
  mkdir -p "$evidence_dir/$kind/$arch"
  docker run --name "$container" --init --platform "linux/$arch" \
    --network none --cap-drop ALL --security-opt no-new-privileges \
    --mount "type=bind,src=$source_dir,dst=/workspace,readonly" \
    --mount "type=bind,src=$input_dir,dst=/inputs,readonly" \
    "shiju-acp-linux-env:ubuntu22-$arch" \
    python3 -B scripts/verify_acp_linux_backend.py --agent "$key" \
    --gateway-bin /inputs/shiju --acp-bin /inputs/acp --aionrs-bin /inputs/aionrs-acp \
    --environment-kind "$kind" --require-candidate-evidence --timeout 600 \
    --output "/evidence/$key.json"
  status=$?
  docker cp "$container:/evidence/$key.json" "$evidence_dir/$kind/$arch/$key.json" || exit 1
  exit "$status"
)
```

## 完整 x86_64 Ubuntu 客户机

在主机下载并校验 Ubuntu 发布的 AMD64 QCOW2。当前发布路径会滚动，重跑时保留原文件和实际校验值。下面的 SHA-256 对应本次准备时读取的发布清单。若公开路径已切换，重新核对官方清单后更新本地输入。[Ubuntu 发布目录与校验清单](https://cloud-images.ubuntu.com/releases/jammy/release/)

```sh
vm_dir=$(mktemp -d)
base=https://cloud-images.ubuntu.com/releases/jammy/release
image=ubuntu-22.04-server-cloudimg-amd64.img
digest=77d19e53656f87c95f1f6c6be59c789083b3f77fa08f9d88011ee04085c61f87
curl --fail --location "$base/$image" -o "$vm_dir/$image"
(cd "$vm_dir" && printf '%s  %s\n' "$digest" "$image" | shasum -a 256 -c -)
```

统一回归时，用仅为该客户机生成的 SSH 密钥和 QCOW2 overlay。QEMU 在容器内做完整系统模拟，客户机使用自己的 x86_64 内核。SSH 转发仅在 QEMU 容器的回环地址监听。

```sh
ssh-keygen -q -t ed25519 -N '' -f "$vm_dir/guest-key"
printf 'instance-id: shiju-acp-jammy-amd64\nlocal-hostname: shiju-acp-jammy\n' > "$vm_dir/meta-data"
printf '#cloud-config\nssh_pwauth: false\nssh_authorized_keys:\n  - %s\n' \
  "$(cat "$vm_dir/guest-key.pub")" > "$vm_dir/user-data"
vm="shiju-acp-qemu-$$"
docker run -d --init --name "$vm" --network bridge --cap-drop ALL \
  --security-opt no-new-privileges --user "$(id -u):$(id -g)" \
  --mount "type=bind,src=$vm_dir,dst=/vm" shiju-acp-linux-env:qemu-host sh -ec '
    qemu-img create -f qcow2 -F qcow2 -b /vm/ubuntu-22.04-server-cloudimg-amd64.img /vm/run.qcow2 32G
    cloud-localds /vm/seed.img /vm/user-data /vm/meta-data
    exec qemu-system-x86_64 -machine q35,accel=tcg -cpu max -smp 2 -m 4096 \
      -bios /usr/share/OVMF/OVMF_CODE.fd -nographic \
      -drive file=/vm/run.qcow2,format=qcow2,if=virtio \
      -drive file=/vm/seed.img,format=raw,if=virtio \
      -nic user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:2222-:22
  '
docker exec -it "$vm" ssh -p 2222 -i /vm/guest-key \
  -o UserKnownHostsFile=/vm/known_hosts -o StrictHostKeyChecking=accept-new ubuntu@127.0.0.1
# 结束后只移除本次 VM 容器。客户机写入位于独立 overlay。
docker rm -f "$vm"
```

仅复制已审源码和候选制品到客户机，可用 `docker exec -i` 将归档转入容器内的 `ssh`。客户机中以普通用户运行验收，传入 `--environment-kind system_emulation`。记录 `uname -m`、`uname -r`、`getconf GNU_LIBC_VERSION`，并单列所需 BPF 和 Bubblewrap 的实际结果。安装客户机依赖时只访问 Ubuntu 公共仓库。离线验收可重启已准备的 overlay，将 QEMU 网络加上 `restrict=on` 后运行。已准备的 overlay 需要继续使用时，跳过创建 overlay 和 seed 的两条命令。

## 候选驱动的取证接口

- `context.discover_candidate(entry, executable, arguments=(), install=False)` 调用正式网关发现和已装接口。需要走网关安装时传 `install=True`。脚本入口和实际 GNU ELF 可以是不同文件，分别验证并导出摘要。传入供应商自己的原生可执行文件。
- 在真实网关会话仍运行时调用 `context.observe_candidate()`。它核对实际进程所属的私有网关 OS 会话及可执行文件身份。驱动仍需通过相应的网关调用记录 launch 阶段。
- 回环模型转发前记录 `len(fixture.snapshot()["requests"])`，转发后调用 `context.observe_loopback_model(phase, fixture, after=..., model=...)`。按阶段记录新请求数。
- `context.loopback_mcp(fixture, transport=..., prompt_marker=..., tool_name=...)` 提供只读随机附件和计数夹具。将返回的配置经正式挂载路由应用，向模型发送包含唯一 marker 的请求，待工具调用和续轮完成后退出上下文。它同时检查 MCP 执行计数及该轮原始 call ID 的关联。当前复用 STDIO 和 SSE 夹具。
- `--require-candidate-evidence` 要求通过的安装、启动、回环模型、挂载阶段具有对应记录。已有驱动可继续输出原有阶段报告。退出码 124 表示公共期限已到，报告记录处理阶段，临时状态由退出流程回收。
