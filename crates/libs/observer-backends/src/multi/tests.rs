//! MultiObserver 单元测试模块
//!
//! 本模块提供 `MultiObserver` 的完整测试套件，验证其多观察者分发能力。
//!
//! # 测试范围
//!
//! - 基础属性测试：名称标识、空观察者容错
//! - 事件分发测试：验证事件能正确广播至所有注册观察者
//! - 指标分发测试：验证指标能正确广播至所有注册观察者
//! - 刷新分发测试：验证 flush 操作能正确传播至所有观察者
//!
//! # 测试辅助
//!
//! 使用 `CountingObserver` 作为测试替身，通过原子计数器追踪调用次数。

use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// 计数观察者测试替身
struct CountingObserver {
    event_count: Arc<AtomicUsize>,
    metric_count: Arc<AtomicUsize>,
    flush_count: Arc<AtomicUsize>,
}

impl CountingObserver {
    /// 创建新的计数观察者实例
    fn new(
        event_count: Arc<AtomicUsize>,
        metric_count: Arc<AtomicUsize>,
        flush_count: Arc<AtomicUsize>,
    ) -> Self {
        Self { event_count, metric_count, flush_count }
    }
}

impl Observer for CountingObserver {
    /// 记录事件并递增事件计数器
    fn record_event(&self, _event: &ObserverEvent) {
        self.event_count.fetch_add(1, Ordering::SeqCst);
    }

    /// 记录指标并递增指标计数器
    fn record_metric(&self, _metric: &ObserverMetric) {
        self.metric_count.fetch_add(1, Ordering::SeqCst);
    }

    /// 执行刷新并递增刷新计数器
    fn flush(&self) {
        self.flush_count.fetch_add(1, Ordering::SeqCst);
    }

    /// 返回观察者的标识名称
    fn name(&self) -> &str {
        "counting"
    }

    /// 返回 `self` 作为 `Any` trait 对象的引用
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// 测试 MultiObserver 的名称属性
#[test]
fn multi_name() {
    let m = MultiObserver::new(vec![]);
    assert_eq!(m.name(), "multi");
}

/// 测试空 MultiObserver 的容错性
#[test]
fn multi_empty_no_panic() {
    let m = MultiObserver::new(vec![]);
    m.record_event(&ObserverEvent::TurnComplete);
    m.record_metric(&ObserverMetric::TokensUsed(10));
    m.flush();
}

/// 测试事件的多播分发
#[test]
fn multi_fans_out_events() {
    let ec1 = Arc::new(AtomicUsize::new(0));
    let mc1 = Arc::new(AtomicUsize::new(0));
    let fc1 = Arc::new(AtomicUsize::new(0));

    let ec2 = Arc::new(AtomicUsize::new(0));
    let mc2 = Arc::new(AtomicUsize::new(0));
    let fc2 = Arc::new(AtomicUsize::new(0));

    let m = MultiObserver::new(vec![
        Box::new(CountingObserver::new(ec1.clone(), mc1.clone(), fc1.clone())),
        Box::new(CountingObserver::new(ec2.clone(), mc2.clone(), fc2.clone())),
    ]);

    m.record_event(&ObserverEvent::TurnComplete);
    m.record_event(&ObserverEvent::TurnComplete);
    m.record_event(&ObserverEvent::TurnComplete);

    assert_eq!(ec1.load(Ordering::SeqCst), 3);
    assert_eq!(ec2.load(Ordering::SeqCst), 3);
}

/// 测试指标的多播分发
#[test]
fn multi_fans_out_metrics() {
    let ec1 = Arc::new(AtomicUsize::new(0));
    let mc1 = Arc::new(AtomicUsize::new(0));
    let fc1 = Arc::new(AtomicUsize::new(0));

    let ec2 = Arc::new(AtomicUsize::new(0));
    let mc2 = Arc::new(AtomicUsize::new(0));
    let fc2 = Arc::new(AtomicUsize::new(0));

    let m = MultiObserver::new(vec![
        Box::new(CountingObserver::new(ec1.clone(), mc1.clone(), fc1.clone())),
        Box::new(CountingObserver::new(ec2.clone(), mc2.clone(), fc2.clone())),
    ]);

    m.record_metric(&ObserverMetric::TokensUsed(100));
    m.record_metric(&ObserverMetric::RequestLatency(Duration::from_millis(5)));

    assert_eq!(mc1.load(Ordering::SeqCst), 2);
    assert_eq!(mc2.load(Ordering::SeqCst), 2);
}

/// 测试刷新操作的多播分发
#[test]
fn multi_fans_out_flush() {
    // 共享的事件和指标计数器（此测试中不使用，但需要传入构造函数）
    let ec = Arc::new(AtomicUsize::new(0));
    let mc = Arc::new(AtomicUsize::new(0));

    // 两个独立的刷新计数器
    let fc1 = Arc::new(AtomicUsize::new(0));
    let fc2 = Arc::new(AtomicUsize::new(0));

    let m = MultiObserver::new(vec![
        Box::new(CountingObserver::new(ec.clone(), mc.clone(), fc1.clone())),
        Box::new(CountingObserver::new(ec.clone(), mc.clone(), fc2.clone())),
    ]);

    m.flush();

    assert_eq!(fc1.load(Ordering::SeqCst), 1);
    assert_eq!(fc2.load(Ordering::SeqCst), 1);
}

/// 测试 `as_any` 方法的下转型能力
#[test]
fn multi_as_any_downcast() {
    let m = MultiObserver::new(vec![]);
    let obs: &dyn Observer = &m;
    let downcasted = obs.as_any().downcast_ref::<MultiObserver>();
    assert!(downcasted.is_some());
    assert_eq!(downcasted.unwrap().name(), "multi");
}
