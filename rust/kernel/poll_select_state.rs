// SPDX-License-Identifier: GPL-2.0-only

//! Native poll and select wait registration, readiness, and timeout state.
//!
//! Rust owns the poll wait table, readiness loops, timeout setup and
//! completion, select bitmap traversal, poll chunk scheduling, and compat
//! policy. C retains syscall wrappers, descriptors, waitqueues, allocation,
//! user access, signal restore, and complete fallback implementations.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_long, c_short, c_uint, c_ulong, c_void};
use core::mem::{offset_of, size_of, MaybeUninit};
use core::ptr::{self, read_volatile, write_bytes};
use macros::export;

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Entry = bindings::poll_table_entry;
type FdSet = bindings::fd_set;
type FdSetBits = bindings::poll_select_fd_set;
type File = bindings::file;
type OldTimeval32 = bindings::old_timeval32;
type PollFd = bindings::pollfd;
type PollList = bindings::poll_list;
type PollMask = bindings::__poll_t;
type PollTable = bindings::poll_table_struct;
type PollWqueues = bindings::poll_wqueues;
type RestartBlock = bindings::restart_block;
type Time64 = bindings::timespec64;

#[cfg(CONFIG_COMPAT)]
type CompatUlong = bindings::compat_ulong_t;

const EFAULT: c_int = -(bindings::EFAULT as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EBADF: c_int = -(bindings::EBADF as c_int);
const EINTR: c_int = -(bindings::EINTR as c_int);
const ERESTARTNOHAND: c_int = -(bindings::ERESTARTNOHAND as c_int);

const PT_TIMEVAL: bindings::poll_select_time_type = bindings::poll_select_time_type_PT_TIMEVAL;
const PT_OLD_TIMEVAL: bindings::poll_select_time_type =
    bindings::poll_select_time_type_PT_OLD_TIMEVAL;
const PT_TIMESPEC: bindings::poll_select_time_type = bindings::poll_select_time_type_PT_TIMESPEC;
const PT_OLD_TIMESPEC: bindings::poll_select_time_type =
    bindings::poll_select_time_type_PT_OLD_TIMESPEC;

const EPOLLIN: PollMask = 0x0001;
const EPOLLPRI: PollMask = 0x0002;
const EPOLLOUT: PollMask = 0x0004;
const EPOLLERR: PollMask = 0x0008;
const EPOLLHUP: PollMask = 0x0010;
const EPOLLNVAL: PollMask = 0x0020;
const EPOLLRDNORM: PollMask = 0x0040;
const EPOLLRDBAND: PollMask = 0x0080;
const EPOLLWRNORM: PollMask = 0x0100;
const EPOLLWRBAND: PollMask = 0x0200;
const POLL_BUSY_LOOP: PollMask = 0x8000;

const POLLIN_SET: PollMask = EPOLLRDNORM | EPOLLRDBAND | EPOLLIN | EPOLLHUP | EPOLLERR | EPOLLNVAL;
const POLLOUT_SET: PollMask = EPOLLWRBAND | EPOLLWRNORM | EPOLLOUT | EPOLLERR | EPOLLNVAL;
const POLLEX_SET: PollMask = EPOLLPRI | EPOLLNVAL;

const MAX_SLACK: i64 = 100 * bindings::NSEC_PER_MSEC as i64;
const NSEC_PER_SEC: i64 = bindings::NSEC_PER_SEC as i64;
const USEC_PER_SEC: c_long = bindings::USEC_PER_SEC as c_long;
const NSEC_PER_USEC: c_long = bindings::NSEC_PER_USEC as c_long;
const NSEC_PER_MSEC: c_long = bindings::NSEC_PER_MSEC as c_long;
const MSEC_PER_SEC: c_int = bindings::MSEC_PER_SEC as c_int;
const TASK_RUNNING: c_ulong = bindings::TASK_RUNNING as c_ulong;
const TASK_INTERRUPTIBLE: c_ulong = bindings::TASK_INTERRUPTIBLE as c_ulong;
const HRTIMER_MODE_ABS: bindings::hrtimer_mode = bindings::hrtimer_mode_HRTIMER_MODE_ABS;
const PAGE_SIZE: usize = bindings::PAGE_SIZE;
const SELECT_STACK_ALLOC: usize = bindings::SELECT_STACK_ALLOC as usize;
const POLL_STACK_ALLOC: usize = bindings::POLL_STACK_ALLOC as usize;

const TEST_ENTRY_ACCURACY: u32 = 1;
const TEST_ENTRY_INIT: u32 = 2;
const TEST_ENTRY_FREE: u32 = 3;
const TEST_ENTRY_TIMEOUT: u32 = 4;
const TEST_ENTRY_SELECT: u32 = 5;

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
const TEST_ENTRY_COUNT: usize = 5;
const TEST_STAGE_ENTRY: u32 = 0;
const TEST_STAGE_PROGRESS: u32 = 1;
const TEST_STAGE_ROLLBACK: u32 = 2;
const TEST_STAGE_COMPLETE: u32 = 3;
#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
const TEST_STAGE_COUNT: usize = 4;

const TRACE_TIME: u32 = 1;
const TRACE_WAIT_ALLOC: u32 = 2;
const TRACE_WAIT_FILE: u32 = 3;
const TRACE_WAIT_ADD: u32 = 4;
const TRACE_WAIT_REMOVE: u32 = 5;
const TRACE_PAGE_FREE: u32 = 6;
const TRACE_SELECT_INIT: u32 = 7;
const TRACE_SELECT_POLL: u32 = 8;
const TRACE_WAIT_WAKE: u32 = 9;
const TRACE_SELECT_FREE: u32 = 10;
const TRACE_TIMEOUT: u32 = 11;
const TRACE_FINISH: u32 = 12;

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
static TEST_COUNTS: [AtomicU32; TEST_ENTRY_COUNT * TEST_STAGE_COUNT] =
    [const { AtomicU32::new(0) }; TEST_ENTRY_COUNT * TEST_STAGE_COUNT];
#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
static TEST_FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
static TEST_FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
static TEST_CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
static TEST_CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
static TEST_CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
static TEST_FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
static TEST_TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
const TEST_TRACE_LIMIT: usize = 256;
#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
static TEST_TRACE: [AtomicU32; TEST_TRACE_LIMIT] = [const { AtomicU32::new(0) }; TEST_TRACE_LIMIT];

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    let task = unsafe { bindings::rust_helper_poll_select_current_task() as usize };

    !TEST_CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (TEST_CAPTURE_ACTIVE.load(Ordering::Acquire)
            && TEST_CAPTURE_TASK.load(Ordering::Relaxed) == task)
}

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
    TEST_COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_POLL_SELECT_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TEST_TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TEST_TRACE_LIMIT {
        TEST_TRACE[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_POLL_SELECT_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
fn fail_point(entry: u32, stage: u32) -> bool {
    if !capture_matches()
        || TEST_FAIL_ENTRY.load(Ordering::Acquire) != entry
        || TEST_FAIL_STAGE
            .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
            .is_err()
    {
        return false;
    }

    TEST_FAIL_ENTRY.store(0, Ordering::Release);
    TEST_FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_POLL_SELECT_STATE_KUNIT_TEST))]
fn fail_point(_entry: u32, _stage: u32) -> bool {
    false
}

fn rollback(entry: u32) {
    record(entry, TEST_STAGE_ROLLBACK);
}

fn admit(entry: u32) -> bool {
    record(entry, TEST_STAGE_ENTRY);
    if fail_point(entry, TEST_STAGE_ENTRY) {
        rollback(entry);
        return false;
    }
    true
}

