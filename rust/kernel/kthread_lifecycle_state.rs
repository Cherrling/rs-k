// SPDX-License-Identifier: GPL-2.0-only

//! Native kernel-thread lifecycle state.
//!
//! Rust directly defines the kthread creation request protocol, the worker
//! entry and initialization order, the lifecycle layout ownership, parking,
//! unparking, stopping, lifecycle predicates, freezer handling, and exit
//! result publication.
//!
//! C retains the kthreadd loop and request queue, public variadic name
//! formatting, layout and atomic operations, allocator and task references,
//! scheduler and task primitives, affinity machinery, completions, the
//! freezer, diagnostics, and complete fallback implementations.

use crate::bindings;
use crate::ffi::{c_char, c_int, c_long, c_uint, c_void};
use crate::task::Task;
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Completion = bindings::completion;
type Kthread = bindings::kthread;
type KthreadCreateInfo = bindings::kthread_create_info;
type TaskStruct = bindings::task_struct;

type ThreadFn = Option<unsafe extern "C" fn(*mut c_void) -> c_int>;

const ENTRY_CREATE_NODE: u32 = 1;
const ENTRY_CREATE_KTHREAD: u32 = 2;
const ENTRY_KTHREAD: u32 = 3;
const ENTRY_SET_STRUCT: u32 = 4;
const ENTRY_FREE_STRUCT: u32 = 5;
const ENTRY_CREATE_CPU: u32 = 6;
const ENTRY_SET_PER_CPU: u32 = 7;
const ENTRY_IS_PER_CPU: u32 = 8;
const ENTRY_PARK: u32 = 9;
const ENTRY_UNPARK: u32 = 10;
const ENTRY_STOP: u32 = 11;
const ENTRY_STOP_PUT: u32 = 12;
const ENTRY_PARKME: u32 = 13;
const ENTRY_SHOULD_STOP: u32 = 14;
const ENTRY_SHOULD_PARK: u32 = 15;
const ENTRY_SHOULD_STOP_OR_PARK: u32 = 16;
const ENTRY_FREEZABLE_SHOULD_STOP: u32 = 17;
const ENTRY_DO_EXIT: u32 = 18;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

const FLAG_IS_PER_CPU: c_uint = bindings::RUST_KTHREAD_FLAG_IS_PER_CPU;
const FLAG_SHOULD_STOP: c_uint = bindings::RUST_KTHREAD_FLAG_SHOULD_STOP;
const FLAG_SHOULD_PARK: c_uint = bindings::RUST_KTHREAD_FLAG_SHOULD_PARK;

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    CreateNode = ENTRY_CREATE_NODE,
    CreateKthread = ENTRY_CREATE_KTHREAD,
    Kthread = ENTRY_KTHREAD,
    SetStruct = ENTRY_SET_STRUCT,
    FreeStruct = ENTRY_FREE_STRUCT,
    CreateCpu = ENTRY_CREATE_CPU,
    SetPerCpu = ENTRY_SET_PER_CPU,
    IsPerCpu = ENTRY_IS_PER_CPU,
    Park = ENTRY_PARK,
    Unpark = ENTRY_UNPARK,
    Stop = ENTRY_STOP,
    StopPut = ENTRY_STOP_PUT,
    Parkme = ENTRY_PARKME,
    ShouldStop = ENTRY_SHOULD_STOP,
    ShouldPark = ENTRY_SHOULD_PARK,
    ShouldStopOrPark = ENTRY_SHOULD_STOP_OR_PARK,
    FreezableShouldStop = ENTRY_FREEZABLE_SHOULD_STOP,
    DoExit = ENTRY_DO_EXIT,
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 18;
#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    Task::current_raw() as usize
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !CAPTURE_ACTIVE.load(Ordering::Acquire) || !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: u32) -> bool {
    if !CAPTURE_ACTIVE.load(Ordering::Acquire) || !capture_matches() {
        return false;
    }
    if FAIL_TASK.load(Ordering::Relaxed) != current_task_address()
        || FAIL_ENTRY.load(Ordering::Acquire) != entry as u32
    {
        return false;
    }
    if FAIL_STAGE
        .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return false;
    }

    FAIL_ENTRY.store(0, Ordering::Release);
    FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST))]
fn fail_point(_entry: Entry, _stage: u32) -> bool {
    false
}

fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

fn admit(entry: Entry) -> bool {
    record(entry, STAGE_ENTRY);
    if fail_point(entry, STAGE_ENTRY) {
        rollback(entry);
        return false;
    }
    true
}

fn progress(entry: Entry) -> bool {
    record(entry, STAGE_PROGRESS);
    if fail_point(entry, STAGE_PROGRESS) {
        rollback(entry);
        return false;
    }
    true
}

fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

fn error_ptr(error: c_int) -> *mut TaskStruct {
    // SAFETY: Error pointers use the kernel pointer ABI.
    unsafe { bindings::ERR_PTR(error as c_long).cast() }
}

fn errno(error: u32) -> c_int {
    -(error as c_int)
}

/// # Safety
///
/// `completion` must point to writable, properly aligned storage.
unsafe fn init_completion(completion: *mut Completion) {
    // SAFETY: The caller provides writable, properly aligned storage.
    unsafe { bindings::init_completion(completion) };
}

/// # Safety
///
/// `completion` must point to a live initialized completion.
unsafe fn complete_completion(completion: *mut Completion) {
    // SAFETY: The caller owns a live initialized completion.
    unsafe { bindings::complete(completion) };
}

