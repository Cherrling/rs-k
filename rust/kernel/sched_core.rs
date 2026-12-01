// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler core state machines.
//!
//! Rust owns task-state matching, reschedule requests, idle CPU wakeups, task
//! CPU selection, runqueue enqueue and dequeue routing, wake activation, wake
//! preemption, scheduler-class transition routing, previous-task balancing,
//! next-task selection, core-scheduling task picking, deferred wake queues,
//! and task blocking decisions. Rust also directly defines the top-level task
//! wakeup entry and owns its lock, retry, migration, and queue decisions. C
//! retains raw task and runqueue locking, warning delivery, scheduling-class
//! implementations, class ordering anchors, cpumask operations, CPU
//! eligibility queries, fallback placement, and fatal scheduler invariant
//! reporting.

use crate::bindings;
#[cfg(any(
    CONFIG_RUST_SCHED_WAKE_Q,
    CONFIG_RUST_SCHED_WAKE_API,
    CONFIG_RUST_SCHED_WAKE_STATE,
    CONFIG_RUST_SCHED_TRY_WAKEUP,
    CONFIG_RUST_SCHED_WAKE_PREEMPT,
    CONFIG_RUST_SCHED_RESCHED_CURR,
    CONFIG_RUST_SCHED_RESCHED_CPU,
    CONFIG_RUST_SCHED_WAKE_IF_IDLE,
    CONFIG_RUST_SCHED_SELECT_TASK_RQ,
    CONFIG_RUST_SCHED_RQ_OPS,
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_TTWU_RUNNABLE,
    CONFIG_RUST_SCHED_TTWU_ACTIVATE,
    CONFIG_RUST_SCHED_RQ_TRANSITION
))]
use crate::ffi::c_int;
#[cfg(any(
    CONFIG_RUST_SCHED_TTWU_ACTIVATE,
    CONFIG_RUST_SCHED_WAKE_STATE,
    CONFIG_RUST_SCHED_BLOCK_TASK,
    CONFIG_RUST_SCHED_WAKE_PREEMPT,
    CONFIG_RUST_SCHED_RESCHED_CURR,
    CONFIG_RUST_SCHED_RESCHED_CPU
))]
use crate::ffi::c_ulong;
#[cfg(any(
    CONFIG_RUST_SCHED_TTWU_RUNNABLE,
    CONFIG_RUST_SCHED_TRY_WAKEUP,
    CONFIG_RUST_SCHED_RQ_TRANSITION,
    CONFIG_RUST_SCHED_WAKE_PREEMPT
))]
use crate::sync::atomic::atomic_load;
#[cfg(CONFIG_RUST_SCHED_RQ_TRANSITION)]
use crate::sync::atomic::atomic_store;
#[cfg(CONFIG_RUST_SCHED_TRY_WAKEUP)]
use crate::sync::atomic::Acquire;
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
use crate::sync::atomic::Atomic;
#[cfg(any(
    CONFIG_RUST_SCHED_TTWU_ACTIVATE,
    CONFIG_RUST_SCHED_TTWU_RUNNABLE,
    CONFIG_RUST_SCHED_RQ_TRANSITION,
    CONFIG_RUST_SCHED_WAKE_PREEMPT
))]
use crate::sync::atomic::Relaxed;
use macros::export;

#[cfg(any(
    CONFIG_RUST_SCHED_WAKE_STATE,
    CONFIG_RUST_SCHED_WAKE_API,
    CONFIG_RUST_SCHED_TRY_WAKEUP,
    CONFIG_RUST_SCHED_WAKE_PREEMPT,
    CONFIG_RUST_SCHED_RESCHED_CURR,
    CONFIG_RUST_SCHED_WAKE_IF_IDLE,
    CONFIG_RUST_SCHED_SELECT_TASK_RQ,
    CONFIG_RUST_SCHED_RQ_OPS,
    CONFIG_RUST_SCHED_CLASS_TRANSITION,
    CONFIG_RUST_SCHED_TTWU_RUNNABLE,
    CONFIG_RUST_SCHED_TTWU_ACTIVATE,
    CONFIG_RUST_SCHED_BLOCK_TASK,
    CONFIG_RUST_SCHED_RQ_TRANSITION,
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK
))]
type Task = bindings::task_struct;
#[cfg(CONFIG_RUST_SCHED_WAKE_Q)]
type WakeQHead = bindings::wake_q_head;
#[cfg(CONFIG_RUST_SCHED_WAKE_Q)]
type WakeQNode = bindings::wake_q_node;
#[cfg(CONFIG_RUST_SCHED_WAKE_API)]
type WaitQueueEntry = bindings::wait_queue_entry;
#[cfg(any(
    CONFIG_RUST_SCHED_BLOCK_TASK,
    CONFIG_RUST_SCHED_TRY_WAKEUP,
    CONFIG_RUST_SCHED_RQ_TRANSITION,
    CONFIG_RUST_SCHED_TTWU_ACTIVATE,
    CONFIG_RUST_SCHED_TTWU_RUNNABLE,
    CONFIG_RUST_SCHED_WAKE_PREEMPT,
    CONFIG_RUST_SCHED_RESCHED_CURR,
    CONFIG_RUST_SCHED_WAKE_IF_IDLE,
    CONFIG_RUST_SCHED_RESCHED_CPU,
    CONFIG_RUST_SCHED_RQ_OPS,
    CONFIG_RUST_SCHED_CLASS_TRANSITION,
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK
))]
type Rq = bindings::rq;
#[cfg(any(
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK,
    CONFIG_RUST_SCHED_WAKE_IF_IDLE,
    CONFIG_RUST_SCHED_TTWU_RUNNABLE,
    CONFIG_RUST_SCHED_TTWU_ACTIVATE
))]
type RqFlags = bindings::rq_flags;
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
type Cpumask = bindings::cpumask;
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
type SelectTaskRqCallback =
    unsafe extern "C" fn(task: *mut Task, task_cpu: c_int, flags: c_int) -> c_int;
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
type TaskWokenCallback = unsafe extern "C" fn(rq: *mut Rq, task: *mut Task);
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
type WakeupPreemptCallback = unsafe extern "C" fn(rq: *mut Rq, task: *mut Task, wake_flags: c_int);
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
type EnqueueTaskCallback = unsafe extern "C" fn(rq: *mut Rq, task: *mut Task, flags: c_int);
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
type DequeueTaskCallback = unsafe extern "C" fn(rq: *mut Rq, task: *mut Task, flags: c_int) -> bool;
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
type PutPrevTaskCallback = unsafe extern "C" fn(rq: *mut Rq, prev: *mut Task, next: *mut Task);
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
type SetNextTaskCallback = unsafe extern "C" fn(rq: *mut Rq, next: *mut Task, first: bool);
#[cfg(CONFIG_RUST_SCHED_PREV_BALANCE)]
type BalanceCallback = unsafe extern "C" fn(rq: *mut Rq, rf: *mut RqFlags) -> c_int;
#[cfg(any(CONFIG_RUST_SCHED_PICK_NEXT_TASK, CONFIG_RUST_SCHED_CORE_PICK_TASK))]
type PickTaskCallback = unsafe extern "C" fn(rq: *mut Rq, rf: *mut RqFlags) -> *mut Task;

#[cfg(CONFIG_RUST_SCHED_WAKE_Q)]
const WAKE_Q_TAIL: *mut WakeQNode = bindings::RUST_SCHED_WAKE_Q_TAIL as usize as *mut WakeQNode;
#[cfg(CONFIG_RUST_SCHED_WAKE_API)]
const TASK_NORMAL: u32 = bindings::RUST_SCHED_TASK_NORMAL;
#[cfg(CONFIG_RUST_SCHED_WAKE_API)]
const WF_SYNC: c_int = bindings::RUST_SCHED_WF_SYNC as c_int;
#[cfg(CONFIG_RUST_SCHED_WAKE_API)]
const WF_CURRENT_CPU: c_int = bindings::RUST_SCHED_WF_CURRENT_CPU as c_int;

#[cfg(any(
    CONFIG_RUST_SCHED_TTWU_RUNNABLE,
    CONFIG_RUST_SCHED_RQ_TRANSITION,
    CONFIG_RUST_SCHED_WAKE_PREEMPT
))]
const TASK_ON_RQ_QUEUED: i8 = bindings::RUST_SCHED_TASK_ON_RQ_QUEUED as i8;
#[cfg(CONFIG_RUST_SCHED_RQ_TRANSITION)]
const TASK_ON_RQ_MIGRATING: i8 = bindings::RUST_SCHED_TASK_ON_RQ_MIGRATING as i8;
#[cfg(CONFIG_RUST_SCHED_TRY_WAKEUP)]
const WF_TTWU: c_int = bindings::RUST_SCHED_WF_TTWU as c_int;
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
const PREEMPT_CLASS_SAME: u32 = bindings::RUST_SCHED_WAKE_PREEMPT_CLASS_SAME;
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
const PREEMPT_CLASS_ABOVE: u32 = bindings::RUST_SCHED_WAKE_PREEMPT_CLASS_ABOVE;
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
const PREEMPT_CLASS_BELOW: u32 = bindings::RUST_SCHED_WAKE_PREEMPT_CLASS_BELOW;
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
const PREEMPT_CALL: u32 = bindings::RUST_SCHED_WAKE_PREEMPT_CALL;
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
const PREEMPT_RESCHED: u32 = bindings::RUST_SCHED_WAKE_PREEMPT_RESCHED;
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
const PREEMPT_UPDATE_NEXT: u32 = bindings::RUST_SCHED_WAKE_PREEMPT_UPDATE_NEXT;
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
const PREEMPT_SKIP_CLOCK: u32 = bindings::RUST_SCHED_WAKE_PREEMPT_SKIP_CLOCK;
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
const RQCF_REQ_SKIP: u32 = bindings::RUST_SCHED_RQCF_REQ_SKIP;
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
const RESCHED_LOCAL_SET: u32 = bindings::RUST_SCHED_RESCHED_LOCAL_SET;
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
const RESCHED_LOCAL_PREEMPT: u32 = bindings::RUST_SCHED_RESCHED_LOCAL_PREEMPT;
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
const RESCHED_REMOTE_SET: u32 = bindings::RUST_SCHED_RESCHED_REMOTE_SET;
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
const RESCHED_SEND_IPI: u32 = bindings::RUST_SCHED_RESCHED_SEND_IPI;
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
const RESCHED_WAKE_IDLE: u32 = bindings::RUST_SCHED_RESCHED_WAKE_IDLE;
#[cfg(CONFIG_RUST_SCHED_WAKE_IF_IDLE)]
const WAKE_IF_IDLE_LOCK: u32 = bindings::RUST_SCHED_WAKE_IF_IDLE_LOCK;
#[cfg(CONFIG_RUST_SCHED_WAKE_IF_IDLE)]
const WAKE_IF_IDLE_RESCHED: u32 = bindings::RUST_SCHED_WAKE_IF_IDLE_RESCHED;
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
const RQ_OP_UPDATE_CLOCK: u32 = bindings::RUST_SCHED_RQ_OP_UPDATE_CLOCK;
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
const RQ_OP_INFO: u32 = bindings::RUST_SCHED_RQ_OP_INFO;
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
const RQ_OP_CORE: u32 = bindings::RUST_SCHED_RQ_OP_CORE;
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
const CLASS_TRANSITION_WARN: u32 = bindings::RUST_SCHED_CLASS_TRANSITION_WARN;
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
const CLASS_TRANSITION_SERVER: u32 = bindings::RUST_SCHED_CLASS_TRANSITION_SERVER;
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
const CLASS_TRANSITION_PUT: u32 = bindings::RUST_SCHED_CLASS_TRANSITION_PUT;
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
const CLASS_TRANSITION_SET: u32 = bindings::RUST_SCHED_CLASS_TRANSITION_SET;
#[cfg(any(
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK
))]
const SCX_ENABLED: u32 = bindings::RUST_SCHED_SCX_ENABLED;
#[cfg(any(
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK
))]
const SCX_SWITCHED_ALL: u32 = bindings::RUST_SCHED_SCX_SWITCHED_ALL;
#[cfg(CONFIG_RUST_SCHED_PREV_BALANCE)]
const BALANCE_CALL: u32 = bindings::RUST_SCHED_BALANCE_CALL;
#[cfg(CONFIG_RUST_SCHED_PREV_BALANCE)]
const BALANCE_STOP: u32 = bindings::RUST_SCHED_BALANCE_STOP;
#[cfg(any(
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK
))]
const NEXT_ACTIVE_ADVANCE: u32 = bindings::RUST_SCHED_NEXT_ACTIVE_ADVANCE;
#[cfg(any(
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK
))]
const NEXT_ACTIVE_SKIP_FAIR: u32 = bindings::RUST_SCHED_NEXT_ACTIVE_SKIP_FAIR;
#[cfg(any(
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK
))]
const NEXT_ACTIVE_SKIP_EXT: u32 = bindings::RUST_SCHED_NEXT_ACTIVE_SKIP_EXT;
#[cfg(CONFIG_RUST_SCHED_PICK_NEXT_TASK)]
const PICK_ACTION_RESTART: u32 = bindings::RUST_SCHED_PICK_ACTION_RESTART;
#[cfg(CONFIG_RUST_SCHED_PICK_NEXT_TASK)]
const PICK_ACTION_IDLE: u32 = bindings::RUST_SCHED_PICK_ACTION_IDLE;
#[cfg(CONFIG_RUST_SCHED_PICK_NEXT_TASK)]
const PICK_ACTION_CONTINUE: u32 = bindings::RUST_SCHED_PICK_ACTION_CONTINUE;
#[cfg(CONFIG_RUST_SCHED_PICK_NEXT_TASK)]
const PICK_ACTION_TRANSITION: u32 = bindings::RUST_SCHED_PICK_ACTION_TRANSITION;
#[cfg(CONFIG_RUST_SCHED_CORE_PICK_TASK)]
const CORE_PICK_ACTION_RETURN: u32 = bindings::RUST_SCHED_CORE_PICK_ACTION_RETURN;
#[cfg(CONFIG_RUST_SCHED_CORE_PICK_TASK)]
const CORE_PICK_ACTION_CONTINUE: u32 = bindings::RUST_SCHED_CORE_PICK_ACTION_CONTINUE;

/// Claims a task's wake-queue node for the caller.
///
/// The pre-atomic barrier and compare-exchange give one caller ownership of
/// the node before the sequence pointer is appended.
///
/// # Safety
///
/// `head` and `task` must remain live for the duration of the call. The caller
/// must provide exclusive access to `head`.
#[cfg(CONFIG_RUST_SCHED_WAKE_Q)]
unsafe fn wake_q_add_one(head: *mut WakeQHead, task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live. The C helper
    // resolves the randomized task layout to the embedded wake-queue node.
    let node = unsafe { bindings::rust_helper_sched_wake_q_node(task) };
    // SAFETY: The caller provides exclusive access to `head`, and the task
    // remains live across the compare-exchange.
    if !unsafe { bindings::rust_helper_sched_wake_q_claim(node) } {
        return false;
    }

    // SAFETY: The caller provides exclusive access to the context-local head.
    unsafe { *(*head).lastp = node };
    // SAFETY: The task's wake-queue node remains live because this function
    // has claimed it and the caller will keep a task reference until drain.
    unsafe { (*head).lastp = core::ptr::addr_of_mut!((*node).next) };
    true
}

/// Queues a task for a later wakeup and acquires its task reference.
///
/// # Safety
///
/// `head` must point to valid, exclusively owned wake-queue head storage.
/// `task` must remain live and be ready to be woken.
#[cfg(CONFIG_RUST_SCHED_WAKE_Q)]
#[export]
unsafe extern "C" fn wake_q_add(head: *mut WakeQHead, task: *mut Task) {
    // SAFETY: The caller satisfies the wake-queue head and task contracts.
    if unsafe { wake_q_add_one(head, task) } {
        // SAFETY: The caller guarantees that the task remains live. The queue
        // now owns one reference until `wake_up_q()` drains the entry.
        unsafe { bindings::get_task_struct(task) };
    }
}

