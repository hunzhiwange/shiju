//! PTY 运行时的兼容入口；进程与终端 I/O 由 pty 子模块适配。

pub mod pty;

pub use pty::*;