fn progress(entry: u32) -> bool {
    record(entry, TEST_STAGE_PROGRESS);
    if fail_point(entry, TEST_STAGE_PROGRESS) {
        rollback(entry);
        return false;
    }
    true
}

fn complete(entry: u32) {
    record(entry, TEST_STAGE_COMPLETE);
}

unsafe fn current_task() -> *mut bindings::task_struct {
    unsafe { bindings::rust_helper_poll_select_current_task() }
}

unsafe fn timespec_valid(ts: *const Time64) -> bool {
    unsafe { bindings::rust_helper_poll_select_timespec_valid(ts) }
}

unsafe fn timespec_sub(lhs: *const Time64, rhs: *const Time64) -> Time64 {
    unsafe { bindings::rust_helper_poll_select_timespec_sub(lhs, rhs) }
}

unsafe fn timespec_add_safe(lhs: *const Time64, rhs: *const Time64) -> Time64 {
    unsafe { bindings::rust_helper_poll_select_timespec_add_safe(lhs, rhs) }
}

fn estimate_accuracy_value(tv: &Time64) -> c_long {
    let mut divfactor: i64 = 1000;

    if tv.tv_sec < 0 {
        return 0;
    }
    if unsafe { bindings::rust_helper_poll_select_current_nice() } > 0 {
        divfactor /= 5;
    }
    if tv.tv_sec > MAX_SLACK / (NSEC_PER_SEC / divfactor) {
        return MAX_SLACK as c_long;
    }

    let mut slack = tv.tv_nsec as i64 / divfactor;
    slack += tv.tv_sec * (NSEC_PER_SEC / divfactor);
    if slack > MAX_SLACK {
        MAX_SLACK as c_long
    } else {
        slack as c_long
    }
}

unsafe fn estimate_accuracy_inner(tv: *mut Time64) -> u64 {
    trace(TRACE_TIME);
    let slack = unsafe { bindings::rust_helper_poll_select_timer_slack() };
    if slack == 0 {
        return 0;
    }

    let mut now = MaybeUninit::<Time64>::uninit();
    unsafe { bindings::rust_helper_poll_select_ktime_get_ts(now.as_mut_ptr()) };
    let now = unsafe { now.assume_init() };
    let remaining = unsafe { timespec_sub(tv, &now) };
    let ret = estimate_accuracy_value(&remaining) as u64;
    if ret < slack {
        slack
    } else {
        ret
    }
}

unsafe fn set_timeout_inner(to: *mut Time64, sec: i64, nsec: c_long) -> c_int {
    trace(TRACE_TIMEOUT);
    let ts = Time64 {
        tv_sec: sec,
        tv_nsec: nsec,
    };
    if !unsafe { timespec_valid(&ts) } {
        return EINVAL;
    }

    if sec == 0 && nsec == 0 {
        unsafe {
            (*to).tv_sec = 0;
            (*to).tv_nsec = 0;
        }
    } else {
        let mut now = MaybeUninit::<Time64>::uninit();
        unsafe { bindings::rust_helper_poll_select_ktime_get_ts(now.as_mut_ptr()) };
        let now = unsafe { now.assume_init() };
        unsafe { *to = timespec_add_safe(&now, &ts) };
    }
    0
}

fn alloc_poll_page(entry: *mut *mut bindings::poll_table_page) -> bool {
    let page = unsafe { bindings::rust_helper_poll_select_alloc_page() }
        .cast::<bindings::poll_table_page>();

    if page.is_null() {
        return false;
    }

    let entries = unsafe {
        page.cast::<u8>()
            .add(offset_of!(bindings::poll_table_page, entries))
            .cast::<Entry>()
    };
    unsafe {
        (*page).entry = entries;
        *entry = page;
    }
    true
}

unsafe fn poll_get_entry(pwq: *mut PollWqueues) -> *mut Entry {
    let inline_count = unsafe { (*pwq).inline_entries.len() };
    let inline_index = unsafe { (*pwq).inline_index as usize };
    if inline_index < inline_count {
        let entry = unsafe { (*pwq).inline_entries.as_mut_ptr().add(inline_index) };
        unsafe { (*pwq).inline_index += 1 };
        return entry;
    }

    let mut table = unsafe { (*pwq).table };
    let full = !table.is_null()
        && unsafe { ((*table).entry as usize).saturating_add(size_of::<Entry>()) }
            > (table as usize).saturating_add(PAGE_SIZE);
    if table.is_null() || full {
        let mut page: *mut bindings::poll_table_page = ptr::null_mut();
        if !alloc_poll_page(&mut page) {
            unsafe { (*pwq).error = ENOMEM };
            return ptr::null_mut();
        }
        unsafe {
            (*page).next = table;
            (*pwq).table = page;
        }
        table = page;
    }

    let entry = unsafe { (*table).entry };
    unsafe { (*table).entry = entry.add(1) };
    entry
}

unsafe extern "C" fn select_poll_wait(
    filp: *mut File,
    wait_address: *mut bindings::wait_queue_head,
    p: *mut PollTable,
) {
    let pwq = unsafe { crate::container_of!(p, PollWqueues, pt) };
    let entry = unsafe { poll_get_entry(pwq) };
    if entry.is_null() {
        return;
    }

    trace(TRACE_WAIT_ALLOC);
    unsafe {
        (*entry).filp = bindings::rust_helper_poll_select_get_file(filp);
        trace(TRACE_WAIT_FILE);
        (*entry).wait_address = wait_address;
        (*entry).key = (*p)._key;
        bindings::rust_helper_poll_select_init_wait(entry, Some(select_poll_wake), pwq.cast());
        trace(TRACE_WAIT_ADD);
        bindings::rust_helper_poll_select_add_wait(wait_address, ptr::addr_of_mut!((*entry).wait));
    }
}

unsafe extern "C" fn select_poll_wake(
    wait: *mut bindings::wait_queue_entry,
    mode: c_uint,
    sync: c_int,
    key: *mut c_void,
) -> c_int {
    let entry = unsafe { crate::container_of!(wait, Entry, wait) };
    let key_mask = key as usize as PollMask;
    if !key.is_null() && (key_mask & unsafe { (*entry).key }) == 0 {
        return 0;
    }

    let pwq = unsafe { (*wait).private.cast::<PollWqueues>() };
    trace(TRACE_WAIT_WAKE);
    unsafe {
        bindings::rust_helper_poll_select_mark_triggered(pwq);
        bindings::rust_helper_poll_select_default_wake((*pwq).polling_task, mode, sync, key)
    }
}

unsafe fn free_poll_entry(entry: *mut Entry) {
    trace(TRACE_WAIT_REMOVE);
    unsafe {
        bindings::rust_helper_poll_select_remove_wait(
            (*entry).wait_address,
            ptr::addr_of_mut!((*entry).wait),
        );
        bindings::rust_helper_poll_select_put_file((*entry).filp);
    }
}

unsafe fn init_pollwait_inner(pwq: *mut PollWqueues) {
    trace(TRACE_SELECT_INIT);
    unsafe {
        (*pwq).pt._qproc = Some(select_poll_wait);
        (*pwq).pt._key = !0;
        (*pwq).polling_task = current_task();
        (*pwq).table = ptr::null_mut();
        (*pwq).triggered = 0;
        (*pwq).error = 0;
        (*pwq).inline_index = 0;
    }
}

