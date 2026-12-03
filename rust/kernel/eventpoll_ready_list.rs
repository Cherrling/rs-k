// SPDX-License-Identifier: GPL-2.0-only

//! Native eventpoll ready-list scan and delivery state.
//!
//! Rust directly defines event availability, scan entry and exit, poll
//! callback queueing, overflow handling, event delivery, and the event-send
//! loop. Rust owns ready-list and overflow-list transitions, duplicate
//! suppression, scan completion order, wakeup selection, user-copy failure
//! recovery, oneshot masking, and level-triggered requeue policy.
//!
//! C retains eventpoll and epitem layouts, spinlock and seqcount primitives,
//! list operations, wait queues, RCU and PM wakeup-source primitives, poll
//! callback registration, file pinning, user-copy helpers, and the complete
//! fallback implementation.

use crate::bindings;
use core::ffi::{c_int, c_uint, c_void};
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

type Epitem = bindings::epitem;
type EpollEvent = bindings::epoll_event;
type Eventpoll = bindings::eventpoll;
type ListHead = bindings::list_head;
type PollTable = bindings::poll_table;
type WaitEntry = bindings::wait_queue_entry;

// UAPI poll bits. These names use __force casts in C, so bindgen omits them.
const IN_BIT: u32 = 0x001;
const OUT_BIT: u32 = 0x004;
const INOUT_BITS: u32 = IN_BIT | OUT_BIT;
const POLLFREE: u32 = 0x4000;
const URING_WAKE: u32 = 1 << 27;
const EXCLUSIVE_BIT: u32 = 1 << 28;
const WAKEUP_BIT: u32 = 1 << 29;
const ONESHOT_BIT: u32 = 1 << 30;
const EDGE_BIT: u32 = 1 << 31;
const PRIVATE_BITS: u32 = EXCLUSIVE_BIT | WAKEUP_BIT | ONESHOT_BIT | EDGE_BIT;
const EFAULT: c_int = bindings::EFAULT as c_int;
const EINTR: c_int = bindings::EINTR as c_int;
const EP_UNACTIVE_PTR: *mut Epitem = ptr::without_provenance_mut(usize::MAX);

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    EventsAvailable = 0,
    ScanEntry = 1,
    ScanSeq = 2,
    ScanSplice = 3,
    ScanEnter = 4,
    ScanDoneEntry = 5,
    ScanDoneOverflow = 6,
    ScanDoneClear = 7,
    ScanDoneRequeue = 8,
    ScanDoneExit = 9,
    ScanDoneMerge = 10,
    ScanDoneWake = 11,
    ScanDoneExitEntry = 12,
    CallbackEntry = 13,
    CallbackDisabled = 14,
    CallbackFilter = 15,
    CallbackOverflow = 16,
    CallbackReady = 17,
    CallbackWake = 18,
    CallbackFinally = 19,
    DeliverEntry = 20,
    DeliverPm = 21,
    DeliverRemove = 22,
    DeliverRepoll = 23,
    DeliverEmpty = 24,
    DeliverCopy = 25,
    DeliverFault = 26,
    DeliverOneshot = 27,
    DeliverLevel = 28,
    DeliverDone = 29,
    SendEntry = 30,
    SendSignal = 31,
    SendLock = 32,
    SendStart = 33,
    SendLoop = 34,
    SendMax = 35,
    SendDeliver = 36,
    SendDone = 37,
    SendUnlock = 38,
}

#[cfg(CONFIG_EVENTPOLL_READY_LIST_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(CONFIG_EVENTPOLL_READY_LIST_KUNIT_TEST)]
const STAGE_COUNT: usize = 39;

#[cfg(CONFIG_EVENTPOLL_READY_LIST_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

fn record(stage: Stage) {
    #[cfg(CONFIG_EVENTPOLL_READY_LIST_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_EVENTPOLL_READY_LIST_KUNIT_TEST))]
    let _ = stage;
}

/// Resets native eventpoll ready-list counters.
#[cfg(CONFIG_EVENTPOLL_READY_LIST_KUNIT_TEST)]
#[export]
extern "C" fn rust_eventpoll_ready_list_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
}

