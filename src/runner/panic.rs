use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Mutex;

static HOOK_LOCK: Mutex<()> = Mutex::new(());

pub fn catch_solver_panic<T>(run: impl FnOnce() -> T) -> Result<T, Box<dyn Any + Send>> {
    // Panic hooks are process-wide. Keep runner calls from restoring each other's hooks.
    let _guard = HOOK_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let previous_hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(AssertUnwindSafe(run));
    panic::set_hook(previous_hook);
    result
}