/// # Safety
///
/// `completion` must point to a live initialized completion.
unsafe fn wait_completion(completion: *mut Completion) {
    // SAFETY: The caller owns a live initialized completion.
    unsafe { bindings::wait_for_completion(completion) };
}

/// # Safety
///
/// `completion` must point to a live initialized completion.
unsafe fn wait_completion_killable(completion: *mut Completion) -> c_int {
    // SAFETY: The caller owns a live initialized completion.
    unsafe { bindings::wait_for_completion_killable(completion) }
}

/// Creates a kernel-thread request using an already formatted name.
///
/// # Safety
///
/// `full_name` must be null or point to an allocated NUL-terminated kernel
/// string whose ownership transfers to this entry. `threadfn` must remain
/// valid for the complete lifetime of the created task.
#[export]
unsafe extern "C" fn __kthread_create_on_node(
    threadfn: ThreadFn,
    data: *mut c_void,
    node: c_int,
    full_name: *mut c_char,
) -> *mut TaskStruct {
    if !admit(Entry::CreateNode) || !progress(Entry::CreateNode) {
        // SAFETY: The caller transferred name ownership on entry, including
        // when the failed path accepts a null pointer.
        unsafe { bindings::kfree(full_name.cast()) };
        return error_ptr(errno(bindings::EINTR));
    }

    let mut done = MaybeUninit::<Completion>::uninit();
    // SAFETY: The completion stays on this stack for the complete protocol.
    unsafe { init_completion(done.as_mut_ptr()) };

    // SAFETY: The allocation helper retains the request allocation size.
    let create = unsafe { bindings::rust_helper_kthread_create_info_alloc() };
    if create.is_null() {
        // SAFETY: The caller transferred ownership of a null or allocated
        // string, and the allocation attempt failed.
        unsafe { bindings::kfree(full_name.cast()) };
        return error_ptr(errno(bindings::ENOMEM));
    }

    // SAFETY: The newly allocated request belongs exclusively to this entry.
    unsafe {
        (*create).threadfn = threadfn;
        (*create).data = data;
        (*create).node = node;
        (*create).done = done.as_mut_ptr();
        (*create).full_name = full_name;
    }

    // SAFETY: The complete request is initialized before queue publication.
    unsafe { bindings::rust_helper_kthread_enqueue_create(create) };
    // SAFETY: The creator task is initialized before kthreadd processes the
    // published request.
    unsafe { bindings::rust_helper_kthread_wake_creator() };

    // SAFETY: The completion remains live until this entry removes or waits
    // for the request's completion ownership.
    if unsafe { wait_completion_killable(done.as_mut_ptr()) } != 0 {
        // SAFETY: A non-null exchange transfers request cleanup to this path.
        if unsafe { !bindings::rust_helper_kthread_xchg_done(create, ptr::null_mut()).is_null() } {
            return error_ptr(errno(bindings::EINTR));
        }

        // SAFETY: The other completion owner keeps `done` live long enough to
        // signal this stack completion.
        unsafe { wait_completion(done.as_mut_ptr()) };
    }

    // SAFETY: Completion makes the result field visible to this entry.
    let task = unsafe { (*create).result };
    // SAFETY: This entry owns the unpublished request wrapper.
    unsafe { bindings::kfree(create.cast()) };
    complete(Entry::CreateNode);
    task
}

/// Spawns the kernel thread for one request from the kthreadd context.
///
/// # Safety
///
/// `create` must be a live request removed from the creation queue. Its
/// `threadfn`, `data`, and `full_name` fields must be valid for task creation.
#[export]
unsafe extern "C" fn create_kthread(create: *mut KthreadCreateInfo) {
    if !admit(Entry::CreateKthread) || !progress(Entry::CreateKthread) {
        return;
    }

    // SAFETY: The kthreadd caller owns a live request for current CPU context.
    unsafe { bindings::rust_helper_kthread_set_pref_node(create) };
    // SAFETY: The retained kernel-thread spawner receives the Rust callback
    // and the request's owned formatted name.
    let pid = unsafe { bindings::rust_helper_kthread_spawn(create) };
    if pid < 0 {
        // SAFETY: A null exchange claims request cleanup for this path.
        let done = unsafe { bindings::rust_helper_kthread_xchg_done(create, ptr::null_mut()) };
        // SAFETY: The failed spawn did not transfer the name to a task.
        let full_name = unsafe { (*create).full_name };
        // SAFETY: The request owns the formatted name.
        unsafe { bindings::kfree(full_name.cast()) };
        if done.is_null() {
            // SAFETY: No other owner can retain the request after the null
            // completion exchange.
            unsafe { bindings::kfree(create.cast()) };
            complete(Entry::CreateKthread);
            return;
        }

        // SAFETY: The calling context owns the request and the completion
        // pointer returned by the exchange.
        unsafe {
            (*create).result = error_ptr(pid);
            complete_completion(done.cast::<Completion>());
        }
    }

    complete(Entry::CreateKthread);
}

