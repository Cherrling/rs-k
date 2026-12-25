// SPDX-License-Identifier: GPL-2.0-only

//! Native eventpoll watch and teardown state.
//!
//! Rust directly defines epoll control transactions, closing-file cleanup,
//! watch insertion and modification, single-item removal, the two-pass
//! eventpoll close sequence, and final release. C retains the eventpoll
//! layouts, descriptor and callback ABI, nested-topology lock and walk,
//! RB-tree/list/lock/RCU/slab/waitqueue primitives, and the complete fallback.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use core::ffi::c_int;
#[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
use core::ffi::c_uint;
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type EpCtlCtx = bindings::ep_ctl_ctx;
type EpPqueue = bindings::ep_pqueue;
type Epitem = bindings::epitem;
type EpitemsHead = bindings::epitems_head;
type EpollEvent = bindings::epoll_event;
type EpollKey = bindings::epoll_key;
type Eventpoll = bindings::eventpoll;
type File = bindings::file;
type PollTable = bindings::poll_table;
type RbNode = bindings::rb_node;
type WaitQueueHead = bindings::wait_queue_head_t;

// UAPI poll bits use __force casts in C, so bindgen omits them.
const WAKEUP_BIT: u32 = 1 << 29;
const EXCLUSIVE_BIT: u32 = 1 << 28;

const EPERM: c_int = bindings::EPERM as c_int;
const EINVAL: c_int = bindings::EINVAL as c_int;
const EIO: c_int = bindings::EIO as c_int;
const EEXIST: c_int = bindings::EEXIST as c_int;
const ENOENT: c_int = bindings::ENOENT as c_int;
const EBADF: c_int = bindings::EBADF as c_int;
const ENOMEM: c_int = bindings::ENOMEM as c_int;

const EPOLL_CTL_ADD: c_int = bindings::EPOLL_CTL_ADD as c_int;
const EPOLL_CTL_DEL: c_int = bindings::EPOLL_CTL_DEL as c_int;
const EPOLL_CTL_MOD: c_int = bindings::EPOLL_CTL_MOD as c_int;

const EP_UNACTIVE_PTR: *mut EpitemsHead = ptr::without_provenance_mut(usize::MAX);

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Ctl = 0,
    CtlFile = 1,
    ReleaseFile = 2,
    Insert = 3,
    Modify = 4,
    Remove = 5,
    DrainPollwaits = 6,
    DrainTree = 7,
    ClearAndPut = 8,
    Free = 9,
    Alloc = 10,
    Attach = 11,
    ReversePath = 12,
    Wakeup = 13,
    PollQueue = 14,
    ReadyPublish = 15,
}

#[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 16;
#[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
    COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[inline]
fn stage_failure(stage: Stage) -> bool {
    record(stage);
    #[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
    let failed = NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok();
    #[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
    if failed {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

unsafe fn file_get(fd: c_int) -> *mut File {
    unsafe { bindings::rust_helper_epoll_watch_file_get(fd) }
}

unsafe fn file_put(file: *mut File) {
    unsafe { bindings::rust_helper_epoll_watch_file_put(file) };
}

unsafe fn file_can_poll(file: *mut File) -> bool {
    unsafe { bindings::rust_helper_epoll_watch_file_can_poll(file) }
}

unsafe fn is_file_epoll(file: *mut File) -> bool {
    unsafe { bindings::rust_helper_epoll_watch_is_file_epoll(file) }
}

unsafe fn take_care_of_wakeup(event: *mut EpollEvent, has_event: bool) {
    unsafe {
        bindings::rust_helper_epoll_watch_take_care_of_wakeup(event, has_event);
    }
}

unsafe fn exclusive_ok_bits() -> u32 {
    unsafe { bindings::rust_helper_epoll_watch_exclusive_ok_bits() }
}

unsafe fn error_hup_bits() -> u32 {
    unsafe { bindings::rust_helper_epoll_watch_error_hup_bits() }
}

unsafe fn ep_ctl_lock(
    ctx: *mut EpCtlCtx,
    ep: *mut Eventpoll,
    op: c_int,
    epfile: *mut File,
    tfile: *mut File,
    nonblock: bool,
) -> c_int {
    unsafe { bindings::rust_helper_epoll_watch_ep_ctl_lock(ctx, ep, op, epfile, tfile, nonblock) }
}

unsafe fn ep_ctl_unlock(ctx: *mut EpCtlCtx, ep: *mut Eventpoll, full_check: c_int) {
    unsafe {
        bindings::rust_helper_epoll_watch_ep_ctl_unlock(ctx, ep, full_check);
    }
}

unsafe fn ep_find(ep: *mut Eventpoll, key: *mut EpollKey) -> *mut Epitem {
    unsafe { bindings::rust_helper_epoll_watch_ep_find(ep, key) }
}

unsafe fn mutex_lock(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_mutex_lock(ep) };
}

unsafe fn mutex_unlock(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_mutex_unlock(ep) };
}