/// Queues a task for a later wakeup and transfers a caller-owned reference.
///
/// If another waker already queued the task, this function releases the
/// caller-owned reference instead.
///
/// # Safety
///
/// `head` must point to valid, exclusively owned wake-queue head storage.
/// `task` must remain live, be ready to be woken, and have a caller-owned
/// reference suitable for transfer to this function.
#[cfg(CONFIG_RUST_SCHED_WAKE_Q)]
#[export]
unsafe extern "C" fn wake_q_add_safe(head: *mut WakeQHead, task: *mut Task) {
    // SAFETY: The caller satisfies the wake-queue head and task contracts.
    if !unsafe { wake_q_add_one(head, task) } {
        // SAFETY: The caller transferred its reference to this function.
        unsafe { bindings::put_task_struct(task) };
    }
}

/// Wakes every task in a wake queue and releases the queue-owned references.
///
/// The head is not reinitialized. Callers that reuse it must call the existing
/// `wake_q_init()` inline helper after this function returns.
///
/// # Safety
///
/// `head` must point to a valid wake queue initialized by `wake_q_init()` or
/// `DEFINE_WAKE_Q()`. Every queued entry must still own one task reference.
#[cfg(CONFIG_RUST_SCHED_WAKE_Q)]
#[export]
unsafe extern "C" fn wake_up_q(head: *mut WakeQHead) {
    // SAFETY: The caller guarantees that the head is initialized.
    let mut node = unsafe { (*head).first };

    while node != WAKE_Q_TAIL {
        // SAFETY: The queue owns a reference to the containing task while the
        // node is linked.
        let task = unsafe { bindings::rust_helper_sched_wake_q_task(node) };
        // SAFETY: The queue entry remains live until this iteration releases
        // its task reference.
        let next = unsafe { (*node).next };
        // SAFETY: The task reference keeps the node live. Clear it before the
        // wakeup so the task can be queued again after this store.
        unsafe { core::ptr::addr_of_mut!((*node).next).write_volatile(core::ptr::null_mut()) };

        // SAFETY: The task is live and a wake was published before queueing.
        #[cfg(CONFIG_RUST_SCHED_WAKE_API)]
        unsafe {
            wake_up_process(task);
        }
        // SAFETY: The task is live and a wake was published before queueing.
        #[cfg(not(CONFIG_RUST_SCHED_WAKE_API))]
        unsafe {
            bindings::wake_up_process(task);
        }
        // SAFETY: This releases the reference acquired for the queue entry.
        unsafe { bindings::put_task_struct(task) };
        node = next;
    }
}

/// Forwards a scheduler wake request through the direct task wakeup entry.
///
/// # Safety
///
/// `task` must remain live and satisfy the `try_to_wake_up()` contract.
#[cfg(CONFIG_RUST_SCHED_WAKE_API)]
unsafe fn wake_task(task: *mut Task, state: u32, wake_flags: c_int) -> c_int {
    // SAFETY: The caller guarantees the task and wake-entry contracts.
    #[cfg(CONFIG_RUST_SCHED_TRY_WAKEUP)]
    return unsafe { try_to_wake_up(task, state, wake_flags) };
    // SAFETY: The caller guarantees the task and wake-entry contracts.
    #[cfg(not(CONFIG_RUST_SCHED_TRY_WAKEUP))]
    return unsafe { bindings::try_to_wake_up(task, state, wake_flags) };
}

/// Returns whether a default wait-queue callback received supported flags.
#[cfg(CONFIG_RUST_SCHED_WAKE_API)]
fn default_wake_flags_valid(wake_flags: c_int) -> bool {
    wake_flags & !(WF_SYNC | WF_CURRENT_CPU) == 0
}

/// Wakes a specific process with the normal wake-state mask.
///
/// # Safety
///
/// `task` must remain live and satisfy the `wake_up_process()` contract.
#[cfg(CONFIG_RUST_SCHED_WAKE_API)]
#[export]
unsafe extern "C" fn wake_up_process(task: *mut Task) -> c_int {
    // SAFETY: The caller satisfies the direct wake-entry contract.
    unsafe { wake_task(task, TASK_NORMAL, 0) }
}

/// Wakes a process whose state matches the supplied mask.
///
/// # Safety
///
/// `task` must remain live and satisfy the `wake_up_state()` contract.
#[cfg(CONFIG_RUST_SCHED_WAKE_API)]
#[export]
unsafe extern "C" fn wake_up_state(task: *mut Task, state: u32) -> c_int {
    // SAFETY: The caller satisfies the direct wake-entry contract.
    unsafe { wake_task(task, state, 0) }
}

/// Wakes the task associated with a default wait-queue entry.
///
/// # Safety
///
/// `entry` must point to a valid wait-queue entry whose private task pointer
/// remains live across the call.
#[cfg(CONFIG_RUST_SCHED_WAKE_API)]
#[export]
unsafe extern "C" fn default_wake_function(
    entry: *mut WaitQueueEntry,
    mode: u32,
    wake_flags: c_int,
    _key: *mut core::ffi::c_void,
) -> c_int {
    if !default_wake_flags_valid(wake_flags) {
        // SAFETY: The helper only reports the invalid callback flags.
        unsafe { bindings::rust_helper_sched_wake_api_warn_invalid() };
    }

    // SAFETY: The caller guarantees a valid entry and a live private task.
    let task = unsafe { (*entry).private.cast::<Task>() };
    // SAFETY: The entry contract supplies the direct wake-entry guarantee.
    unsafe { wake_task(task, mode, wake_flags) }
}

/// Selects default wait-queue callback flag validity for KUnit.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_WAKE_API))]
#[export]
extern "C" fn rust_sched_wake_api_default_flags_select(wake_flags: c_int) -> bool {
    default_wake_flags_valid(wake_flags)
}

/// Reads the current task wake state.
///
/// # Safety
///
/// `task` must remain live while this function reads its state field.
#[cfg(CONFIG_RUST_SCHED_WAKE_STATE)]
unsafe fn task_state(task: *const Task) -> u32 {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // load so this has the single-read behavior of the C scalar access.
    unsafe { core::ptr::addr_of!((*task).__state).read_volatile() }
}

/// Reads the saved task wake state.
///
/// # Safety
///
/// `task` must remain live while this function reads its saved-state field.
#[cfg(CONFIG_RUST_SCHED_WAKE_STATE)]
unsafe fn task_saved_state(task: *const Task) -> u32 {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // load so this has the single-read behavior of the C scalar access.
    unsafe { core::ptr::addr_of!((*task).saved_state).read_volatile() }
}

/// Publishes the saved task wake state.
///
/// # Safety
///
/// `task` must remain live and the caller must provide the serialization
/// required by the scheduler's saved-state protocol.
#[cfg(CONFIG_RUST_SCHED_WAKE_STATE)]
unsafe fn set_task_saved_state(task: *mut Task, state: u32) {
    // SAFETY: The caller guarantees that the task remains live and that the
    // saved-state update is serialized. Use a volatile store so this has the
    // single-store behavior of the C scalar access.
    unsafe { core::ptr::addr_of_mut!((*task).saved_state).write_volatile(state) };
}

/// Reads the scheduler's task runqueue membership state.
///
/// # Safety
///
/// `task` must remain live while this function reads its membership field.
#[cfg(any(
    CONFIG_RUST_SCHED_TTWU_RUNNABLE,
    CONFIG_RUST_SCHED_RQ_TRANSITION,
    CONFIG_RUST_SCHED_WAKE_PREEMPT
))]
unsafe fn task_on_rq_state(task: *mut Task) -> i8 {
    // SAFETY: The caller guarantees that the task remains live. The field has
    // one-byte alignment, and all other writers use the same atomic access.
    let state = unsafe { core::ptr::addr_of_mut!((*task).on_rq) }.cast::<i8>();
    // SAFETY: The pointer is valid, aligned, and all concurrent accesses are
    // atomic. Relaxed atomic load is the LKMM equivalent of READ_ONCE().
    unsafe { atomic_load(state, Relaxed) }
}

/// Returns whether a task is blocked on another task.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_TTWU_RUNNABLE)]
unsafe fn task_is_blocked(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // load so this has the single-read behavior of the C scalar access.
    unsafe { core::ptr::addr_of!((*task).is_blocked).read_volatile() != 0 }
}

/// Updates whether a task is blocked.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the task runqueue lock.
#[cfg(any(CONFIG_RUST_SCHED_TTWU_RUNNABLE, CONFIG_RUST_SCHED_TTWU_ACTIVATE))]
unsafe fn set_task_is_blocked(task: *mut Task, blocked: bool) {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // store so this has single-store visibility.
    unsafe { core::ptr::addr_of_mut!((*task).is_blocked).write_volatile(u8::from(blocked)) };
}

/// Publishes the running task state.
///
/// # Safety
///
/// `task` must remain live and the caller must serialize the state update.
#[cfg(any(CONFIG_RUST_SCHED_TTWU_RUNNABLE, CONFIG_RUST_SCHED_TTWU_ACTIVATE))]
unsafe fn set_task_running(task: *mut Task) {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // store so this has the single-store behavior of WRITE_ONCE().
    unsafe { core::ptr::addr_of_mut!((*task).__state).write_volatile(bindings::TASK_RUNNING) };
}

/// Publishes the waking task state.
///
/// # Safety
///
/// `task` must remain live and the caller must serialize the state update with
/// the task pi lock or disabled preemption.
#[cfg(CONFIG_RUST_SCHED_TRY_WAKEUP)]
unsafe fn set_task_waking(task: *mut Task) {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // store so this has the single-store behavior of WRITE_ONCE().
    unsafe { core::ptr::addr_of_mut!((*task).__state).write_volatile(bindings::TASK_WAKING) };
}

/// Reads the CPU from which a task was last woken.
///
/// # Safety
///
/// `task` must remain live and the caller must hold its pi lock.
#[cfg(CONFIG_RUST_SCHED_TRY_WAKEUP)]
unsafe fn task_wake_cpu(task: *const Task) -> c_int {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // load so this has the single-read behavior of the C field access.
    unsafe { core::ptr::addr_of!((*task).wake_cpu).read_volatile() }
}

/// Updates the CPU from which a task was last woken.
///
/// # Safety
///
/// `task` must remain live and the caller must hold its pi lock.
#[cfg(CONFIG_RUST_SCHED_TRY_WAKEUP)]
unsafe fn set_task_wake_cpu(task: *mut Task, cpu: c_int) {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // store so this has the single-store behavior of the C field update.
    unsafe { core::ptr::addr_of_mut!((*task).wake_cpu).write_volatile(cpu) };
}

/// Returns whether a task is currently running on a CPU.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_TTWU_RUNNABLE)]
unsafe fn task_on_cpu_state(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // load so this has the single-read behavior of the C scalar access.
    unsafe { core::ptr::addr_of!((*task).on_cpu).read_volatile() != 0 }
}

/// Acquire-loads whether a task is currently running on a CPU.
///
/// # Safety
///
/// `task` must remain live.
#[cfg(CONFIG_RUST_SCHED_TRY_WAKEUP)]
unsafe fn task_on_cpu_acquire(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live. The field has
    // one-byte alignment, and all other accesses use the same atomic access.
    let on_cpu = unsafe { core::ptr::addr_of_mut!((*task).on_cpu) }.cast::<i8>();
    // SAFETY: The pointer is valid, aligned, and all concurrent accesses are
    // atomic. Acquire matches smp_load_acquire().
    unsafe { atomic_load(on_cpu, Acquire) != 0 }
}

/// Returns whether a task has delayed scheduler state.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_TTWU_RUNNABLE)]
unsafe fn task_sched_delayed(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // load so this has the single-read behavior of the C scalar access.
    unsafe { core::ptr::addr_of!((*task).se.sched_delayed).read_volatile() != 0 }
}

/// Publishes the state update for a woken task.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the task runqueue lock.
#[cfg(any(CONFIG_RUST_SCHED_TTWU_RUNNABLE, CONFIG_RUST_SCHED_TTWU_ACTIVATE))]
unsafe fn publish_task_wakeup_state(task: *mut Task) {
    // SAFETY: The caller holds the task runqueue lock.
    unsafe { set_task_is_blocked(task, false) };
    // SAFETY: The caller holds the task runqueue lock.
    unsafe { set_task_running(task) };
}

/// Returns whether a task contributes to uninterruptible load.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
unsafe fn task_contributes_to_load(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live. The scheduler
    // serializes this bitfield with the task runqueue lock.
    unsafe { Task::sched_contributes_to_load_raw(task.cast_const()) != 0 }
}

/// Returns whether a task is waiting for I/O.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
unsafe fn task_in_iowait(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live. The scheduler
    // serializes this bitfield with the task runqueue lock.
    unsafe { Task::in_iowait_raw(task.cast_const()) != 0 }
}

/// Updates whether a task contributes to uninterruptible load.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_BLOCK_TASK)]
unsafe fn set_task_contributes_to_load(task: *mut Task, contributes_load: bool) {
    // SAFETY: The caller guarantees that the task remains live. The scheduler
    // serializes this bitfield with the task runqueue lock.
    unsafe {
        Task::set_sched_contributes_to_load_raw(task, u32::from(contributes_load));
    }
}

/// Returns whether a task is queued on a runqueue.
///
/// # Safety
///
/// `task` must remain live during the state check.
#[cfg(any(CONFIG_RUST_SCHED_TTWU_RUNNABLE, CONFIG_RUST_SCHED_WAKE_PREEMPT))]
unsafe fn task_on_rq_queued(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live.
    unsafe { task_on_rq_state(task) == TASK_ON_RQ_QUEUED }
}

/// Returns whether a task is migrating between runqueues.
///
/// # Safety
///
/// `task` must remain live during the state check.
#[cfg(CONFIG_RUST_SCHED_RQ_TRANSITION)]
unsafe fn task_on_rq_migrating(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live.
    unsafe { task_on_rq_state(task) == TASK_ON_RQ_MIGRATING }
}

/// Publishes scheduler task runqueue membership state.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RQ_TRANSITION)]
unsafe fn publish_task_on_rq(task: *mut Task, state: i8) {
    // SAFETY: The caller guarantees that the task remains live. The field has
    // one-byte alignment, and all other accesses use the same atomic access.
    let state_ptr = unsafe { core::ptr::addr_of_mut!((*task).on_rq) }.cast::<i8>();
    // SAFETY: The pointer is valid, aligned, and all concurrent accesses are
    // atomic. Relaxed atomic store is the LKMM equivalent of WRITE_ONCE().
    unsafe { atomic_store(state_ptr, state, Relaxed) };
    // SAFETY: The caller holds the runqueue lock and the task remains live.
    unsafe { bindings::rust_helper_sched_rq_assert_exclusive_writer(task) };
}

/// Classifies a task state against a requested wake mask.
#[cfg(CONFIG_RUST_SCHED_WAKE_STATE)]
fn state_match(task_state: u32, saved_state: u32, requested_state: u32) -> c_int {
    if task_state & requested_state != 0 {
        1
    } else if saved_state & requested_state != 0 {
        -1
    } else {
        0
    }
}

/// Returns the task-state match result while the task pi lock is held.
///
/// A positive result matches the task's current state. A negative result
/// matches its saved state and requires the caller to wait for a lock or
/// freezer restore. Zero means that the requested state did not match.
///
/// # Safety
///
/// `task` must remain live for the duration of the call.
#[cfg(CONFIG_RUST_SCHED_WAKE_STATE)]
unsafe fn task_state_match_locked(task: *const Task, state: u32) -> c_int {
    // SAFETY: The caller guarantees that the task remains live.
    let task_state = unsafe { task_state(task) };
    // SAFETY: The caller guarantees that the task remains live.
    let saved_state = unsafe { task_saved_state(task) };
    state_match(task_state, saved_state, state)
}