/// Returns one native eventpoll ready-list stage counter.
#[cfg(CONFIG_EVENTPOLL_READY_LIST_KUNIT_TEST)]
#[export]
extern "C" fn rust_eventpoll_ready_list_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Tests whether an eventpoll scan is active.
///
/// # Safety
///
/// `ep` must remain live for the duration of this operation.
unsafe fn is_scanning(ep: *mut Eventpoll) -> bool {
    // SAFETY: The caller supplies a live eventpoll.
    unsafe { ptr::read_volatile(ptr::addr_of!((*ep).ovflist)) != EP_UNACTIVE_PTR }
}

/// Enters scan mode.
///
/// # Safety
///
/// `ep` must remain live and `ep->lock` must be held.
unsafe fn enter_scan(ep: *mut Eventpoll) {
    // SAFETY: The caller holds the eventpoll lock.
    unsafe { ptr::write_volatile(ptr::addr_of_mut!((*ep).ovflist), ptr::null_mut()) };
}

/// Leaves scan mode.
///
/// # Safety
///
/// `ep` must remain live and `ep->lock` must be held.
unsafe fn exit_scan(ep: *mut Eventpoll) {
    // SAFETY: The caller holds the eventpoll lock.
    unsafe { ptr::write_volatile(ptr::addr_of_mut!((*ep).ovflist), EP_UNACTIVE_PTR) };
}

/// Tests whether an item is on the current scan overflow list.
///
/// # Safety
///
/// `epi` must remain live and `epi->ep->lock` must be held.
unsafe fn on_overflow(epi: *mut Epitem) -> bool {
    // SAFETY: The caller holds the owning eventpoll lock.
    unsafe { (*epi).ovflist_next != EP_UNACTIVE_PTR }
}

/// Marks an item as absent from every overflow list.
///
/// # Safety
///
/// `epi` must remain live and `epi->ep->lock` must be held.
unsafe fn clear_overflow(epi: *mut Epitem) {
    // SAFETY: The caller holds the owning eventpoll lock.
    unsafe { (*epi).ovflist_next = EP_UNACTIVE_PTR };
}

/// Tests whether an item is linked on its ready list.
///
/// # Safety
///
/// `epi` must remain live and `epi->ep->lock` must be held.
unsafe fn is_linked(epi: *mut Epitem) -> bool {
    // SAFETY: The caller holds the owning eventpoll lock.
    !unsafe { bindings::rust_helper_eventpoll_list_empty(ptr::addr_of_mut!((*epi).rdllink)) }
}

/// Returns whether the ready list or an in-flight transition can hold events.
///
/// # Safety
///
/// `ep` must remain live for the duration of this operation.
#[export]
unsafe extern "C" fn ep_events_available(ep: *mut Eventpoll) -> bool {
    record(Stage::EventsAvailable);
    // SAFETY: The caller supplies a live eventpoll.
    let seq = unsafe { bindings::rust_helper_eventpoll_read_seqcount_begin(ep) };
    // SAFETY: The caller supplies a live eventpoll.
    let ready = !unsafe {
        bindings::rust_helper_eventpoll_list_empty_careful(ptr::addr_of!((*ep).rdllist))
    };
    // SAFETY: The caller supplies a live eventpoll.
    if ready || unsafe { is_scanning(ep) } {
        return true;
    }
    // SAFETY: The caller supplies a live eventpoll.
    unsafe { bindings::rust_helper_eventpoll_read_seqcount_retry(ep, seq) }
}