unsafe fn target_mutex_lock(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_target_mutex_lock(ep) };
}

unsafe fn target_mutex_unlock(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_target_mutex_unlock(ep) };
}

unsafe fn alloc_epitem(
    ep: *mut Eventpoll,
    event: *const EpollEvent,
    key: *mut EpollKey,
) -> *mut Epitem {
    unsafe { bindings::rust_helper_epoll_watch_alloc_epitem(ep, event, key) }
}

unsafe fn epitem_is_error(epi: *const Epitem) -> bool {
    unsafe { bindings::rust_helper_epoll_watch_epitem_is_error(epi) }
}

unsafe fn epitem_error(epi: *const Epitem) -> c_int {
    unsafe { bindings::rust_helper_epoll_watch_epitem_error(epi) }
}

unsafe fn free_unregistered(ep: *mut Eventpoll, epi: *mut Epitem) {
    unsafe {
        bindings::rust_helper_epoll_watch_free_unregistered_epitem(ep, epi);
    }
}

unsafe fn attach_file(file: *mut File, epi: *mut Epitem) -> c_int {
    unsafe { bindings::rust_helper_epoll_watch_attach_file(file, epi) }
}

unsafe fn list_file(file: *mut File, ctx: *mut EpCtlCtx) {
    unsafe { bindings::rust_helper_epoll_watch_list_file(file, ctx) };
}

unsafe fn rbtree_insert(ep: *mut Eventpoll, epi: *mut Epitem) {
    unsafe { bindings::rust_helper_epoll_watch_rbtree_insert(ep, epi) };
}

unsafe fn ep_get(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_get(ep) };
}

unsafe fn ep_put(ep: *mut Eventpoll) -> bool {
    unsafe { bindings::rust_helper_epoll_watch_put(ep) }
}

unsafe fn reverse_path_check(ctx: *mut EpCtlCtx) -> c_int {
    unsafe { bindings::rust_helper_epoll_watch_reverse_path_check(ctx) }
}

unsafe fn has_wakeup_source(epi: *const Epitem) -> bool {
    unsafe { bindings::rust_helper_epoll_watch_has_wakeup_source(epi) }
}

unsafe fn create_wakeup_source(epi: *mut Epitem) -> c_int {
    unsafe { bindings::rust_helper_epoll_watch_create_wakeup_source(epi) }
}

unsafe fn destroy_wakeup_source(epi: *mut Epitem) {
    unsafe { bindings::rust_helper_epoll_watch_destroy_wakeup_source(epi) };
}

unsafe fn set_interest(epi: *mut Epitem, event: *const EpollEvent) {
    unsafe { bindings::rust_helper_epoll_watch_set_interest(epi, event) };
}

unsafe fn memory_barrier() {
    unsafe { bindings::rust_helper_epoll_watch_memory_barrier() };
}

unsafe fn init_plain_poll_table(pt: *mut PollTable) {
    unsafe { bindings::rust_helper_epoll_watch_init_plain_poll_table(pt) };
}

unsafe fn init_insert_poll_table(epq: *mut EpPqueue, epi: *mut Epitem) {
    unsafe {
        bindings::rust_helper_epoll_watch_init_insert_poll_table(epq, epi);
    }
}

unsafe fn poll_queue_ok(epq: *const EpPqueue) -> bool {
    unsafe { bindings::rust_helper_epoll_watch_poll_queue_ok(epq) }
}

unsafe fn item_poll(epi: *const Epitem, pt: *mut PollTable, depth: c_int) -> u32 {
    unsafe { bindings::rust_helper_epoll_watch_item_poll(epi, pt, depth) }
}

unsafe fn set_busy_poll_napi_id(epi: *mut Epitem) {
    unsafe { bindings::rust_helper_epoll_watch_set_busy_poll_napi_id(epi) };
}

unsafe fn item_linked(epi: *const Epitem) -> bool {
    unsafe { bindings::rust_helper_epoll_watch_item_linked(epi) }
}