/// Matches a task state while serializing against RT-lock and freezer state.
///
/// # Safety
///
/// `task` must remain live for the duration of the call.
#[cfg(CONFIG_RUST_SCHED_WAKE_STATE)]
#[export]
unsafe extern "C" fn task_state_match(task: *mut Task, state: u32) -> c_int {
    // SAFETY: The helper acquires the task pi lock and returns its matching
    // interrupt state.
    let flags = unsafe { bindings::rust_helper_sched_pi_lock_irqsave(task) };
    // SAFETY: The task remains live and the pi lock is held.
    let matched = unsafe { task_state_match_locked(task.cast_const(), state) };
    // SAFETY: This releases the pi lock acquired above.
    unsafe { bindings::rust_helper_sched_pi_unlock_irqrestore(task, flags) };
    matched
}

/// Runs the scheduler wake-state match and updates the saved state.
///
/// A current-state match wakes the task. A saved-state match reports success
/// without waking the task and clears the saved state so a later lock restore
/// does not lose visibility of the wakeup.
///
/// # Safety
///
/// `task` must remain live and `success` must point to writable storage. The
/// caller must serialize access as required by `try_to_wake_up()`.
#[cfg(CONFIG_RUST_SCHED_WAKE_STATE)]
#[export]
unsafe extern "C" fn ttwu_state_match(task: *mut Task, state: u32, success: *mut c_int) -> bool {
    if cfg!(CONFIG_DEBUG_PREEMPT)
        && state & bindings::TASK_RTLOCK_WAIT != 0
        && state != bindings::TASK_RTLOCK_WAIT
    {
        // SAFETY: The helper only reports the invalid wake mask.
        unsafe { bindings::rust_helper_sched_warn_ttwu_state(state) };
    }

    // SAFETY: The caller guarantees that the task remains live.
    let matched = unsafe { task_state_match_locked(task.cast_const(), state) };
    // SAFETY: The caller guarantees writable success storage.
    unsafe { *success = c_int::from(matched != 0) };

    if matched < 0 {
        // SAFETY: The caller provides the serialization required by the
        // scheduler's saved-state protocol.
        unsafe { set_task_saved_state(task, bindings::TASK_RUNNING) };
    }

    matched > 0
}

/// Returns the state-match result for the wake-state KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_WAKE_STATE))]
#[export]
extern "C" fn rust_sched_state_match_select(
    task_state: u32,
    saved_state: u32,
    requested_state: u32,
) -> c_int {
    state_match(task_state, saved_state, requested_state)
}

/// Implements the task-runqueue-locked runnable wake path.
///
/// Rust owns the ordering of the queued check, clock update, delayed enqueue,
/// proxy return, preemption decision, and wake-state publication.
///
/// # Safety
///
/// `task` must remain live, `rq` must be its current runqueue, and the caller
/// must hold the task runqueue lock required by `ttwu_runnable()`.
#[cfg(CONFIG_RUST_SCHED_TTWU_RUNNABLE)]
unsafe fn ttwu_runnable_locked(rq: *mut Rq, task: *mut Task, wake_flags: c_int) -> c_int {
    // SAFETY: The caller holds the task runqueue lock.
    if !unsafe { task_on_rq_queued(task) } {
        return 0;
    }

    // SAFETY: The caller holds the task runqueue lock.
    unsafe { bindings::update_rq_clock(rq) };

    // SAFETY: The caller holds the task runqueue lock.
    if unsafe { task_is_blocked(task) } {
        // SAFETY: The caller holds the task runqueue lock.
        if unsafe { task_sched_delayed(task) } {
            // SAFETY: The task is queued on this runqueue and the caller holds
            // the runqueue lock.
            unsafe { bindings::enqueue_task(rq, task, ENQUEUE_NOCLOCK | ENQUEUE_DELAYED) };
        }

        // SAFETY: The caller holds the task runqueue lock.
        if unsafe { bindings::rust_helper_sched_ttwu_proxy_return(rq, task) } {
            return 0;
        }
    }

    // SAFETY: The caller holds the task runqueue lock.
    if !unsafe { task_on_cpu_state(task) } {
        // SAFETY: The caller holds the task runqueue lock.
        unsafe { ttwu_wakeup_preempt(rq, task, wake_flags) };
    }

    // SAFETY: The caller holds the task runqueue lock.
    unsafe { publish_task_wakeup_state(task) };
    // SAFETY: The task state is published and the task remains live.
    unsafe { bindings::rust_helper_sched_ttwu_trace_wakeup(task) };
    1
}

/// Handles a queued wake target.
///
/// # Safety
///
/// `task` must remain live and the caller must hold `task->pi_lock`, or must
/// disable preemption when `task` is current.
#[cfg(CONFIG_RUST_SCHED_TTWU_RUNNABLE)]
#[export]
unsafe extern "C" fn ttwu_runnable(task: *mut Task, wake_flags: c_int) -> c_int {
    let mut storage = [0_usize; RQ_FLAGS_STORAGE_WORDS];
    let rf = storage.as_mut_ptr().cast::<RqFlags>();
    // SAFETY: The caller satisfies the pi-lock or preemption contract. The
    // helper initializes `rf` and acquires the task runqueue lock.
    let rq = unsafe { bindings::rust_helper_sched_ttwu_lock(task, rf) };
    // SAFETY: The helper acquired the runqueue lock and initialized `rf`.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_resched_assert_locked(rq)
    };
    // SAFETY: The runqueue lock protects the task and its runqueue state.
    let ret = unsafe { ttwu_runnable_locked(rq, task, wake_flags) };
    // SAFETY: This releases the runqueue lock acquired above with the matching
    // lock context.
    unsafe { bindings::rust_helper_sched_ttwu_unlock(rq, task, rf) };
    ret
}

/// Returns the scalar task flags used by the runnable wake path.
///
/// # Safety
///
/// `task` must remain live. The KUnit caller uses an otherwise unused task.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_TTWU_RUNNABLE))]
#[export]
unsafe extern "C" fn rust_sched_ttwu_task_flags_select(task: *mut Task) -> u32 {
    let mut flags = 0;

    // SAFETY: The caller provides a live task.
    if unsafe { task_is_blocked(task) } {
        flags |= bindings::RUST_SCHED_TTWU_TASK_IS_BLOCKED;
    }
    // SAFETY: The caller provides a live task.
    if unsafe { task_on_cpu_state(task) } {
        flags |= bindings::RUST_SCHED_TTWU_TASK_ON_CPU;
    }
    // SAFETY: The caller provides a live task.
    if unsafe { task_sched_delayed(task) } {
        flags |= bindings::RUST_SCHED_TTWU_TASK_DELAYED;
    }

    flags
}

/// Returns the flags used for delayed runnable enqueue.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_TTWU_RUNNABLE))]
#[export]
extern "C" fn rust_sched_ttwu_delayed_enqueue_flags_select() -> c_int {
    ENQUEUE_NOCLOCK | ENQUEUE_DELAYED
}

/// Publishes the wake state for the scheduler KUnit test.
///
/// # Safety
///
/// `task` must remain live. The KUnit caller uses an otherwise unused task.
#[cfg(all(
    CONFIG_KUNIT,
    any(CONFIG_RUST_SCHED_TTWU_RUNNABLE, CONFIG_RUST_SCHED_TTWU_ACTIVATE)
))]
#[export]
unsafe extern "C" fn rust_sched_ttwu_wakeup_state_select(task: *mut Task) {
    // SAFETY: The caller provides a live task with exclusive access.
    unsafe { publish_task_wakeup_state(task) };
}

#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
const ACTIVATE_DEC_LOAD: u32 = 0x01;
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
const ACTIVATE_RQ_SELECTED: u32 = 0x02;
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
const ACTIVATE_MIGRATED: u32 = 0x04;
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
const ACTIVATE_IO_WAIT: u32 = 0x08;
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
const WF_MIGRATED: c_int = bindings::RUST_SCHED_WF_MIGRATED as c_int;
#[cfg(any(CONFIG_RUST_SCHED_TTWU_ACTIVATE, CONFIG_RUST_SCHED_SELECT_TASK_RQ))]
const WF_RQ_SELECTED: c_int = bindings::RUST_SCHED_WF_RQ_SELECTED as c_int;
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
const SELECT_TASK_RQ_CLASS: u32 = bindings::RUST_SCHED_SELECT_TASK_RQ_CLASS;
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
const SELECT_TASK_RQ_SINGLE: u32 = bindings::RUST_SCHED_SELECT_TASK_RQ_SINGLE;
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
const ENQUEUE_WAKEUP: c_int = bindings::RUST_SCHED_ENQUEUE_WAKEUP as c_int;
#[cfg(any(
    CONFIG_RUST_SCHED_TTWU_RUNNABLE,
    CONFIG_RUST_SCHED_TTWU_ACTIVATE,
    CONFIG_RUST_SCHED_RQ_OPS
))]
const ENQUEUE_NOCLOCK: c_int = bindings::RUST_SCHED_ENQUEUE_NOCLOCK as c_int;
#[cfg(CONFIG_RUST_SCHED_TTWU_RUNNABLE)]
const ENQUEUE_DELAYED: c_int = bindings::RUST_SCHED_ENQUEUE_DELAYED as c_int;
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
const ENQUEUE_RQ_SELECTED: c_int = bindings::RUST_SCHED_ENQUEUE_RQ_SELECTED as c_int;
#[cfg(any(CONFIG_RUST_SCHED_TTWU_ACTIVATE, CONFIG_RUST_SCHED_RQ_TRANSITION))]
const ENQUEUE_MIGRATED: c_int = bindings::RUST_SCHED_ENQUEUE_MIGRATED as c_int;
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
const ENQUEUE_RESTORE: c_int = bindings::RUST_SCHED_ENQUEUE_RESTORE as c_int;
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
const DEQUEUE_SAVE: c_int = bindings::RUST_SCHED_DEQUEUE_SAVE as c_int;
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
const DEQUEUE_NOCLOCK: c_int = bindings::RUST_SCHED_DEQUEUE_NOCLOCK as c_int;
#[cfg(any(CONFIG_RUST_SCHED_TTWU_RUNNABLE, CONFIG_RUST_SCHED_WAKE_IF_IDLE))]
const RQ_FLAGS_STORAGE_WORDS: usize =
    (bindings::RQ_FLAGS_SIZE as usize).div_ceil(core::mem::size_of::<usize>());

/// Returns a pointer to the runqueue's uninterruptible task count.
///
/// # Safety
///
/// `rq` must remain live and point to the start of a C `struct rq`.
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
unsafe fn rq_uninterruptible_ptr(rq: *mut Rq) -> *mut c_ulong {
    // SAFETY: The generated offset comes from `offsetof(struct rq,
    // nr_uninterruptible)` and the caller provides the live base pointer.
    unsafe {
        rq.cast::<u8>()
            .add(bindings::RQ_nr_uninterruptible as usize)
            .cast()
    }
}

/// Decrements the runqueue's uninterruptible task count.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
unsafe fn dec_rq_uninterruptible(rq: *mut Rq) {
    // SAFETY: The caller guarantees that the runqueue remains live and locked.
    let count = unsafe { rq_uninterruptible_ptr(rq) };
    // SAFETY: The runqueue lock serializes this read-modify-write sequence.
    let value = unsafe { count.read_volatile() };
    // SAFETY: The runqueue lock remains held and the field is writable.
    unsafe { count.write_volatile(value.wrapping_sub(1)) };
}

/// Returns a pointer to the runqueue's I/O wait count.
///
/// # Safety
///
/// `rq` must remain live and point to the start of a C `struct rq`.
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
unsafe fn rq_iowait_ptr(rq: *mut Rq) -> *mut i32 {
    // SAFETY: The generated offset comes from `offsetof(struct rq, nr_iowait)`
    // and the caller provides the live base pointer.
    unsafe { rq.cast::<u8>().add(bindings::RQ_nr_iowait as usize).cast() }
}

/// Decrements the runqueue's I/O wait count.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
unsafe fn dec_rq_iowait(rq: *mut Rq) {
    // SAFETY: The caller guarantees that the runqueue remains live and locked.
    let count = unsafe { rq_iowait_ptr(rq) };
    // SAFETY: The generated offset points to a live `atomic_t`, and all access
    // to the counter is atomic.
    unsafe { Atomic::from_ptr(count) }.fetch_sub(1, Relaxed);
}

/// Returns the task's optional scheduling-class wake callback.
///
/// # Safety
///
/// `task` must remain live and its scheduling class must remain valid.
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
unsafe fn task_woken_callback(task: *mut Task) -> Option<TaskWokenCallback> {
    // SAFETY: The caller guarantees that the task and its class are live.
    let class = unsafe { core::ptr::addr_of!((*task).sched_class).read_volatile() };
    // SAFETY: The generated offset comes from
    // `offsetof(struct sched_class, task_woken)`.
    let callback = unsafe {
        class
            .cast::<u8>()
            .add(bindings::SCHED_CLASS_task_woken as usize)
            .cast::<Option<TaskWokenCallback>>()
    };
    // SAFETY: The generated offset points to the optional callback field.
    unsafe { callback.read_volatile() }
}

/// Reads a task pointer from the generated runqueue field offset.
///
/// # Safety
///
/// `rq` must remain live and the offset must name a live task pointer field.
#[cfg(any(
    CONFIG_RUST_SCHED_WAKE_PREEMPT,
    CONFIG_RUST_SCHED_RESCHED_CURR,
    CONFIG_RUST_SCHED_WAKE_IF_IDLE,
    CONFIG_RUST_SCHED_CLASS_TRANSITION,
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK
))]
unsafe fn rq_task_pointer(rq: *mut Rq, offset: u32) -> *mut Task {
    // SAFETY: The generated offset identifies the requested pointer field in
    // the live runqueue. Use a volatile load to match the C field access.
    unsafe {
        rq.cast::<u8>()
            .add(offset as usize)
            .cast::<*mut Task>()
            .read_volatile()
    }
}

/// Reads the current thread-info flags of a task.
///
/// # Safety
///
/// `task` must remain live while this function reads its thread flags.
#[cfg(any(CONFIG_RUST_SCHED_WAKE_PREEMPT, CONFIG_RUST_SCHED_RESCHED_CURR))]
unsafe fn task_thread_flags(task: *mut Task) -> c_ulong {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // load so this has the read behavior of the C thread-flag check.
    unsafe { core::ptr::addr_of!((*task).thread_info.flags).read_volatile() }
}

/// Reads the selected scheduling class from the runqueue.
///
/// # Safety
///
/// `rq` must remain live and the caller must provide the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
unsafe fn rq_next_class(rq: *mut Rq) -> *mut bindings::sched_class {
    // SAFETY: The generated offset identifies the selected class field in the
    // live runqueue. Use a volatile load to match the C field access.
    unsafe {
        rq.cast::<u8>()
            .add(bindings::RQ_next_class as usize)
            .cast::<*mut bindings::sched_class>()
            .read_volatile()
    }
}

/// Publishes the selected scheduling class on the runqueue.
///
/// # Safety
///
/// `rq` and `class` must remain live and the caller must hold the runqueue
/// lock.
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
unsafe fn set_rq_next_class(rq: *mut Rq, class: *mut bindings::sched_class) {
    // SAFETY: The generated offset identifies the selected class field. The
    // caller holds the runqueue lock during the volatile store.
    unsafe {
        rq.cast::<u8>()
            .add(bindings::RQ_next_class as usize)
            .cast::<*mut bindings::sched_class>()
            .write_volatile(class);
    }
}

/// Reads the scheduling class of a task.
///
/// # Safety
///
/// `task` must remain live and the caller must hold `task->pi_lock` or the
/// task's runqueue lock to keep the scheduling class stable.
#[cfg(any(
    CONFIG_RUST_SCHED_WAKE_PREEMPT,
    CONFIG_RUST_SCHED_SELECT_TASK_RQ,
    CONFIG_RUST_SCHED_RQ_OPS,
    CONFIG_RUST_SCHED_CLASS_TRANSITION,
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK
))]
unsafe fn task_sched_class(task: *mut Task) -> *const bindings::sched_class {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // load to match the C field access.
    unsafe { core::ptr::addr_of!((*task).sched_class).read_volatile() }
}