/// Defines the kernel-thread callback and its startup/shutdown protocol.
///
/// # Safety
///
/// This entry is called only by `kernel_thread()` with a live
/// `KthreadCreateInfo` argument. The callback function must remain valid while
/// the task runs.
#[export]
unsafe extern "C" fn kthread(create_arg: *mut c_void) -> c_int {
    if !admit(Entry::Kthread) || !progress(Entry::Kthread) {
        return errno(bindings::EINTR);
    }

    let create = create_arg.cast::<KthreadCreateInfo>();
    // SAFETY: The kernel_thread callback owns the request until it returns.
    let threadfn = unsafe { (*create).threadfn };
    // SAFETY: The request is live and contains the callback data pointer.
    let data = unsafe { (*create).data };
    // SAFETY: The request is live and owns the optional formatted name.
    let full_name = unsafe { (*create).full_name };

    // SAFETY: A null exchange transfers cleanup responsibility to this task
    // after the creator was interrupted.
    let done = unsafe { bindings::rust_helper_kthread_xchg_done(create, ptr::null_mut()) };
    if done.is_null() {
        // SAFETY: The failed spawn path gave this task ownership of the name
        // and request wrapper.
        unsafe {
            bindings::kfree(full_name.cast());
            bindings::kfree(create.cast());
        }
        complete(Entry::Kthread);
        // SAFETY: Interrupted task creation exits through the direct do_exit
        // entry, either the native Rust implementation or its complete
        // fallback.
        unsafe { bindings::do_exit(errno(bindings::EINTR) as c_long) };
    }

    let current = Task::current_raw();
    // SAFETY: Every task calling this callback has a published kthread layout.
    let kthread = unsafe { bindings::rust_helper_kthread_to(current) };
    // SAFETY: This task exclusively owns its unpublished lifecycle fields at
    // this point and transfers the name from the request.
    unsafe {
        (*kthread).full_name = full_name;
        (*kthread).threadfn = threadfn;
        (*kthread).data = data;
    }

    // SAFETY: The new task inherited the creator's policy and can now be
    // restored to the normal scheduling class in its own task context.
    unsafe { bindings::rust_helper_kthread_set_default_scheduler() };

    // SAFETY: This current task has not yet published itself through `done`.
    unsafe {
        bindings::rust_helper_kthread_set_current_state(bindings::TASK_UNINTERRUPTIBLE as c_long)
    };
    // SAFETY: The task is private until it completes the creator and sleeps.
    unsafe { (*create).result = current };

    // SAFETY: Preemption stays disabled from completion publication through
    // the point where this task schedules out.
    unsafe {
        bindings::rust_helper_kthread_preempt_disable();
        complete_completion(done.cast::<Completion>());
        bindings::rust_helper_kthread_schedule_preempt_disabled();
        bindings::rust_helper_kthread_preempt_enable();
        (*kthread).started = 1;
    }

    // SAFETY: The task remains current, and the retained affinity helper owns
    // the complete affinity-list and mask protocol.
    if unsafe {
        bindings::rust_helper_kthread_affinity_is_free(current)
            && (*kthread).preferred_affinity.is_null()
    } {
        // SAFETY: The current task has an initialized, empty affinity node.
        unsafe { bindings::rust_helper_kthread_affine_node() };
    }

    let mut ret = errno(bindings::EINTR);
    // SAFETY: The stop bit is published with atomic bit operations.
    if unsafe { !bindings::rust_helper_kthread_test_flag(kthread, FLAG_SHOULD_STOP) } {
        // SAFETY: A non-stopping task completes cgroup startup before parking.
        unsafe { bindings::rust_helper_kthread_cgroup_ready() };
        // SAFETY: This entry runs in the task whose park state it consumes.
        unsafe { kthread_parkme() };

        ret = match threadfn {
            Some(threadfn) => {
                // SAFETY: The callback and its data remain live for the task.
                unsafe { threadfn(data) }
            }
            None => errno(bindings::EINVAL),
        };
    }

    complete(Entry::Kthread);
    // SAFETY: The kthread lifecycle requires final exit through the direct
    // do_exit entry, either the native Rust implementation or its complete
    // fallback.
    unsafe { bindings::do_exit(ret as c_long) };
}

/// Initializes one task's kthread-private layout.
///
/// # Safety
///
/// `task` must be an unpublished task marked with `PF_KTHREAD`, and its
/// `worker_private` field must be unused.
#[export]
unsafe extern "C" fn set_kthread_struct(task: *mut TaskStruct) -> bool {
    if !admit(Entry::SetStruct) || !progress(Entry::SetStruct) {
        return false;
    }

    // SAFETY: The unpublished kthread task cannot already own a kthread
    // layout, and the retained helper preserves the original warning.
    if unsafe { bindings::rust_helper_kthread_warn_existing(task) } {
        return false;
    }

    // SAFETY: Zeroed allocation establishes all aggregate fields before they
    // are published through `task->worker_private`.
    let kthread = unsafe { bindings::rust_helper_kthread_alloc() };
    if kthread.is_null() {
        return false;
    }

    // SAFETY: The newly allocated lifecycle layout is exclusively owned.
    unsafe {
        init_completion(bindings::rust_helper_kthread_exited_completion(kthread));
        init_completion(bindings::rust_helper_kthread_parked_completion(kthread));
        bindings::rust_helper_kthread_init_affinity_node(kthread);
        bindings::rust_helper_kthread_set_vfork_done(task, kthread);
    }

    let current = Task::current_raw();
    // SAFETY: The task and current context are live, and the layout remains
    // private until `worker_private` publication.
    unsafe {
        (*kthread).task = task;
        (*kthread).node = bindings::rust_helper_kthread_fork_node(current) as c_uint;
        bindings::rust_helper_kthread_publish_worker_private(task, kthread);
    }

    complete(Entry::SetStruct);
    true
}