unsafe fn lock_ready(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_lock_ready(ep) };
}

unsafe fn unlock_ready(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_unlock_ready(ep) };
}

unsafe fn add_ready_tail(epi: *mut Epitem) {
    unsafe { bindings::rust_helper_epoll_watch_add_ready_tail(epi) };
}

unsafe fn pm_stay_awake_epi(epi: *mut Epitem) {
    unsafe { bindings::rust_helper_epoll_watch_pm_stay_awake_epi(epi) };
}

unsafe fn waitqueue_active(wq: *mut WaitQueueHead) -> bool {
    unsafe { bindings::rust_helper_epoll_watch_waitqueue_active(wq) }
}

unsafe fn wake_up(wq: *mut WaitQueueHead) {
    unsafe { bindings::rust_helper_epoll_watch_wake_up(wq) };
}

unsafe fn safewake(ep: *mut Eventpoll, epi: *mut Epitem, pollflags: u32) {
    unsafe { bindings::rust_helper_epoll_watch_safewake(ep, epi, pollflags) };
}

unsafe fn assert_holds(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_assert_holds(ep) };
}

unsafe fn unregister_pollwait(ep: *mut Eventpoll, epi: *mut Epitem) {
    unsafe {
        bindings::rust_helper_epoll_watch_unregister_pollwait(ep, epi);
    }
}

unsafe fn pin_file(epi: *const Epitem) -> *mut File {
    unsafe { bindings::rust_helper_epoll_watch_pin_file(epi) }
}

unsafe fn remove_file(ep: *mut Eventpoll, epi: *mut Epitem, file: *mut File) {
    unsafe {
        bindings::rust_helper_epoll_watch_remove_file(ep, epi, file);
    }
}

unsafe fn remove_epi(ep: *mut Eventpoll, epi: *mut Epitem) {
    unsafe { bindings::rust_helper_epoll_watch_remove_epi(ep, epi) };
}

unsafe fn warn_last_put() {
    unsafe { bindings::rust_helper_epoll_watch_warn_last_put() };
}

unsafe fn lock_file(file: *mut File) {
    unsafe { bindings::rust_helper_epoll_watch_lock_file(file) };
}

unsafe fn unlock_file(file: *mut File) {
    unsafe { bindings::rust_helper_epoll_watch_unlock_file(file) };
}

unsafe fn file_has_epitems(file: *mut File) -> bool {
    unsafe { bindings::rust_helper_epoll_watch_file_has_epitems(file) }
}

unsafe fn first_file_epi(file: *mut File) -> *mut Epitem {
    unsafe { bindings::rust_helper_epoll_watch_first_file_epi(file) }
}

unsafe fn rb_first(ep: *mut Eventpoll) -> *mut RbNode {
    unsafe { bindings::rust_helper_epoll_watch_rb_first(ep) }
}

unsafe fn rb_next(node: *mut RbNode) -> *mut RbNode {
    unsafe { bindings::rust_helper_epoll_watch_rb_next(node) }
}

unsafe fn rb_epi(node: *mut RbNode) -> *mut Epitem {
    unsafe { bindings::rust_helper_epoll_watch_rb_epi(node) }
}

unsafe fn cond_resched() {
    unsafe { bindings::rust_helper_epoll_watch_cond_resched() };
}

unsafe fn resume_napi_irqs(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_resume_napi_irqs(ep) };
}

unsafe fn mutex_destroy(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_mutex_destroy(ep) };
}

unsafe fn put_user_watches(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_put_user_watches(ep) };
}

unsafe fn wakeup_source_unregister(ws: *mut bindings::wakeup_source) {
    unsafe {
        bindings::rust_helper_epoll_watch_wakeup_source_unregister(ws);
    }
}

unsafe fn free_eventpoll_rcu(ep: *mut Eventpoll) {
    unsafe { bindings::rust_helper_epoll_watch_free_eventpoll_rcu(ep) };
}