/// Reads the number of CPUs on which a task may run.
///
/// # Safety
///
/// `task` must remain live and the caller must hold `task->pi_lock`.
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
unsafe fn task_nr_cpus_allowed(task: *const Task) -> c_int {
    // SAFETY: The caller guarantees that the task remains live. The affinity
    // count is stable under the task pi lock.
    unsafe { core::ptr::addr_of!((*task).nr_cpus_allowed).read_volatile() }
}

/// Reads whether migration is disabled for a task.
///
/// # Safety
///
/// `task` must remain live and the caller must hold `task->pi_lock`.
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
unsafe fn task_migration_disabled(task: *const Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live. The migration
    // state is stable under the task pi lock.
    unsafe { core::ptr::addr_of!((*task).migration_disabled).read_volatile() != 0 }
}

/// Reads the CPU affinity mask pointer of a task.
///
/// # Safety
///
/// `task` must remain live and the caller must hold `task->pi_lock`.
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
unsafe fn task_cpus_ptr(task: *const Task) -> *const Cpumask {
    // SAFETY: The caller guarantees that the task remains live. The affinity
    // pointer is stable under the task pi lock.
    unsafe { core::ptr::addr_of!((*task).cpus_ptr).read_volatile() }
}

/// Reads the scheduling-class task CPU selection callback.
///
/// # Safety
///
/// `task` and its scheduling class must remain live, and the caller must hold
/// `task->pi_lock`.
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
unsafe fn task_select_task_rq_callback(task: *mut Task) -> SelectTaskRqCallback {
    // SAFETY: The caller guarantees that the task and class remain live.
    let class = unsafe { task_sched_class(task) };
    // SAFETY: The generated offset identifies the non-optional callback field
    // in the live scheduling class.
    unsafe {
        class
            .cast::<u8>()
            .add(bindings::SCHED_CLASS_select_task_rq as usize)
            .cast::<SelectTaskRqCallback>()
            .read_volatile()
    }
}

/// Selects the production task CPU selection path.
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
fn select_task_rq_path(nr_cpus_allowed: c_int, migration_disabled: bool) -> u32 {
    if nr_cpus_allowed > 1 && !migration_disabled {
        SELECT_TASK_RQ_CLASS
    } else {
        SELECT_TASK_RQ_SINGLE
    }
}

/// Selects the task CPU selection path for a task.
///
/// # Safety
///
/// `task` must remain live and the caller must hold `task->pi_lock`.
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
unsafe fn select_task_rq_path_for_task(task: *const Task) -> u32 {
    // SAFETY: The caller provides the task pi lock.
    let nr_cpus_allowed = unsafe { task_nr_cpus_allowed(task) };
    // SAFETY: The caller provides the task pi lock.
    let migration_disabled = unsafe { task_migration_disabled(task) };

    select_task_rq_path(nr_cpus_allowed, migration_disabled)
}

/// Selects a task CPU with the supplied scheduling-class callback.
///
/// # Safety
///
/// `task` must remain live. A callback must remain live when `path` selects
/// the scheduling-class path. The caller must hold `task->pi_lock` and provide
/// a valid `wake_flags` pointer.
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
unsafe fn select_task_rq_with_callback(
    task: *mut Task,
    cpu: c_int,
    wake_flags: *mut c_int,
    path: u32,
    callback: Option<SelectTaskRqCallback>,
) -> c_int {
    let mut selected = if path == SELECT_TASK_RQ_CLASS {
        // SAFETY: The caller guarantees that a class-path selection provides
        // a live callback.
        let callback = unsafe { callback.unwrap_unchecked() };
        // SAFETY: The caller provides a valid wake-flags pointer.
        let flags = unsafe { wake_flags.read_volatile() };
        // SAFETY: The caller guarantees that the callback follows the
        // scheduling-class contract.
        let selected = unsafe { callback(task, cpu, flags) };
        // SAFETY: The caller provides a valid wake-flags pointer.
        let flags = unsafe { wake_flags.read_volatile() };
        // Preserve the C operation order: select the CPU, then publish that
        // the scheduling-class callback ran.
        // SAFETY: The caller provides a valid wake-flags pointer.
        unsafe { wake_flags.write_volatile(flags | WF_RQ_SELECTED) };
        selected
    } else {
        // SAFETY: The caller provides the task pi lock.
        let mask = unsafe { task_cpus_ptr(task) };
        // SAFETY: The pi lock keeps the affinity mask live and stable.
        unsafe { bindings::rust_helper_sched_select_task_rq_cpumask_any(mask) }
    };

    // SAFETY: The task and selected CPU state remain live under the pi lock.
    if !unsafe { bindings::rust_helper_sched_select_task_rq_cpu_allowed(task, selected) } {
        // SAFETY: The task and its current CPU remain live under the pi lock.
        let task_cpu = unsafe { bindings::rust_helper_sched_select_task_rq_task_cpu(task) };
        // SAFETY: The caller provides the task pi lock required by fallback
        // placement.
        selected = unsafe { bindings::rust_helper_sched_select_task_rq_fallback(task_cpu, task) };
    }

    selected
}

/// Implements the production task CPU selection entry point.
///
/// # Safety
///
/// `task` must remain live, the caller must hold `task->pi_lock`, and
/// `wake_flags` must point to writable storage.
#[cfg(CONFIG_RUST_SCHED_SELECT_TASK_RQ)]
#[export]
unsafe extern "C" fn select_task_rq(task: *mut Task, cpu: c_int, wake_flags: *mut c_int) -> c_int {
    // SAFETY: The caller holds the task pi lock.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_select_task_rq_assert_locked(task)
    };
    // SAFETY: The caller satisfies the task pi-lock contract.
    let path = unsafe { select_task_rq_path_for_task(task) };
    let callback = if path == SELECT_TASK_RQ_CLASS {
        // SAFETY: The caller satisfies the task and scheduling-class
        // contracts.
        Some(unsafe { task_select_task_rq_callback(task) })
    } else {
        None
    };
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { select_task_rq_with_callback(task, cpu, wake_flags, path, callback) }
}

/// Implements the production task wakeup entry point.
///
/// Rust owns the preemption-disabled region, current-task and pi-lock paths,
/// state-match retry, runnable wake, on-CPU wait, CPU selection, migration,
/// wake-list attempt, final queue decision, and lock release ordering.
///
/// # Safety
///
/// `task` must remain live during the call. The caller must satisfy
/// `try_to_wake_up()`.
#[cfg(CONFIG_RUST_SCHED_TRY_WAKEUP)]
#[export]
unsafe extern "C" fn try_to_wake_up(task: *mut Task, state: u32, mut wake_flags: c_int) -> c_int {
    let mut success = 0;
    wake_flags |= WF_TTWU;

    // SAFETY: The helper changes only the preemption count.
    unsafe { bindings::rust_helper_sched_try_wakeup_preempt_disable() };

    // SAFETY: The task pointer and current task remain live for the complete
    // preemption-disabled region.
    if task == unsafe { bindings::get_current() } {
        // SAFETY: The caller and current-task path satisfy the blocked-state
        // serialization contract.
        unsafe { bindings::rust_helper_sched_try_wakeup_current_preamble(task) };

        // SAFETY: Disabled preemption serializes the current task's state.
        if unsafe { ttwu_state_match(task, state, &mut success) } {
            // SAFETY: The current task state matched and remains live.
            unsafe { bindings::rust_helper_sched_try_wakeup_trace_waking(task) };
            // SAFETY: Disabled preemption serializes the wake-state update.
            unsafe { publish_task_wakeup_state(task) };
            // SAFETY: The wake state is published and the task remains live.
            unsafe { bindings::rust_helper_sched_ttwu_trace_wakeup(task) };
        }
    } else {
        // SAFETY: The helper acquires the task pi lock and returns its matching
        // interrupt state.
        let irq_flags = unsafe { bindings::rust_helper_sched_pi_lock_irqsave(task) };

        // SAFETY: The helper emits the barrier paired with the spinlock
        // acquisition and the task remains live.
        unsafe { bindings::rust_helper_sched_try_wakeup_mb_after_spinlock() };

        // SAFETY: The task pi lock is held and enables the state-match retry.
        if unsafe { ttwu_state_match(task, state, &mut success) } {
            // SAFETY: The task state matched and remains live.
            unsafe { bindings::rust_helper_sched_try_wakeup_trace_waking(task) };

            // SAFETY: This read barrier orders the state check before the
            // runqueue membership load.
            unsafe { bindings::rust_helper_sched_try_wakeup_rmb() };

            let mut wake_done = false;
            // SAFETY: The task pi lock keeps the task and its runqueue
            // membership stable across the runnable path.
            if unsafe { task_on_rq_state(task) } != 0
                // SAFETY: The task pi lock keeps the task and its runqueue
                // membership stable across the runnable path.
                && unsafe { ttwu_runnable(task, wake_flags) } != 0
            {
                wake_done = true;
            }

            if !wake_done {
                // SAFETY: This acquire barrier follows the failed runnable
                // control dependency and preserves schedule() ordering.
                unsafe {
                    bindings::rust_helper_sched_try_wakeup_acquire_after_ctrl_dep();
                }
                // SAFETY: The task pi lock serializes this state update.
                unsafe { set_task_waking(task) };

                // SAFETY: The task remains live and the acquire load matches
                // the scheduler's release store.
                if unsafe { task_on_cpu_acquire(task) }
                    // SAFETY: The task pi lock keeps the task and its current
                    // CPU stable across the wake-list attempt.
                    && unsafe {
                        let cpu = bindings::rust_helper_sched_select_task_rq_task_cpu(task);
                        bindings::rust_helper_sched_try_wakeup_queue_wakelist(task, cpu, wake_flags)
                    }
                {
                    wake_done = true;
                }

                if !wake_done {
                    // SAFETY: The helper waits for the previous CPU to stop
                    // referencing the task.
                    unsafe { bindings::rust_helper_sched_try_wakeup_wait_on_cpu(task) };

                    // SAFETY: The caller holds the task pi lock and the task
                    // remains live.
                    let cpu = unsafe { select_task_rq(task, task_wake_cpu(task), &mut wake_flags) };
                    // SAFETY: The task remains live under the pi lock.
                    let task_cpu =
                        unsafe { bindings::rust_helper_sched_select_task_rq_task_cpu(task) };

                    if task_cpu != cpu {
                        // SAFETY: The task remains live under the pi lock.
                        if unsafe { task_in_iowait(task) } {
                            // SAFETY: The helper completes I/O wait accounting.
                            unsafe {
                                bindings::rust_helper_sched_ttwu_delayacct_blkio_end(task);
                            }
                            // SAFETY: The task remains live under the pi lock.
                            let rq =
                                unsafe { bindings::rust_helper_sched_try_wakeup_task_rq(task) };
                            // SAFETY: The runqueue remains live under the pi
                            // lock and the I/O wait count is atomic.
                            unsafe { dec_rq_iowait(rq) };
                        }

                        wake_flags |= WF_MIGRATED;
                        // SAFETY: The task remains live under the pi lock.
                        unsafe {
                            bindings::rust_helper_sched_try_wakeup_psi_dequeue(task);
                            bindings::set_task_cpu(task, cpu as u32);
                        }
                    } else {
                        // SAFETY: The task remains live under the pi lock.
                        let wake_cpu = unsafe { task_wake_cpu(task) };
                        if cpu != wake_cpu {
                            // SAFETY: The task remains live under the pi lock.
                            unsafe { set_task_wake_cpu(task, cpu) };
                        }
                    }

                    // SAFETY: The task remains live and the selected runqueue
                    // becomes stable under the pi lock.
                    unsafe {
                        bindings::rust_helper_sched_try_wakeup_queue(task, cpu, wake_flags);
                    }
                }
            }
        }

        // SAFETY: This releases the pi lock acquired above with the matching
        // interrupt state.
        unsafe { bindings::rust_helper_sched_pi_unlock_irqrestore(task, irq_flags) };
    }

    if success != 0 {
        // SAFETY: The task remains live and the helper updates only scheduler
        // statistics.
        unsafe {
            bindings::rust_helper_sched_try_wakeup_stat(
                task,
                bindings::rust_helper_sched_select_task_rq_task_cpu(task),
                wake_flags,
            );
        }
    }

    // SAFETY: This enables preemption inside the original scope. The helper
    // may run pending reschedule work.
    unsafe { bindings::rust_helper_sched_try_wakeup_preempt_enable() };
    success
}

/// Selects the task CPU routing path for KUnit.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_SELECT_TASK_RQ))]
#[export]
extern "C" fn rust_sched_select_task_rq_path_select(
    nr_cpus_allowed: c_int,
    migration_disabled: bool,
) -> u32 {
    select_task_rq_path(nr_cpus_allowed, migration_disabled)
}

/// Runs task CPU selection with a KUnit callback.
///
/// # Safety
///
/// `task` and `callback` must remain live. The caller must hold
/// `task->pi_lock`.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_SELECT_TASK_RQ))]
#[export]
unsafe extern "C" fn rust_sched_select_task_rq_test(
    task: *mut Task,
    cpu: c_int,
    wake_flags: *mut c_int,
    callback: Option<SelectTaskRqCallback>,
) -> c_int {
    // SAFETY: The caller satisfies the test entry-point task pi-lock
    // contract.
    let path = unsafe { select_task_rq_path_for_task(task) };
    // SAFETY: The caller satisfies the test entry-point contract.
    unsafe { select_task_rq_with_callback(task, cpu, wake_flags, path, callback) }
}

/// Selects the conditional enqueue actions.
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
fn enqueue_task_plan(flags: c_int, core_enabled: bool) -> u32 {
    let mut plan = 0;

    if flags & ENQUEUE_NOCLOCK == 0 {
        plan |= RQ_OP_UPDATE_CLOCK;
    }
    if flags & ENQUEUE_RESTORE == 0 {
        plan |= RQ_OP_INFO;
    }
    if core_enabled {
        plan |= RQ_OP_CORE;
    }

    plan
}

/// Selects the conditional dequeue actions.
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
fn dequeue_task_plan(flags: c_int, core_enabled: bool) -> u32 {
    let mut plan = 0;

    if core_enabled {
        plan |= RQ_OP_CORE;
    }
    if flags & DEQUEUE_NOCLOCK == 0 {
        plan |= RQ_OP_UPDATE_CLOCK;
    }
    if flags & DEQUEUE_SAVE == 0 {
        plan |= RQ_OP_INFO;
    }

    plan
}

/// Returns the conditional enqueue action bits for the scheduler KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_RQ_OPS))]
#[export]
extern "C" fn rust_sched_enqueue_task_plan_select(flags: c_int, core_enabled: bool) -> u32 {
    enqueue_task_plan(flags, core_enabled)
}

/// Returns the conditional dequeue action bits for the scheduler KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_RQ_OPS))]
#[export]
extern "C" fn rust_sched_dequeue_task_plan_select(flags: c_int, core_enabled: bool) -> u32 {
    dequeue_task_plan(flags, core_enabled)
}

/// Reads a task's scheduling-class enqueue callback.
///
/// # Safety
///
/// `task` and its scheduling class must remain live, and the caller must hold
/// the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
unsafe fn task_enqueue_task_callback(task: *mut Task) -> EnqueueTaskCallback {
    // SAFETY: The caller holds the task runqueue lock.
    let class = unsafe { task_sched_class(task) };
    // SAFETY: The generated offset identifies the required callback field.
    unsafe {
        class
            .cast::<u8>()
            .add(bindings::SCHED_CLASS_enqueue_task as usize)
            .cast::<EnqueueTaskCallback>()
            .read_volatile()
    }
}