unsafe fn free_pollwait_inner(pwq: *mut PollWqueues) {
    let inline_index = unsafe { (*pwq).inline_index as usize };
    for index in 0..inline_index {
        let entry = unsafe { (*pwq).inline_entries.as_mut_ptr().add(index) };
        unsafe { free_poll_entry(entry) };
    }

    let mut page = unsafe { (*pwq).table };
    while !page.is_null() {
        let old = page;
        let entries = unsafe {
            page.cast::<u8>()
                .add(offset_of!(bindings::poll_table_page, entries))
                .cast::<Entry>()
        };
        if unsafe { (*page).entry > entries } {
            let mut entry = unsafe { (*page).entry };
            loop {
                entry = unsafe { entry.sub(1) };
                unsafe { free_poll_entry(entry) };
                if entry as usize <= entries as usize {
                    break;
                }
            }
        }
        page = unsafe { (*page).next };
        unsafe { bindings::rust_helper_poll_select_free_page(old.cast()) };
        trace(TRACE_PAGE_FREE);
    }
    trace(TRACE_SELECT_FREE);
}

unsafe fn poll_schedule_timeout(
    pwq: *mut PollWqueues,
    state: c_ulong,
    expires: *mut bindings::ktime_t,
    slack: u64,
) -> c_int {
    let mut rc = -EINTR;

    unsafe {
        bindings::rust_helper_poll_select_set_current_state(state as c_long);
        if read_volatile(ptr::addr_of!((*pwq).triggered)) == 0 {
            rc = bindings::rust_helper_poll_select_schedule_hrtimeout(
                expires,
                slack as c_ulong,
                HRTIMER_MODE_ABS,
            );
        }
        bindings::rust_helper_poll_select_reset_current_state(TASK_RUNNING as c_long);
        bindings::rust_helper_poll_select_store_triggered(pwq, 0);
    }
    rc
}

unsafe fn max_select_fd(mut n: usize, fds: *mut FdSetBits) -> c_int {
    let bits_per_long = usize::BITS as usize;
    let shift = n & (bits_per_long - 1);
    let partial = !((!0usize) << shift);
    let mut max: c_int = 0;

    n /= bits_per_long;
    let mut open_fds = unsafe { bindings::rust_helper_poll_select_open_fds_at(n as c_ulong) };

    if partial != 0 {
        let set = partial
            & (unsafe { *(*fds).in_.add(n) }
                | unsafe { *(*fds).out.add(n) }
                | unsafe { *(*fds).ex.add(n) });
        if set != 0 {
            let open = unsafe { read_volatile(open_fds) };
            if set & !open != 0 {
                return EBADF;
            }
            let mut remaining = set;
            while remaining != 0 {
                max = max.wrapping_add(1);
                remaining >>= 1;
            }
            max = max.wrapping_add((n * bits_per_long) as c_int);
        }
    }

    while n != 0 {
        n -= 1;
        open_fds = unsafe { open_fds.sub(1) };
        let set = unsafe { *(*fds).in_.add(n) }
            | unsafe { *(*fds).out.add(n) }
            | unsafe { *(*fds).ex.add(n) };
        if set == 0 {
            continue;
        }

        let open = unsafe { read_volatile(open_fds) };
        if set & !open != 0 {
            return EBADF;
        }
        if max != 0 {
            continue;
        }

        let mut remaining = set;
        while remaining != 0 {
            max = max.wrapping_add(1);
            remaining >>= 1;
        }
        max = max.wrapping_add((n * bits_per_long) as c_int);
    }
    max
}

unsafe fn select_poll_one(
    fd: c_int,
    wait: *mut PollTable,
    input: usize,
    output: usize,
    bit: usize,
    busy_flag: PollMask,
) -> PollMask {
    trace(TRACE_SELECT_POLL);
    let mut key = POLLEX_SET | busy_flag;
    if input & bit != 0 {
        key |= POLLIN_SET;
    }
    if output & bit != 0 {
        key |= POLLOUT_SET;
    }
    unsafe {
        (*wait)._key = key;
        bindings::rust_helper_poll_select_poll_fd(fd, wait)
    }
}

unsafe fn do_select_inner(mut n: c_int, fds: *mut FdSetBits, end_time: *const Time64) -> c_int {
    if n < 0 {
        return EINVAL;
    }

    unsafe {
        bindings::rust_helper_poll_select_rcu_read_lock();
    }
    let max = unsafe { max_select_fd(n as usize, fds) };
    unsafe {
        bindings::rust_helper_poll_select_rcu_read_unlock();
    }
    if max < 0 {
        return max;
    }
    n = max;

    let mut table = MaybeUninit::<PollWqueues>::uninit();
    let table_ptr = table.as_mut_ptr();
    let wait = unsafe { ptr::addr_of_mut!((*table_ptr).pt) };
    unsafe { init_pollwait_inner(table_ptr) };

    let mut timed_out = false;
    if !end_time.is_null() && unsafe { (*end_time).tv_sec == 0 && (*end_time).tv_nsec == 0 } {
        unsafe { (*wait)._qproc = None };
        timed_out = true;
    }

    let mut slack = 0u64;
    if !end_time.is_null() && !timed_out {
        slack = unsafe { estimate_accuracy_inner(end_time.cast_mut()) };
    }

    let mut retval: c_int = 0;
    let mut busy_flag = if unsafe { bindings::rust_helper_poll_select_net_busy_loop_on() } {
        POLL_BUSY_LOOP
    } else {
        0
    };
    let mut busy_start = 0usize;
    let mut expire = MaybeUninit::<bindings::ktime_t>::uninit();
    let mut to: *mut bindings::ktime_t = ptr::null_mut();

    loop {
        let mut inp = unsafe { (*fds).in_ };
        let mut outp = unsafe { (*fds).out };
        let mut exp = unsafe { (*fds).ex };
        let mut rinp = unsafe { (*fds).res_in };
        let mut routp = unsafe { (*fds).res_out };
        let mut rexp = unsafe { (*fds).res_ex };
        let mut index = 0;
        let mut can_busy_loop = false;

        while index < n {
            let input = unsafe { *inp };
            let output = unsafe { *outp };
            let exceptional = unsafe { *exp };
            let all_bits = input | output | exceptional;
            let mut res_in = 0usize;
            let mut res_out = 0usize;
            let mut res_ex = 0usize;

            if all_bits != 0 {
                let mut bit = 1usize;
                let mut lane = 0;
                while lane < usize::BITS && index < n {
                    if bit & all_bits != 0 {
                        let mask =
                            unsafe { select_poll_one(index, wait, input, output, bit, busy_flag) };
                        if mask & POLLIN_SET != 0 && input & bit != 0 {
                            res_in |= bit;
                            retval = retval.wrapping_add(1);
                            unsafe { (*wait)._qproc = None };
                        }
                        if mask & POLLOUT_SET != 0 && output & bit != 0 {
                            res_out |= bit;
                            retval = retval.wrapping_add(1);
                            unsafe { (*wait)._qproc = None };
                        }
                        if mask & POLLEX_SET != 0 && exceptional & bit != 0 {
                            res_ex |= bit;
                            retval = retval.wrapping_add(1);
                            unsafe { (*wait)._qproc = None };
                        }
                        if retval != 0 {
                            can_busy_loop = false;
                            busy_flag = 0;
                        } else if mask & busy_flag != 0 {
                            can_busy_loop = true;
                        }
                    }
                    bit <<= 1;
                    lane += 1;
                    index += 1;
                }
            } else {
                index += usize::BITS as c_int;
            }

            if res_in != 0 {
                unsafe { *rinp = res_in };
            }
            if res_out != 0 {
                unsafe { *routp = res_out };
            }
            if res_ex != 0 {
                unsafe { *rexp = res_ex };
            }
            inp = unsafe { inp.add(1) };
            outp = unsafe { outp.add(1) };
            exp = unsafe { exp.add(1) };
            rinp = unsafe { rinp.add(1) };
            routp = unsafe { routp.add(1) };
            rexp = unsafe { rexp.add(1) };
            if all_bits != 0 {
                unsafe { bindings::rust_helper_poll_select_cond_resched() };
            }
        }

        unsafe { (*wait)._qproc = None };
        if retval != 0 || timed_out || unsafe { bindings::rust_helper_poll_select_signal_pending() }
        {
            break;
        }
        if unsafe { (*table_ptr).error } != 0 {
            retval = unsafe { (*table_ptr).error };
            break;
        }

        if can_busy_loop && !unsafe { bindings::rust_helper_poll_select_need_resched() } {
            if busy_start == 0 {
                busy_start = unsafe { bindings::rust_helper_poll_select_busy_loop_time() as usize };
                continue;
            }
            if !unsafe {
                bindings::rust_helper_poll_select_busy_loop_timeout(busy_start as c_ulong)
            } {
                continue;
            }
        }
        busy_flag = 0;

        if !end_time.is_null() && to.is_null() {
            expire.write(unsafe { bindings::rust_helper_poll_select_timespec_to_ktime(end_time) });
            to = expire.as_mut_ptr();
        }

        if unsafe { poll_schedule_timeout(table_ptr, TASK_INTERRUPTIBLE, to, slack) } == 0 {
            timed_out = true;
        }
    }

    unsafe { free_pollwait_inner(table_ptr) };
    retval
}