/// Handles one descriptor-indexed epoll control request.
///
/// # Safety
///
/// `events` must point to a live kernel `struct epoll_event`.
#[export]
unsafe extern "C" fn do_epoll_ctl(
    epfd: c_int,
    op: c_int,
    fd: c_int,
    events: *mut EpollEvent,
    nonblock: bool,
) -> c_int {
    if stage_failure(Stage::Ctl) {
        return -EIO;
    }

    // SAFETY: Each acquisition returns a pinned live file or NULL.
    let epfile = unsafe { file_get(epfd) };
    if epfile.is_null() {
        return -EBADF;
    }
    // SAFETY: The target descriptor is acquired into an independent pin.
    let target = unsafe { file_get(fd) };
    if target.is_null() {
        // SAFETY: Release the successful epoll-file pin on this path.
        unsafe { file_put(epfile) };
        return -EBADF;
    }

    let mut key = EpollKey { file: target, fd };
    // SAFETY: The entry receives live file pins, a valid key, and the event.
    let ret = unsafe { do_epoll_ctl_file(epfile, op, &mut key, events, nonblock) };
    // SAFETY: Release the target pin first, matching the original fd guards.
    unsafe { file_put(target) };
    // SAFETY: Release the eventpoll-file pin after the target.
    unsafe { file_put(epfile) };
    ret
}

/// Handles one epoll control request with already acquired file references.
///
/// # Safety
///
/// `f` and `tf.file` must be live pinned files, `tf` must be valid, and
/// `epds` must point to a live kernel event for operations other than DEL.
#[export]
unsafe extern "C" fn do_epoll_ctl_file(
    f: *mut File,
    op: c_int,
    tf: *mut EpollKey,
    epds: *mut EpollEvent,
    nonblock: bool,
) -> c_int {
    if stage_failure(Stage::CtlFile) {
        return -EIO;
    }

    // SAFETY: The caller holds one live watched-file reference.
    let target = unsafe { (*tf).file };
    // SAFETY: The file operations and inode state remain live with the pin.
    if !unsafe { file_can_poll(target) } {
        return -EPERM;
    }

    let has_event = op != EPOLL_CTL_DEL;
    // SAFETY: The caller supplies a live event for event-bearing operations.
    unsafe { take_care_of_wakeup(epds, has_event) };

    // SAFETY: `f` is one live eventpoll file and `target` is one pinned file.
    if f == target || !unsafe { is_file_epoll(f) } {
        return -EINVAL;
    }

    if has_event {
        // SAFETY: Event-bearing operations have a live kernel event.
        let events = unsafe { (*epds).events };
        if events & EXCLUSIVE_BIT != 0 {
            if op == EPOLL_CTL_MOD {
                return -EINVAL;
            }
            // SAFETY: The target file is pinned for an exclusive check.
            let target_is_epoll = unsafe { is_file_epoll(target) };
            // SAFETY: The retained mask exposes the exact UAPI allow-list.
            let allowed = unsafe { exclusive_ok_bits() };
            if op == EPOLL_CTL_ADD && (target_is_epoll || events & !allowed != 0) {
                return -EINVAL;
            }
        }
    }

    // SAFETY: The retained eventpoll file stores its live eventpoll context.
    let ep = unsafe { (*f).private_data.cast::<Eventpoll>() };
    let mut ctx = EpCtlCtx {
        inserting_into: ptr::null_mut(),
        tfile_check_list: EP_UNACTIVE_PTR,
        path_count: [0; bindings::EPOLL_WATCH_PATH_ARR_SIZE as usize],
    };
    let ctx = ptr::addr_of_mut!(ctx);

    // SAFETY: Both files, the eventpoll context, and the scratch context are live.
    let full_check = unsafe { ep_ctl_lock(ctx, ep, op, f, target, nonblock) };
    if full_check < 0 {
        return full_check;
    }

    // SAFETY: `ep_ctl_lock` succeeded and holds `ep->mtx`; `tf` remains live.
    let epi = unsafe { ep_find(ep, tf) };
    let error = match op {
        EPOLL_CTL_ADD if epi.is_null() => {
            // SAFETY: The event remains live and ADD requires a full event.
            unsafe {
                (*epds).events |= error_hup_bits();
            }
            // SAFETY: The caller holds ep->mtx and retains the topology guard.
            unsafe { ep_insert(ctx, ep, epds, tf, full_check) }
        }
        EPOLL_CTL_ADD => -EEXIST,
        EPOLL_CTL_DEL if !epi.is_null() => {
            // SAFETY: The epoll file retains the extra eventpoll reference.
            unsafe { ep_remove(ep, epi) };
            0
        }
        EPOLL_CTL_DEL => -ENOENT,
        EPOLL_CTL_MOD if !epi.is_null() => {
            // SAFETY: The found item remains stable under ep->mtx.
            let events = unsafe { (*epi).event.events };
            if events & EXCLUSIVE_BIT == 0 {
                // SAFETY: The caller supplies a live kernel event for MOD.
                unsafe {
                    (*epds).events |= error_hup_bits();
                }
                // SAFETY: The item stays stable under ep->mtx.
                unsafe { ep_modify(ep, epi, epds) }
            } else {
                -EINVAL
            }
        }
        EPOLL_CTL_MOD => -ENOENT,
        _ => -EINVAL,
    };

    // SAFETY: This releases the lock state returned by `ep_ctl_lock`.
    unsafe { ep_ctl_unlock(ctx, ep, full_check) };
    error
}

