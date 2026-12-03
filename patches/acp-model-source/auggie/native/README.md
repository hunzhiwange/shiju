# Auggie Linux Node exec lock

固定 Node-API 8 扩展，只支持 Linux GNU x86_64 与 aarch64。官方头文件来自 Node v24.22.3，URL 和 SHA-256 见 `headers.json`。导出 ABI 为 `require('/app/package/native/exec-lock.node').lock(): number`，只有同步安装策略完全成功才返回数字 `0`；调用方须检查严格相等，并在读取模型配置、发现 MCP、动态导入供应商前调用。

策略与 `process_sandbox::bubblewrap::lock_restricted_stdio_exec` 一致：先要求继承 `PR_GET_NO_NEW_PRIVS == 1` 及 `PR_GET_SECCOMP == FILTER`，不自行创建宽松的第一阶段；再校验 syscall audit ABI，用 `SECCOMP_FILTER_FLAG_TSYNC` 给整个现有 Node 线程组追加 `execve`/`execveat -> EPERM`。x86 x32 或其他 ABI 直接 kill。TSYNC 负 errno、正 TID、缺内核支持及 Node-API 错误均同步抛错，不返回成功或降级。

模块没有 DT_NEEDED、ELF initializer、可执行栈或 RWX 段，只导入 5 个稳定 Node-API 函数。原始 syscall 封装不依赖宿主 libc；加载和策略仍须与已审 Node、Ubuntu loader/库、第一阶段沙箱一起验收。此模块不会为宿主证明第一阶段策略来源，不能单独当授权凭据。

仓库制品位于 `x64/exec-lock.node` 与 `arm64/exec-lock.node`，安装时按目标复制到唯一位置 `package/native/exec-lock.node`，并在安装、重发现和派生会话时核对 `../guard-artifacts.json` 的目标 digest。不可根据运行时环境自由选择其它 addon。

可复现交叉构建（只编译，不加载或执行目标）：

```sh
python3 patches/acp-model-source/auggie/native/build.py --clang /path/to/clang --linker /path/to/ld.lld
```

本轮用 Clang/LLD 23.1.4 静态生成两个小型 ELF 并读取其 ELF 表，未运行 Cargo、Node、供应商或单元测试。后续须在两种真实 Linux 宿主补验：未隔离 Node 加载时拒绝、受限启动时返回 0、已存在的线程均不能 re-exec、原线程/文件/Unix 中继仍可用、内核/TSYNC 失败不启动供应商。静态 Python 用例已编写但未执行。