unsafe fn do_pollfd(
    pfd: *mut PollFd,
    wait: *mut PollTable,
    can_busy_poll: &mut bool,
    busy_flag: PollMask,
) -> PollMask {
    let fd = unsafe { (*pfd).fd };
    if fd < 0 {
        return 0;
    }

    let filter = unsafe { bindings::rust_helper_poll_select_demangle((*pfd).events as u16) }
        | EPOLLERR
        | EPOLLHUP;
    unsafe { (*wait)._key = filter | busy_flag };
    let mask = unsafe { bindings::rust_helper_poll_select_poll_fd(fd, wait) };
    if mask & busy_flag != 0 {
        *can_busy_poll = true;
    }
    mask & filter
}

unsafe fn do_poll_inner(
    list: *mut PollList,
    wait: *mut PollWqueues,
    end_time: *const Time64,
) -> c_int {
    let pt = unsafe { ptr::addr_of_mut!((*wait).pt) };
    let mut timed_out = false;
    let mut count: c_int = 0;
    let mut slack = 0u64;
    let mut busy_flag = if unsafe { bindings::rust_helper_poll_select_net_busy_loop_on() } {
        POLL_BUSY_LOOP
    } else {
        0
    };
    let mut busy_start = 0usize;
    let mut expire = MaybeUninit::<bindings::ktime_t>::uninit();
    let mut to: *mut bindings::ktime_t = ptr::null_mut();

    if !end_time.is_null() && unsafe { (*end_time).tv_sec == 0 && (*end_time).tv_nsec == 0 } {
        unsafe { (*pt)._qproc = None };
        timed_out = true;
    }
    if !end_time.is_null() && !timed_out {
        slack = unsafe { estimate_accuracy_inner(end_time.cast_mut()) };
    }

    loop {
        let mut can_busy_loop = false;
        let mut walk = list;
        while !walk.is_null() {
            let len = unsafe { (*walk).len as usize };
            let entries = unsafe { ptr::addr_of_mut!((*walk).entries).cast::<PollFd>() };
            for index in 0..len {
                let pfd = unsafe { entries.add(index) };
                let mask = unsafe { do_pollfd(pfd, pt, &mut can_busy_loop, busy_flag) };
                unsafe {
                    (*pfd).revents = bindings::rust_helper_poll_select_mangle(mask) as c_short;
                }
                if mask != 0 {
                    count = count.wrapping_add(1);
                    unsafe { (*pt)._qproc = None };
                    busy_flag = 0;
                    can_busy_loop = false;
                }
            }
            walk = unsafe { (*walk).next };
        }

        unsafe { (*pt)._qproc = None };
        if count == 0 {
            count = unsafe { (*wait).error };
            if unsafe { bindings::rust_helper_poll_select_signal_pending() } {
                count = ERESTARTNOHAND;
            }
        }
        if count != 0 || timed_out {
            break;
        }

        if can_busy_loop && !unsafe { bindings::rust_helper_poll_select_need_resched() } {
            if busy_start == 0 {
                busy_start = unsafe { bindings::rust_helper_poll_select_busy_loop_time() as usize };
                continue;
            }
            if !unsafe {
                bindings::rust_helper_poll_select_busy_loop_timeout(busy_start as c_ulong)
            } {
                continue;
            }
        }
        busy_flag = 0;

        if !end_time.is_null() && to.is_null() {
            expire.write(unsafe { bindings::rust_helper_poll_select_timespec_to_ktime(end_time) });
            to = expire.as_mut_ptr();
        }

        if unsafe { poll_schedule_timeout(wait, TASK_INTERRUPTIBLE, to, slack) } == 0 {
            timed_out = true;
        }
    }
    count
}

unsafe fn do_sys_poll_inner(ufds: *mut PollFd, nfds: c_uint, end_time: *const Time64) -> c_int {
    if nfds as c_ulong > unsafe { bindings::rust_helper_poll_select_nofile_rlimit() } {
        return EINVAL;
    }

    let mut stack_storage = [0usize; POLL_STACK_ALLOC / size_of::<usize>()];
    let head = stack_storage.as_mut_ptr().cast::<PollList>();
    let stack_entries = (POLL_STACK_ALLOC - size_of::<PollList>()) / size_of::<PollFd>();
    let page_entries = (PAGE_SIZE - size_of::<PollList>()) / size_of::<PollFd>();
    let mut todo = nfds;
    let mut len = nfds.min(stack_entries as c_uint);
    let mut walk = head;
    let mut error = 0;

    loop {
        unsafe {
            (*walk).next = ptr::null_mut();
            (*walk).len = len;
        }
        if len == 0 {
            break;
        }

        let entries = unsafe { ptr::addr_of_mut!((*walk).entries).cast::<PollFd>() };
        let source = ufds.wrapping_add((nfds - todo) as usize);
        if unsafe { bindings::rust_helper_poll_select_copy_pollfds(entries, source, len) } != 0 {
            error = EFAULT;
            break;
        }
        if len >= todo {
            break;
        }
        todo -= len;
        len = todo.min(page_entries as c_uint);
        let next = unsafe { bindings::rust_helper_poll_select_alloc_poll_list(len) };
        unsafe { (*walk).next = next };
        walk = next;
        if walk.is_null() {
            error = ENOMEM;
            break;
        }
    }

    if error != 0 {
        let mut walk = unsafe { (*head).next };
        while !walk.is_null() {
            let next = unsafe { (*walk).next };
            unsafe { bindings::rust_helper_poll_select_free_poll_list(walk) };
            walk = next;
        }
        return error;
    }

    let fdcount = unsafe { rust_poll_select_do_poll(head, end_time.cast_mut()) };
    if unsafe { bindings::rust_helper_poll_select_put_pollfds(ufds, head, nfds) } != 0 {
        error = EFAULT;
    }

    let mut walk = unsafe { (*head).next };
    while !walk.is_null() {
        let next = unsafe { (*walk).next };
        unsafe { bindings::rust_helper_poll_select_free_poll_list(walk) };
        walk = next;
    }

    if error != 0 {
        EFAULT
    } else {
        fdcount
    }
}