/// Removes every watch attached to a watched file during its final close.
///
/// # Safety
///
/// `file` must own its final open-file reference and no later file access is
/// allowed after the retained close handshake starts.
#[export]
unsafe extern "C" fn eventpoll_release_file(file: *mut File) {
    if stage_failure(Stage::ReleaseFile) {
        return;
    }

    loop {
        // SAFETY: The closing file owns its f_ep state for this cleanup.
        unsafe { lock_file(file) };
        // SAFETY: `file` remains live and its reverse links are led by f_ep.
        if !unsafe { file_has_epitems(file) } {
            // SAFETY: Release the same file lock before returning.
            unsafe { unlock_file(file) };
            break;
        }
        // SAFETY: The checked non-empty f_ep list supplies its first item.
        let epi = unsafe { first_file_epi(file) };
        // SAFETY: The item is still linked while the file lock is dropped.
        unsafe { unlock_file(file) };
        // SAFETY: The linked item owns one eventpoll reference.
        let ep = unsafe { (*epi).ep };
        // SAFETY: The item reference keeps the eventpoll object alive.
        unsafe { mutex_lock(ep) };
        // SAFETY: This pass quiesces the item's poll callbacks first.
        unsafe { unregister_pollwait(ep, epi) };
        // SAFETY: The item is linked to the caller's closing file.
        unsafe { remove_file(ep, epi, file) };
        // SAFETY: The poll hooks are gone and tree publication is serialized.
        unsafe { remove_epi(ep, epi) };
        // SAFETY: All eventpoll tree changes for this item are complete.
        unsafe { mutex_unlock(ep) };
        // SAFETY: The removed item no longer owns its extra reference.
        if unsafe { ep_put(ep) } {
            // SAFETY: No caller retains another eventpoll reference.
            unsafe { ep_free(ep) };
        }
    }
}