/// Reads a task's scheduling-class dequeue callback.
///
/// # Safety
///
/// `task` and its scheduling class must remain live, and the caller must hold
/// the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
unsafe fn task_dequeue_task_callback(task: *mut Task) -> DequeueTaskCallback {
    // SAFETY: The caller holds the task runqueue lock.
    let class = unsafe { task_sched_class(task) };
    // SAFETY: The generated offset identifies the required callback field.
    unsafe {
        class
            .cast::<u8>()
            .add(bindings::SCHED_CLASS_dequeue_task as usize)
            .cast::<DequeueTaskCallback>()
            .read_volatile()
    }
}

/// Enqueues a task while its runqueue lock remains held.
///
/// # Safety
///
/// `rq` must remain live, `task` must be entering `rq`, and the caller must
/// hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
unsafe fn enqueue_task_locked(rq: *mut Rq, task: *mut Task, flags: c_int) {
    // SAFETY: The caller holds the runqueue lock.
    let core_enabled = unsafe { bindings::rust_helper_sched_rq_core_enabled(rq) };
    let plan = enqueue_task_plan(flags, core_enabled);

    if plan & RQ_OP_UPDATE_CLOCK != 0 {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::update_rq_clock(rq) };
    }
    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_sched_rq_enqueue_uclamp(rq, task, flags) };
    // SAFETY: The task and its scheduling class remain stable under the lock.
    let callback = unsafe { task_enqueue_task_callback(task) };
    // SAFETY: The scheduling-class callback runs with the runqueue lock held.
    unsafe { callback(rq, task, flags) };
    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_sched_rq_enqueue_psi(task, flags) };

    if plan & RQ_OP_INFO != 0 {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::rust_helper_sched_rq_enqueue_info(rq, task) };
    }
    if plan & RQ_OP_CORE != 0 {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::rust_helper_sched_rq_core_enqueue(rq, task) };
    }
}

/// Dequeues a task while its runqueue lock remains held.
///
/// # Safety
///
/// `rq` must remain live, `task` must belong to `rq`, and the caller must hold
/// the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
unsafe fn dequeue_task_locked(rq: *mut Rq, task: *mut Task, flags: c_int) -> bool {
    // SAFETY: The caller holds the runqueue lock.
    let core_enabled = unsafe { bindings::rust_helper_sched_rq_core_enabled(rq) };
    let plan = dequeue_task_plan(flags, core_enabled);

    if plan & RQ_OP_CORE != 0 {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::rust_helper_sched_rq_core_dequeue(rq, task, flags) };
    }
    if plan & RQ_OP_UPDATE_CLOCK != 0 {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::update_rq_clock(rq) };
    }
    if plan & RQ_OP_INFO != 0 {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::rust_helper_sched_rq_dequeue_info(rq, task) };
    }
    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_sched_rq_dequeue_psi(task, flags) };
    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_sched_rq_dequeue_uclamp(rq, task) };
    // SAFETY: The task and its scheduling class remain stable under the lock.
    let callback = unsafe { task_dequeue_task_callback(task) };
    // SAFETY: The scheduling-class callback runs with the runqueue lock held.
    unsafe { callback(rq, task, flags) }
}

/// Enqueues a task on a runqueue.
///
/// # Safety
///
/// `rq` must remain live, `task` must be entering `rq`, and the caller must
/// hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
#[export]
unsafe extern "C" fn enqueue_task(rq: *mut Rq, task: *mut Task, flags: c_int) {
    // SAFETY: The caller holds the runqueue lock.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_resched_assert_locked(rq)
    };
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { enqueue_task_locked(rq, task, flags) };
}

/// Dequeues a task from a runqueue.
///
/// # Safety
///
/// `rq` must remain live, `task` must belong to `rq`, and the caller must hold
/// the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RQ_OPS)]
#[export]
unsafe extern "C" fn dequeue_task(rq: *mut Rq, task: *mut Task, flags: c_int) -> bool {
    // SAFETY: The caller holds the runqueue lock.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_resched_assert_locked(rq)
    };
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { dequeue_task_locked(rq, task, flags) }
}

/// Selects the standalone put-prev actions.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
fn put_prev_task_plan(donor_matches: bool) -> u32 {
    let mut plan = CLASS_TRANSITION_PUT;

    if !donor_matches {
        plan |= CLASS_TRANSITION_WARN;
    }
    plan
}

/// Selects the complete put-prev and set-next actions.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
fn put_prev_set_next_task_plan(donor_matches: bool, same_task: bool) -> u32 {
    let mut plan = CLASS_TRANSITION_SERVER;

    if !donor_matches {
        plan |= CLASS_TRANSITION_WARN;
    }
    if !same_task {
        plan |= CLASS_TRANSITION_PUT | CLASS_TRANSITION_SET;
    }
    plan
}

/// Returns the standalone put-prev action bits for the scheduler KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_CLASS_TRANSITION))]
#[export]
extern "C" fn rust_sched_class_put_prev_plan_select(donor_matches: bool) -> u32 {
    put_prev_task_plan(donor_matches)
}

/// Returns the complete transition action bits for the scheduler KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_CLASS_TRANSITION))]
#[export]
extern "C" fn rust_sched_class_put_prev_set_next_plan_select(
    donor_matches: bool,
    same_task: bool,
) -> u32 {
    put_prev_set_next_task_plan(donor_matches, same_task)
}

/// Returns a task's deferred scheduling-server pointer.
///
/// # Safety
///
/// `task` must remain live and point to the start of a C `struct task_struct`.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
unsafe fn task_dl_server_ptr(task: *mut Task) -> *mut *mut core::ffi::c_void {
    // SAFETY: The generated offset comes from `offsetof(struct task_struct,
    // dl_server)` and the caller provides the live base pointer.
    unsafe {
        task.cast::<u8>()
            .add(bindings::TASK_STRUCT_dl_server as usize)
            .cast()
    }
}

/// Returns the runqueue's deferred scheduling-server pointer.
///
/// # Safety
///
/// `rq` must remain live and point to the start of a C `struct rq`.
#[cfg(any(
    CONFIG_RUST_SCHED_CLASS_TRANSITION,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK
))]
unsafe fn rq_dl_server_ptr(rq: *mut Rq) -> *mut *mut core::ffi::c_void {
    // SAFETY: The generated offset comes from
    // `offsetof(struct rq, dl_server)` and the caller provides the live base
    // pointer.
    unsafe { rq.cast::<u8>().add(bindings::RQ_dl_server as usize).cast() }
}

/// Reads a task's scheduling-class put-prev callback.
///
/// # Safety
///
/// `task` and its scheduling class must remain live, and the caller must hold
/// the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
unsafe fn task_put_prev_task_callback(task: *mut Task) -> PutPrevTaskCallback {
    // SAFETY: The caller holds the task runqueue lock.
    let class = unsafe { task_sched_class(task) };
    // SAFETY: The generated offset identifies the required callback field.
    unsafe {
        class
            .cast::<u8>()
            .add(bindings::SCHED_CLASS_put_prev_task as usize)
            .cast::<PutPrevTaskCallback>()
            .read_volatile()
    }
}

/// Reads a task's scheduling-class set-next callback.
///
/// # Safety
///
/// `task` and its scheduling class must remain live, and the caller must hold
/// the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
unsafe fn task_set_next_task_callback(task: *mut Task) -> SetNextTaskCallback {
    // SAFETY: The caller holds the task runqueue lock.
    let class = unsafe { task_sched_class(task) };
    // SAFETY: The generated offset identifies the required callback field.
    unsafe {
        class
            .cast::<u8>()
            .add(bindings::SCHED_CLASS_set_next_task as usize)
            .cast::<SetNextTaskCallback>()
            .read_volatile()
    }
}

/// Returns whether the runqueue donor matches a task.
///
/// # Safety
///
/// `rq` and `task` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
unsafe fn rq_donor_matches(rq: *mut Rq, task: *mut Task) -> bool {
    // SAFETY: The caller holds the runqueue lock.
    unsafe { rq_task_pointer(rq, bindings::RQ_donor) == task }
}

/// Moves the deferred scheduling server from the runqueue to the next task.
///
/// # Safety
///
/// The tasks and runqueue must remain live and the caller must hold the
/// runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
unsafe fn transfer_dl_server(rq: *mut Rq, prev: *mut Task, next: *mut Task) {
    // SAFETY: The caller guarantees that all three objects remain live.
    let prev_server = unsafe { task_dl_server_ptr(prev) };
    // SAFETY: The caller guarantees that all three objects remain live.
    let next_server = unsafe { task_dl_server_ptr(next) };
    // SAFETY: The caller guarantees that the runqueue remains live.
    let rq_server = unsafe { rq_dl_server_ptr(rq) };
    // SAFETY: The runqueue lock serializes access to the deferred server.
    let server = unsafe { rq_server.read() };

    // SAFETY: The runqueue lock serializes all three stores.
    unsafe {
        prev_server.write(core::ptr::null_mut());
        next_server.write(server);
        rq_server.write(core::ptr::null_mut());
    }
}

/// Runs put-prev for a task while its runqueue lock remains held.
///
/// # Safety
///
/// `rq` and `prev` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
unsafe fn put_prev_task_locked(rq: *mut Rq, prev: *mut Task) {
    // SAFETY: The caller holds the runqueue lock.
    let plan = put_prev_task_plan(unsafe { rq_donor_matches(rq, prev) });

    if plan & CLASS_TRANSITION_WARN != 0 {
        // SAFETY: Warning delivery remains in C.
        unsafe { bindings::rust_helper_sched_class_warn_donor_mismatch() };
    }
    // SAFETY: The task and its class remain stable under the runqueue lock.
    let callback = unsafe { task_put_prev_task_callback(prev) };
    // SAFETY: The callback runs with the runqueue lock held.
    unsafe { callback(rq, prev, core::ptr::null_mut()) };
}

/// Runs set-next for a task while its runqueue lock remains held.
///
/// # Safety
///
/// `rq` and `next` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
unsafe fn set_next_task_locked(rq: *mut Rq, next: *mut Task) {
    // SAFETY: The task and its class remain stable under the runqueue lock.
    let callback = unsafe { task_set_next_task_callback(next) };
    // SAFETY: The callback runs with the runqueue lock held.
    unsafe { callback(rq, next, false) };
}

/// Runs a complete scheduler-class transition under the runqueue lock.
///
/// # Safety
///
/// `rq`, `prev`, and `next` must remain live and the caller must hold the
/// runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
unsafe fn put_prev_set_next_task_locked(rq: *mut Rq, prev: *mut Task, next: *mut Task) {
    // SAFETY: The caller holds the runqueue lock.
    let donor_matches = unsafe { rq_donor_matches(rq, prev) };
    let plan = put_prev_set_next_task_plan(donor_matches, prev == next);

    if plan & CLASS_TRANSITION_WARN != 0 {
        // SAFETY: Warning delivery remains in C.
        unsafe { bindings::rust_helper_sched_class_warn_donor_mismatch() };
    }
    if plan & CLASS_TRANSITION_SERVER != 0 {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { transfer_dl_server(rq, prev, next) };
    }
    if prev == next {
        return;
    }
    // SAFETY: The task and its class remain stable under the runqueue lock.
    let put_callback = unsafe { task_put_prev_task_callback(prev) };
    // SAFETY: The callback runs with the runqueue lock held.
    unsafe { put_callback(rq, prev, next) };
    // SAFETY: The task and its class remain stable under the runqueue lock.
    let set_callback = unsafe { task_set_next_task_callback(next) };
    // SAFETY: The callback runs with the runqueue lock held.
    unsafe { set_callback(rq, next, true) };
}

/// Runs the production standalone put-prev operation.
///
/// # Safety
///
/// `rq` and `prev` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
#[export]
unsafe extern "C" fn put_prev_task(rq: *mut Rq, prev: *mut Task) {
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { put_prev_task_locked(rq, prev) };
}

/// Runs the production standalone set-next operation.
///
/// # Safety
///
/// `rq` and `next` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
#[export]
unsafe extern "C" fn set_next_task(rq: *mut Rq, next: *mut Task) {
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { set_next_task_locked(rq, next) };
}

/// Runs the production complete scheduler-class transition.
///
/// # Safety
///
/// `rq`, `prev`, and `next` must remain live and the caller must hold the
/// runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CLASS_TRANSITION)]
#[export]
unsafe extern "C" fn put_prev_set_next_task(rq: *mut Rq, prev: *mut Task, next: *mut Task) {
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { put_prev_set_next_task_locked(rq, prev, next) };
}

/// Selects the actions for one scheduler-class balance callback.
#[cfg(CONFIG_RUST_SCHED_PREV_BALANCE)]
fn prev_balance_plan(has_callback: bool, result: c_int) -> u32 {
    let mut plan = 0;

    if has_callback {
        plan |= BALANCE_CALL;
        if result != 0 {
            plan |= BALANCE_STOP;
        }
    }
    plan
}

/// Selects the active-class step after advancing to the next class slot.
#[cfg(any(
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK
))]
fn next_active_plan(scx_state: u32, at_fair: bool, at_ext: bool) -> u32 {
    let mut plan = NEXT_ACTIVE_ADVANCE;

    if scx_state & SCX_SWITCHED_ALL != 0 && at_fair {
        plan |= NEXT_ACTIVE_SKIP_FAIR;
    }
    if scx_state & SCX_ENABLED == 0 && at_ext {
        plan |= NEXT_ACTIVE_SKIP_EXT;
    }
    plan
}

/// Returns the action bits for one balance callback decision.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_PREV_BALANCE))]
#[export]
extern "C" fn rust_sched_prev_balance_plan_select(has_callback: bool, result: c_int) -> u32 {
    prev_balance_plan(has_callback, result)
}

/// Returns the action bits for one active-class step.
#[cfg(all(
    CONFIG_KUNIT,
    any(
        CONFIG_RUST_SCHED_PREV_BALANCE,
        CONFIG_RUST_SCHED_PICK_NEXT_TASK,
        CONFIG_RUST_SCHED_CORE_PICK_TASK
    )
))]
#[export]
extern "C" fn rust_sched_next_active_plan_select(
    scx_state: u32,
    at_fair: bool,
    at_ext: bool,
) -> u32 {
    next_active_plan(scx_state, at_fair, at_ext)
}

/// Reads the scheduling class of the runqueue donor.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold its runqueue lock.
#[cfg(any(CONFIG_RUST_SCHED_PREV_BALANCE, CONFIG_RUST_SCHED_PICK_NEXT_TASK))]
unsafe fn rq_donor_class(rq: *mut Rq) -> *const bindings::sched_class {
    // SAFETY: The caller holds the runqueue lock.
    let donor = unsafe { rq_task_pointer(rq, bindings::RQ_donor) };
    // SAFETY: The donor remains live and locked across the balance pass.
    unsafe { task_sched_class(donor) }
}

/// Reads an optional scheduling-class balance callback.
///
/// # Safety
///
/// `class` must remain live and refer to a complete `struct sched_class`.
#[cfg(CONFIG_RUST_SCHED_PREV_BALANCE)]
unsafe fn class_balance_callback(class: *const bindings::sched_class) -> Option<BalanceCallback> {
    // SAFETY: The generated offset identifies the optional callback field.
    unsafe {
        class
            .cast::<u8>()
            .add(bindings::SCHED_CLASS_balance as usize)
            .cast::<Option<BalanceCallback>>()
            .read_volatile()
    }
}

