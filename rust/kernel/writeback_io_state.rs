// SPDX-License-Identifier: GPL-2.0

//! Native writeback work lifecycle.
//!
//! Rust owns queued-work selection, completion publication, writeback policy
//! order, running state, worker draining, background wakeups, flusher wakeups,
//! and inode-sync entry selection. C retains writeback layouts, intrusive
//! lists, locks, workqueues, request dispatch, inode writeback execution,
//! filesystem callbacks, accounting, and the complete fallback.

use crate::{bindings, ffi::c_long};
use core::{ffi::c_int, ptr};
use macros::export;

type Bdi = bindings::backing_dev_info;
type BdiWriteback = bindings::bdi_writeback;
type CLong = c_long;
type Completion = bindings::wb_completion;
type Inode = bindings::inode;
type Work = bindings::wb_writeback_work;
type WorkStruct = bindings::work_struct;
type WritebackControl = bindings::writeback_control;

#[inline]
fn completion_begin(done: *mut Completion) {
    // SAFETY: The caller supplies a live writeback completion.
    unsafe { bindings::rust_helper_wb_io_completion_begin(done) };
}

#[inline]
fn completion_wait(done: *mut Completion) {
    // SAFETY: The caller supplies a live writeback completion.
    unsafe { bindings::rust_helper_wb_io_completion_wait(done) };
}

#[inline]
fn work_auto_free(work: *const Work) -> bool {
    // SAFETY: The caller supplies a live writeback work item.
    unsafe { bindings::rust_helper_wb_io_work_auto_free(work) }
}

#[inline]
fn free_work(work: *mut Work) {
    // SAFETY: The work item is auto-freed and is not accessed afterwards.
    unsafe { bindings::rust_helper_wb_io_free_work(work) };
}

#[inline]
fn work_done(work: *const Work) -> *mut Completion {
    // SAFETY: The caller supplies a live writeback work item.
    unsafe { bindings::rust_helper_wb_io_work_done(work) }
}

#[inline]
fn completion_dec(done: *mut Completion) -> bool {
    // SAFETY: The caller supplies a live writeback completion.
    unsafe { bindings::rust_helper_wb_io_completion_dec(done) }
}

#[inline]
fn completion_wake(done: *mut Completion) {
    // SAFETY: The final completion decrement kept the waitqueue alive.
    unsafe { bindings::rust_helper_wb_io_completion_wake(done) };
}

#[inline]
fn lock_work_list(wb: *mut BdiWriteback) {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_lock_work_list(wb) };
}

#[inline]
fn unlock_work_list(wb: *mut BdiWriteback) {
    // SAFETY: The caller owns the writeback work-list lock.
    unsafe { bindings::rust_helper_wb_io_unlock_work_list(wb) };
}

#[inline]
fn work_list_empty(wb: *const BdiWriteback) -> bool {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_work_list_empty(wb) }
}

#[inline]
fn work_list_first(wb: *mut BdiWriteback) -> *mut bindings::list_head {
    // SAFETY: The caller owns the writeback work-list lock.
    unsafe { bindings::rust_helper_wb_io_work_list_first(wb) }
}

#[inline]
fn list_del_init(node: *mut bindings::list_head) {
    // SAFETY: The caller owns the list lock and the node is linked.
    unsafe { bindings::rust_helper_wb_io_list_del_init(node) };
}

#[inline]
fn work_from_list(node: *mut bindings::list_head) -> *mut Work {
    // SAFETY: The node belongs to a writeback work item.
    unsafe { bindings::rust_helper_wb_io_work_from_list(node) }
}

#[inline]
fn set_running(wb: *mut BdiWriteback) {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_set_running(wb) };
}

#[inline]
fn clear_running(wb: *mut BdiWriteback) {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_clear_running(wb) };
}

#[inline]
fn trace_exec(wb: *mut BdiWriteback, work: *mut Work) {
    // SAFETY: The caller supplies live writeback and work objects.
    unsafe { bindings::rust_helper_wb_io_trace_exec(wb, work) };
}