/// Frees one task's kthread-private layout after task teardown.
///
/// # Safety
///
/// `task` must no longer execute and must no longer be reachable by task
/// users. A non-null `worker_private` must be the kthread layout allocated for
/// this task.
#[export]
unsafe extern "C" fn free_kthread_struct(task: *mut TaskStruct) {
    if !admit(Entry::FreeStruct) || !progress(Entry::FreeStruct) {
        return;
    }

    // SAFETY: The final task-release caller owns the task layout.
    let kthread = unsafe { bindings::rust_helper_kthread_to(task) };
    if kthread.is_null() {
        complete(Entry::FreeStruct);
        return;
    }

    // SAFETY: The final release context owns every remaining layout resource.
    unsafe {
        bindings::rust_helper_kthread_warn_blkcg(kthread);
        bindings::rust_helper_kthread_clear_worker_private(task);
        let full_name = (*kthread).full_name;
        bindings::kfree(full_name.cast());
        bindings::kfree(kthread.cast());
    }
    complete(Entry::FreeStruct);
}

/// Creates a CPU-bound kernel thread and publishes its per-CPU binding state.
///
/// # Safety
///
/// `namefmt` must be a valid NUL-terminated format restricted to one unsigned
/// CPU argument. `cpu` must identify a possible CPU, and `threadfn` must remain
/// valid for the complete task lifetime.
#[export]
unsafe extern "C" fn kthread_create_on_cpu(
    threadfn: ThreadFn,
    data: *mut c_void,
    cpu: c_uint,
    namefmt: *const c_char,
) -> *mut TaskStruct {
    if !admit(Entry::CreateCpu) || !progress(Entry::CreateCpu) {
        return error_ptr(errno(bindings::EINTR));
    }

    // SAFETY: The retained variadic formatter consumes exactly one CPU
    // argument and returns an owned kernel string.
    let full_name = unsafe { bindings::rust_helper_kthread_format_cpu_name(namefmt, cpu) };
    if full_name.is_null() {
        complete(Entry::CreateCpu);
        return error_ptr(errno(bindings::ENOMEM));
    }

    // SAFETY: A possible CPU has a valid CPU-to-node mapping or `NUMA_NO_NODE`.
    let node = unsafe { bindings::rust_helper_kthread_cpu_to_node(cpu) };
    // SAFETY: The already formatted name transfers to the direct creation
    // entry, which owns both success and error disposal.
    let task = unsafe { __kthread_create_on_node(threadfn, data, node, full_name) };
    // SAFETY: The creation entry returns a task pointer or an encoded error.
    if unsafe { bindings::IS_ERR(task.cast()) } {
        complete(Entry::CreateCpu);
        return task;
    }

    // SAFETY: The retained bind operation consumes an unpublished task and
    // preserves its waiting and affinity boundary.
    unsafe {
        bindings::rust_helper_kthread_bind_cpu(task, cpu);
        bindings::rust_helper_kthread_set_cpu(task, cpu);
    }
    complete(Entry::CreateCpu);
    task
}

/// Updates whether a kthread is per-CPU and stores its associated CPU.
///
/// # Safety
///
/// `task` must point to a live task. A valid kthread must already have
/// `PF_NO_SETAFFINITY` when the retained diagnostic requires it.
#[export]
unsafe extern "C" fn kthread_set_per_cpu(task: *mut TaskStruct, cpu: c_int) {
    if !admit(Entry::SetPerCpu) || !progress(Entry::SetPerCpu) {
        return;
    }

    // SAFETY: The caller supplies a live task that may not be a kthread.
    let kthread = unsafe { bindings::rust_helper_kthread_to(task) };
    if kthread.is_null() {
        complete(Entry::SetPerCpu);
        return;
    }

    // SAFETY: The retained diagnostic preserves the original bound-task
    // warning without changing the transition.
    unsafe { bindings::rust_helper_kthread_warn_not_bound(task) };
    if cpu < 0 {
        // SAFETY: The layout remains live and the atomic flag helper clears the
        // per-CPU membership.
        unsafe {
            bindings::rust_helper_kthread_clear_flag(kthread, FLAG_IS_PER_CPU);
        }
        complete(Entry::SetPerCpu);
        return;
    }

    // SAFETY: The task and layout remain live, and Rust owns the store before
    // the membership publication.
    unsafe {
        bindings::rust_helper_kthread_set_cpu(task, cpu as c_uint);
        bindings::rust_helper_kthread_set_flag(kthread, FLAG_IS_PER_CPU);
    }
    complete(Entry::SetPerCpu);
}

/// Reports whether a task is a per-CPU kthread.
///
/// # Safety
///
/// `task` must remain live for the complete query.
#[export]
unsafe extern "C" fn kthread_is_per_cpu(task: *mut TaskStruct) -> bool {
    if !admit(Entry::IsPerCpu) || !progress(Entry::IsPerCpu) {
        return false;
    }

    // SAFETY: Non-kthread tasks return null without reading kthread storage.
    let kthread = unsafe { bindings::rust_helper_kthread_from_task(task) };
    let per_cpu = // SAFETY: A non-null pointer identifies live kthread storage.
        unsafe {
            !kthread.is_null()
                && bindings::rust_helper_kthread_test_flag(kthread, FLAG_IS_PER_CPU)
        };
    complete(Entry::IsPerCpu);
    per_cpu
}