/// Starts one ready-list scan.
///
/// # Safety
///
/// `ep` must remain live, IRQs must be enabled, and the caller must hold
/// `ep->mtx`. `scan_batch` must identify a caller-private initialized list.
#[export]
unsafe extern "C" fn ep_start_scan(ep: *mut Eventpoll, scan_batch: *mut ListHead) {
    record(Stage::ScanEntry);
    // SAFETY: The caller satisfies the eventpoll scan preconditions.
    unsafe { bindings::rust_helper_eventpoll_assert_irqs_enabled() };
    // SAFETY: The caller supplies a live eventpoll.
    let flags = unsafe { bindings::rust_helper_eventpoll_lock_irqsave(ep) };
    // SAFETY: The eventpoll lock is held.
    unsafe { bindings::rust_helper_eventpoll_write_seqcount_begin(ep) };
    record(Stage::ScanSeq);
    // SAFETY: The caller supplies a live eventpoll and private scan batch.
    unsafe {
        bindings::rust_helper_eventpoll_list_splice_init(
            ptr::addr_of_mut!((*ep).rdllist),
            scan_batch,
        );
    }
    record(Stage::ScanSplice);
    // SAFETY: The eventpoll lock is held.
    unsafe { enter_scan(ep) };
    record(Stage::ScanEnter);
    // SAFETY: This matches the begin operation above.
    unsafe { bindings::rust_helper_eventpoll_write_seqcount_end(ep) };
    // SAFETY: This restores the state saved by the lock helper.
    unsafe { bindings::rust_helper_eventpoll_unlock_irqrestore(ep, flags) };
}

/// Completes one ready-list scan.
///
/// # Safety
///
/// `ep` must remain live, the caller must hold `ep->mtx`, and `scan_batch`
/// must be the initialized list supplied to the matching start operation.
#[export]
unsafe extern "C" fn ep_done_scan(ep: *mut Eventpoll, scan_batch: *mut ListHead) {
    record(Stage::ScanDoneEntry);
    // SAFETY: The caller supplies a live eventpoll.
    let flags = unsafe { bindings::rust_helper_eventpoll_lock_irqsave(ep) };

    // SAFETY: The eventpoll lock is held, so the overflow list is stable.
    let mut next = unsafe { ptr::read(ptr::addr_of!((*ep).ovflist)) };
    while !next.is_null() {
        let epi = next;
        // SAFETY: The callback creates the overflow list from live epitems.
        next = unsafe { (*epi).ovflist_next };
        // SAFETY: The eventpoll lock is held.
        unsafe { clear_overflow(epi) };
        record(Stage::ScanDoneClear);
        // SAFETY: The eventpoll lock is held.
        if !unsafe { is_linked(epi) } {
            // SAFETY: The list and epitem remain live while scan is active.
            unsafe {
                bindings::rust_helper_eventpoll_list_add(
                    ptr::addr_of_mut!((*epi).rdllink),
                    ptr::addr_of_mut!((*ep).rdllist),
                );
                bindings::rust_helper_eventpoll_pm_stay_awake_epi(epi);
            }
            record(Stage::ScanDoneRequeue);
        }
    }
    record(Stage::ScanDoneOverflow);

    // SAFETY: The eventpoll lock is held.
    unsafe { bindings::rust_helper_eventpoll_write_seqcount_begin(ep) };
    // SAFETY: The eventpoll lock is held.
    unsafe { exit_scan(ep) };
    record(Stage::ScanDoneExit);
    // SAFETY: The caller supplied the scan batch used by the start operation.
    unsafe {
        bindings::rust_helper_eventpoll_list_splice(scan_batch, ptr::addr_of_mut!((*ep).rdllist));
    }
    record(Stage::ScanDoneMerge);
    // SAFETY: The begin operation above protects this transition.
    unsafe { bindings::rust_helper_eventpoll_write_seqcount_end(ep) };

    // SAFETY: The eventpoll lock is held and ep->ws has eventpoll lifetime.
    unsafe { bindings::rust_helper_eventpoll_pm_relax((*ep).ws) };
    // SAFETY: The eventpoll lock protects the ready list.
    let ready_empty =
        unsafe { bindings::rust_helper_eventpoll_list_empty(ptr::addr_of!((*ep).rdllist)) };
    // SAFETY: The eventpoll lock protects the waitqueue head.
    let waitqueue_active =
        unsafe { bindings::rust_helper_eventpoll_waitqueue_active(ptr::addr_of_mut!((*ep).wq)) };
    if !ready_empty && waitqueue_active {
        // SAFETY: Wakeup occurs under the ready-list lock, as required.
        unsafe { bindings::rust_helper_eventpoll_wake_up(ptr::addr_of_mut!((*ep).wq)) };
        record(Stage::ScanDoneWake);
    }

    record(Stage::ScanDoneExitEntry);
    // SAFETY: This restores the state saved by the lock helper.
    unsafe { bindings::rust_helper_eventpoll_unlock_irqrestore(ep, flags) };
}