#[inline]
fn execute_work(wb: *mut BdiWriteback, work: *mut Work) -> CLong {
    // SAFETY: The caller supplies live writeback and work objects.
    unsafe { bindings::rust_helper_wb_io_execute_work(wb, work) }
}

#[inline]
fn check_start_all(wb: *mut BdiWriteback) -> CLong {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_check_start_all(wb) }
}

#[inline]
fn check_start_dontcache(wb: *mut BdiWriteback) -> CLong {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_check_start_dontcache(wb) }
}

#[inline]
fn check_old_data(wb: *mut BdiWriteback) -> CLong {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_check_old_data(wb) }
}

#[inline]
fn check_background(wb: *mut BdiWriteback) -> CLong {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_check_background(wb) }
}

#[inline]
fn wb_from_work(work: *mut WorkStruct) -> *mut BdiWriteback {
    // SAFETY: The caller supplies the delayed work embedded in a writeback.
    unsafe { bindings::rust_helper_wb_io_wb_from_work(work) }
}

#[inline]
fn set_worker_desc(wb: *const BdiWriteback) {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_set_worker_desc(wb) };
}

#[inline]
fn current_is_rescuer() -> bool {
    // SAFETY: The helper reads the current workqueue state.
    unsafe { bindings::rust_helper_wb_io_current_is_rescuer() }
}

#[inline]
fn registered(wb: *const BdiWriteback) -> bool {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_registered(wb) }
}

#[inline]
fn rescue(wb: *mut BdiWriteback) -> CLong {
    // SAFETY: The caller supplies a live registered writeback object.
    unsafe { bindings::rust_helper_wb_io_rescue(wb) }
}

#[inline]
fn trace_pages_written(pages: CLong) {
    // SAFETY: The helper emits a tracepoint with a scalar value.
    unsafe { bindings::rust_helper_wb_io_trace_pages_written(pages) };
}

#[inline]
fn wakeup(wb: *mut BdiWriteback) {
    // SAFETY: The caller supplies a live registered writeback object.
    unsafe { bindings::rust_helper_wb_io_wakeup(wb) };
}

#[inline]
fn wakeup_delayed(wb: *mut BdiWriteback) {
    // SAFETY: The caller supplies a live registered writeback object.
    unsafe { bindings::rust_helper_wb_io_wakeup_delayed(wb) };
}

#[inline]
fn trace_wake_background(wb: *mut BdiWriteback) {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_trace_wake_background(wb) };
}

#[inline]
fn has_dirty_io(wb: *mut BdiWriteback) -> bool {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_has_dirty_io(wb) }
}

#[inline]
fn dirty_interval_enabled() -> bool {
    // SAFETY: The helper reads global writeback configuration.
    unsafe { bindings::rust_helper_wb_io_dirty_interval_enabled() }
}

#[inline]
fn start_all_pending_or_set(wb: *mut BdiWriteback) -> bool {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_start_all_pending_or_set(wb) }
}

#[inline]
fn set_start_reason(wb: *mut BdiWriteback, reason: bindings::wb_reason) {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_helper_wb_io_set_start_reason(wb, reason) };
}

#[inline]
fn bdi_has_dirty_io(bdi: *mut Bdi) -> bool {
    // SAFETY: The caller supplies a live backing-device object.
    unsafe { bindings::rust_helper_wb_io_bdi_has_dirty_io(bdi) }
}

#[inline]
fn next_wb(bdi: *mut Bdi, previous: *mut BdiWriteback) -> *mut BdiWriteback {
    // SAFETY: The caller holds RCU and supplies a live BDI writeback list.
    unsafe { bindings::rust_helper_wb_io_next_wb(bdi, previous) }
}

#[inline]
fn next_bdi(previous: *mut Bdi) -> *mut Bdi {
    // SAFETY: The caller holds RCU and supplies the global BDI list.
    unsafe { bindings::rust_helper_wb_io_next_bdi(previous) }
}