unsafe fn copy_timeval_input(
    user: *const c_void,
    tv: &mut bindings::__kernel_old_timeval,
) -> c_int {
    unsafe { bindings::rust_helper_poll_select_get_timeval(tv, user) }
}

unsafe fn copy_old_timeval_input(user: *const c_void, tv: &mut OldTimeval32) -> c_int {
    unsafe { bindings::rust_helper_poll_select_get_old_timeval(tv, user) }
}

unsafe fn finish_select(
    end_time: *const Time64,
    user: *mut c_void,
    time_type: bindings::poll_select_time_type,
    ret: c_int,
) -> c_int {
    trace(TRACE_FINISH);
    unsafe {
        bindings::rust_helper_poll_select_restore_sigmask(ret == ERESTARTNOHAND);
    }
    if user.is_null() {
        return ret;
    }

    if unsafe { bindings::rust_helper_poll_select_sticky_timeouts() } {
        return if ret == ERESTARTNOHAND { EINTR } else { ret };
    }

    if unsafe { (*end_time).tv_sec == 0 && (*end_time).tv_nsec == 0 } {
        return ret;
    }

    let mut now = MaybeUninit::<Time64>::uninit();
    unsafe { bindings::rust_helper_poll_select_ktime_get_ts(now.as_mut_ptr()) };
    let now = unsafe { now.assume_init() };
    let mut remaining = unsafe { timespec_sub(end_time, &now) };
    if remaining.tv_sec < 0 {
        remaining.tv_sec = 0;
        remaining.tv_nsec = 0;
    }

    let put = match time_type {
        PT_TIMEVAL => unsafe { bindings::rust_helper_poll_select_put_timeval(user, &remaining) },
        PT_OLD_TIMEVAL => unsafe {
            bindings::rust_helper_poll_select_put_old_timeval(user, &remaining)
        },
        PT_TIMESPEC => unsafe { bindings::rust_helper_poll_select_put_timespec(user, &remaining) },
        PT_OLD_TIMESPEC => unsafe {
            bindings::rust_helper_poll_select_put_old_timespec(user, &remaining)
        },
        _ => EFAULT,
    };
    if put == 0 {
        ret
    } else if ret == ERESTARTNOHAND {
        EINTR
    } else {
        ret
    }
}

unsafe fn kern_select_inner(
    n: c_int,
    inp: *mut FdSet,
    outp: *mut FdSet,
    exp: *mut FdSet,
    tvp: *mut bindings::__kernel_old_timeval,
) -> c_long {
    let mut end_time = MaybeUninit::<Time64>::uninit();
    let mut to: *mut Time64 = ptr::null_mut();

    if !tvp.is_null() {
        let mut tv = bindings::__kernel_old_timeval::default();
        if unsafe { copy_timeval_input(tvp.cast(), &mut tv) } != 0 {
            return EFAULT as c_long;
        }
        if tv.tv_sec < 0 || tv.tv_usec < 0 {
            return EINVAL as c_long;
        }

        to = end_time.as_mut_ptr();
        let sec = tv.tv_sec.wrapping_add(tv.tv_usec / USEC_PER_SEC) as i64;
        let nsec = (tv.tv_usec % USEC_PER_SEC) * NSEC_PER_USEC;
        if unsafe { set_timeout_inner(to, sec, nsec) } != 0 {
            return EINVAL as c_long;
        }
    }

    let ret = unsafe { core_sys_select_inner(n, inp, outp, exp, to) };
    (unsafe { finish_select(end_time.as_ptr(), tvp.cast(), PT_TIMEVAL, ret) }) as c_long
}

#[allow(clippy::too_many_arguments)]
unsafe fn pselect_inner(
    n: c_int,
    inp: *mut FdSet,
    outp: *mut FdSet,
    exp: *mut FdSet,
    tsp: *const c_void,
    sigmask: *const bindings::sigset_t,
    sigsetsize: usize,
    time_type: bindings::poll_select_time_type,
) -> c_long {
    let mut end_time = MaybeUninit::<Time64>::uninit();
    let mut to: *mut Time64 = ptr::null_mut();

    if !tsp.is_null() {
        let mut ts = MaybeUninit::<Time64>::uninit();
        let get = match time_type {
            PT_TIMESPEC => unsafe {
                bindings::rust_helper_poll_select_get_timespec(ts.as_mut_ptr(), tsp)
            },
            PT_OLD_TIMESPEC => unsafe {
                bindings::rust_helper_poll_select_get_old_timespec(ts.as_mut_ptr(), tsp)
            },
            _ => return EFAULT as c_long,
        };
        if get != 0 {
            return EFAULT as c_long;
        }
        let ts = unsafe { ts.assume_init() };
        to = end_time.as_mut_ptr();
        if unsafe { set_timeout_inner(to, ts.tv_sec, ts.tv_nsec) } != 0 {
            return EINVAL as c_long;
        }
    }

    let sigmask =
        unsafe { bindings::rust_helper_poll_select_set_user_sigmask(sigmask, sigsetsize) };
    if sigmask != 0 {
        return sigmask as c_long;
    }

    let ret = unsafe { core_sys_select_inner(n, inp, outp, exp, to) };
    (unsafe { finish_select(end_time.as_ptr(), tsp.cast_mut(), time_type, ret) }) as c_long
}

unsafe fn ppoll_inner(
    ufds: *mut PollFd,
    nfds: c_uint,
    tsp: *const c_void,
    sigmask: *const bindings::sigset_t,
    sigsetsize: usize,
    time_type: bindings::poll_select_time_type,
) -> c_long {
    let mut end_time = MaybeUninit::<Time64>::uninit();
    let mut to: *mut Time64 = ptr::null_mut();

    if !tsp.is_null() {
        let mut ts = MaybeUninit::<Time64>::uninit();
        let get = match time_type {
            PT_TIMESPEC => unsafe {
                bindings::rust_helper_poll_select_get_timespec(ts.as_mut_ptr(), tsp)
            },
            PT_OLD_TIMESPEC => unsafe {
                bindings::rust_helper_poll_select_get_old_timespec(ts.as_mut_ptr(), tsp)
            },
            _ => return EFAULT as c_long,
        };
        if get != 0 {
            return EFAULT as c_long;
        }
        let ts = unsafe { ts.assume_init() };
        to = end_time.as_mut_ptr();
        if unsafe { set_timeout_inner(to, ts.tv_sec, ts.tv_nsec) } != 0 {
            return EINVAL as c_long;
        }
    }

    let ret = unsafe { bindings::rust_helper_poll_select_set_user_sigmask(sigmask, sigsetsize) };
    if ret != 0 {
        return ret as c_long;
    }

    let ret = unsafe { do_sys_poll_inner(ufds, nfds, to) };
    (unsafe { finish_select(end_time.as_ptr(), tsp.cast_mut(), time_type, ret) }) as c_long
}

