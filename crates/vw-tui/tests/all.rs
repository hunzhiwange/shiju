#![allow(clippy::expect_used)]

//! 将分散的集成测试模块聚合到一个测试二进制中，统一复用测试后端。
//! 具体用例仍按行为域保存在 `tests/suite/`，本文件不承载测试逻辑。

mod test_backend;

mod suite;