/// Queues an item after one watched file reports a wakeup.
///
/// # Safety
///
/// `wait` must identify a live eventpoll wait entry. Its containing epitem,
/// eventpoll, and watched file must remain live until all callbacks finish.
#[export]
unsafe extern "C" fn ep_poll_callback(
    wait: *mut WaitEntry,
    mode: c_uint,
    sync: c_int,
    key: *mut c_void,
) -> c_int {
    record(Stage::CallbackEntry);
    let _ = mode;
    // SAFETY: The wakeup caller supplies a live eventpoll wait entry.
    let epi = unsafe { bindings::rust_helper_eventpoll_epi_from_wait(wait) };
    // SAFETY: The epitem retains its eventpoll until the wait entry is removed.
    let ep = unsafe { (*epi).ep };
    // SAFETY: The callback key uses the kernel poll bit encoding.
    let pollflags = unsafe { bindings::rust_helper_eventpoll_key_to_poll(key) };
    let mut pwake = false;
    let mut ewake = 0;

    // SAFETY: The eventpoll outlives the registered wait entry.
    let flags = unsafe { bindings::rust_helper_eventpoll_lock_irqsave(ep) };
    // SAFETY: The callback owns a live epitem.
    unsafe { bindings::rust_helper_eventpoll_set_busy_poll_napi_id(epi) };

    // SAFETY: The callback holds the eventpoll lock.
    let disabled = unsafe { (*epi).event.events } & !PRIVATE_BITS == 0;
    if disabled {
        record(Stage::CallbackDisabled);
    }

    // SAFETY: The callback holds the eventpoll lock.
    let filtered = !disabled && pollflags != 0 && pollflags & unsafe { (*epi).event.events } == 0;
    if filtered {
        record(Stage::CallbackFilter);
    }

    if !disabled && !filtered {
        // SAFETY: The eventpoll lock makes both list states stable.
        if unsafe { is_scanning(ep) } {
            // SAFETY: The eventpoll lock is held.
            if !unsafe { on_overflow(epi) } {
                // SAFETY: The callback owns a live epitem and eventpoll.
                unsafe {
                    (*epi).ovflist_next = ptr::read(ptr::addr_of!((*ep).ovflist));
                    ptr::write(ptr::addr_of_mut!((*ep).ovflist), epi);
                    bindings::rust_helper_eventpoll_pm_stay_awake_rcu(epi);
                }
                record(Stage::CallbackOverflow);
            }
        // SAFETY: The eventpoll lock is held.
        } else if !unsafe { is_linked(epi) } {
            // SAFETY: Both objects remain live under the callback lock.
            unsafe {
                bindings::rust_helper_eventpoll_list_add_tail(
                    ptr::addr_of_mut!((*epi).rdllink),
                    ptr::addr_of_mut!((*ep).rdllist),
                );
                bindings::rust_helper_eventpoll_pm_stay_awake_rcu(epi);
            }
            record(Stage::CallbackReady);
        }

        // SAFETY: The callback holds the eventpoll lock.
        if unsafe { bindings::rust_helper_eventpoll_waitqueue_active(ptr::addr_of_mut!((*ep).wq)) }
        {
            // SAFETY: The callback holds the eventpoll lock.
            if unsafe { (*epi).event.events } & EXCLUSIVE_BIT != 0 && pollflags & POLLFREE == 0 {
                // SAFETY: The callback owns a live epitem.
                let events = unsafe { (*epi).event.events };
                match pollflags & INOUT_BITS {
                    IN_BIT if events & IN_BIT != 0 => ewake = 1,
                    OUT_BIT if events & OUT_BIT != 0 => ewake = 1,
                    0 => ewake = 1,
                    _ => {}
                }
            }
            // SAFETY: Wakeup occurs under the ready-list lock, as required.
            unsafe {
                if sync != 0 {
                    bindings::rust_helper_eventpoll_wake_up_sync(ptr::addr_of_mut!((*ep).wq));
                } else {
                    bindings::rust_helper_eventpoll_wake_up(ptr::addr_of_mut!((*ep).wq));
                }
            }
            record(Stage::CallbackWake);
        }
        // SAFETY: The callback holds the eventpoll lock.
        if unsafe {
            bindings::rust_helper_eventpoll_waitqueue_active(ptr::addr_of_mut!((*ep).poll_wait))
        } {
            pwake = true;
        }
    }

    // SAFETY: This restores the state saved by the lock helper.
    unsafe { bindings::rust_helper_eventpoll_unlock_irqrestore(ep, flags) };

    if pwake {
        // SAFETY: Safe wake must run outside the eventpoll lock.
        unsafe { bindings::rust_helper_eventpoll_safewake(ep, epi, pollflags & URING_WAKE) };
    }

    record(Stage::CallbackFinally);
    // SAFETY: The callback owns a live epitem.
    if unsafe { (*epi).event.events } & EXCLUSIVE_BIT == 0 {
        ewake = 1;
    }

    if pollflags & POLLFREE != 0 {
        // SAFETY: The wait entry belongs to the wakeup caller and is live.
        unsafe { bindings::rust_helper_eventpoll_list_del_init(ptr::addr_of_mut!((*wait).entry)) };
        // SAFETY: The containing eppoll entry is live for this callback.
        let pwq = unsafe { bindings::rust_helper_eventpoll_pwq_from_wait(wait) };
        // SAFETY: The helper publishes the teardown with release ordering.
        unsafe { bindings::rust_helper_eventpoll_pollfree_clear(pwq) };
    }

    ewake
}