/// Installs one watch and publishes its initial readiness.
///
/// # Safety
///
/// The caller must hold `ep->mtx`, `ctx` must hold the matching topology guard,
/// and all input objects must remain live until this function returns.
#[export]
unsafe extern "C" fn ep_insert(
    ctx: *mut EpCtlCtx,
    ep: *mut Eventpoll,
    event: *const EpollEvent,
    tf: *mut EpollKey,
    full_check: c_int,
) -> c_int {
    if stage_failure(Stage::Insert) {
        return -EIO;
    }

    // SAFETY: `tf->file` is pinned by the enclosing control transaction.
    let target = unsafe { (*tf).file };
    // SAFETY: A nested target eventpoll is live while its file is pinned.
    let tep = if unsafe { is_file_epoll(target) } {
        unsafe { (*target).private_data.cast::<Eventpoll>() }
    } else {
        ptr::null_mut()
    };
    // SAFETY: `ep->mtx` is held and this retained assertion is the IRQ contract.
    unsafe { assert_holds(ep) };

    if stage_failure(Stage::Alloc) {
        return -ENOMEM;
    }
    // SAFETY: Quota, slab allocation, and initialization are one retained
    // primitive; the returned pointer is either a live item or an integer error.
    let epi = unsafe { alloc_epitem(ep, event, tf) };
    if unsafe { epitem_is_error(epi) } {
        // SAFETY: The error pointer only encodes the allocation errno.
        return unsafe { epitem_error(epi) };
    }

    if !tep.is_null() {
        // SAFETY: The nested target is pinned and uses the retained subclass.
        unsafe { target_mutex_lock(tep) };
    }
    let error = if stage_failure(Stage::Attach) {
        -ENOMEM
    } else {
        // SAFETY: The target pin and optional nested mutex protect f_ep.
        unsafe { attach_file(target, epi) }
    };
    if error != 0 {
        if !tep.is_null() {
            // SAFETY: Release the nested target lock taken above.
            unsafe { target_mutex_unlock(tep) };
        }
        // SAFETY: The item was never linked and owns quota to roll back.
        unsafe { free_unregistered(ep, epi) };
        return error;
    }

    if full_check != 0 && tep.is_null() {
        // SAFETY: The pinned target supplies its head to the topology scratch list.
        unsafe { list_file(target, ctx) };
    }
    // SAFETY: `ep->mtx` serializes the tree and no publication can fail here.
    unsafe { rbtree_insert(ep, epi) };
    if !tep.is_null() {
        // SAFETY: Release the nested target lock after publishing the item.
        unsafe { target_mutex_unlock(tep) };
    }
    // SAFETY: The published item now owns one extra eventpoll reference.
    unsafe { ep_get(ep) };

    if full_check != 0
        && (stage_failure(Stage::ReversePath) || unsafe { reverse_path_check(ctx) } != 0)
    {
        // SAFETY: Roll back every successful publication stage.
        unsafe { ep_remove(ep, epi) };
        return -EINVAL;
    }

    if stage_failure(Stage::Wakeup) {
        // SAFETY: Failure injection restores the already installed item.
        unsafe { ep_remove(ep, epi) };
        return -ENOMEM;
    }
    // SAFETY: The input event remains live for the full insert transaction.
    let events = unsafe { (*event).events };
    if events & WAKEUP_BIT != 0 {
        // SAFETY: The fully published item is protected by `ep->mtx`.
        let error = unsafe { create_wakeup_source(epi) };
        if error != 0 {
            // SAFETY: A failed source leaves no source and requires full unwind.
            unsafe { ep_remove(ep, epi) };
            return error;
        }
    }

    let mut epq = MaybeUninit::<EpPqueue>::zeroed();
    let epq = epq.as_mut_ptr();
    // SAFETY: The item and temporary queue remain live across poll registration.
    unsafe {
        init_insert_poll_table(epq, epi);
        (*epq).epi = epi;
    }
    // SAFETY: The target pin keeps the poll-visible file live.
    let revents = unsafe { item_poll(epi, ptr::addr_of_mut!((*epq).pt), 1) };
    let poll_ok = !stage_failure(Stage::PollQueue) && unsafe { poll_queue_ok(epq) };
    if !poll_ok {
        // SAFETY: Poll registration failed and may have installed no new hook.
        unsafe { ep_remove(ep, epi) };
        return -ENOMEM;
    }

    if revents != 0 && stage_failure(Stage::ReadyPublish) {
        // SAFETY: Failure injection restores the fully installed item.
        unsafe { ep_remove(ep, epi) };
        return -ENOMEM;
    }
    unsafe { lock_ready(ep) };
    // SAFETY: The item's busy-poll identity is initialized under the lock.
    unsafe { set_busy_poll_napi_id(epi) };
    let mut pwake = false;
    if revents != 0 && !unsafe { item_linked(epi) } {
        // SAFETY: The item is published only while `ep->lock` is held.
        unsafe {
            add_ready_tail(epi);
            pm_stay_awake_epi(epi);
        }
        // SAFETY: Both waitqueue heads belong to the live eventpoll.
        let wq = unsafe { ptr::addr_of_mut!((*ep).wq) };
        // SAFETY: The waitqueue lives under the same eventpoll lock.
        if unsafe { waitqueue_active(wq) } {
            // SAFETY: Wake callbacks run under the caller-provided epoll lock.
            unsafe { wake_up(wq) };
        }
        // SAFETY: poll_wait receives nested eventpoll wakeups.
        let poll_wait = unsafe { ptr::addr_of_mut!((*ep).poll_wait) };
        // SAFETY: Waitqueue activity is checked while eventpoll state is stable.
        if unsafe { waitqueue_active(poll_wait) } {
            pwake = true;
        }
    }
    // SAFETY: Release the ready-list lock on every outcome.
    unsafe { unlock_ready(ep) };
    if pwake {
        // SAFETY: Nested eventpoll wakeup runs outside `ep->lock`.
        unsafe { safewake(ep, ptr::null_mut(), 0) };
    }
    0
}