/// Advances to the next active scheduling class.
///
/// # Safety
///
/// `class` must refer to a class in the scheduler-class linker array.
#[cfg(any(
    CONFIG_RUST_SCHED_PREV_BALANCE,
    CONFIG_RUST_SCHED_PICK_NEXT_TASK,
    CONFIG_RUST_SCHED_CORE_PICK_TASK
))]
unsafe fn next_active_class(
    class: *const bindings::sched_class,
    fair_class: *const bindings::sched_class,
    ext_class: *const bindings::sched_class,
    class_size: usize,
) -> *const bindings::sched_class {
    // SAFETY: The caller stays within the scheduler-class linker array.
    let next = unsafe { class.cast::<u8>().add(class_size).cast() };
    // SAFETY: The generated state combines the two SCX static-key values.
    let scx_state = unsafe { bindings::rust_helper_sched_scx_state() };
    let plan = next_active_plan(scx_state, next == fair_class, next == ext_class);

    if plan & (NEXT_ACTIVE_SKIP_FAIR | NEXT_ACTIVE_SKIP_EXT) != 0 {
        // SAFETY: At most one active-class slot is skipped after this step.
        unsafe { next.cast::<u8>().add(class_size).cast() }
    } else {
        next
    }
}

/// Runs the previous-task balance pass under the runqueue lock.
///
/// # Safety
///
/// `rq` and `rf` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_PREV_BALANCE)]
unsafe fn prev_balance_locked(rq: *mut Rq, rf: *mut RqFlags) {
    // SAFETY: Fixed class anchors are immutable for the lifetime of the kernel.
    let fair_class = unsafe { bindings::rust_helper_sched_fair_class() };
    // SAFETY: The idle anchor is immutable for the lifetime of the kernel.
    let idle_class = unsafe { bindings::rust_helper_sched_idle_class() };
    // SAFETY: This accessor returns NULL when sched_ext is not configured.
    let ext_class = unsafe { bindings::rust_helper_sched_ext_class() };
    // SAFETY: The class size is a compile-time C constant.
    let class_size = unsafe { bindings::rust_helper_sched_class_size() } as usize;
    // SAFETY: The caller holds the runqueue lock.
    let mut class = unsafe { rq_donor_class(rq) };

    while class != idle_class {
        // SAFETY: The class remains in the immutable scheduling-class array.
        if let Some(callback) = unsafe { class_balance_callback(class) } {
            // SAFETY: The runqueue lock remains held across the callback.
            let result = unsafe { callback(rq, rf) };
            if prev_balance_plan(true, result) & BALANCE_STOP != 0 {
                break;
            }
        }
        // SAFETY: The caller is below the idle class anchor.
        class = unsafe { next_active_class(class, fair_class, ext_class, class_size) };
    }
}

/// Runs the production previous-task balance pass.
///
/// # Safety
///
/// `rq` and `rf` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_PREV_BALANCE)]
#[export]
unsafe extern "C" fn prev_balance(rq: *mut Rq, rf: *mut RqFlags) {
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { prev_balance_locked(rq, rf) };
}

/// Returns whether the fair queue accounts for all runnable tasks.
#[cfg(CONFIG_RUST_SCHED_PICK_NEXT_TASK)]
fn pick_fast_counts_match(nr_running: u32, cfs_h_nr_queued: u32) -> bool {
    nr_running == cfs_h_nr_queued
}

/// Selects the actions for a result from the fair-class fast path.
#[cfg(CONFIG_RUST_SCHED_PICK_NEXT_TASK)]
fn pick_fast_result_plan(retry: bool, has_task: bool) -> u32 {
    if retry {
        PICK_ACTION_RESTART
    } else if has_task {
        PICK_ACTION_TRANSITION
    } else {
        PICK_ACTION_IDLE | PICK_ACTION_TRANSITION
    }
}

/// Selects the actions for a result from one scheduling-class scan step.
#[cfg(CONFIG_RUST_SCHED_PICK_NEXT_TASK)]
fn pick_class_result_plan(retry: bool, has_task: bool) -> u32 {
    if retry {
        PICK_ACTION_RESTART
    } else if has_task {
        PICK_ACTION_TRANSITION
    } else {
        PICK_ACTION_CONTINUE
    }
}

/// Returns whether the fair queue accounts for all runnable tasks.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_PICK_NEXT_TASK))]
#[export]
extern "C" fn rust_sched_pick_fast_counts_select(nr_running: u32, cfs_h_nr_queued: u32) -> bool {
    pick_fast_counts_match(nr_running, cfs_h_nr_queued)
}

/// Returns the action bits for a fair-class fast-path result.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_PICK_NEXT_TASK))]
#[export]
extern "C" fn rust_sched_pick_fast_result_select(retry: bool, has_task: bool) -> u32 {
    pick_fast_result_plan(retry, has_task)
}

/// Returns the action bits for a scheduling-class scan result.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_PICK_NEXT_TASK))]
#[export]
extern "C" fn rust_sched_pick_class_result_select(retry: bool, has_task: bool) -> u32 {
    pick_class_result_plan(retry, has_task)
}

/// Reads an unsigned runqueue field through a generated offset.
///
/// # Safety
///
/// `rq` must remain live and the offset must name a live `unsigned int` field.
#[cfg(CONFIG_RUST_SCHED_PICK_NEXT_TASK)]
unsafe fn rq_u32_field(rq: *mut Rq, offset: u32) -> u32 {
    // SAFETY: The caller supplies a live runqueue and a generated field offset.
    unsafe {
        rq.cast::<u8>()
            .add(offset as usize)
            .cast::<u32>()
            .read_volatile()
    }
}

/// Clears the runqueue's deferred scheduling-server pointer.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold the runqueue lock.
#[cfg(any(CONFIG_RUST_SCHED_PICK_NEXT_TASK, CONFIG_RUST_SCHED_CORE_PICK_TASK))]
unsafe fn clear_rq_dl_server(rq: *mut Rq) {
    // SAFETY: The generated offset identifies the live runqueue pointer field.
    unsafe {
        rq_dl_server_ptr(rq).write_volatile(core::ptr::null_mut());
    }
}

/// Reads a scheduling class's pick-task callback.
///
/// # Safety
///
/// `class` must remain live and refer to a complete `struct sched_class`.
#[cfg(any(CONFIG_RUST_SCHED_PICK_NEXT_TASK, CONFIG_RUST_SCHED_CORE_PICK_TASK))]
unsafe fn class_pick_task_callback(class: *const bindings::sched_class) -> PickTaskCallback {
    // SAFETY: The generated offset identifies the required callback field.
    unsafe {
        class
            .cast::<u8>()
            .add(bindings::SCHED_CLASS_pick_task as usize)
            .cast::<PickTaskCallback>()
            .read_volatile()
    }
}

/// Selects the action for one core-scheduling class-pick result.
#[cfg(CONFIG_RUST_SCHED_CORE_PICK_TASK)]
fn core_pick_result_plan(retry: bool, has_task: bool) -> u32 {
    if retry || has_task {
        CORE_PICK_ACTION_RETURN
    } else {
        CORE_PICK_ACTION_CONTINUE
    }
}

/// Returns the action bits for one core-scheduling class-pick result.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_CORE_PICK_TASK))]
#[export]
extern "C" fn rust_sched_core_pick_result_select(retry: bool, has_task: bool) -> u32 {
    core_pick_result_plan(retry, has_task)
}

/// Implements the production core-scheduling task pick path.
///
/// # Safety
///
/// `rq` and `rf` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CORE_PICK_TASK)]
unsafe fn core_pick_task_locked(rq: *mut Rq, rf: *mut RqFlags) -> *mut Task {
    // SAFETY: Fixed class anchors are immutable for the lifetime of the kernel.
    let fair_class = unsafe { bindings::rust_helper_sched_fair_class() };
    // SAFETY: This accessor returns NULL when sched_ext is not configured.
    let ext_class = unsafe { bindings::rust_helper_sched_ext_class() };
    // SAFETY: The class anchors bound the immutable scheduling-class array.
    let highest_class = unsafe { bindings::rust_helper_sched_class_highest() };
    // SAFETY: The class anchors bound the immutable scheduling-class array.
    let lowest_class = unsafe { bindings::rust_helper_sched_class_lowest() };
    // SAFETY: The class size is a compile-time C constant.
    let class_size = unsafe { bindings::rust_helper_sched_class_size() } as usize;
    // SAFETY: The sentinel is a C scheduler constant used only for comparison.
    let retry_task = unsafe { bindings::rust_helper_sched_retry_task() };
    // SAFETY: The caller holds the runqueue lock.
    unsafe { clear_rq_dl_server(rq) };

    let mut class = highest_class;
    while class != lowest_class {
        // SAFETY: The class remains in the immutable scheduling-class array.
        let callback = unsafe { class_pick_task_callback(class) };
        // SAFETY: The runqueue lock remains held across the callback.
        let task = unsafe { callback(rq, rf) };
        let plan = core_pick_result_plan(task == retry_task, !task.is_null());

        if plan & CORE_PICK_ACTION_RETURN != 0 {
            return task;
        }
        debug_assert_ne!(plan & CORE_PICK_ACTION_CONTINUE, 0);
        // SAFETY: The caller is below the lowest class anchor.
        class = unsafe { next_active_class(class, fair_class, ext_class, class_size) };
    }

    // SAFETY: The idle class must always provide a task. Preserve the original
    // fatal invariant report if class traversal exhausts the active classes.
    unsafe { bindings::BUG() }
}

/// Defines the production core-scheduling task pick entry.
///
/// # Safety
///
/// `rq` and `rf` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_CORE_PICK_TASK)]
#[export]
unsafe extern "C" fn pick_task(rq: *mut Rq, rf: *mut RqFlags) -> *mut Task {
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { core_pick_task_locked(rq, rf) }
}

/// Implements the production next-task selection path.
///
/// # Safety
///
/// `rq` and `rf` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_PICK_NEXT_TASK)]
unsafe fn pick_next_task_locked(rq: *mut Rq, rf: *mut RqFlags) -> *mut Task {
    // SAFETY: Fixed class anchors are immutable for the lifetime of the kernel.
    let fair_class = unsafe { bindings::rust_helper_sched_fair_class() };
    // SAFETY: This accessor returns NULL when sched_ext is not configured.
    let ext_class = unsafe { bindings::rust_helper_sched_ext_class() };
    // SAFETY: The class anchors bound the immutable scheduling-class array.
    let highest_class = unsafe { bindings::rust_helper_sched_class_highest() };
    // SAFETY: The class anchors bound the immutable scheduling-class array.
    let lowest_class = unsafe { bindings::rust_helper_sched_class_lowest() };
    // SAFETY: The class size is a compile-time C constant.
    let class_size = unsafe { bindings::rust_helper_sched_class_size() } as usize;
    // SAFETY: The sentinel is a C scheduler constant used only for comparison.
    let retry_task = unsafe { bindings::rust_helper_sched_retry_task() };
    // SAFETY: The caller holds the runqueue lock.
    unsafe { clear_rq_dl_server(rq) };

    // SAFETY: The generated state combines the two SCX static-key values.
    let scx_state = unsafe { bindings::rust_helper_sched_scx_state() };
    if scx_state & SCX_ENABLED == 0 {
        // SAFETY: The caller holds the runqueue lock.
        let donor_class = unsafe { rq_donor_class(rq) };
        if (donor_class as usize) >= (fair_class as usize) {
            // SAFETY: The generated offsets identify live counters.
            let nr_running = unsafe { rq_u32_field(rq, bindings::RQ_nr_running) };
            // SAFETY: The generated offset identifies the fair counter.
            let cfs_h_nr_queued = unsafe { rq_u32_field(rq, bindings::RQ_cfs_h_nr_queued) };

            if pick_fast_counts_match(nr_running, cfs_h_nr_queued) {
                // SAFETY: The runqueue lock remains held across the pick.
                let mut task = unsafe { bindings::rust_helper_sched_pick_task_fair(rq, rf) };
                let plan = pick_fast_result_plan(task == retry_task, !task.is_null());

                if plan & PICK_ACTION_RESTART == 0 {
                    if plan & PICK_ACTION_IDLE != 0 {
                        // SAFETY: The fair class returned no task.
                        task = unsafe { bindings::rust_helper_sched_pick_task_idle(rq, rf) };
                    }
                    if plan & PICK_ACTION_TRANSITION != 0 {
                        // SAFETY: The runqueue lock remains held across the transition.
                        unsafe {
                            bindings::rust_helper_sched_pick_transition(
                                rq,
                                rq_task_pointer(rq, bindings::RQ_donor),
                                task,
                            )
                        };
                        return task;
                    }
                }
            }
        }
    }

    'restart: loop {
        #[cfg(CONFIG_RUST_SCHED_PREV_BALANCE)]
        // SAFETY: The caller holds the runqueue lock across the balance pass.
        unsafe {
            prev_balance_locked(rq, rf)
        };
        #[cfg(not(CONFIG_RUST_SCHED_PREV_BALANCE))]
        // SAFETY: The caller holds the runqueue lock across the balance pass.
        unsafe {
            bindings::rust_helper_sched_pick_prev_balance(rq, rf)
        };
        let mut class = highest_class;

        while class != lowest_class {
            // SAFETY: The class remains in the immutable scheduling-class array.
            let callback = unsafe { class_pick_task_callback(class) };
            // SAFETY: The runqueue lock remains held across the callback.
            let task = unsafe { callback(rq, rf) };
            let plan = pick_class_result_plan(task == retry_task, !task.is_null());

            if plan & PICK_ACTION_RESTART != 0 {
                continue 'restart;
            }
            if plan & PICK_ACTION_TRANSITION != 0 {
                // SAFETY: The runqueue lock remains held across the transition.
                unsafe {
                    bindings::rust_helper_sched_pick_transition(
                        rq,
                        rq_task_pointer(rq, bindings::RQ_donor),
                        task,
                    )
                };
                return task;
            }
            debug_assert_ne!(plan & PICK_ACTION_CONTINUE, 0);
            // SAFETY: The caller is below the lowest class anchor.
            class = unsafe { next_active_class(class, fair_class, ext_class, class_size) };
        }

        // The C caller owns the fatal idle-class invariant report.
        return core::ptr::null_mut();
    }
}

/// Implements the production next-task selection path.
///
/// # Safety
///
/// `rq` and `rf` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_PICK_NEXT_TASK)]
#[export]
unsafe extern "C" fn rust_sched_pick_next_task(rq: *mut Rq, rf: *mut RqFlags) -> *mut Task {
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { pick_next_task_locked(rq, rf) }
}

/// Reads a scheduling class's wakeup-preemption callback.
///
/// # Safety
///
/// `class` must remain live and refer to a complete `struct sched_class`.
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
unsafe fn wakeup_preempt_callback(class: *mut bindings::sched_class) -> WakeupPreemptCallback {
    // SAFETY: The generated offset identifies the non-optional callback field.
    unsafe {
        class
            .cast::<u8>()
            .add(bindings::SCHED_CLASS_wakeup_preempt as usize)
            .cast::<WakeupPreemptCallback>()
            .read_volatile()
    }
}

/// Returns whether a task has the reschedule thread flag set.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the task runqueue lock.
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
unsafe fn task_need_resched(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live.
    let flags = unsafe { task_thread_flags(task) };
    let mask = (1 as c_ulong) << bindings::TIF_NEED_RESCHED;
    flags & mask != 0
}

/// Requests omission of the next redundant runqueue clock update.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
unsafe fn request_rq_clock_skip(rq: *mut Rq) {
    // SAFETY: The generated offset identifies the clock-update flags. The
    // runqueue lock serializes this read-modify-write sequence.
    let flags = unsafe {
        rq.cast::<u8>()
            .add(bindings::RQ_clock_update_flags as usize)
            .cast::<u32>()
    };
    // SAFETY: The caller holds the runqueue lock and the field is writable.
    unsafe { flags.write_volatile(flags.read_volatile() | RQCF_REQ_SKIP) };
}

/// Reads the CPU that owns a runqueue.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold its lock.
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
unsafe fn rq_cpu(rq: *mut Rq) -> c_int {
    // SAFETY: The generated offset identifies the immutable CPU field in the
    // live runqueue.
    unsafe {
        rq.cast::<u8>()
            .add(bindings::RQ_cpu as usize)
            .cast::<c_int>()
            .read_volatile()
    }
}

