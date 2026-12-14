use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::Arc;

thread_local! {
    static STORE: RefCell<HashMap<TypeId, Vec<Box<dyn Any>>>> = RefCell::new(HashMap::new());
}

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

pub struct Context<T: 'static> {
    name: &'static str,
    _marker: PhantomData<T>,
}

pub fn create<T: 'static>(name: &'static str) -> Context<T> {
    Context { name, _marker: PhantomData }
}

impl<T: 'static> Context<T> {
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