#[inline]
fn rcu_read_lock() {
    // SAFETY: The caller enters a nested RCU read-side critical section.
    unsafe { bindings::rust_helper_wb_io_rcu_read_lock() };
}

#[inline]
fn rcu_read_unlock() {
    // SAFETY: The caller leaves the matching RCU read-side critical section.
    unsafe { bindings::rust_helper_wb_io_rcu_read_unlock() };
}

#[inline]
fn flush_plug() {
    // SAFETY: The helper flushes the current task plug.
    unsafe { bindings::rust_helper_wb_io_flush_plug() };
}

#[inline]
fn mapping_can_writeback(inode: *mut Inode) -> bool {
    // SAFETY: The caller supplies a live inode.
    unsafe { bindings::rust_helper_wb_io_mapping_can_writeback(inode) }
}

#[inline]
fn sync_mode(synchronous: bool) -> bindings::writeback_sync_modes {
    // SAFETY: The helper maps a boolean to the public sync-mode enum.
    unsafe { bindings::rust_helper_wb_io_sync_mode(synchronous) }
}

#[inline]
fn might_sleep() {
    // SAFETY: The helper has no preconditions in task context.
    unsafe { bindings::rust_helper_wb_io_might_sleep() };
}

#[inline]
fn writeback_single_inode(inode: *mut Inode, wbc: *mut WritebackControl) -> c_int {
    // SAFETY: The caller supplies a live inode and initialized control block.
    unsafe { bindings::rust_helper_wb_io_writeback_single_inode(inode, wbc) }
}

/// Waits for all writeback work items attached to a completion.
///
/// # Safety
///
/// `done` must be initialized and remain live until all attached work items
/// complete.
#[export]
unsafe extern "C" fn wb_wait_for_completion(done: *mut Completion) {
    completion_begin(done);
    completion_wait(done);
}

/// Publishes completion of one writeback work item.
///
/// # Safety
///
/// `work` must remain live until this function returns. A non-null completion
/// must remain live until its final decrement.
#[export]
unsafe extern "C" fn finish_writeback_work(work: *mut Work) {
    let done = work_done(work);

    if work_auto_free(work) {
        free_work(work);
    }
    if !done.is_null() && completion_dec(done) {
        completion_wake(done);
    }
}

/// Removes the oldest queued writeback work item.
///
/// # Safety
///
/// `wb` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn get_next_work_item(wb: *mut BdiWriteback) -> *mut Work {
    lock_work_list(wb);
    let node = work_list_first(wb);
    let work = if node.is_null() {
        ptr::null_mut()
    } else {
        list_del_init(node);
        work_from_list(node)
    };
    unlock_work_list(wb);
    work
}

/// Starts all-dirty-page writeback once for a writeback object.
///
/// # Safety
///
/// `wb` must remain live until this function returns.
#[export]
unsafe extern "C" fn wb_start_writeback(wb: *mut BdiWriteback, reason: bindings::wb_reason) {
    if !has_dirty_io(wb) || start_all_pending_or_set(wb) {
        return;
    }

    set_start_reason(wb, reason);
    wakeup(wb);
}

/// Starts background writeback for a writeback object.
///
/// # Safety
///
/// `wb` must remain live until this function returns.
#[export]
unsafe extern "C" fn wb_start_background_writeback(wb: *mut BdiWriteback) {
    trace_wake_background(wb);
    wakeup(wb);
}

/// Executes one writeback pass.
///
/// # Safety
///
/// `wb` and every work item removed from its queue must remain live until the
/// pass finishes.
#[export]
unsafe extern "C" fn wb_do_writeback(wb: *mut BdiWriteback) -> CLong {
    let mut wrote: CLong = 0;

    set_running(wb);
    loop {
        // SAFETY: The writeback object remains live during the pass.
        let work = unsafe { get_next_work_item(wb) };
        if work.is_null() {
            break;
        }

        trace_exec(wb, work);
        wrote = wrote.wrapping_add(execute_work(wb, work));
        // SAFETY: The removed work item remains live until publication.
        unsafe { finish_writeback_work(work) };
    }

    wrote = wrote.wrapping_add(check_start_all(wb));
    wrote = wrote.wrapping_add(check_start_dontcache(wb));
    wrote = wrote.wrapping_add(check_old_data(wb));
    wrote = wrote.wrapping_add(check_background(wb));
    clear_running(wb);
    wrote
}