/// Changes one installed watch's mask and publishes matching readiness.
///
/// # Safety
///
/// The caller must hold `ep->mtx`; the item and event must remain live through
/// the call.
#[export]
unsafe extern "C" fn ep_modify(
    ep: *mut Eventpoll,
    epi: *mut Epitem,
    event: *const EpollEvent,
) -> c_int {
    if stage_failure(Stage::Modify) {
        return -EIO;
    }

    // SAFETY: `ep->mtx` is held and the retained assertion is the IRQ contract.
    unsafe { assert_holds(ep) };
    let mut pt = MaybeUninit::<PollTable>::zeroed();
    let pt = pt.as_mut_ptr();
    // SAFETY: A plain poll table carries no queue callback.
    unsafe { init_plain_poll_table(pt) };
    if stage_failure(Stage::Wakeup) {
        return -EIO;
    }

    // SAFETY: The interest update is serialized by `ep->mtx`.
    unsafe { set_interest(epi, event) };
    // SAFETY: The input event remains live for the complete update.
    let events = unsafe { (*event).events };
    // SAFETY: Wakeup-source presence is read under the eventpoll mutex.
    let has_source = unsafe { has_wakeup_source(epi) };
    if events & WAKEUP_BIT != 0 {
        if !has_source {
            // SAFETY: Source creation is serialized under `ep->mtx`; the
            // original modify path intentionally ignores this return value.
            unsafe { create_wakeup_source(epi) };
        }
    } else if has_source {
        // SAFETY: The source still exists and this removes it under `ep->mtx`.
        unsafe { destroy_wakeup_source(epi) };
    }
    // SAFETY: This publishes the interest update before the retained poll.
    unsafe { memory_barrier() };

    // SAFETY: The pinned watched file remains live through the caller's guard.
    let revents = unsafe { item_poll(epi, pt, 1) };
    let mut pwake = false;
    if revents != 0 {
        // SAFETY: Ready-list publication requires the retained IRQ spinlock.
        unsafe { lock_ready(ep) };
        // SAFETY: This checks duplicate membership under the same lock.
        if !unsafe { item_linked(epi) } {
            // SAFETY: The item is published atomically to the ready list.
            unsafe {
                add_ready_tail(epi);
                pm_stay_awake_epi(epi);
            }
            // SAFETY: The eventpoll waitqueue remains live under `ep->lock`.
            let wq = unsafe { ptr::addr_of_mut!((*ep).wq) };
            if unsafe { waitqueue_active(wq) } {
                // SAFETY: Wake callbacks observe the published ready state.
                unsafe { wake_up(wq) };
            }
            // SAFETY: The nested eventpoll waitqueue is checked under the lock.
            let poll_wait = unsafe { ptr::addr_of_mut!((*ep).poll_wait) };
            if unsafe { waitqueue_active(poll_wait) } {
                pwake = true;
            }
        }
        // SAFETY: Release the ready-list lock on every matching outcome.
        unsafe { unlock_ready(ep) };
    }
    if pwake {
        // SAFETY: Nested eventpoll wakeup runs after dropping `ep->lock`.
        unsafe { safewake(ep, ptr::null_mut(), 0) };
    }
    0
}

/// Removes one watch from a live eventpoll context.
///
/// # Safety
///
/// The caller must hold `ep->mtx` and retain an extra eventpoll reference while
/// the entry runs.
#[export]
unsafe extern "C" fn ep_remove(ep: *mut Eventpoll, epi: *mut Epitem) {
    if stage_failure(Stage::Remove) {
        return;
    }

    // SAFETY: The caller holds the eventpoll mutex and IRQ-safe context.
    unsafe { assert_holds(ep) };
    // SAFETY: Callback teardown must precede every item release.
    unsafe { unregister_pollwait(ep, epi) };
    // SAFETY: The pin either excludes final close or reports final close.
    let file = unsafe { pin_file(epi) };
    if file.is_null() {
        return;
    }
    // SAFETY: The file pin serializes file->f_ep removal against final close.
    unsafe { remove_file(ep, epi, file) };
    // SAFETY: Wait entries are gone; the mutex protects tree and ready removal.
    unsafe { remove_epi(ep, epi) };
    // SAFETY: The caller retained an extra eventpoll reference, so final drop
    // here would violate the reference invariant.
    if unsafe { ep_put(ep) } {
        unsafe { warn_last_put() };
    }
    // SAFETY: The original scoped fput runs after the retained ep_put check.
    unsafe { file_put(file) };
}