/// Parks a kthread and waits until it has scheduled out in park state.
///
/// # Safety
///
/// `task` must point to a live kthread task. The caller must serialize parking
/// against unparking and stopping for that task.
#[export]
unsafe extern "C" fn kthread_park(task: *mut TaskStruct) -> c_int {
    if !admit(Entry::Park) || !progress(Entry::Park) {
        return errno(bindings::EBUSY);
    }

    // SAFETY: The caller supplies a live kthread task.
    let kthread = unsafe { bindings::rust_helper_kthread_to(task) };
    // SAFETY: The retained diagnostic checks the task exit flag without
    // changing the caller's ownership.
    if unsafe { bindings::rust_helper_kthread_warn_exiting(task) } {
        complete(Entry::Park);
        return errno(bindings::ENOSYS);
    }
    // SAFETY: The retained diagnostic checks the already-parked state.
    if unsafe { bindings::rust_helper_kthread_warn_parked(kthread) } {
        complete(Entry::Park);
        return errno(bindings::EBUSY);
    }

    // SAFETY: The live layout owns the atomic parked-state bit.
    unsafe { bindings::rust_helper_kthread_set_flag(kthread, FLAG_SHOULD_PARK) };
    if task != Task::current_raw() {
        // SAFETY: The target task remains live and is woken before waiting for
        // its park completion.
        unsafe { bindings::rust_helper_kthread_wake_process(task) };
        // SAFETY: The completion belongs to the live target task and is
        // initialized by `set_kthread_struct()`.
        unsafe {
            wait_completion(bindings::rust_helper_kthread_parked_completion(kthread));
        }
        // SAFETY: The retained helper waits for the target to schedule out and
        // preserves the original parked-state diagnostic.
        unsafe { bindings::rust_helper_kthread_wait_and_warn_parked(task) };
    }

    complete(Entry::Park);
    0
}

/// Clears a kthread's parked state and makes it runnable again.
///
/// # Safety
///
/// `task` must point to a live kthread task. The caller must serialize unpark
/// against parking and stopping for that task.
#[export]
unsafe extern "C" fn kthread_unpark(task: *mut TaskStruct) {
    if !admit(Entry::Unpark) || !progress(Entry::Unpark) {
        return;
    }

    // SAFETY: The caller supplies a live kthread task.
    let kthread = unsafe { bindings::rust_helper_kthread_to(task) };
    // SAFETY: The atomic parked-state bit protects this early return.
    if unsafe { !bindings::rust_helper_kthread_test_flag(kthread, FLAG_SHOULD_PARK) } {
        complete(Entry::Unpark);
        return;
    }

    // SAFETY: Per-CPU membership and the stored CPU remain stable under the
    // caller's lifecycle serialization.
    if unsafe { bindings::rust_helper_kthread_test_flag(kthread, FLAG_IS_PER_CPU) } {
        // SAFETY: The retained bind waits for park state and restores the
        // original per-CPU mask while the task remains parked.
        unsafe {
            bindings::rust_helper_kthread_bind_parked(
                task,
                bindings::rust_helper_kthread_cpu(kthread),
            );
        }
    }

    // SAFETY: Rust clears the park request before publishing the wakeup.
    unsafe {
        bindings::rust_helper_kthread_clear_flag(kthread, FLAG_SHOULD_PARK);
        bindings::rust_helper_kthread_wake_parked(task);
    }
    complete(Entry::Unpark);
}

/// Stops a kthread, waits for exit, and returns the callback result.
///
/// # Safety
///
/// `task` must point to a live task created for kthread operation. The caller
/// must ensure its task reference remains valid through this call.
#[export]
unsafe extern "C" fn kthread_stop(task: *mut TaskStruct) -> c_int {
    if !admit(Entry::Stop) || !progress(Entry::Stop) {
        return errno(bindings::EINTR);
    }

    // SAFETY: The retained tracepoint consumes the caller's live task pointer.
    unsafe { bindings::rust_helper_kthread_trace_stop(task) };
    // SAFETY: This entry acquires a task reference held until after the exit
    // completion publishes the result.
    unsafe { bindings::rust_helper_kthread_get_task_struct(task) };

    // SAFETY: The new task reference makes the kthread layout safe to access.
    let kthread = unsafe { bindings::rust_helper_kthread_to(task) };
    // SAFETY: The stop bit is set before unparking the target task.
    unsafe {
        bindings::rust_helper_kthread_set_flag(kthread, FLAG_SHOULD_STOP);
    }
    // SAFETY: This direct entry unparks the same live task before wakeup.
    unsafe { kthread_unpark(task) };
    // SAFETY: The task remains live and receives the stop wakeup signal before
    // scheduler wakeup.
    unsafe {
        bindings::rust_helper_kthread_set_notify_signal(task);
        bindings::rust_helper_kthread_wake_process(task);
    }
    // SAFETY: The exit completion belongs to the live task and orders the
    // callback result publication.
    unsafe {
        wait_completion(bindings::rust_helper_kthread_exited_completion(kthread));
    }

    // SAFETY: Exit completion orders the final result store before this read.
    let result = unsafe { (*kthread).result };
    // SAFETY: The entry releases the task reference acquired above.
    unsafe { bindings::rust_helper_kthread_put_task_struct(task) };
    // SAFETY: The retained tracepoint records the completed stop result.
    unsafe { bindings::rust_helper_kthread_trace_stop_ret(result) };

    complete(Entry::Stop);
    result
}