unsafe extern "C" fn restart_poll(restart_block: *mut RestartBlock) -> c_long {
    let poll = unsafe { &(*restart_block).__bindgen_anon_1.poll };
    let to = if poll.has_timeout != 0 {
        ptr::from_ref(&poll.end_time)
    } else {
        ptr::null()
    };
    let mut ret = unsafe { do_sys_poll_inner(poll.ufds, poll.nfds as c_uint, to) } as c_long;

    if ret == ERESTARTNOHAND as c_long {
        unsafe {
            ret =
                bindings::rust_helper_poll_select_set_restart_fn(restart_block, Some(restart_poll));
        }
    }
    ret
}

unsafe fn poll_syscall_inner(ufds: *mut PollFd, nfds: c_uint, timeout_msecs: c_int) -> c_long {
    let mut end_time = MaybeUninit::<Time64>::uninit();
    let mut to: *mut Time64 = ptr::null_mut();

    if timeout_msecs >= 0 {
        to = end_time.as_mut_ptr();
        unsafe {
            set_timeout_inner(
                to,
                i64::from(timeout_msecs / MSEC_PER_SEC),
                NSEC_PER_MSEC * (timeout_msecs % MSEC_PER_SEC) as c_long,
            );
        }
    }

    let mut ret = unsafe { do_sys_poll_inner(ufds, nfds, to) } as c_long;
    if ret == ERESTARTNOHAND as c_long {
        let restart_block = unsafe { bindings::rust_helper_poll_select_restart_block() };
        unsafe {
            (*restart_block).__bindgen_anon_1.poll.ufds = ufds;
            (*restart_block).__bindgen_anon_1.poll.nfds = nfds as c_int;
            if timeout_msecs >= 0 {
                (*restart_block).__bindgen_anon_1.poll.end_time = end_time.assume_init();
                (*restart_block).__bindgen_anon_1.poll.has_timeout = 1;
            } else {
                (*restart_block).__bindgen_anon_1.poll.has_timeout = 0;
            }
            ret =
                bindings::rust_helper_poll_select_set_restart_fn(restart_block, Some(restart_poll));
        }
    }
    ret
}

#[cfg(CONFIG_COMPAT)]
unsafe fn compat_fdset_get(n: usize, user: *mut CompatUlong, kernel: *mut usize) -> c_int {
    unsafe { bindings::rust_helper_poll_select_compat_get_fd_set(n as c_ulong, user, kernel) }
}

#[cfg(CONFIG_COMPAT)]
unsafe fn compat_fdset_put(n: usize, user: *mut CompatUlong, kernel: *mut usize) -> c_int {
    unsafe { bindings::rust_helper_poll_select_compat_put_fd_set(n as c_ulong, user, kernel) }
}

#[cfg(CONFIG_COMPAT)]
unsafe fn compat_core_select_inner(
    n: c_int,
    inp: *mut CompatUlong,
    outp: *mut CompatUlong,
    exp: *mut CompatUlong,
    end_time: *const Time64,
) -> c_int {
    if n < 0 {
        return EINVAL;
    }

    unsafe { bindings::rust_helper_poll_select_rcu_read_lock() };
    let max = unsafe { bindings::rust_helper_poll_select_max_fds() };
    unsafe { bindings::rust_helper_poll_select_rcu_read_unlock() };
    let n = (n as c_uint).min(max) as usize;
    let size = n.div_ceil(usize::BITS as usize) * size_of::<usize>();

    let mut stack_storage = [0usize; SELECT_STACK_ALLOC / size_of::<usize>()];
    let mut bits = stack_storage.as_mut_ptr().cast::<u8>();
    let mut heap = ptr::null_mut();
    if size > SELECT_STACK_ALLOC / 6 {
        heap = unsafe { bindings::rust_helper_poll_select_alloc_compat_bits(6, size as c_ulong) }
            .cast::<u8>();
        if heap.is_null() {
            return ENOMEM;
        }
        bits = heap;
    }

    let mut fds = FdSetBits {
        in_: bits.cast(),
        out: unsafe { bits.add(size) }.cast(),
        ex: unsafe { bits.add(2 * size) }.cast(),
        res_in: unsafe { bits.add(3 * size) }.cast(),
        res_out: unsafe { bits.add(4 * size) }.cast(),
        res_ex: unsafe { bits.add(5 * size) }.cast(),
    };

    let mut ret = unsafe { compat_fdset_get(n, inp, fds.in_) };
    if ret == 0 {
        ret = unsafe { compat_fdset_get(n, outp, fds.out) };
    }
    if ret == 0 {
        ret = unsafe { compat_fdset_get(n, exp, fds.ex) };
    }
    if ret != 0 {
        if !heap.is_null() {
            unsafe { bindings::rust_helper_poll_select_free_bits(heap.cast()) };
        }
        return ret;
    }

    unsafe {
        write_bytes(fds.res_in, 0, size);
        write_bytes(fds.res_out, 0, size);
        write_bytes(fds.res_ex, 0, size);
    }

    ret = unsafe { do_select_inner(n as c_int, &mut fds, end_time) };
    if ret == 0 {
        if unsafe { bindings::rust_helper_poll_select_signal_pending() } {
            ret = ERESTARTNOHAND;
        }
    }

    if ret >= 0 {
        if unsafe { compat_fdset_put(n, inp, fds.res_in) } != 0
            || unsafe { compat_fdset_put(n, outp, fds.res_out) } != 0
            || unsafe { compat_fdset_put(n, exp, fds.res_ex) } != 0
        {
            ret = EFAULT;
        }
    }

    if !heap.is_null() {
        unsafe { bindings::rust_helper_poll_select_free_bits(heap.cast()) };
    }
    ret
}

#[cfg(CONFIG_COMPAT)]
unsafe fn compat_select_inner(
    n: c_int,
    inp: *mut CompatUlong,
    outp: *mut CompatUlong,
    exp: *mut CompatUlong,
    tvp: *const c_void,
) -> c_long {
    let mut end_time = MaybeUninit::<Time64>::uninit();
    let mut to: *mut Time64 = ptr::null_mut();

    if !tvp.is_null() {
        let mut tv = OldTimeval32::default();
        if unsafe { copy_old_timeval_input(tvp, &mut tv) } != 0 {
            return EFAULT as c_long;
        }
        to = end_time.as_mut_ptr();
        let sec = (tv.tv_sec as c_long).wrapping_add(tv.tv_usec as c_long / USEC_PER_SEC) as i64;
        let nsec = (tv.tv_usec as c_long % USEC_PER_SEC) * NSEC_PER_USEC;
        if unsafe { set_timeout_inner(to, sec, nsec) } != 0 {
            return EINVAL as c_long;
        }
    }

    let ret = unsafe { compat_core_select_inner(n, inp, outp, exp, to) };
    (unsafe { finish_select(end_time.as_ptr(), tvp.cast_mut(), PT_OLD_TIMEVAL, ret) }) as c_long
}

