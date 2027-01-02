//! Native future ABI v1. A single Task owns its frame. The context and
//! destination are borrowed only during poll. Pending transfers no value.
use super::*;
use std::{
    pin::Pin,
    task::{Context, Poll},
};

type PollFn = unsafe extern "C" fn(*mut Frame, *mut Context<'_>, *mut *const Value) -> i32;
type DestroyFn = unsafe extern "C" fn(*mut Frame);

pub(crate) struct Frame {
    poll: PollFn,
    destroy: DestroyFn,
    pc: usize,
    slots: Vec<Option<Arc<Value>>>,
    order: Vec<usize>,
    child: Option<Task>,
}

impl Drop for Frame {
    fn drop(&mut self) {
        drop(self.child.take());
        while let Some(slot) = self.order.pop() {
            drop(self.slots[slot].take());
        }
    }
}

pub(crate) struct Task(Option<Box<Frame>>);

impl Task {
    // The native entry returns a unique allocation from hydrogen_future_new_v1.
    pub(crate) unsafe fn new(frame: *mut Frame) -> Self {
        Self(Some(unsafe { Box::from_raw(frame) }))
    }
}

impl Future for Task {
    type Output = Arc<Value>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut output = std::ptr::null();
        let frame = self.0.as_deref_mut().expect("owned frame");
        match unsafe { (frame.poll)(frame, cx, &mut output) } {
            0 => Poll::Pending,
            1 => Poll::Ready(if output.is_null() {
                make(Data::Nothing, 0)
            } else {
                unsafe { Arc::from_raw(output) }
            }),
            _ => fail(0, "invalid native future state"),
        }
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        // Transfer the allocation to the generated destroy routine exactly once.
        let Some(frame) = self.0.take() else { return };
        unsafe { (frame.destroy)(Box::into_raw(frame)) }
    }
}

#[unsafe(no_mangle)]
pub(crate) extern "C" fn hydrogen_future_new_v1(
    poll: PollFn,
    destroy: DestroyFn,
    count: usize,
) -> *mut Frame {
    Box::into_raw(Box::new(Frame {
        poll,
        destroy,
        pc: 0,
        slots: vec![None; count],
        order: Vec::new(),
        child: None,
    }))
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn hydrogen_future_free_v1(frame: *mut Frame) {
    drop(unsafe { Box::from_raw(frame) });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_future_pc_v1(frame: *const Frame) -> usize {
    unsafe { (*frame).pc }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn hydrogen_future_borrow_v1(
    frame: *const Frame,
    slot: usize,
) -> *const Value {
    let frame = unsafe { &*frame };
    frame.slots[slot]
        .as_ref()
        .map_or(std::ptr::null(), Arc::as_ptr)
}

impl Frame {
    fn take(&mut self, slot: usize) -> Option<Arc<Value>> {
        let value = self.slots[slot].take()?;
        if let Some(index) = self.order.iter().rposition(|i| *i == slot) {
            self.order.remove(index);
        }
        Some(value)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_future_take_v1(frame: *mut Frame, slot: usize) -> *const Value {
    unsafe { &mut *frame }
        .take(slot)
        .map_or(std::ptr::null(), Arc::into_raw)
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn hydrogen_future_set_v1(
    frame: *mut Frame,
    slot: usize,
    value: *const Value,
) {
    let frame = unsafe { &mut *frame };
    drop(frame.take(slot));
    if !value.is_null() {
        frame.slots[slot] = Some(unsafe { Arc::from_raw(value) });
        frame.order.push(slot);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_future_suspend_v1(
    frame: *mut Frame,
    child: *mut Frame,
    pc: usize,
    live: *const usize,
    count: usize,
    locals: usize,
) {
    let frame = unsafe { &mut *frame };
    frame.child = Some(unsafe { Task::new(child) });
    frame.pc = pc;
    let keep = if count == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(live, count) }
    };
    // Temporaries still present are owned operands of the unfinished expression.
    for index in (0..frame.order.len()).rev() {
        let slot = frame.order[index];
        if slot < locals && keep.binary_search(&slot).is_err() {
            frame.order.remove(index);
            drop(frame.slots[slot].take());
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hydrogen_future_child_v1(
    frame: *mut Frame,
    cx: *mut Context<'_>,
    out: *mut *const Value,
) -> i32 {
    let frame = unsafe { &mut *frame };
    let Some(child) = frame.child.as_mut() else {
        fail(0, "missing native future")
    };
    match Pin::new(child).poll(unsafe { &mut *cx }) {
        Poll::Pending => 0,
        Poll::Ready(result) => {
            drop(frame.child.take());
            unsafe { *out = Arc::into_raw(result) };
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    static DESTROYED: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn destroy(frame: *mut Frame) {
        DESTROYED.fetch_add(1, Ordering::Relaxed);
        unsafe { hydrogen_future_free_v1(frame) };
    }
    unsafe extern "C" fn pending(_: *mut Frame, cx: *mut Context<'_>, _: *mut *const Value) -> i32 {
        let waker = unsafe { &*cx }.waker();
        waker.wake_by_ref();
        waker.wake_by_ref();
        0
    }
    #[test]
    fn cancelling_before_poll_and_after_wake_destroys_owned_frames_once() {
        let value = make(Data::Boolean(true), 0);
        let parent = hydrogen_future_new_v1(pending, destroy, 2);
        let child = hydrogen_future_new_v1(pending, destroy, 1);
        unsafe {
            hydrogen_future_set_v1(parent, 0, Arc::into_raw(value.clone()));
            hydrogen_future_set_v1(parent, 1, Arc::into_raw(value.clone()));
            hydrogen_future_set_v1(child, 0, Arc::into_raw(value.clone()));
            hydrogen_future_suspend_v1(parent, child, 1, &0, 1, 2);
        }
        assert_eq!(Arc::strong_count(&value), 3);
        drop(unsafe { Task::new(parent) });
        assert_eq!(Arc::strong_count(&value), 1);
        let frame = hydrogen_future_new_v1(pending, destroy, 1);
        let mut task = unsafe { Task::new(frame) };
        let mut cx = Context::from_waker(std::task::Waker::noop());
        assert!(Pin::new(&mut task).poll(&mut cx).is_pending());
        drop(task);
        assert_eq!(DESTROYED.load(Ordering::Relaxed), 3);
    }
}