/// Attempts to deliver one ready event.
///
/// # Safety
///
/// `ep` and `epi` must remain live, the caller must hold `ep->mtx`, and a
/// matching scan must be active. `uevents` must identify the caller's user
/// buffer cursor and `scan_batch` must be the active private batch.
#[export]
unsafe extern "C" fn ep_deliver_event(
    ep: *mut Eventpoll,
    epi: *mut Epitem,
    pt: *mut PollTable,
    uevents: *mut *mut EpollEvent,
    scan_batch: *mut ListHead,
) -> c_int {
    record(Stage::DeliverEntry);
    // SAFETY: The caller holds ep->mtx for the item lifetime.
    let ws = unsafe { bindings::rust_helper_eventpoll_wakeup_source(epi) };
    if !ws.is_null() {
        // SAFETY: The eventpoll mutex keeps the wakeup source alive.
        let active = unsafe { bindings::rust_helper_eventpoll_wakeup_source_active(ws) };
        if active {
            // SAFETY: Scan delivery activates the eventpoll source first.
            unsafe { bindings::rust_helper_eventpoll_pm_stay_awake((*ep).ws) };
        }
        // SAFETY: The item source remains live under the eventpoll mutex.
        unsafe { bindings::rust_helper_eventpoll_pm_relax(ws) };
        record(Stage::DeliverPm);
    }

    // SAFETY: The caller holds ep->mtx and the item is on scan_batch.
    unsafe { bindings::rust_helper_eventpoll_list_del_init(ptr::addr_of_mut!((*epi).rdllink)) };
    record(Stage::DeliverRemove);
    // SAFETY: The caller holds ep->mtx for the file pin and poll operation.
    let revents = unsafe { bindings::rust_helper_eventpoll_item_poll(epi, pt, 1) };
    record(Stage::DeliverRepoll);
    if revents == 0 {
        record(Stage::DeliverEmpty);
        return 0;
    }

    // SAFETY: uevents points to the caller's cursor in the validated buffer.
    let next =
        unsafe { bindings::rust_helper_eventpoll_put_uevent(revents, (*epi).event.data, *uevents) };
    record(Stage::DeliverCopy);
    if next.is_null() {
        // SAFETY: The scan batch and epitem remain live under ep->mtx.
        unsafe {
            bindings::rust_helper_eventpoll_list_add(ptr::addr_of_mut!((*epi).rdllink), scan_batch);
            bindings::rust_helper_eventpoll_pm_stay_awake_epi(epi);
        }
        record(Stage::DeliverFault);
        return -EFAULT;
    }
    // SAFETY: The cursor points into the caller's user buffer.
    unsafe { *uevents = next };

    // SAFETY: The caller holds ep->mtx for event-mask updates.
    if unsafe { (*epi).event.events } & ONESHOT_BIT != 0 {
        // SAFETY: The caller serializes event-mask updates.
        unsafe { (*epi).event.events &= PRIVATE_BITS };
        record(Stage::DeliverOneshot);
    // SAFETY: The caller serializes event-mask updates.
    } else if unsafe { (*epi).event.events } & EDGE_BIT == 0 {
        // SAFETY: Scan callbacks queue overflow items, not the ready list.
        unsafe {
            bindings::rust_helper_eventpoll_list_add_tail(
                ptr::addr_of_mut!((*epi).rdllink),
                ptr::addr_of_mut!((*ep).rdllist),
            );
            bindings::rust_helper_eventpoll_pm_stay_awake_epi(epi);
        }
        record(Stage::DeliverLevel);
    }
    record(Stage::DeliverDone);
    1
}