/// Quiesces poll callbacks for every watch before any item can be freed.
///
/// # Safety
///
/// The caller must hold `ep->mtx` and IRQ-safe context.
#[export]
unsafe extern "C" fn ep_drain_pollwaits(ep: *mut Eventpoll) {
    if stage_failure(Stage::DrainPollwaits) {
        return;
    }
    // SAFETY: This pass does not mutate the tree until each node is visited.
    let mut node = unsafe { rb_first(ep) };
    while !node.is_null() {
        // SAFETY: The RB node belongs to this live eventpoll tree.
        let epi = unsafe { rb_epi(node) };
        // SAFETY: Removing the wait entry synchronizes with its callbacks.
        unsafe { unregister_pollwait(ep, epi) };
        // SAFETY: This is the same reschedule point as the C implementation.
        unsafe { cond_resched() };
        // SAFETY: The tree is unchanged in this pass, so the next node is stable.
        node = unsafe { rb_next(node) };
    }
}

/// Removes every tree item after the wait-callback quiescence pass.
///
/// # Safety
///
/// The caller must hold `ep->mtx`, and `ep_drain_pollwaits` must have completed.
#[export]
unsafe extern "C" fn ep_drain_tree(ep: *mut Eventpoll) {
    if stage_failure(Stage::DrainTree) {
        return;
    }
    // SAFETY: The tree is stable at the first-node read under `ep->mtx`.
    let mut node = unsafe { rb_first(ep) };
    while !node.is_null() {
        // SAFETY: Capture the successor before the current node is erased.
        let next = unsafe { rb_next(node) };
        // SAFETY: The node belongs to this live eventpoll tree.
        let epi = unsafe { rb_epi(node) };
        // SAFETY: Poll hooks were drained and removal owns the serialized tree.
        unsafe { ep_remove(ep, epi) };
        // SAFETY: Preserve the original per-item reschedule point.
        unsafe { cond_resched() };
        node = next;
    }
}

/// Performs the complete close sequence for an eventpoll file.
///
/// # Safety
///
/// `ep` must be live and this call must own the file's original reference.
#[export]
unsafe extern "C" fn ep_clear_and_put(ep: *mut Eventpoll) {
    if stage_failure(Stage::ClearAndPut) {
        return;
    }

    // SAFETY: `poll_wait` belongs to the live eventpoll being closed.
    let poll_wait = unsafe { ptr::addr_of_mut!((*ep).poll_wait) };
    // SAFETY: Wake poll-on-ep waiters before acquiring the cleanup mutex.
    if unsafe { waitqueue_active(poll_wait) } {
        unsafe { safewake(ep, ptr::null_mut(), 0) };
    }
    // SAFETY: This serializes close cleanup with control and file close paths.
    unsafe { mutex_lock(ep) };
    // SAFETY: Every callback must be quiesced before the tree is drained.
    unsafe { ep_drain_pollwaits(ep) };
    // SAFETY: Tree removal follows completed callback quiescence.
    unsafe { ep_drain_tree(ep) };
    // SAFETY: All tree mutations for close are complete.
    unsafe { mutex_unlock(ep) };
    // SAFETY: Drop the file-owned reference and retain final-drop ownership.
    if unsafe { ep_put(ep) } {
        // SAFETY: The caller has transferred final eventpoll ownership.
        unsafe { ep_free(ep) };
    }
}

/// Tears down the final eventpoll allocation in its required release order.
///
/// # Safety
///
/// `ep` must contain the final reference and no later access is allowed.
#[export]
unsafe extern "C" fn ep_free(ep: *mut Eventpoll) {
    if stage_failure(Stage::Free) {
        return;
    }

    // SAFETY: NAPI IRQs are resumed before the mutex and wakeup state disappear.
    unsafe { resume_napi_irqs(ep) };
    // SAFETY: The final reference means no lock user remains.
    unsafe { mutex_destroy(ep) };
    // SAFETY: The user-watch accounting reference is released before final free.
    unsafe { put_user_watches(ep) };
    // SAFETY: The eventpoll wakeup source belongs exclusively to this context.
    let ws = unsafe { (*ep).ws };
    unsafe { wakeup_source_unregister(ws) };
    // SAFETY: RCU readers may still observe `ep`, so release defers storage free.
    unsafe { free_eventpoll_rcu(ep) };
}

#[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_epoll_watch_state_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_epoll_watch_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Relaxed) as c_uint
}

#[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_epoll_watch_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_uint
}

#[cfg(CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_epoll_watch_state_test_fail_next(stage: c_uint) {
    if (stage as usize) < STAGE_COUNT {
        NEXT_FAILURE.store(stage, Ordering::Relaxed);
    }
}
