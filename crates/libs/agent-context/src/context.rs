//! 上下文管理模块
//!
//! 本模块提供线程本地的上下文管理功能，类似于 React 的 Context API。
//! 它允许在调用栈中传递数据，而无需显式地将参数传递给每一层函数。
//!
//! # 主要特性
//!
//! - **线程本地存储**：每个线程都有独立的上下文存储，避免跨线程数据竞争
//! - **类型安全**：使用泛型和 `TypeId` 确保类型安全的数据访问
//! - **作用域管理**：使用 RAII 模式自动管理上下文的生命周期
//! - **嵌套支持**：支持上下文值的嵌套，内层值会覆盖外层值
//!
//! # 使用示例
//!
//! ```rust
//! use agent_context::context;
//!
//! // 创建一个字符串类型的上下文
//! let ctx = context::create::<String>("app_name");
//!
//! // 提供上下文值并使用它
//! ctx.provide("VibeWindow".to_string(), || {
//!     if let Ok(value) = ctx.use_value() {
//!         println!("应用名称: {}", value);
//!     }
//! });
//! ```

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::Arc;

// 按线程和类型维护值栈，同类型的嵌套作用域通过出栈恢复外层值。
thread_local! {
    static STORE: RefCell<HashMap<TypeId, Vec<Box<dyn Any>>>> = RefCell::new(HashMap::new());
}

/// 上下文未找到错误
///
/// 当尝试使用 `Context::use_value()` 获取上下文值，
/// 但当前作用域中没有提供该类型的值时，会返回此错误。
///
/// # 字段
///
/// - `name`: 上下文的名称，用于错误信息展示
#[derive(Debug)]
pub struct NotFound {
    pub name: &'static str,
}

impl std::fmt::Display for NotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "No context found for {}", self.name)
    }
}

impl std::error::Error for NotFound {}

/// 类型安全的上下文
///
/// `Context<T>` 代表一个特定类型 `T` 的上下文，允许在调用栈中
/// 传递该类型的值，而无需显式地作为函数参数传递。
///
/// # 类型参数
///
/// - `T`: 上下文值的类型，必须满足 `'static` 生命周期约束
///
/// # 特性
///
/// - **类型安全**：每个上下文绑定到特定类型，编译时保证类型安全
/// - **线程本地**：上下文值存储在线程本地存储中，每个线程独立
/// - **作用域限制**：上下文值只在 `provide` 的闭包作用域内有效
/// - **嵌套支持**：支持嵌套调用 `provide`，内层值优先
///
/// # 示例
///
/// ```rust
/// let ctx = context::create::<i32>("counter");
///
/// ctx.provide(42, || {
///     // 在此作用域内，use_value 返回 42
///     assert_eq!(ctx.use_value().unwrap().as_ref(), &42);
///
///     ctx.provide(100, || {
///         // 嵌套作用域，内层值覆盖外层
///         assert_eq!(ctx.use_value().unwrap().as_ref(), &100);
///     });
///
///     // 嵌套作用域结束后，恢复到外层值
///     assert_eq!(ctx.use_value().unwrap().as_ref(), &42);
/// });
///
/// // provide 作用域外，无法获取值
/// assert!(ctx.use_value().is_err());
/// ```
pub struct Context<T: 'static> {
    name: &'static str,
    _marker: PhantomData<T>,
}

/// 创建一个新的上下文
///
/// 工厂函数，用于创建指定类型的上下文实例。
///
/// # 类型参数
///
/// - `T`: 上下文值的类型，必须满足 `'static` 生命周期约束
///
/// # 参数
///
/// - `name`: 上下文的名称，用于错误信息和调试。建议使用有意义的名称，
///   如 "database_pool"、"config"、"logger" 等
///
/// # 返回值
///
/// 返回一个 `Context<T>` 实例，可用于提供和使用上下文值
///
/// # 示例
///
/// ```rust
/// // 创建一个数据库连接池的上下文
/// let db_ctx = context::create::<DatabasePool>("database_pool");
///
/// // 创建一个配置的上下文
/// let config_ctx = context::create::<AppConfig>("config");
/// ```
pub fn create<T: 'static>(name: &'static str) -> Context<T> {
    Context { name, _marker: PhantomData }
}

impl<T: 'static> Context<T> {
    /// 读取当前线程为该类型提供的最内层值。缺失时返回 `NotFound`。
    pub fn use_value(&self) -> Result<Arc<T>, NotFound> {
        STORE.with(|store| {
            let store = store.borrow();

            let Some(stack) = store.get(&TypeId::of::<T>()) else {
                return Err(NotFound { name: self.name });
            };

            let Some(top) = stack.last() else { return Err(NotFound { name: self.name }) };

            let Some(v) = top.downcast_ref::<Arc<T>>() else {
                return Err(NotFound { name: self.name });
            };

            Ok(v.clone())
        })
    }

    /// 在闭包执行期间提供上下文值，闭包发生 panic 时也会恢复外层值。
    pub fn provide<R>(&self, value: T, f: impl FnOnce() -> R) -> R {
        let v = Arc::new(value);

        struct Guard<T: 'static> {
            _marker: PhantomData<T>,
        }

        impl<T: 'static> Drop for Guard<T> {
            fn drop(&mut self) {
                STORE.with(|store| {
                    let mut store = store.borrow_mut();
                    if let Some(stack) = store.get_mut(&TypeId::of::<T>()) {
                        stack.pop();
                        if stack.is_empty() {
                            store.remove(&TypeId::of::<T>());
                        }
                    }
                });
            }
        }

        STORE.with(|store| {
            let mut store = store.borrow_mut();
            store.entry(TypeId::of::<T>()).or_default().push(Box::new(v) as Box<dyn Any>);
        });

        let _guard = Guard::<T> { _marker: PhantomData };

        f()
    }
}