/// Returns whether a task is an idle task.
///
/// # Safety
///
/// `task` must remain live while this function reads its flags.
#[cfg(any(CONFIG_RUST_SCHED_RESCHED_CURR, CONFIG_RUST_SCHED_WAKE_IF_IDLE))]
unsafe fn task_is_idle(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live. Use a volatile
    // load so this has the read behavior of the C task-flag check.
    let flags = unsafe { core::ptr::addr_of!((*task).flags).read_volatile() };
    flags & bindings::PF_IDLE != 0
}

/// Applies the immediate-reschedule rule for an idle task.
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
fn resched_tif(idle: bool, tif: c_int) -> c_int {
    if idle && tif == bindings::TIF_NEED_RESCHED_LAZY as c_int {
        bindings::TIF_NEED_RESCHED as c_int
    } else {
        tif
    }
}

/// Selects local or remote delivery for a non-duplicate reschedule request.
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
fn resched_needed(tif: c_int, flags: c_ulong) -> bool {
    let requested = (1 as c_ulong) << (tif as u32);
    let urgent = (1 as c_ulong) << bindings::TIF_NEED_RESCHED;

    flags & (requested | urgent) == 0
}

/// Selects local or remote delivery for a required reschedule request.
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
fn resched_target_plan(tif: c_int, local: bool) -> u32 {
    if !local {
        return RESCHED_REMOTE_SET;
    }

    let mut plan = RESCHED_LOCAL_SET;
    if tif == bindings::TIF_NEED_RESCHED as c_int {
        plan |= RESCHED_LOCAL_PREEMPT;
    }
    plan
}

/// Selects the actions for a reschedule request.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_RESCHED_CURR))]
fn resched_plan(tif: c_int, flags: c_ulong, local: bool) -> u32 {
    if !resched_needed(tif, flags) {
        0
    } else {
        resched_target_plan(tif, local)
    }
}

/// Selects the action after an atomic remote thread-flag update.
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
fn resched_remote_plan(atomic_set: bool, tif: c_int) -> u32 {
    if !atomic_set {
        RESCHED_WAKE_IDLE
    } else if tif == bindings::TIF_NEED_RESCHED as c_int {
        RESCHED_SEND_IPI
    } else {
        0
    }
}

/// Implements a runqueue-locked current-task reschedule request.
///
/// # Safety
///
/// `rq` and its current task must remain live. The caller must hold the
/// runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
unsafe fn resched_curr_locked(rq: *mut Rq, tif: c_int) {
    // SAFETY: The caller holds the runqueue lock.
    let curr = unsafe { rq_task_pointer(rq, bindings::RQ_curr) };
    // SAFETY: The caller holds the runqueue lock.
    let idle = unsafe { task_is_idle(curr) };
    let tif = resched_tif(idle, tif);
    // SAFETY: The caller holds the runqueue lock.
    let flags = unsafe { task_thread_flags(curr) };
    if !resched_needed(tif, flags) {
        return;
    }
    // SAFETY: The caller holds the runqueue lock.
    let cpu = unsafe { rq_cpu(rq) };

    // SAFETY: The task remains live under the runqueue lock.
    unsafe { bindings::rust_helper_sched_resched_trace(curr, cpu, tif) };

    // SAFETY: The runqueue lock disables migration.
    let current_cpu = unsafe { bindings::rust_helper_sched_resched_current_cpu() };
    let plan = resched_target_plan(tif, cpu == current_cpu);

    if plan & RESCHED_LOCAL_SET != 0 {
        // SAFETY: The task remains live and the caller holds the lock.
        unsafe { bindings::rust_helper_sched_resched_set_local(curr, tif) };
        if plan & RESCHED_LOCAL_PREEMPT != 0 {
            // SAFETY: The runqueue lock disables migration and preemption.
            unsafe { bindings::rust_helper_sched_resched_set_preempt() };
        }
        return;
    }

    // SAFETY: The task remains live under the runqueue lock.
    let atomic_set = unsafe { bindings::rust_helper_sched_resched_set_remote(curr, tif) };
    match resched_remote_plan(atomic_set, tif) {
        RESCHED_SEND_IPI => {
            // SAFETY: The target CPU owns the runqueue selected by the caller.
            unsafe { bindings::rust_helper_sched_resched_send_ipi(cpu) };
        }
        RESCHED_WAKE_IDLE => {
            // SAFETY: The target CPU owns the polling idle task.
            unsafe { bindings::rust_helper_sched_resched_trace_wake_idle(cpu) };
        }
        _ => {}
    }
}

/// Requests rescheduling of the current task on a runqueue.
///
/// # Safety
///
/// `rq` and its current task must remain live. The caller must hold the
/// runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
#[export]
unsafe extern "C" fn resched_curr(rq: *mut Rq) {
    // SAFETY: The caller holds the runqueue lock.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_resched_assert_locked(rq)
    };
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { resched_curr_locked(rq, bindings::TIF_NEED_RESCHED as c_int) };
}

/// Requests lazy rescheduling of the current task on a runqueue.
///
/// # Safety
///
/// `rq` and its current task must remain live. The caller must hold the
/// runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RESCHED_CURR)]
#[export]
unsafe extern "C" fn resched_curr_lazy(rq: *mut Rq) {
    // SAFETY: The caller holds the runqueue lock.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_resched_assert_locked(rq)
    };
    // SAFETY: The runqueue lock disables migration and preemption.
    let tif = unsafe { bindings::rust_helper_sched_resched_lazy_tif() };
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { resched_curr_locked(rq, tif) };
}

/// Selects the effective reschedule thread flag for a task.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_RESCHED_CURR))]
#[export]
extern "C" fn rust_sched_resched_tif_select(idle: bool, tif: c_int) -> c_int {
    resched_tif(idle, tif)
}

/// Selects local or remote delivery for the reschedule KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_RESCHED_CURR))]
#[export]
extern "C" fn rust_sched_resched_plan_select(tif: c_int, flags: c_ulong, local: bool) -> u32 {
    resched_plan(tif, flags, local)
}

/// Selects the remote reschedule action for the KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_RESCHED_CURR))]
#[export]
extern "C" fn rust_sched_resched_remote_select(atomic_set: bool, tif: c_int) -> u32 {
    resched_remote_plan(atomic_set, tif)
}

/// Returns whether a per-CPU reschedule request is required.
#[cfg(CONFIG_RUST_SCHED_RESCHED_CPU)]
fn resched_cpu_needed(cpu_online: bool, cpu_local: bool) -> bool {
    cpu_online || cpu_local
}

/// Implements a runqueue-locked per-CPU reschedule request.
///
/// # Safety
///
/// `rq` must remain live, must belong to `cpu`, and the caller must hold its
/// runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RESCHED_CPU)]
unsafe fn resched_cpu_locked(rq: *mut Rq, cpu: c_int) {
    // SAFETY: The caller holds the target runqueue lock.
    let cpu_online = unsafe { bindings::rust_helper_sched_resched_cpu_online(cpu) };
    // Preserve the C short-circuit: query the current CPU only for an offline
    // target.
    // SAFETY: The runqueue lock disables migration and IRQs on this CPU.
    let cpu_local =
        !cpu_online && cpu == unsafe { bindings::rust_helper_sched_resched_cpu_current() };

    if resched_cpu_needed(cpu_online, cpu_local) {
        // SAFETY: The caller holds the target runqueue lock.
        unsafe { bindings::resched_curr(rq) };
    }
}

/// Requests rescheduling of a CPU after acquiring its runqueue lock.
///
/// # Safety
///
/// `cpu` must be a valid CPU index.
#[cfg(CONFIG_RUST_SCHED_RESCHED_CPU)]
#[export]
unsafe extern "C" fn resched_cpu(cpu: c_int) {
    // SAFETY: The caller provides a valid CPU index.
    let rq = unsafe { bindings::rust_helper_sched_resched_rq(cpu) };
    // SAFETY: The runqueue is live and the helper disables interrupts.
    let flags = unsafe { bindings::rust_helper_sched_resched_lock(rq) };
    // SAFETY: The helper acquired the target runqueue lock.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_resched_assert_locked(rq)
    };
    // SAFETY: The helper acquired the target runqueue lock.
    unsafe { resched_cpu_locked(rq, cpu) };
    // SAFETY: The helper releases the lock acquired above with the matching
    // interrupt state.
    unsafe { bindings::rust_helper_sched_resched_unlock(rq, flags) };
}

/// Selects whether a per-CPU reschedule request is required for KUnit.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_RESCHED_CPU))]
#[export]
extern "C" fn rust_sched_resched_cpu_select(cpu_online: bool, cpu_local: bool) -> bool {
    resched_cpu_needed(cpu_online, cpu_local)
}

/// Selects whether an idle CPU wakeup must lock and request rescheduling.
#[cfg(CONFIG_RUST_SCHED_WAKE_IF_IDLE)]
fn wake_if_idle_plan(curr_idle: bool, locked_idle: bool) -> u32 {
    if !curr_idle {
        return 0;
    }

    let mut plan = WAKE_IF_IDLE_LOCK;
    if locked_idle {
        plan |= WAKE_IF_IDLE_RESCHED;
    }
    plan
}

/// Checks whether the first idle-CPU wakeup gate requires the runqueue lock.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold the RCU read lock.
#[cfg(CONFIG_RUST_SCHED_WAKE_IF_IDLE)]
unsafe fn wake_if_idle_needs_lock(rq: *mut Rq) -> bool {
    // SAFETY: The caller holds the RCU read lock and the helper performs the
    // required RCU dereference of the current-task pointer.
    let curr = unsafe { bindings::rust_helper_sched_wake_if_idle_curr(rq) };
    // SAFETY: RCU protects the current task from reclamation until it is
    // checked.
    let curr_idle = unsafe { task_is_idle(curr) };
    wake_if_idle_plan(curr_idle, false) & WAKE_IF_IDLE_LOCK != 0
}

/// Requests rescheduling if the locked recheck still observes an idle task.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold its runqueue lock.
#[cfg(CONFIG_RUST_SCHED_WAKE_IF_IDLE)]
unsafe fn wake_if_idle_locked(rq: *mut Rq) {
    // SAFETY: The caller holds the runqueue lock.
    let curr = unsafe { rq_task_pointer(rq, bindings::RQ_curr) };
    // SAFETY: The caller holds the runqueue lock.
    let locked_idle = unsafe { task_is_idle(curr) };
    if wake_if_idle_plan(true, locked_idle) & WAKE_IF_IDLE_RESCHED != 0 {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::resched_curr(rq) };
    }
}

/// Wakes an idle CPU if the target runqueue remains idle.
///
/// # Safety
///
/// `cpu` must be a valid CPU index.
#[cfg(CONFIG_RUST_SCHED_WAKE_IF_IDLE)]
#[export]
unsafe extern "C" fn wake_up_if_idle(cpu: c_int) {
    // SAFETY: The caller provides a valid CPU index.
    let rq = unsafe { bindings::rust_helper_sched_wake_if_idle_rq(cpu) };
    // SAFETY: The matching helper releases the RCU read lock on every path.
    unsafe { bindings::rust_helper_sched_wake_if_idle_rcu_read_lock() };
    // SAFETY: The RCU read lock protects the first current-task check.
    if unsafe { wake_if_idle_needs_lock(rq) } {
        let mut storage = [0_usize; RQ_FLAGS_STORAGE_WORDS];
        let rf = storage.as_mut_ptr().cast::<RqFlags>();
        // SAFETY: The helper initializes `rf` and acquires the runqueue lock.
        unsafe { bindings::rust_helper_sched_wake_if_idle_lock(rq, rf) };
        // SAFETY: The runqueue lock is held.
        #[cfg(CONFIG_LOCKDEP)]
        unsafe {
            bindings::rust_helper_sched_resched_assert_locked(rq)
        };
        // SAFETY: The runqueue lock protects the locked recheck.
        unsafe { wake_if_idle_locked(rq) };
        // SAFETY: The matching helper releases the runqueue lock with the
        // saved interrupt state.
        unsafe { bindings::rust_helper_sched_wake_if_idle_unlock(rq, rf) };
    }
    // SAFETY: This matches the read lock acquired above.
    unsafe { bindings::rust_helper_sched_wake_if_idle_rcu_read_unlock() };
}

/// Selects the idle-CPU wakeup actions for KUnit.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_WAKE_IF_IDLE))]
#[export]
extern "C" fn rust_sched_wake_if_idle_select(curr_idle: bool, locked_idle: bool) -> u32 {
    wake_if_idle_plan(curr_idle, locked_idle)
}

/// Classifies the task scheduling class relative to the selected class.
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
fn preempt_class_relation(
    task_class: *const bindings::sched_class,
    next_class: *mut bindings::sched_class,
) -> u32 {
    if task_class == next_class {
        PREEMPT_CLASS_SAME
    } else if (task_class as usize) < (next_class as usize) {
        PREEMPT_CLASS_ABOVE
    } else {
        PREEMPT_CLASS_BELOW
    }
}

/// Selects the actions for a wakeup-preemption event.
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
fn wakeup_preempt_plan(class_relation: u32, donor_queued: bool, need_resched: bool) -> u32 {
    let mut plan = match class_relation {
        PREEMPT_CLASS_SAME => PREEMPT_CALL,
        PREEMPT_CLASS_ABOVE => PREEMPT_CALL | PREEMPT_RESCHED | PREEMPT_UPDATE_NEXT,
        _ => 0,
    };

    if donor_queued && need_resched {
        plan |= PREEMPT_SKIP_CLOCK;
    }

    plan
}

/// Implements the runqueue-locked wakeup-preemption state machine.
///
/// # Safety
///
/// `rq`, `task`, and all scheduling classes involved must remain live. The
/// caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
unsafe fn wakeup_preempt_locked(rq: *mut Rq, task: *mut Task, wake_flags: c_int) {
    // SAFETY: The caller holds the runqueue lock.
    let donor = unsafe { rq_task_pointer(rq, bindings::RQ_donor) };
    // SAFETY: The caller holds the runqueue lock.
    let task_class = unsafe { task_sched_class(task) };
    // SAFETY: The caller holds the runqueue lock.
    let next_class = unsafe { rq_next_class(rq) };
    let relation = preempt_class_relation(task_class, next_class);
    let class_plan = wakeup_preempt_plan(relation, false, false);

    if class_plan & PREEMPT_CALL != 0 {
        // SAFETY: The selected class and task remain live under the lock.
        let callback = unsafe { wakeup_preempt_callback(next_class) };
        // SAFETY: The callback uses the runqueue lock contract of the caller.
        unsafe { callback(rq, task, wake_flags) };
    }
    if class_plan & PREEMPT_RESCHED != 0 {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::resched_curr(rq) };
    }
    if class_plan & PREEMPT_UPDATE_NEXT != 0 {
        // SAFETY: The task class remains live and the caller holds the lock.
        unsafe { set_rq_next_class(rq, task_class.cast_mut()) };
    }

    // SAFETY: The caller holds the runqueue lock.
    let donor_queued = unsafe { task_on_rq_queued(donor) };
    // SAFETY: The caller holds the runqueue lock.
    let curr = unsafe { rq_task_pointer(rq, bindings::RQ_curr) };
    // SAFETY: The caller holds the runqueue lock.
    let need_resched = unsafe { task_need_resched(curr) };
    if wakeup_preempt_plan(relation, donor_queued, need_resched) & PREEMPT_SKIP_CLOCK != 0 {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { request_rq_clock_skip(rq) };
    }
}

/// Implements the production wakeup-preemption entry point.
///
/// # Safety
///
/// `rq`, `task`, and all scheduling classes involved must remain live. The
/// caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
#[export]
unsafe extern "C" fn wakeup_preempt(rq: *mut Rq, task: *mut Task, wake_flags: c_int) {
    // SAFETY: The caller satisfies the exported entry-point contract.
    unsafe { wakeup_preempt_locked(rq, task, wake_flags) };
}