/// Stops a kthread and releases the caller's extra task reference.
///
/// # Safety
///
/// `task` must point to a live kthread task. The caller must own an extra
/// task reference that remains valid until this entry completes.
#[export]
unsafe extern "C" fn kthread_stop_put(task: *mut TaskStruct) -> c_int {
    if !admit(Entry::StopPut) || !progress(Entry::StopPut) {
        return errno(bindings::EINTR);
    }

    // SAFETY: The caller's extra reference keeps the target valid through the
    // stop operation and the following final reference release.
    let result = unsafe { kthread_stop(task) };
    // SAFETY: This entry consumes the caller's extra task reference.
    unsafe { bindings::rust_helper_kthread_put_task_struct(task) };
    complete(Entry::StopPut);
    result
}

/// Parks the current kthread until its park bit clears.
///
/// # Safety
///
/// This entry must run in the context of a live kthread task.
#[export]
unsafe extern "C" fn kthread_parkme() {
    if !admit(Entry::Parkme) || !progress(Entry::Parkme) {
        return;
    }

    let current = Task::current_raw();
    // SAFETY: The current task is necessarily a kthread for this API.
    let kthread = unsafe { bindings::rust_helper_kthread_to(current) };
    loop {
        // SAFETY: The current task serializes `TASK_PARKED` against pending
        // wakeups with the retained special-state store.
        unsafe { bindings::rust_helper_kthread_set_special_state(bindings::TASK_PARKED as c_long) };
        // SAFETY: The atomic park bit determines whether this loop may sleep.
        if unsafe { !bindings::rust_helper_kthread_test_flag(kthread, FLAG_SHOULD_PARK) } {
            break;
        }

        // SAFETY: The current task disables preemption while publishing park
        // completion and switching out.
        unsafe {
            bindings::rust_helper_kthread_preempt_disable();
            complete_completion(bindings::rust_helper_kthread_parked_completion(kthread));
            bindings::rust_helper_kthread_schedule_preempt_disabled();
            bindings::rust_helper_kthread_preempt_enable();
        }
    }

    // SAFETY: The current task is leaving the parked protocol.
    unsafe { bindings::rust_helper_kthread_set_current_state(bindings::TASK_RUNNING as c_long) };
    complete(Entry::Parkme);
}

/// Reports whether the current kthread must stop.
///
/// # Safety
///
/// This entry must run in the context of a live kthread task.
#[export]
unsafe extern "C" fn kthread_should_stop() -> bool {
    if !admit(Entry::ShouldStop) || !progress(Entry::ShouldStop) {
        return false;
    }

    let current = Task::current_raw();
    // SAFETY: The current task has a live kthread layout.
    let kthread = unsafe { bindings::rust_helper_kthread_to(current) };
    // SAFETY: The stop bit is read with the retained atomic bit helper.
    let stop = unsafe { bindings::rust_helper_kthread_test_flag(kthread, FLAG_SHOULD_STOP) };
    complete(Entry::ShouldStop);
    stop
}

/// Reports whether the current kthread must park.
///
/// # Safety
///
/// This entry must run in the context of a live kthread task.
#[export]
unsafe extern "C" fn kthread_should_park() -> bool {
    if !admit(Entry::ShouldPark) || !progress(Entry::ShouldPark) {
        return false;
    }

    let current = Task::current_raw();
    // SAFETY: The current task has a live kthread layout.
    let kthread = unsafe { bindings::rust_helper_kthread_to(current) };
    // SAFETY: The park bit is read with the retained atomic bit helper.
    let park = unsafe { bindings::rust_helper_kthread_test_flag(kthread, FLAG_SHOULD_PARK) };
    complete(Entry::ShouldPark);
    park
}

/// Reports whether the current task is a kthread that must stop or park.
///
/// # Safety
///
/// This entry runs in current task context and accepts non-kthread tasks.
#[export]
unsafe extern "C" fn kthread_should_stop_or_park() -> bool {
    if !admit(Entry::ShouldStopOrPark) || !progress(Entry::ShouldStopOrPark) {
        return false;
    }

    let current = Task::current_raw();
    // SAFETY: Non-kthread tasks return null without reading kthread storage.
    let kthread = unsafe { bindings::rust_helper_kthread_from_task(current) };
    let pending = // SAFETY: A non-null pointer identifies live kthread storage.
        unsafe {
            !kthread.is_null()
                && (bindings::rust_helper_kthread_test_flag(kthread, FLAG_SHOULD_STOP)
                    || bindings::rust_helper_kthread_test_flag(
                        kthread,
                        FLAG_SHOULD_PARK,
                    ))
        };
    complete(Entry::ShouldStopOrPark);
    pending
}

/// Reports and records the freezer result for a freezable kthread.
///
/// # Safety
///
/// This entry must run in kthread context that may sleep. `was_frozen` must be
/// null or point to writable task-local storage.
#[export]
unsafe extern "C" fn kthread_freezable_should_stop(was_frozen: *mut bool) -> bool {
    if !admit(Entry::FreezableShouldStop) || !progress(Entry::FreezableShouldStop) {
        return false;
    }

    // SAFETY: This lifecycle predicate is allowed to sleep.
    unsafe { bindings::rust_helper_kthread_might_sleep() };

    let current = Task::current_raw();
    let mut frozen = false;
    // SAFETY: The freezer query runs in the current task context.
    if unsafe { bindings::rust_helper_kthread_freezing(current) } {
        // SAFETY: The retained refrigerator operation handles the current
        // freezable kthread and preserves the stop-aware behavior.
        frozen = unsafe { bindings::rust_helper_kthread_refrigerator() };
    }

    if !was_frozen.is_null() {
        // SAFETY: The caller supplied optional writable output storage.
        unsafe { ptr::write(was_frozen, frozen) };
    }

    // SAFETY: Freezable stop uses the same direct stop predicate after the
    // freezer transition.
    let stop = unsafe { kthread_should_stop() };
    complete(Entry::FreezableShouldStop);
    stop
}

