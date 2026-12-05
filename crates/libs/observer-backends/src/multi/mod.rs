//! 将事件、指标和刷新操作按注册顺序同步转发给多个观察者。
//!
//! # 使用示例
//!
//! ```ignore
//! use observer_backends::{MultiObserver, LogObserver, NoopObserver};
//! use observer_types::{Observer, ObserverEvent};
//!
//! // 创建多个观察者实例
//! let log_obs = Box::new(LogObserver::new());
//! let noop_obs = Box::new(NoopObserver);
//!
//! // 组合为多观察者
//! let multi = MultiObserver::new(vec![log_obs, noop_obs]);
//!
//! // 广播事件到所有观察者
//! multi.record_event(&ObserverEvent::TurnComplete);
//! ```

use observer_types::{Observer, ObserverEvent, ObserverMetric};
use std::any::Any;

/// 按注册顺序同步调用子观察者；线程安全由 `Observer` 的约束保证。
pub struct MultiObserver {
    observers: Vec<Box<dyn Observer>>,
}

impl MultiObserver {
    /// 创建组合器，调用顺序与 `observers` 顺序一致。
    ///
    /// # 示例
    ///
    /// ```ignore
    /// let observers: Vec<Box<dyn Observer>> = vec![
    ///     Box::new(LogObserver::new()),
    ///     Box::new(NoopObserver),
    /// ];
    /// let multi = MultiObserver::new(observers);
    /// ```
    pub fn new(observers: Vec<Box<dyn Observer>>) -> Self {
        Self { observers }
    }
}

impl Observer for MultiObserver {
    fn record_event(&self, event: &ObserverEvent) {
        for obs in &self.observers {
            obs.record_event(event);
        }
    }

    fn record_metric(&self, metric: &ObserverMetric) {
        for obs in &self.observers {
            obs.record_metric(metric);
        }
    }

    /// 按注册顺序刷新子观察者，退出前由调用方显式调用。
    fn flush(&self) {
        for obs in &self.observers {
            obs.flush();
        }
    }

    fn name(&self) -> &str {
        "multi"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests;