/// Delivers ready events into one user buffer.
///
/// # Safety
///
/// `ep` must remain live. `events` must identify `maxevents` writable user
/// event slots. The caller must not hold `ep->mtx`.
#[export]
unsafe extern "C" fn ep_send_events(
    ep: *mut Eventpoll,
    events: *mut EpollEvent,
    maxevents: c_int,
) -> c_int {
    record(Stage::SendEntry);
    // SAFETY: The helper queries signal state for the current task.
    if unsafe { bindings::rust_helper_eventpoll_fatal_signal_pending() } {
        record(Stage::SendSignal);
        return -EINTR;
    }

    let mut pt = MaybeUninit::<PollTable>::uninit();
    // SAFETY: The helper initializes the complete poll table.
    unsafe { bindings::rust_helper_eventpoll_init_poll_table(pt.as_mut_ptr()) };
    // SAFETY: The helper initialized every field that event polling reads.
    let mut pt = unsafe { pt.assume_init() };
    let mut scan_batch = ListHead {
        next: ptr::null_mut(),
        prev: ptr::null_mut(),
    };
    // SAFETY: The helper initializes the caller-private list head.
    unsafe { bindings::rust_helper_eventpoll_list_head_init(&mut scan_batch) };
    let mut events = events;
    let mut res = 0;

    // SAFETY: The caller does not hold ep->mtx.
    unsafe { bindings::rust_helper_eventpoll_mutex_lock(ep) };
    record(Stage::SendLock);
    // SAFETY: The mutex protects this scan transition.
    unsafe { ep_start_scan(ep, &mut scan_batch) };
    record(Stage::SendStart);

    let batch_head = ptr::addr_of_mut!(scan_batch);
    let mut link = scan_batch.next;
    while link != batch_head {
        // SAFETY: The current link belongs to a live epitem.
        let epi = unsafe { bindings::rust_helper_eventpoll_epi_from_rdllink(link) };
        // SAFETY: The safe iteration captures the next link before delivery.
        let next = unsafe { (*link).next };
        record(Stage::SendLoop);
        if res >= maxevents {
            record(Stage::SendMax);
            break;
        }
        // SAFETY: The scan protects the item and its user-buffer cursor.
        let delivered = unsafe { ep_deliver_event(ep, epi, &mut pt, &mut events, batch_head) };
        record(Stage::SendDeliver);
        if delivered < 0 {
            if res == 0 {
                res = delivered;
            }
            break;
        }
        res += delivered;
        link = next;
    }

    // SAFETY: This completes the matching scan transition.
    unsafe { ep_done_scan(ep, batch_head) };
    record(Stage::SendDone);
    // SAFETY: This releases the mutex acquired above.
    unsafe { bindings::rust_helper_eventpoll_mutex_unlock(ep) };
    record(Stage::SendUnlock);
    res
}