/// Selects the wakeup-preemption actions for a class relation and clock state.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_WAKE_PREEMPT))]
#[export]
extern "C" fn rust_sched_wakeup_preempt_select(
    class_relation: u32,
    donor_queued: bool,
    need_resched: bool,
) -> u32 {
    wakeup_preempt_plan(class_relation, donor_queued, need_resched)
}

/// Calls the production wakeup-preemption implementation.
///
/// # Safety
///
/// The caller must hold the runqueue lock and satisfy `wakeup_preempt()`.
#[cfg(any(CONFIG_RUST_SCHED_TTWU_RUNNABLE, CONFIG_RUST_SCHED_TTWU_ACTIVATE))]
unsafe fn ttwu_wakeup_preempt(rq: *mut Rq, task: *mut Task, wake_flags: c_int) {
    #[cfg(CONFIG_RUST_SCHED_WAKE_PREEMPT)]
    // SAFETY: The caller provides the runqueue lock contract.
    unsafe {
        wakeup_preempt_locked(rq, task, wake_flags);
    }

    #[cfg(not(CONFIG_RUST_SCHED_WAKE_PREEMPT))]
    // SAFETY: The caller provides the runqueue lock contract.
    unsafe {
        bindings::wakeup_preempt(rq, task, wake_flags);
    }
}

/// Constructs the enqueue flags for a woke task.
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
fn activation_flags(rq_selected: bool, migrated: bool) -> c_int {
    let mut flags = ENQUEUE_WAKEUP | ENQUEUE_NOCLOCK;

    if rq_selected {
        flags |= ENQUEUE_RQ_SELECTED;
    }
    if migrated {
        flags |= ENQUEUE_MIGRATED;
    }

    flags
}

/// Decodes the wake flags used by the activation state machine.
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
fn decode_wake_flags(wake_flags: c_int) -> u32 {
    let mut flags = 0;

    if wake_flags & WF_RQ_SELECTED != 0 {
        flags |= ACTIVATE_RQ_SELECTED;
    }
    if wake_flags & WF_MIGRATED != 0 {
        flags |= ACTIVATE_MIGRATED;
    }

    flags
}

/// Selects the state-changing actions for a woke task activation.
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
fn activate_plan(
    contributes_load: bool,
    rq_selected: bool,
    migrated: bool,
    in_iowait: bool,
) -> u32 {
    let mut plan = 0;
    if contributes_load {
        plan |= ACTIVATE_DEC_LOAD;
    }
    if rq_selected {
        plan |= ACTIVATE_RQ_SELECTED;
    }
    if migrated {
        plan |= ACTIVATE_MIGRATED;
    } else if in_iowait {
        plan |= ACTIVATE_IO_WAIT;
    }
    plan
}

/// Returns the activation action bits for the wake-state KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_TTWU_ACTIVATE))]
#[export]
extern "C" fn rust_sched_ttwu_activate_select(
    contributes_load: bool,
    rq_selected: bool,
    migrated: bool,
    in_iowait: bool,
) -> u32 {
    activate_plan(contributes_load, rq_selected, migrated, in_iowait)
}

/// Returns the task flags used by woke-task activation.
///
/// # Safety
///
/// `task` must remain live. The KUnit caller uses an otherwise unused task.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_TTWU_ACTIVATE))]
#[export]
unsafe extern "C" fn rust_sched_ttwu_task_activate_flags_select(task: *mut Task) -> u32 {
    let mut flags = 0;

    // SAFETY: The caller provides a live task.
    if unsafe { task_contributes_to_load(task) } {
        flags |= ACTIVATE_DEC_LOAD;
    }
    // SAFETY: The caller provides a live task.
    if unsafe { task_in_iowait(task) } {
        flags |= ACTIVATE_IO_WAIT;
    }

    flags
}

/// Returns the decoded scheduler wake flags for the KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_TTWU_ACTIVATE))]
#[export]
extern "C" fn rust_sched_ttwu_wake_flags_select(wake_flags: c_int) -> u32 {
    decode_wake_flags(wake_flags)
}

/// Returns the activation enqueue flags for the KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_TTWU_ACTIVATE))]
#[export]
extern "C" fn rust_sched_ttwu_activate_flags_select(rq_selected: bool, migrated: bool) -> c_int {
    activation_flags(rq_selected, migrated)
}

/// Decrements a runqueue load counter for the scheduler KUnit test.
///
/// Returns the counter value after the decrement.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_TTWU_ACTIVATE))]
#[export]
extern "C" fn rust_sched_ttwu_dec_uninterruptible_select(initial: c_ulong) -> c_ulong {
    const OFFSET: usize = bindings::RQ_nr_uninterruptible as usize;
    const WORDS: usize =
        (OFFSET + core::mem::size_of::<c_ulong>()).div_ceil(core::mem::size_of::<u64>());
    let mut storage = [0_u64; WORDS];
    let rq = storage.as_mut_ptr().cast::<Rq>();
    // SAFETY: The storage contains the generated counter offset.
    let count = unsafe { rq_uninterruptible_ptr(rq) };

    // SAFETY: The aligned storage is valid for a raw write and the helper
    // accesses only the initialized counter field.
    unsafe { count.write(initial) };
    // SAFETY: The local storage remains valid and has exclusive access.
    unsafe { dec_rq_uninterruptible(rq) };
    // SAFETY: The helper initialized and updated the counter field.
    unsafe { count.read_volatile() }
}

/// Decrements a runqueue I/O wait counter for the scheduler KUnit test.
///
/// Returns the counter value after the decrement.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_TTWU_ACTIVATE))]
#[export]
extern "C" fn rust_sched_ttwu_dec_iowait_select(initial: c_int) -> c_int {
    const OFFSET: usize = bindings::RQ_nr_iowait as usize;
    const WORDS: usize =
        (OFFSET + core::mem::size_of::<c_int>()).div_ceil(core::mem::size_of::<u64>());
    let mut storage = [0_u64; WORDS];
    let rq = storage.as_mut_ptr().cast::<Rq>();
    // SAFETY: The storage contains the generated counter offset.
    let count = unsafe { rq_iowait_ptr(rq) };

    // SAFETY: The aligned storage contains the initialized atomic counter.
    unsafe { Atomic::from_ptr(count) }.store(initial, Relaxed);
    // SAFETY: The local storage remains valid and has exclusive access.
    unsafe { dec_rq_iowait(rq) };
    // SAFETY: The helper initialized and updated the atomic counter.
    unsafe { Atomic::from_ptr(count) }.load(Relaxed)
}

/// Activates a woke task while its runqueue lock remains held.
///
/// Rust owns load accounting, I/O wait completion, enqueue-flag selection,
/// task activation, preemption, wake publication, and the optional
/// scheduling-class callback.
///
/// # Safety
///
/// `task` must remain live, `rq` must be its current runqueue, `rf` must be
/// the matching lock context, and the caller must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_TTWU_ACTIVATE)]
#[export]
unsafe extern "C" fn ttwu_do_activate(
    rq: *mut Rq,
    task: *mut Task,
    wake_flags: c_int,
    rf: *mut bindings::rq_flags,
) {
    // SAFETY: The caller holds the task runqueue lock.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_resched_assert_locked(rq)
    };
    let decoded_wake_flags = decode_wake_flags(wake_flags);
    let plan = activate_plan(
        // SAFETY: The caller holds the task runqueue lock.
        unsafe { task_contributes_to_load(task) },
        decoded_wake_flags & ACTIVATE_RQ_SELECTED != 0,
        decoded_wake_flags & ACTIVATE_MIGRATED != 0,
        // SAFETY: The caller holds the task runqueue lock.
        unsafe { task_in_iowait(task) },
    );

    if plan & ACTIVATE_DEC_LOAD != 0 {
        // SAFETY: The caller holds the task runqueue lock.
        unsafe { dec_rq_uninterruptible(rq) };
    }
    if plan & ACTIVATE_IO_WAIT != 0 {
        // SAFETY: The task and its current runqueue are locked and live.
        unsafe { bindings::rust_helper_sched_ttwu_delayacct_blkio_end(task) };
        // SAFETY: The caller holds the task runqueue lock.
        unsafe { dec_rq_iowait(rq) };
    }

    let enqueue_flags = activation_flags(
        plan & ACTIVATE_RQ_SELECTED != 0,
        plan & ACTIVATE_MIGRATED != 0,
    );
    // SAFETY: The task is locked and ready to enter its runqueue.
    unsafe { bindings::activate_task(rq, task, enqueue_flags) };
    // SAFETY: The caller holds the task runqueue lock.
    unsafe { ttwu_wakeup_preempt(rq, task, wake_flags) };
    // SAFETY: The caller holds the task runqueue lock.
    unsafe { publish_task_wakeup_state(task) };
    // SAFETY: The task state is published and the task remains live.
    unsafe { bindings::rust_helper_sched_ttwu_trace_wakeup(task) };

    // SAFETY: The task and its scheduling class remain stable under the lock.
    if let Some(callback) = unsafe { task_woken_callback(task) } {
        // SAFETY: The callback lock contract requires a matching unpin and
        // repin around the class callback.
        unsafe { bindings::rust_helper_sched_rq_unpin_lock(rq, rf) };
        // SAFETY: The task is fully awake and both pointers remain valid for
        // the duration of the scheduling-class callback.
        unsafe { callback(rq, task) };
        // SAFETY: The callback returned and the runqueue remains live.
        unsafe { bindings::rust_helper_sched_rq_repin_lock(rq, rf) };
    }
}

#[cfg(CONFIG_RUST_SCHED_BLOCK_TASK)]
const BLOCK_CONTRIBUTES_LOAD: u32 = 0x01;
#[cfg(CONFIG_RUST_SCHED_BLOCK_TASK)]
const BLOCK_SPECIAL: u32 = 0x02;

/// Selects the state-changing actions for a task that is about to block.
#[cfg(CONFIG_RUST_SCHED_BLOCK_TASK)]
fn block_plan(task_state: u32) -> u32 {
    let special = bindings::__TASK_STOPPED
        | bindings::__TASK_TRACED
        | bindings::TASK_PARKED
        | bindings::TASK_DEAD
        | bindings::TASK_WAKING
        | bindings::TASK_FROZEN;
    let mut plan = 0;

    if task_state & bindings::TASK_UNINTERRUPTIBLE != 0
        && task_state & bindings::TASK_NOLOAD == 0
        && task_state & bindings::TASK_FROZEN == 0
    {
        plan |= BLOCK_CONTRIBUTES_LOAD;
    }
    if task_state & special != 0 {
        plan |= BLOCK_SPECIAL;
    }

    plan
}

/// Returns the blocking action bits for the scheduler KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_BLOCK_TASK))]
#[export]
extern "C" fn rust_sched_block_task_select(task_state: u32) -> u32 {
    block_plan(task_state)
}

/// Updates the contributes-to-load flag for the scheduler KUnit test.
///
/// # Safety
///
/// `task` must remain live. The KUnit caller uses an otherwise unused task.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_BLOCK_TASK))]
#[export]
unsafe extern "C" fn rust_sched_block_task_set_contributes_load_select(
    task: *mut Task,
    contributes_load: bool,
) {
    // SAFETY: The caller provides a live task and exclusive field access.
    unsafe { set_task_contributes_to_load(task, contributes_load) };
}

/// Blocks a task while its runqueue lock remains held.
///
/// Rust owns load and special-state classification, the contributes-to-load
/// transition, dequeue-flag selection, and the ordering of dequeue and block
/// accounting.
///
/// # Safety
///
/// `task` must remain live, `rq` must be its current runqueue, and the caller
/// must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_BLOCK_TASK)]
#[export]
unsafe extern "C" fn block_task(rq: *mut Rq, task: *mut Task, task_state: c_ulong) {
    // SAFETY: The caller holds the task runqueue lock.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_resched_assert_locked(rq)
    };
    let plan = block_plan(task_state as u32);

    // SAFETY: The caller holds the task runqueue lock.
    unsafe { set_task_contributes_to_load(task, plan & BLOCK_CONTRIBUTES_LOAD != 0) };
    // SAFETY: The task is queued on the caller's locked runqueue.
    if unsafe { bindings::rust_helper_sched_block_dequeue(rq, task, plan & BLOCK_SPECIAL != 0) } {
        // SAFETY: Dequeue succeeded and the runqueue lock remains held.
        unsafe { bindings::rust_helper_sched_block_finish(rq, task) };
    }
}

#[cfg(CONFIG_RUST_SCHED_RQ_TRANSITION)]
const RQ_ADD_MIGRATED: u32 = 0x01;
#[cfg(CONFIG_RUST_SCHED_RQ_TRANSITION)]
const RQ_WARN_DEQUEUE_SLEEP: u32 = 0x02;

#[cfg(CONFIG_RUST_SCHED_RQ_TRANSITION)]
const DEQUEUE_SLEEP: c_int = bindings::RUST_SCHED_DEQUEUE_SLEEP as c_int;

/// Selects the actions for a task runqueue activation or deactivation.
#[cfg(CONFIG_RUST_SCHED_RQ_TRANSITION)]
fn rq_transition_plan(migrating: bool, deactivate_flags: c_int) -> u32 {
    let mut plan = 0;

    if migrating {
        plan |= RQ_ADD_MIGRATED;
    }
    if deactivate_flags & DEQUEUE_SLEEP != 0 {
        plan |= RQ_WARN_DEQUEUE_SLEEP;
    }

    plan
}

/// Returns the runqueue transition action bits for the scheduler KUnit table.
#[cfg(all(CONFIG_KUNIT, CONFIG_RUST_SCHED_RQ_TRANSITION))]
#[export]
extern "C" fn rust_sched_rq_transition_select(migrating: bool, deactivate_flags: c_int) -> u32 {
    rq_transition_plan(migrating, deactivate_flags)
}

/// Activates a task while its runqueue lock remains held.
///
/// Rust owns migrated-enqueue selection, queue insertion, and queued-state
/// publication order.
///
/// # Safety
///
/// `task` must remain live, `rq` must be its current runqueue, and the caller
/// must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RQ_TRANSITION)]
#[export]
unsafe extern "C" fn activate_task(rq: *mut Rq, task: *mut Task, flags: c_int) {
    // SAFETY: The caller holds the runqueue lock.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_resched_assert_locked(rq)
    };
    // SAFETY: The caller holds the task runqueue lock.
    let migrating = unsafe { task_on_rq_migrating(task) };
    let plan = rq_transition_plan(migrating, 0);
    let flags = if plan & RQ_ADD_MIGRATED != 0 {
        flags | ENQUEUE_MIGRATED
    } else {
        flags
    };

    // SAFETY: The task is entering the caller's locked runqueue.
    unsafe { bindings::enqueue_task(rq, task, flags) };
    // SAFETY: The caller holds the runqueue lock and the task is live.
    unsafe { publish_task_on_rq(task, TASK_ON_RQ_QUEUED) };
}

/// Deactivates a task while its runqueue lock remains held.
///
/// Rust owns sleeping-dequeue validation and the order of migrating-state
/// publication and dequeue.
///
/// # Safety
///
/// `task` must remain live, `rq` must be its current runqueue, and the caller
/// must hold the runqueue lock.
#[cfg(CONFIG_RUST_SCHED_RQ_TRANSITION)]
#[export]
unsafe extern "C" fn deactivate_task(rq: *mut Rq, task: *mut Task, flags: c_int) {
    // SAFETY: The caller holds the runqueue lock.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_resched_assert_locked(rq)
    };
    let plan = rq_transition_plan(false, flags);

    if plan & RQ_WARN_DEQUEUE_SLEEP != 0 {
        // SAFETY: The helper emits the existing scheduler warning.
        unsafe { bindings::rust_helper_sched_rq_warn_dequeue_sleep() };
    }

    // SAFETY: The caller holds the runqueue lock and the task is live.
    unsafe { publish_task_on_rq(task, TASK_ON_RQ_MIGRATING) };
    // SAFETY: The task runqueue lock remains held.
    unsafe { bindings::dequeue_task(rq, task, flags) };
}