/// Handles one writeback delayed-work callback.
///
/// # Safety
///
/// `work` must be the delayed work embedded in a live `bdi_writeback`.
#[export]
unsafe extern "C" fn wb_workfn(work: *mut WorkStruct) {
    let wb = wb_from_work(work);
    let pages_written;

    set_worker_desc(wb);
    if !current_is_rescuer() || !registered(wb) {
        loop {
            // SAFETY: The delayed work owns a live writeback object.
            trace_pages_written(unsafe { wb_do_writeback(wb) });
            if work_list_empty(wb) {
                break;
            }
        }
    } else {
        pages_written = rescue(wb);
        trace_pages_written(pages_written);
    }

    if !work_list_empty(wb) {
        wakeup(wb);
    } else if has_dirty_io(wb) && dirty_interval_enabled() {
        wakeup_delayed(wb);
    }
}

/// Starts writeback of all dirty work on one backing device.
///
/// # Safety
///
/// `bdi` must remain live and its writeback list must be visible to RCU.
#[export]
unsafe extern "C" fn wakeup_flusher_threads_bdi(bdi: *mut Bdi, reason: bindings::wb_reason) {
    rcu_read_lock();
    if bdi_has_dirty_io(bdi) {
        let mut wb = ptr::null_mut();
        loop {
            wb = next_wb(bdi, wb);
            if wb.is_null() {
                break;
            }
            // SAFETY: The RCU-protected writeback object remains live.
            unsafe { wb_start_writeback(wb, reason) };
        }
    }
    rcu_read_unlock();
}

/// Starts writeback of all dirty work on every backing device.
///
/// # Safety
///
/// The global backing-device list and every visible BDI must remain live for
/// the duration of the RCU read-side critical section.
#[export]
unsafe extern "C" fn wakeup_flusher_threads(reason: bindings::wb_reason) {
    flush_plug();
    rcu_read_lock();
    let mut bdi = ptr::null_mut();
    loop {
        bdi = next_bdi(bdi);
        if bdi.is_null() {
            break;
        }
        if bdi_has_dirty_io(bdi) {
            let mut wb = ptr::null_mut();
            loop {
                wb = next_wb(bdi, wb);
                if wb.is_null() {
                    break;
                }
                // SAFETY: The RCU-protected writeback object remains live.
                unsafe { wb_start_writeback(wb, reason) };
            }
        }
    }
    rcu_read_unlock();
}

/// Writes an inode and its dirty data to disk.
///
/// # Safety
///
/// The caller must hold an inode reference or set `I_WILL_FREE`.
#[export]
unsafe extern "C" fn write_inode_now(inode: *mut Inode, sync: c_int) -> c_int {
    let nr_to_write = if mapping_can_writeback(inode) {
        CLong::MAX
    } else {
        0
    };
    let mut wbc = WritebackControl {
        nr_to_write,
        sync_mode: sync_mode(sync != 0),
        range_start: 0,
        range_end: i64::MAX as bindings::loff_t,
        ..Default::default()
    };
    might_sleep();
    writeback_single_inode(inode, &mut wbc)
}

/// Writes inode metadata to disk.
///
/// # Safety
///
/// The caller must hold an inode reference or set `I_WILL_FREE`.
#[export]
unsafe extern "C" fn sync_inode_metadata(inode: *mut Inode, wait: c_int) -> c_int {
    let mut wbc = WritebackControl {
        nr_to_write: 0,
        sync_mode: sync_mode(wait != 0),
        ..Default::default()
    };
    writeback_single_inode(inode, &mut wbc)
}

const _: () = {
    assert!(core::mem::size_of::<Work>() != 0);
    assert!(core::mem::size_of::<Completion>() != 0);
};