#[cfg(CONFIG_COMPAT)]
#[allow(clippy::too_many_arguments)]
unsafe fn compat_pselect_inner(
    n: c_int,
    inp: *mut CompatUlong,
    outp: *mut CompatUlong,
    exp: *mut CompatUlong,
    tsp: *const c_void,
    sigmask: *const bindings::compat_sigset_t,
    sigsetsize: bindings::compat_size_t,
    time_type: bindings::poll_select_time_type,
) -> c_long {
    let mut end_time = MaybeUninit::<Time64>::uninit();
    let mut to: *mut Time64 = ptr::null_mut();

    if !tsp.is_null() {
        let mut ts = MaybeUninit::<Time64>::uninit();
        let get = match time_type {
            PT_OLD_TIMESPEC => unsafe {
                bindings::rust_helper_poll_select_get_old_timespec(ts.as_mut_ptr(), tsp)
            },
            PT_TIMESPEC => unsafe {
                bindings::rust_helper_poll_select_get_timespec(ts.as_mut_ptr(), tsp)
            },
            _ => return EFAULT as c_long,
        };
        if get != 0 {
            return EFAULT as c_long;
        }
        let ts = unsafe { ts.assume_init() };
        to = end_time.as_mut_ptr();
        if unsafe { set_timeout_inner(to, ts.tv_sec, ts.tv_nsec) } != 0 {
            return EINVAL as c_long;
        }
    }

    let ret = unsafe { bindings::rust_helper_poll_select_set_compat_sigmask(sigmask, sigsetsize) };
    if ret != 0 {
        return ret as c_long;
    }

    let ret = unsafe { compat_core_select_inner(n, inp, outp, exp, to) };
    (unsafe { finish_select(end_time.as_ptr(), tsp.cast_mut(), time_type, ret) }) as c_long
}

#[cfg(CONFIG_COMPAT)]
unsafe fn compat_ppoll_inner(
    ufds: *mut PollFd,
    nfds: c_uint,
    tsp: *const c_void,
    sigmask: *const bindings::compat_sigset_t,
    sigsetsize: bindings::compat_size_t,
    time_type: bindings::poll_select_time_type,
) -> c_long {
    let mut end_time = MaybeUninit::<Time64>::uninit();
    let mut to: *mut Time64 = ptr::null_mut();

    if !tsp.is_null() {
        let mut ts = MaybeUninit::<Time64>::uninit();
        let get = match time_type {
            PT_OLD_TIMESPEC => unsafe {
                bindings::rust_helper_poll_select_get_old_timespec(ts.as_mut_ptr(), tsp)
            },
            PT_TIMESPEC => unsafe {
                bindings::rust_helper_poll_select_get_timespec(ts.as_mut_ptr(), tsp)
            },
            _ => return EFAULT as c_long,
        };
        if get != 0 {
            return EFAULT as c_long;
        }
        let ts = unsafe { ts.assume_init() };
        to = end_time.as_mut_ptr();
        if unsafe { set_timeout_inner(to, ts.tv_sec, ts.tv_nsec) } != 0 {
            return EINVAL as c_long;
        }
    }

    let ret = unsafe { bindings::rust_helper_poll_select_set_compat_sigmask(sigmask, sigsetsize) };
    if ret != 0 {
        return ret as c_long;
    }

    let ret = unsafe { do_sys_poll_inner(ufds, nfds, to) };
    (unsafe { finish_select(end_time.as_ptr(), tsp.cast_mut(), time_type, ret) }) as c_long
}

unsafe fn core_sys_select_inner(
    n: c_int,
    inp: *mut FdSet,
    outp: *mut FdSet,
    exp: *mut FdSet,
    end_time: *const Time64,
) -> c_int {
    if n < 0 {
        return EINVAL;
    }

    unsafe { bindings::rust_helper_poll_select_rcu_read_lock() };
    let max_fds = unsafe { bindings::rust_helper_poll_select_max_fds() };
    unsafe { bindings::rust_helper_poll_select_rcu_read_unlock() };
    let n = (n as c_uint).min(max_fds) as usize;
    let size = n.div_ceil(usize::BITS as usize) * size_of::<usize>();

    let mut stack_storage = [0usize; SELECT_STACK_ALLOC / size_of::<usize>()];
    let mut bits = stack_storage.as_mut_ptr().cast::<u8>();
    let mut heap = ptr::null_mut();
    if size > SELECT_STACK_ALLOC / 6 {
        if size > usize::MAX / 6 {
            return ENOMEM;
        }
        heap = unsafe { bindings::rust_helper_poll_select_alloc_bits((6 * size) as c_ulong) }
            .cast::<u8>();
        if heap.is_null() {
            return ENOMEM;
        }
        bits = heap;
    }

    let mut fds = FdSetBits {
        in_: bits.cast(),
        out: unsafe { bits.add(size) }.cast(),
        ex: unsafe { bits.add(2 * size) }.cast(),
        res_in: unsafe { bits.add(3 * size) }.cast(),
        res_out: unsafe { bits.add(4 * size) }.cast(),
        res_ex: unsafe { bits.add(5 * size) }.cast(),
    };

    let mut ret = 0;
    if inp.is_null() {
        unsafe { write_bytes(fds.in_, 0, size) };
    } else if unsafe {
        bindings::rust_helper_poll_select_copy_from_user(
            fds.in_.cast(),
            inp.cast(),
            size as c_ulong,
        )
    } != 0
    {
        ret = EFAULT;
    }
    if ret == 0 {
        if outp.is_null() {
            unsafe { write_bytes(fds.out, 0, size) };
        } else if unsafe {
            bindings::rust_helper_poll_select_copy_from_user(
                fds.out.cast(),
                outp.cast(),
                size as c_ulong,
            )
        } != 0
        {
            ret = EFAULT;
        }
    }
    if ret == 0 {
        if exp.is_null() {
            unsafe { write_bytes(fds.ex, 0, size) };
        } else if unsafe {
            bindings::rust_helper_poll_select_copy_from_user(
                fds.ex.cast(),
                exp.cast(),
                size as c_ulong,
            )
        } != 0
        {
            ret = EFAULT;
        }
    }

    if ret == 0 {
        unsafe {
            write_bytes(fds.res_in, 0, size);
            write_bytes(fds.res_out, 0, size);
            write_bytes(fds.res_ex, 0, size);
        }
        ret = unsafe { do_select_inner(n as c_int, &mut fds, end_time) };
    }

    if ret == 0 && unsafe { bindings::rust_helper_poll_select_signal_pending() } {
        ret = ERESTARTNOHAND;
    }

    if ret >= 0 {
        if !inp.is_null()
            && unsafe {
                bindings::rust_helper_poll_select_copy_to_user_no_fault(
                    inp.cast(),
                    fds.res_in.cast(),
                    size as c_ulong,
                )
            } != 0
        {
            ret = EFAULT;
        }
        if ret >= 0
            && !outp.is_null()
            && unsafe {
                bindings::rust_helper_poll_select_copy_to_user_no_fault(
                    outp.cast(),
                    fds.res_out.cast(),
                    size as c_ulong,
                )
            } != 0
        {
            ret = EFAULT;
        }
        if ret >= 0
            && !exp.is_null()
            && unsafe {
                bindings::rust_helper_poll_select_copy_to_user_no_fault(
                    exp.cast(),
                    fds.res_ex.cast(),
                    size as c_ulong,
                )
            } != 0
        {
            ret = EFAULT;
        }
    }

    if !heap.is_null() {
        unsafe { bindings::rust_helper_poll_select_free_bits(heap.cast()) };
    }
    ret
}

/// Estimates timer slack for one select or poll timeout.
#[export]
unsafe extern "C" fn select_estimate_accuracy(tv: *mut Time64) -> u64 {
    if !admit(TEST_ENTRY_ACCURACY) || !progress(TEST_ENTRY_ACCURACY) {
        return 0;
    }
    let ret = unsafe { estimate_accuracy_inner(tv) };
    complete(TEST_ENTRY_ACCURACY);
    ret
}

/// Initializes one poll wait table.
#[export]
unsafe extern "C" fn poll_initwait(pwq: *mut PollWqueues) {
    if !admit(TEST_ENTRY_INIT) || !progress(TEST_ENTRY_INIT) {
        return;
    }
    unsafe { init_pollwait_inner(pwq) };
    complete(TEST_ENTRY_INIT);
}