/// Publishes a kthread's exit result and releases affinity state.
///
/// # Safety
///
/// `kthread` must be the current task's live kthread layout and the task must
/// be in its final exit path.
#[export]
unsafe extern "C" fn kthread_do_exit(kthread: *mut Kthread, result: c_long) {
    if !admit(Entry::DoExit) || !progress(Entry::DoExit) {
        return;
    }

    // SAFETY: The current exiting task owns its lifecycle layout and result.
    unsafe { (*kthread).result = result as c_int };
    // SAFETY: The affinity-list ownership is protected by the retained lock.
    if unsafe { !bindings::rust_helper_kthread_affinity_empty(kthread) } {
        // SAFETY: The lock serializes the complete node unlink.
        unsafe {
            bindings::rust_helper_kthread_affinity_lock();
            bindings::rust_helper_kthread_affinity_unlink(kthread);
            bindings::rust_helper_kthread_affinity_unlock();
        }

        // SAFETY: The unlinked layout is no longer shared with affinity
        // iteration.
        if unsafe { !(*kthread).preferred_affinity.is_null() } {
            // SAFETY: This exit path owns the preferred mask reference.
            unsafe {
                bindings::rust_helper_kthread_free_preferred_affinity(kthread);
            }
        }
    }

    complete(Entry::DoExit);
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
impl Entry {
    fn from_u32(value: u32) -> Option<Self> {
        let entry = match value {
            ENTRY_CREATE_NODE => Self::CreateNode,
            ENTRY_CREATE_KTHREAD => Self::CreateKthread,
            ENTRY_KTHREAD => Self::Kthread,
            ENTRY_SET_STRUCT => Self::SetStruct,
            ENTRY_FREE_STRUCT => Self::FreeStruct,
            ENTRY_CREATE_CPU => Self::CreateCpu,
            ENTRY_SET_PER_CPU => Self::SetPerCpu,
            ENTRY_IS_PER_CPU => Self::IsPerCpu,
            ENTRY_PARK => Self::Park,
            ENTRY_UNPARK => Self::Unpark,
            ENTRY_STOP => Self::Stop,
            ENTRY_STOP_PUT => Self::StopPut,
            ENTRY_PARKME => Self::Parkme,
            ENTRY_SHOULD_STOP => Self::ShouldStop,
            ENTRY_SHOULD_PARK => Self::ShouldPark,
            ENTRY_SHOULD_STOP_OR_PARK => Self::ShouldStopOrPark,
            ENTRY_FREEZABLE_SHOULD_STOP => Self::FreezableShouldStop,
            ENTRY_DO_EXIT => Self::DoExit,
            _ => return None,
        };
        Some(entry)
    }
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
fn create_plan(interrupted: bool, done_owned: bool) -> u32 {
    if !interrupted {
        bindings::RUST_KTHREAD_TEST_CREATE_RESULT
    } else if done_owned {
        bindings::RUST_KTHREAD_TEST_CREATE_INTERRUPTED
    } else {
        bindings::RUST_KTHREAD_TEST_CREATE_WAIT
    }
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
fn park_plan(exiting: bool, parked: bool, self_task: bool) -> u32 {
    if exiting || parked {
        bindings::RUST_KTHREAD_TEST_PARK_NOOP
    } else if self_task {
        bindings::RUST_KTHREAD_TEST_PARK_SELF
    } else {
        bindings::RUST_KTHREAD_TEST_PARK_REMOTE
    }
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
fn unpark_plan(parked: bool, per_cpu: bool) -> u32 {
    if !parked {
        bindings::RUST_KTHREAD_TEST_UNPARK_SKIP
    } else if per_cpu {
        bindings::RUST_KTHREAD_TEST_UNPARK_BIND
    } else {
        bindings::RUST_KTHREAD_TEST_UNPARK_CLEAR
    }
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
fn stop_plan(parked: bool) -> u32 {
    if parked {
        bindings::RUST_KTHREAD_TEST_STOP_UNPARK
    } else {
        bindings::RUST_KTHREAD_TEST_STOP_SKIP_UNPARK
    }
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
fn cpu_plan(kthread: bool, _bound: bool, cpu: c_int) -> u32 {
    if !kthread {
        bindings::RUST_KTHREAD_TEST_CPU_REJECT
    } else if cpu < 0 {
        bindings::RUST_KTHREAD_TEST_CPU_CLEAR
    } else {
        bindings::RUST_KTHREAD_TEST_CPU_SET
    }
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
fn exit_plan(linked: bool, preferred: bool) -> u32 {
    if !linked {
        bindings::RUST_KTHREAD_TEST_EXIT_SKIP
    } else if preferred {
        bindings::RUST_KTHREAD_TEST_EXIT_FREE
    } else {
        bindings::RUST_KTHREAD_TEST_EXIT_UNLINK
    }
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
fn observe_synthetic(entry: Entry) {
    CAPTURE_ACTIVE.store(true, Ordering::Release);
    record(entry, STAGE_ENTRY);
    record(entry, STAGE_PROGRESS);
    complete(entry);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Clears all focused counters and armed failure state.
#[export]
extern "C" fn rust_kthread_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Selects unrestricted or current-task-isolated observation.
#[export]
extern "C" fn rust_kthread_test_scope(isolated: bool) {
    CAPTURE_ACTIVE.store(false, Ordering::Release);
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
    if isolated {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    } else {
        CAPTURE_TASK.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Opens or closes an explicit production-call observation window.
#[export]
extern "C" fn rust_kthread_test_capture(active: bool) {
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Arms one entry or progress failure for the current task.
#[export]
extern "C" fn rust_kthread_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_kthread_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_kthread_test_count(entry: u32, stage: u32) -> u32 {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Returns whether no injected failure or observation state remains.
#[export]
extern "C" fn rust_kthread_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAIL_TASK.load(Ordering::Acquire) == 0
        && FAILURES.load(Ordering::Acquire) == 0
        && !CAPTURE_ACTIVE.load(Ordering::Acquire)
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Drives one direct entry after the caller arms an early failure.
///
/// # Safety
///
/// The caller must arm an entry or progress failure for `entry`. The focused
/// path consumes that failure before any argument dereference or mutation.
#[export]
unsafe extern "C" fn rust_kthread_test_exercise(entry: u32) {
    let Some(entry) = Entry::from_u32(entry) else {
        return;
    };

    CAPTURE_ACTIVE.store(true, Ordering::Release);
    // SAFETY: The caller armed an early failure. Each listed path returns at
    // admission or progress before dereferencing its null arguments.
    unsafe {
        match entry {
            Entry::CreateNode => {
                let _ = __kthread_create_on_node(None, ptr::null_mut(), -1, ptr::null_mut());
            }
            Entry::CreateKthread => create_kthread(ptr::null_mut()),
            Entry::Kthread => {
                let _ = kthread(ptr::null_mut());
            }
            Entry::SetStruct => {
                let _ = set_kthread_struct(ptr::null_mut());
            }
            Entry::FreeStruct => free_kthread_struct(ptr::null_mut()),
            Entry::CreateCpu => {
                let _ = kthread_create_on_cpu(None, ptr::null_mut(), 0, ptr::null());
            }
            Entry::SetPerCpu => kthread_set_per_cpu(ptr::null_mut(), -1),
            Entry::IsPerCpu => {
                let _ = kthread_is_per_cpu(ptr::null_mut());
            }
            Entry::Park => {
                let _ = kthread_park(ptr::null_mut());
            }
            Entry::Unpark => kthread_unpark(ptr::null_mut()),
            Entry::Stop => {
                let _ = kthread_stop(ptr::null_mut());
            }
            Entry::StopPut => {
                let _ = kthread_stop_put(ptr::null_mut());
            }
            Entry::Parkme => kthread_parkme(),
            Entry::ShouldStop => {
                let _ = kthread_should_stop();
            }
            Entry::ShouldPark => {
                let _ = kthread_should_park();
            }
            Entry::ShouldStopOrPark => {
                let _ = kthread_should_stop_or_park();
            }
            Entry::FreezableShouldStop => {
                let _ = kthread_freezable_should_stop(ptr::null_mut());
            }
            Entry::DoExit => kthread_do_exit(ptr::null_mut(), 0),
        }
    }
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Observes every entry and stage through the shared synthetic state path.
#[export]
extern "C" fn rust_kthread_test_observe_all() {
    for entry in [
        Entry::CreateNode,
        Entry::CreateKthread,
        Entry::Kthread,
        Entry::SetStruct,
        Entry::FreeStruct,
        Entry::CreateCpu,
        Entry::SetPerCpu,
        Entry::IsPerCpu,
        Entry::Park,
        Entry::Unpark,
        Entry::Stop,
        Entry::StopPut,
        Entry::Parkme,
        Entry::ShouldStop,
        Entry::ShouldPark,
        Entry::ShouldStopOrPark,
        Entry::FreezableShouldStop,
        Entry::DoExit,
    ] {
        observe_synthetic(entry);
    }
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Computes the interrupted-create completion and result plan.
#[export]
extern "C" fn rust_kthread_test_create_plan(interrupted: bool, done_owned: bool) -> u32 {
    create_plan(interrupted, done_owned)
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Computes the exiting, parked, or self-park plan.
#[export]
extern "C" fn rust_kthread_test_park_plan(exiting: bool, parked: bool, self_task: bool) -> u32 {
    park_plan(exiting, parked, self_task)
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Computes the parked-state and per-CPU unpark plan.
#[export]
extern "C" fn rust_kthread_test_unpark_plan(parked: bool, per_cpu: bool) -> u32 {
    unpark_plan(parked, per_cpu)
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Computes whether stopping must unpark the target.
#[export]
extern "C" fn rust_kthread_test_stop_plan(parked: bool) -> u32 {
    stop_plan(parked)
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Computes the per-CPU task admission and state update plan.
#[export]
extern "C" fn rust_kthread_test_cpu_plan(kthread: bool, bound: bool, cpu: c_int) -> u32 {
    cpu_plan(kthread, bound, cpu)
}

#[cfg(CONFIG_KTHREAD_LIFECYCLE_STATE_KUNIT_TEST)]
/// Computes the linked and preferred-affinity exit cleanup plan.
#[export]
extern "C" fn rust_kthread_test_exit_plan(linked: bool, preferred: bool) -> u32 {
    exit_plan(linked, preferred)
}

const _: () = {
    assert!(Entry::CreateNode as u32 == 1);
    assert!(Entry::DoExit as u32 == 18);
    assert!(STAGE_COMPLETE == 3);
};