/// Releases all wait registrations and storage owned by one poll table.
#[export]
unsafe extern "C" fn poll_freewait(pwq: *mut PollWqueues) {
    if !admit(TEST_ENTRY_FREE) || !progress(TEST_ENTRY_FREE) {
        return;
    }
    unsafe { free_pollwait_inner(pwq) };
    complete(TEST_ENTRY_FREE);
}

/// Converts one relative timeout into an absolute deadline.
#[export]
unsafe extern "C" fn poll_select_set_timeout(to: *mut Time64, sec: i64, nsec: c_long) -> c_int {
    if !admit(TEST_ENTRY_TIMEOUT) || !progress(TEST_ENTRY_TIMEOUT) {
        return ENOMEM;
    }
    let ret = unsafe { set_timeout_inner(to, sec, nsec) };
    if ret == ENOMEM {
        rollback(TEST_ENTRY_TIMEOUT);
    } else {
        complete(TEST_ENTRY_TIMEOUT);
    }
    ret
}

/// Runs the native select bitmap, descriptor, and readiness state machine.
#[export]
unsafe extern "C" fn core_sys_select(
    n: c_int,
    inp: *mut FdSet,
    outp: *mut FdSet,
    exp: *mut FdSet,
    end_time: *mut Time64,
) -> c_int {
    if !admit(TEST_ENTRY_SELECT) || !progress(TEST_ENTRY_SELECT) {
        return ENOMEM;
    }
    let ret = unsafe { core_sys_select_inner(n, inp, outp, exp, end_time) };
    if ret == ENOMEM {
        rollback(TEST_ENTRY_SELECT);
    } else {
        complete(TEST_ENTRY_SELECT);
    }
    ret
}

#[export]
unsafe extern "C" fn rust_poll_select_do_select(
    n: c_int,
    fds: *mut FdSetBits,
    end_time: *mut Time64,
) -> c_int {
    unsafe { do_select_inner(n, fds, end_time) }
}

#[export]
unsafe extern "C" fn rust_poll_select_do_poll(list: *mut PollList, end_time: *mut Time64) -> c_int {
    let mut table = MaybeUninit::<PollWqueues>::uninit();
    let table_ptr = table.as_mut_ptr();
    unsafe {
        init_pollwait_inner(table_ptr);
        let ret = do_poll_inner(list, table_ptr, end_time);
        free_pollwait_inner(table_ptr);
        ret
    }
}

#[export]
unsafe extern "C" fn rust_poll_select_do_sys_poll(
    ufds: *mut PollFd,
    nfds: c_uint,
    end_time: *mut Time64,
) -> c_int {
    unsafe { do_sys_poll_inner(ufds, nfds, end_time) }
}

#[export]
unsafe extern "C" fn rust_poll_select_do_restart_poll(restart_block: *mut RestartBlock) -> c_long {
    unsafe { restart_poll(restart_block) }
}

#[export]
unsafe extern "C" fn rust_poll_select_kern_select(
    n: c_int,
    inp: *mut FdSet,
    outp: *mut FdSet,
    exp: *mut FdSet,
    tvp: *mut bindings::__kernel_old_timeval,
) -> c_long {
    unsafe { kern_select_inner(n, inp, outp, exp, tvp) }
}

#[export]
unsafe extern "C" fn rust_poll_select_pselect(
    n: c_int,
    inp: *mut FdSet,
    outp: *mut FdSet,
    exp: *mut FdSet,
    tsp: *const c_void,
    sigmask: *const bindings::sigset_t,
    sigsetsize: usize,
    time_type: bindings::poll_select_time_type,
) -> c_long {
    unsafe { pselect_inner(n, inp, outp, exp, tsp, sigmask, sigsetsize, time_type) }
}

#[export]
unsafe extern "C" fn rust_poll_select_poll(
    ufds: *mut PollFd,
    nfds: c_uint,
    timeout_msecs: c_int,
) -> c_long {
    unsafe { poll_syscall_inner(ufds, nfds, timeout_msecs) }
}

#[export]
unsafe extern "C" fn rust_poll_select_ppoll(
    ufds: *mut PollFd,
    nfds: c_uint,
    tsp: *const c_void,
    sigmask: *const bindings::sigset_t,
    sigsetsize: usize,
    time_type: bindings::poll_select_time_type,
) -> c_long {
    unsafe { ppoll_inner(ufds, nfds, tsp, sigmask, sigsetsize, time_type) }
}

#[cfg(CONFIG_COMPAT)]
#[export]
unsafe extern "C" fn rust_poll_select_compat_select(
    n: c_int,
    inp: *mut CompatUlong,
    outp: *mut CompatUlong,
    exp: *mut CompatUlong,
    tvp: *const c_void,
) -> c_long {
    unsafe { compat_select_inner(n, inp, outp, exp, tvp) }
}

#[cfg(CONFIG_COMPAT)]
#[export]
unsafe extern "C" fn rust_poll_select_compat_pselect(
    n: c_int,
    inp: *mut CompatUlong,
    outp: *mut CompatUlong,
    exp: *mut CompatUlong,
    tsp: *const c_void,
    sigmask: *const bindings::compat_sigset_t,
    sigsetsize: bindings::compat_size_t,
    time_type: bindings::poll_select_time_type,
) -> c_long {
    unsafe { compat_pselect_inner(n, inp, outp, exp, tsp, sigmask, sigsetsize, time_type) }
}

#[cfg(CONFIG_COMPAT)]
#[export]
unsafe extern "C" fn rust_poll_select_compat_ppoll(
    ufds: *mut PollFd,
    nfds: c_uint,
    tsp: *const c_void,
    sigmask: *const bindings::compat_sigset_t,
    sigsetsize: bindings::compat_size_t,
    time_type: bindings::poll_select_time_type,
) -> c_long {
    unsafe { compat_ppoll_inner(ufds, nfds, tsp, sigmask, sigsetsize, time_type) }
}

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_poll_select_test_reset() {
    for count in &TEST_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    TEST_FAIL_ENTRY.store(0, Ordering::Release);
    TEST_FAIL_STAGE.store(u32::MAX, Ordering::Release);
    TEST_FAILURES.store(0, Ordering::Relaxed);
    TEST_TRACE_LEN.store(0, Ordering::Release);
}

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_poll_select_test_scope(isolated: bool) {
    TEST_CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_poll_select_test_capture(active: bool) {
    if active {
        TEST_CAPTURE_TASK.store(
            unsafe { bindings::rust_helper_poll_select_current_task() as usize },
            Ordering::Relaxed,
        );
    }
    TEST_CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_poll_select_test_fail_next(entry: u32, stage: u32) {
    TEST_FAIL_STAGE.store(stage, Ordering::Release);
    TEST_FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_poll_select_test_failure_count() -> u32 {
    TEST_FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_poll_select_test_count(entry: u32, stage: u32) -> u32 {
    let Some(index) = (entry as usize)
        .checked_sub(1)
        .and_then(|entry| entry.checked_mul(TEST_STAGE_COUNT))
        .and_then(|base| base.checked_add(stage as usize))
    else {
        return 0;
    };
    TEST_COUNTS
        .get(index)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_poll_select_test_trace_count() -> u32 {
    TEST_TRACE_LEN.load(Ordering::Relaxed)
}

#[cfg(CONFIG_POLL_SELECT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_poll_select_test_trace_at(index: u32) -> u32 {
    TEST_TRACE
        .get(index as usize)
        .map_or(0, |trace| trace.load(Ordering::Relaxed))
}
