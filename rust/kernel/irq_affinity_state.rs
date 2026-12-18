// SPDX-License-Identifier: GPL-2.0-only

//! Native IRQ affinity state.
//!
//! Rust directly defines IRQ affinity admission, target selection, chip
//! programming, pending migration, activation-state handling, hint and
//! notifier updates, descriptor update, vCPU selection, and automatic setup.
//! Rust owns every policy decision and ordering rule. C retains descriptor,
//! data, chip, cpumask, action, workqueue, kref, and notifier layouts plus
//! narrow lock, callback, scheduling, mask, and diagnostic primitives.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong, c_void};
use macros::export;

#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type AffinityDesc = bindings::irq_affinity_desc;
type Notify = bindings::irq_affinity_notify;
type Chip = bindings::irq_chip;
type Data = bindings::irq_data;
type Desc = bindings::irq_desc;
type Mask = bindings::cpumask;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    CanSet = 1,
    CanSetUsr = 2,
    DoSet = 3,
    ScheduleNotify = 4,
    SetLocked = 5,
    UpdateDesc = 6,
    Set = 7,
    Force = 8,
    ApplyHint = 9,
    SetNotifier = 10,
    Setup = 11,
    Vcpu = 12,
}

#[cfg_attr(not(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST), allow(dead_code))]
#[derive(Clone, Copy)]
enum Target {
    Irq(c_uint),
    Desc(*mut Desc),
    Data(*mut Data),
}

const STAGE_ENTRY: u32 = bindings::RUST_IRQ_AFFINITY_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_IRQ_AFFINITY_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_IRQ_AFFINITY_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_IRQ_AFFINITY_STAGE_COMPLETE;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const ENOSYS: c_int = -(bindings::ENOSYS as c_int);
const EOPNOTSUPP: c_int = -(bindings::EOPNOTSUPP as c_int);
const NUMA_NO_NODE: c_int = bindings::NUMA_NO_NODE;
const GET_DESC_CHECK_GLOBAL: c_uint = 1;

const STATE_NO_BALANCE: u32 = bindings::IRQD_PER_CPU | bindings::IRQD_NO_BALANCING;
const STATE_PENDING: u32 = bindings::IRQD_SETAFFINITY_PENDING;
const STATE_ACTIVATED: u32 = bindings::IRQD_ACTIVATED;
const STATE_AFFINITY_SET: u32 = bindings::IRQD_AFFINITY_SET;
const STATE_MANAGED: u32 = bindings::IRQD_AFFINITY_MANAGED;
const STATE_STARTED: u32 = bindings::IRQD_IRQ_STARTED;
const STATE_SHUTDOWN: u32 = bindings::IRQD_MANAGED_SHUTDOWN;
const STATE_ON_ACTIVATE: u32 = bindings::IRQD_AFFINITY_ON_ACTIVATE;

const CHIP_MOVE_DEFERRED: c_ulong = bindings::IRQCHIP_MOVE_DEFERRED as c_ulong;
const MASK_OK: c_uint = bindings::IRQ_SET_MASK_OK;
const MASK_OK_NOCOPY: c_uint = bindings::IRQ_SET_MASK_OK_NOCOPY;
const MASK_OK_DONE: c_uint = bindings::IRQ_SET_MASK_OK_DONE;

#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 12;
#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg_attr(not(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST), allow(dead_code))]
#[inline]
fn test_active(target: Target) -> bool {
    #[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
    {
        match target {
            Target::Irq(irq) => {
                // SAFETY: The entry receives a normal IRQ number.
                unsafe { bindings::irq_affinity_state_test_active_irq(irq) }
            }
            Target::Desc(desc) => {
                // SAFETY: The entry receives a nullable live descriptor.
                unsafe { bindings::irq_affinity_state_test_active_desc(desc) }
            }
            Target::Data(data) => {
                // SAFETY: The entry receives a nullable live IRQ data.
                unsafe { bindings::irq_affinity_state_test_active_data(data) }
            }
        }
    }

    #[cfg(not(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST))]
    {
        let _ = target;
        false
    }
}

#[inline]
fn record(entry: Entry, stage: u32, target: Target) {
    #[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
    if test_active(target) {
        let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST))]
    let _ = (entry, stage, target);
}

#[inline]
fn fail_point(entry: Entry, stage: u32, target: Target) -> bool {
    #[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
    {
        if test_active(target)
            && FAIL_STAGE.load(Ordering::Relaxed) == stage
            && FAIL_ENTRY
                .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
            FAILURES.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    #[cfg(not(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage, target);
        false
    }
}

#[inline]
fn check_entry(entry: Entry, target: Target) -> bool {
    record(entry, STAGE_ENTRY, target);
    fail_point(entry, STAGE_ENTRY, target)
}

#[inline]
fn check_progress(entry: Entry, target: Target) -> bool {
    record(entry, STAGE_PROGRESS, target);
    fail_point(entry, STAGE_PROGRESS, target)
}

#[inline]
fn rollback(entry: Entry, target: Target) {
    record(entry, STAGE_ROLLBACK, target);
}

#[inline]
fn complete(entry: Entry, target: Target) {
    record(entry, STAGE_COMPLETE, target);
}

#[inline]
/// Reads retained IRQ data state bits.
///
/// # Safety
///
/// `data` must point to live IRQ data storage for the duration of the call.
unsafe fn data_state(data: *mut Data) -> u32 {
    // SAFETY: The caller supplies live IRQ data storage.
    unsafe { bindings::rust_helper_irq_affinity_state_data_state(data) }
}

#[inline]
/// Returns the retained IRQ chip pointer.
///
/// # Safety
///
/// `data` must point to live IRQ data storage for the duration of the call.
unsafe fn data_chip(data: *mut Data) -> *mut Chip {
    // SAFETY: The caller supplies live IRQ data storage.
    unsafe { bindings::rust_helper_irq_affinity_state_data_chip(data) }
}

#[inline]
/// Returns the IRQ data retained by a descriptor.
///
/// # Safety
///
/// `desc` must point to a live IRQ descriptor for the duration of the call.
unsafe fn desc_data(desc: *mut Desc) -> *mut Data {
    // SAFETY: The caller supplies a live IRQ descriptor.
    unsafe { bindings::rust_helper_irq_affinity_state_desc_data(desc) }
}

#[inline]
/// Returns the descriptor retained by IRQ data.
///
/// # Safety
///
/// `data` must point to live IRQ data storage for the duration of the call.
unsafe fn data_desc(data: *mut Data) -> *mut Desc {
    // SAFETY: The caller supplies live IRQ data storage.
    unsafe { bindings::rust_helper_irq_affinity_state_data_desc(data) }
}

#[inline]
/// Reports whether the descriptor can balance its IRQ target.
///
/// # Safety
///
/// `desc` must be NULL or point to a live IRQ descriptor with readable IRQ
/// data and chip storage.
unsafe fn can_set_affinity(desc: *mut Desc) -> bool {
    if desc.is_null() {
        return false;
    }
    // SAFETY: `desc` is a live IRQ descriptor.
    let data = unsafe { desc_data(desc) };
    if data.is_null() {
        return false;
    }
    // SAFETY: The descriptor owns this live IRQ data.
    let state = unsafe { data_state(data) };
    if state & STATE_NO_BALANCE != 0 {
        return false;
    }
    // SAFETY: The descriptor owns this live IRQ data.
    let chip = unsafe { data_chip(data) };
    // SAFETY: The chip pointer may be NULL.
    unsafe { bindings::rust_helper_irq_affinity_state_chip_has_affinity(chip) }
}

#[inline]
/// Publishes a pending affinity mask.
///
/// # Safety
///
/// `data` must point to live IRQ data. `mask` must point to a readable CPU
/// mask. The caller must hold the descriptor lock while state and pending
/// storage change.
unsafe fn mark_pending(data: *mut Data, mask: *const Mask) {
    // SAFETY: The caller holds the descriptor lock and supplies live state.
    unsafe {
        bindings::rust_helper_irq_affinity_state_or_state(data, STATE_PENDING);
    }
    // SAFETY: The data points to a live IRQ descriptor.
    let desc = unsafe { data_desc(data) };
    // SAFETY: The caller holds the descriptor lock and `mask` is valid.
    unsafe {
        bindings::rust_helper_irq_affinity_state_copy_pending(desc, mask);
    }
}

#[inline]
/// Checks and reports an empty retained effective-affinity mask.
///
/// # Safety
///
/// `data` must point to live IRQ data with retained effective-affinity
/// storage.
unsafe fn validate_effective(data: *mut Data) {
    if !cfg!(CONFIG_GENERIC_IRQ_EFFECTIVE_AFF_MASK) {
        return;
    }

    // SAFETY: The caller supplies live IRQ data with a retained effective mask.
    let mask = unsafe { bindings::rust_helper_irq_affinity_state_data_effective_affinity(data) };
    // SAFETY: The effective-affinity configuration owns this live mask.
    if unsafe { bindings::rust_helper_irq_affinity_state_cpumask_empty(mask) } {
        // SAFETY: The diagnostic helper reads the finalized IRQ data.
        unsafe {
            bindings::rust_helper_irq_affinity_state_warn_empty_effective(data);
        }
    }
}

#[inline]
/// Notifies threads for an IRQ affinity change.
///
/// # Safety
///
/// `desc` must point to a live descriptor with live action storage. The
/// caller must hold the descriptor lock.
unsafe fn notify_threads(desc: *mut Desc) {
    // SAFETY: The descriptor and its retained action storage are live.
    unsafe { bindings::rust_helper_irq_affinity_state_notify_threads(desc) }
}

/// Programs an affinity mask through the selected irqchip callback.
///
/// # Safety
///
/// `data` must point to live IRQ data with a valid chip hierarchy. The
/// descriptor lock must be held by the caller.
unsafe fn program_affinity(data: *mut Data, mask: *const Mask, force: bool) -> c_int {
    // SAFETY: The caller supplies live IRQ data.
    let chip = unsafe { data_chip(data) };
    if chip.is_null()
        || !
        // SAFETY: The chip pointer is live or NULL.
        unsafe {
            bindings::rust_helper_irq_affinity_state_chip_has_affinity(chip)
        }
    {
        return EINVAL;
    }

    // SAFETY: The current CPU owns this temporary per-CPU mask.
    let tmp = unsafe { bindings::rust_helper_irq_affinity_state_tmp_mask() };
    // SAFETY: The online CPU mask is stable for the duration of this step.
    let online = unsafe { bindings::rust_helper_irq_affinity_state_cpu_online_mask() };
    let state = // SAFETY: The lock makes this state read stable.
        unsafe { data_state(data) };
    let prog = if state & STATE_MANAGED != 0
        && // SAFETY: The housekeeping query uses retained isolation state.
        unsafe {
            bindings::rust_helper_irq_affinity_state_managed_housekeeping_enabled()
        } {
        let hk = // SAFETY: Housekeeping is enabled and returns a live mask.
            unsafe {
                bindings::rust_helper_irq_affinity_state_managed_housekeeping_mask()
            };
        // SAFETY: `tmp`, `mask`, and `hk` are valid writable or readable masks.
        unsafe {
            bindings::rust_helper_irq_affinity_state_cpumask_and(tmp, mask, hk);
        }
        // SAFETY: The retained masks are live.
        if unsafe { bindings::rust_helper_irq_affinity_state_cpumask_intersects(tmp, online) } {
            tmp
        } else {
            mask
        }
    } else {
        mask
    };

    // SAFETY: `tmp`, `prog`, and `online` are live cpumasks.
    unsafe {
        bindings::rust_helper_irq_affinity_state_cpumask_and(tmp, prog, online);
    }
    let empty = // SAFETY: `tmp` is an initialized live mask.
        unsafe {
            bindings::rust_helper_irq_affinity_state_cpumask_empty(tmp)
        };
    let mut ret = if !force && !empty {
        // SAFETY: The chip affinity callback is present and masks are live.
        unsafe { bindings::rust_helper_irq_affinity_state_chip_set_affinity(data, tmp, force) }
    } else if force {
        // SAFETY: Forced callers supply the original requested mask.
        unsafe { bindings::rust_helper_irq_affinity_state_chip_set_affinity(data, mask, force) }
    } else {
        EINVAL
    };

    if ret as c_uint == MASK_OK || ret as c_uint == MASK_OK_DONE {
        // SAFETY: The successful callback accepts the requested mask.
        unsafe {
            bindings::rust_helper_irq_affinity_state_copy_affinity(data, mask);
        }
    }
    if ret as c_uint == MASK_OK || ret as c_uint == MASK_OK_NOCOPY || ret as c_uint == MASK_OK_DONE
    {
        // SAFETY: A successful callback finalized the IRQ affinity state.
        unsafe { validate_effective(data) };
        // SAFETY: The caller holds the descriptor lock.
        let desc = unsafe { data_desc(data) };
        // SAFETY: The descriptor belongs to this live IRQ data.
        unsafe { notify_threads(desc) };
        ret = 0;
    }

    ret
}

#[inline]
/// Reports whether a locked update has a programmable chip target.
///
/// # Safety
///
/// `data` must point to live IRQ data with stable chip storage.
unsafe fn set_locked_checks(data: *mut Data) -> bool {
    // SAFETY: The caller supplies live IRQ data.
    let chip = unsafe { data_chip(data) };
    if chip.is_null() {
        return false;
    }
    // SAFETY: The chip pointer is live.
    unsafe { bindings::rust_helper_irq_affinity_state_chip_has_affinity(chip) }
}

#[inline]
/// Applies affinity metadata for an inactive deferred update.
///
/// # Safety
///
/// `data` must point to live IRQ data. `mask` must point to a readable CPU
/// mask. The caller must hold the descriptor lock.
unsafe fn deactivated_affinity(data: *mut Data, mask: *const Mask) -> bool {
    let state = // SAFETY: The caller holds the descriptor lock.
        unsafe { data_state(data) };
    if state & STATE_ACTIVATED != 0 || state & STATE_ON_ACTIVATE == 0 {
        return false;
    }

    // SAFETY: The deactivated IRQ retains writable affinity state.
    unsafe {
        bindings::rust_helper_irq_affinity_state_copy_affinity(data, mask);
        bindings::rust_helper_irq_affinity_state_update_effective_affinity(data, mask);
        bindings::rust_helper_irq_affinity_state_or_state(data, STATE_AFFINITY_SET);
    }
    true
}

#[inline]
/// Reports whether pending migration can move an IRQ between CPUs.
///
/// # Safety
///
/// `data` must point to live IRQ data with stable chip storage. The caller
/// must hold the descriptor lock.
unsafe fn can_move_process(data: *mut Data) -> bool {
    if !cfg!(CONFIG_GENERIC_PENDING_IRQ) {
        return true;
    }
    let chip = // SAFETY: The caller validated live IRQ data and chip storage.
        unsafe { data_chip(data) };
    let flags = // SAFETY: The validated chip remains live under the lock.
        unsafe {
            bindings::rust_helper_irq_affinity_state_chip_flags(chip)
        };
    flags & CHIP_MOVE_DEFERRED == 0
}

/// Tests whether an IRQ permits affinity changes.
///
/// # Safety
///
/// `irq` must be a valid IRQ number or an invalid number with no descriptor.
#[export]
unsafe extern "C" fn irq_can_set_affinity(irq: c_uint) -> c_int {
    let target = Target::Irq(irq);
    if check_entry(Entry::CanSet, target) {
        rollback(Entry::CanSet, target);
        return 0;
    }

    // SAFETY: The retained lookup accepts any IRQ number.
    let desc = unsafe { bindings::rust_helper_irq_affinity_state_desc(irq) };
    if check_progress(Entry::CanSet, target) {
        rollback(Entry::CanSet, target);
        return 0;
    }
    // SAFETY: The descriptor may be NULL.
    let allowed = unsafe { can_set_affinity(desc) };
    complete(Entry::CanSet, target);
    if allowed { 1 } else { 0 }
}

/// Tests whether user space can change an IRQ affinity.
///
/// # Safety
///
/// `irq` must be a valid IRQ number or an invalid number with no descriptor.
#[export]
unsafe extern "C" fn irq_can_set_affinity_usr(irq: c_uint) -> bool {
    let target = Target::Irq(irq);
    if check_entry(Entry::CanSetUsr, target) {
        rollback(Entry::CanSetUsr, target);
        return false;
    }

    // SAFETY: The retained lookup accepts any IRQ number.
    let desc = unsafe { bindings::rust_helper_irq_affinity_state_desc(irq) };
    // SAFETY: The descriptor may be NULL.
    if !unsafe { can_set_affinity(desc) } {
        complete(Entry::CanSetUsr, target);
        return false;
    }
    if check_progress(Entry::CanSetUsr, target) {
        rollback(Entry::CanSetUsr, target);
        return false;
    }

    // SAFETY: The preceding check proved a live descriptor and data.
    let data = unsafe { desc_data(desc) };
    // SAFETY: The descriptor lock is not required for this state test.
    let managed = unsafe { data_state(data) } & STATE_MANAGED != 0;
    complete(Entry::CanSetUsr, target);
    !managed
}

/// Programs an affinity directly through the descriptor irqchip.
///
/// # Safety
///
/// `data` must point to live IRQ data. The descriptor lock must be held by
/// the caller.
#[export]
unsafe extern "C" fn irq_do_set_affinity(data: *mut Data, mask: *const Mask, force: bool) -> c_int {
    let target = Target::Data(data);
    if check_entry(Entry::DoSet, target) {
        rollback(Entry::DoSet, target);
        return EINVAL;
    }
    if !// SAFETY: The locked caller supplies live IRQ data and chip storage.
        unsafe { set_locked_checks(data) }
    {
        complete(Entry::DoSet, target);
        return EINVAL;
    }
    if check_progress(Entry::DoSet, target) {
        rollback(Entry::DoSet, target);
        return EINVAL;
    }

    // SAFETY: The caller validated the live data, masks, and chip callback.
    let ret = unsafe { program_affinity(data, mask, force) };
    complete(Entry::DoSet, target);
    ret
}

/// Schedules notifier work for a locked IRQ descriptor.
///
/// # Safety
///
/// `desc` must point to a live descriptor with a live notifier. The caller
/// must hold the descriptor lock.
#[export]
unsafe extern "C" fn irq_affinity_schedule_notify_work(desc: *mut Desc) {
    let target = Target::Desc(desc);
    if check_entry(Entry::ScheduleNotify, target) {
        rollback(Entry::ScheduleNotify, target);
        return;
    }

    // SAFETY: The caller holds the descriptor lock.
    unsafe {
        bindings::rust_helper_irq_affinity_state_assert_desc_locked(desc);
    }
    // SAFETY: The caller supplied a descriptor with a live notifier.
    let notify = unsafe { bindings::rust_helper_irq_affinity_state_desc_notify(desc) };
    // SAFETY: The notifier owns a stable base reference held by the caller.
    unsafe { bindings::rust_helper_irq_affinity_state_notify_get(notify) };
    if check_progress(Entry::ScheduleNotify, target) {
        // SAFETY: Roll back the extra reference acquired for scheduling.
        unsafe {
            bindings::rust_helper_irq_affinity_state_notify_put(notify);
        }
        rollback(Entry::ScheduleNotify, target);
        return;
    }

    // SAFETY: Scheduling consumes or returns the extra work reference.
    if !unsafe { bindings::rust_helper_irq_affinity_state_notify_schedule(notify) } {
        // SAFETY: Work was already queued, so drop only this extra reference.
        unsafe {
            bindings::rust_helper_irq_affinity_state_notify_put(notify);
        }
    }
    complete(Entry::ScheduleNotify, target);
}

/// Updates affinity while the descriptor lock is already held.
///
/// # Safety
///
/// `data` must point to live IRQ data and the caller must hold the matching
/// descriptor lock.
#[export]
unsafe extern "C" fn irq_set_affinity_locked(
    data: *mut Data,
    mask: *const Mask,
    force: bool,
) -> c_int {
    let target = Target::Data(data);
    if check_entry(Entry::SetLocked, target) {
        rollback(Entry::SetLocked, target);
        return EINVAL;
    }
    if !// SAFETY: The caller supplies live locked IRQ data.
        unsafe { set_locked_checks(data) }
    {
        complete(Entry::SetLocked, target);
        return EINVAL;
    }
    // SAFETY: The locked caller supplies stable state and affinity storage.
    if unsafe { deactivated_affinity(data, mask) } {
        complete(Entry::SetLocked, target);
        return 0;
    }
    if check_progress(Entry::SetLocked, target) {
        rollback(Entry::SetLocked, target);
        return EINVAL;
    }

    let state = // SAFETY: The descriptor lock keeps this state stable.
        unsafe { data_state(data) };
    let pending = state & STATE_PENDING != 0;
    let mut ret = 0;
    if
    // SAFETY: Cutoff state and chip flags are stable under the lock.
    unsafe { can_move_process(data) } && !pending {
        // SAFETY: The caller holds the descriptor lock.
        ret = unsafe { irq_do_set_affinity(data, mask, force) };
        if ret == EBUSY && !force && cfg!(CONFIG_GENERIC_PENDING_IRQ) {
            // SAFETY: The descriptor lock protects the pending mask.
            unsafe { mark_pending(data, mask) };
            ret = 0;
        }
    } else {
        // SAFETY: The descriptor lock protects the pending state and mask.
        unsafe { mark_pending(data, mask) };
    }

    // SAFETY: A live descriptor is derived from the locked IRQ data.
    let desc = unsafe { data_desc(data) };
    // SAFETY: Descriptor notification storage is stable under the lock.
    if !unsafe { bindings::rust_helper_irq_affinity_state_desc_notify(desc) }.is_null() {
        // SAFETY: A notifier is published and scheduling holds one extra ref.
        unsafe { irq_affinity_schedule_notify_work(desc) };
    }
    // SAFETY: The descriptor lock protects all state transitions.
    unsafe {
        bindings::rust_helper_irq_affinity_state_or_state(data, STATE_AFFINITY_SET);
    }
    complete(Entry::SetLocked, target);
    ret
}

/// Updates affinity management metadata for an allocated descriptor.
///
/// # Safety
///
/// `affinity` must point to readable affinity metadata. `irq` must identify a
/// valid descriptor or an unused IRQ number.
#[export]
unsafe extern "C" fn irq_update_affinity_desc(irq: c_uint, affinity: *mut AffinityDesc) -> c_int {
    let target = Target::Irq(irq);
    if check_entry(Entry::UpdateDesc, target) {
        rollback(Entry::UpdateDesc, target);
        return EINVAL;
    }
    if check_progress(Entry::UpdateDesc, target) {
        rollback(Entry::UpdateDesc, target);
        return EINVAL;
    }
    if cfg!(CONFIG_GENERIC_IRQ_RESERVATION_MODE) {
        complete(Entry::UpdateDesc, target);
        return EOPNOTSUPP;
    }

    let mut flags: c_ulong = 0;
    // SAFETY: The retained lookup acquires the bus and descriptor locks.
    let desc =
        unsafe { bindings::rust_helper_irq_affinity_state_get_desc_lock(irq, &mut flags, true, 0) };
    if desc.is_null() {
        complete(Entry::UpdateDesc, target);
        return EINVAL;
    }

    // SAFETY: The descriptor lock is held and the descriptor is live.
    let data = unsafe { desc_data(desc) };
    let state = // SAFETY: The descriptor lock makes the state word stable.
        unsafe { data_state(data) };
    if state & STATE_STARTED != 0 || state & STATE_MANAGED != 0 {
        // SAFETY: Release the exactly acquired bus and descriptor locks.
        unsafe {
            bindings::rust_helper_irq_affinity_state_put_desc_unlock(desc, flags, true);
        }
        complete(Entry::UpdateDesc, target);
        return EBUSY;
    }

    let activated = state & STATE_ACTIVATED != 0;
    if activated {
        // SAFETY: Undo an earlier activation while holding the descriptor lock.
        unsafe {
            bindings::rust_helper_irq_affinity_state_domain_deactivate(data);
        }
    }
    // SAFETY: The retained accessor reads live input metadata.
    if unsafe { bindings::rust_helper_irq_affinity_state_desc_affinity_managed(affinity) } {
        // SAFETY: The descriptor lock protects the management state bits.
        unsafe {
            bindings::rust_helper_irq_affinity_state_or_state(data, STATE_MANAGED | STATE_SHUTDOWN);
        }
    }
    let mask = // SAFETY: The input affinity descriptor owns a live mask.
        unsafe {
            bindings::rust_helper_irq_affinity_state_desc_affinity_mask(affinity)
        };
    // SAFETY: The descriptor lock protects the affinity storage.
    unsafe {
        bindings::rust_helper_irq_affinity_state_copy_affinity(data, mask);
    }
    if activated {
        // SAFETY: Restore the activation state after affinity publication.
        unsafe {
            bindings::rust_helper_irq_affinity_state_domain_activate(data, false);
        }
    }
    // SAFETY: Release the exactly acquired bus and descriptor locks.
    unsafe {
        bindings::rust_helper_irq_affinity_state_put_desc_unlock(desc, flags, true);
    }
    complete(Entry::UpdateDesc, target);
    0
}

/// Sets or forces an IRQ affinity through the public descriptor path.
///
/// # Safety
///
/// `irq` must identify a valid descriptor and `mask` must remain readable for
/// the duration of this call.
#[inline]
unsafe fn set_affinity_entry(
    irq: c_uint,
    mask: *const Mask,
    force: bool,
    entry: Entry,
    target: Target,
) -> c_int {
    // SAFETY: The retained lookup accepts any IRQ number.
    let desc = unsafe { bindings::rust_helper_irq_affinity_state_desc(irq) };
    if desc.is_null() {
        complete(entry, target);
        return EINVAL;
    }

    let mut flags: c_ulong = 0;
    // SAFETY: The descriptor is live and the helper acquires its raw lock.
    unsafe {
        bindings::rust_helper_irq_affinity_state_lock_desc_irqsave(desc, &mut flags);
    }
    if check_progress(entry, target) {
        // SAFETY: Release the descriptor lock acquired above.
        unsafe {
            bindings::rust_helper_irq_affinity_state_unlock_desc_irqrestore(desc, flags);
        }
        rollback(entry, target);
        return EINVAL;
    }

    // SAFETY: The descriptor lock is held.
    let data = unsafe { desc_data(desc) };
    // SAFETY: The public path owns this nested locked update call.
    let ret = unsafe { irq_set_affinity_locked(data, mask, force) };
    // SAFETY: Release the descriptor lock acquired above.
    unsafe {
        bindings::rust_helper_irq_affinity_state_unlock_desc_irqrestore(desc, flags);
    }
    complete(entry, target);
    ret
}

/// Defines the public IRQ affinity setter.
///
/// # Safety
///
/// `irq` must identify a valid descriptor and `mask` must remain readable for
/// the duration of the call.
#[export]
unsafe extern "C" fn irq_set_affinity(irq: c_uint, mask: *const Mask) -> c_int {
    let target = Target::Irq(irq);
    if check_entry(Entry::Set, target) {
        rollback(Entry::Set, target);
        return EINVAL;
    }

    // SAFETY: The path validates lookup, locking, and rollback.
    unsafe { set_affinity_entry(irq, mask, false, Entry::Set, target) }
}

/// Defines the forced IRQ affinity setter.
///
/// # Safety
///
/// `irq` must identify a valid descriptor and `mask` must remain readable for
/// the duration of the call.
#[export]
unsafe extern "C" fn irq_force_affinity(irq: c_uint, mask: *const Mask) -> c_int {
    let target = Target::Irq(irq);
    if check_entry(Entry::Force, target) {
        rollback(Entry::Force, target);
        return EINVAL;
    }

    // SAFETY: The path validates lookup, locking, and rollback.
    unsafe { set_affinity_entry(irq, mask, true, Entry::Force, target) }
}

/// Updates an IRQ affinity hint and optionally applies it.
///
/// # Safety
///
/// `irq` must identify a valid descriptor. A non-NULL `mask` must remain
/// readable for the duration of the call.
#[export]
unsafe extern "C" fn __irq_apply_affinity_hint(
    irq: c_uint,
    mask: *const Mask,
    setaffinity: bool,
) -> c_int {
    let target = Target::Irq(irq);
    if check_entry(Entry::ApplyHint, target) {
        rollback(Entry::ApplyHint, target);
        return EINVAL;
    }

    let mut flags: c_ulong = 0;
    // SAFETY: The helper validates the IRQ and acquires its descriptor lock.
    let desc = unsafe {
        bindings::rust_helper_irq_affinity_state_get_desc_lock(
            irq,
            &mut flags,
            false,
            GET_DESC_CHECK_GLOBAL,
        )
    };
    if desc.is_null() {
        complete(Entry::ApplyHint, target);
        return EINVAL;
    }
    if check_progress(Entry::ApplyHint, target) {
        // SAFETY: Release the descriptor lock acquired above.
        unsafe {
            bindings::rust_helper_irq_affinity_state_put_desc_unlock(desc, flags, false);
        }
        rollback(Entry::ApplyHint, target);
        return EINVAL;
    }

    // SAFETY: The descriptor lock protects the hint pointer update.
    unsafe {
        bindings::rust_helper_irq_affinity_state_set_affinity_hint(desc, mask);
    }
    // SAFETY: Release the descriptor lock before the nested affinity update.
    unsafe {
        bindings::rust_helper_irq_affinity_state_put_desc_unlock(desc, flags, false);
    }

    if !mask.is_null() && setaffinity {
        // SAFETY: The original hint path reapplies and ignores the result.
        unsafe {
            let _ = irq_set_affinity(irq, mask);
        }
    }
    complete(Entry::ApplyHint, target);
    0
}

/// Controls asynchronous notification of IRQ affinity changes.
///
/// # Safety
///
/// `notify` must be NULL or point to a caller-owned object that remains live
/// through its release callback. This entry must run in process context.
#[export]
unsafe extern "C" fn irq_set_affinity_notifier(irq: c_uint, notify: *mut Notify) -> c_int {
    let target = Target::Irq(irq);
    if check_entry(Entry::SetNotifier, target) {
        rollback(Entry::SetNotifier, target);
        return EINVAL;
    }

    // SAFETY: The retained diagnostic enforces the process-context contract.
    unsafe { bindings::rust_helper_irq_affinity_state_might_sleep() };
    // SAFETY: The retained lookup accepts any IRQ number.
    let desc = unsafe { bindings::rust_helper_irq_affinity_state_desc(irq) };
    if desc.is_null()
        || // SAFETY: NMI state is stable for this descriptor lookup.
        unsafe {
            bindings::rust_helper_irq_affinity_state_desc_is_nmi(desc)
        }
    {
        complete(Entry::SetNotifier, target);
        return EINVAL;
    }
    if check_progress(Entry::SetNotifier, target) {
        rollback(Entry::SetNotifier, target);
        return EINVAL;
    }

    if !notify.is_null() {
        // SAFETY: The caller supplied writable notifier storage.
        unsafe {
            bindings::rust_helper_irq_affinity_state_notify_set_irq(notify, irq);
            bindings::rust_helper_irq_affinity_state_notify_init_kref(notify);
            bindings::rust_helper_irq_affinity_state_notify_init_work(notify);
        }
    }

    // SAFETY: The descriptor lock serializes notifier publication.
    unsafe {
        bindings::rust_helper_irq_affinity_state_lock_desc_irq(desc);
    }
    let old = // SAFETY: The descriptor lock protects the notifier pointer.
        unsafe {
            bindings::rust_helper_irq_affinity_state_desc_notify(desc)
        };
    // SAFETY: Publish the caller-owned or NULL notifier under the lock.
    unsafe {
        bindings::rust_helper_irq_affinity_state_set_desc_notify(desc, notify);
        bindings::rust_helper_irq_affinity_state_unlock_desc_irq(desc);
    }

    if !old.is_null() {
        // SAFETY: The old notifier owns a base reference and possibly work.
        if unsafe { bindings::rust_helper_irq_affinity_state_notify_cancel_sync(old) } {
            // SAFETY: Cancellation returned an unreleased work reference.
            unsafe {
                bindings::rust_helper_irq_affinity_state_notify_put(old);
            }
        }
        // SAFETY: Drop the base reference after all pending work is settled.
        unsafe {
            bindings::rust_helper_irq_affinity_state_notify_put(old);
        }
    }
    complete(Entry::SetNotifier, target);
    0
}

/// Selects and programs the automatic affinity for a descriptor.
///
/// # Safety
///
/// `desc` must point to a live descriptor and its retained state must be
/// serialized by the caller.
#[export]
unsafe extern "C" fn irq_setup_affinity(desc: *mut Desc) -> c_int {
    let target = Target::Desc(desc);
    if check_entry(Entry::Setup, target) {
        rollback(Entry::Setup, target);
        return EINVAL;
    }
    // SAFETY: The descriptor may be NULL or live.
    if !unsafe { can_set_affinity(desc) } {
        complete(Entry::Setup, target);
        return 0;
    }

    let node = // SAFETY: The validated descriptor is live.
        unsafe {
            bindings::rust_helper_irq_affinity_state_desc_node(desc)
        };
    let mut selected = // SAFETY: Default affinity is retained global mask state.
        unsafe {
            bindings::rust_helper_irq_affinity_state_default_affinity()
        };
    let online = // SAFETY: The online mask is retained global CPU state.
        unsafe { bindings::rust_helper_irq_affinity_state_cpu_online_mask() };

    // SAFETY: The retained setup lock serializes the shared scratch mask.
    unsafe {
        bindings::rust_helper_irq_affinity_state_setup_mask_lock();
    }
    if check_progress(Entry::Setup, target) {
        // SAFETY: Release the setup lock acquired above.
        unsafe {
            bindings::rust_helper_irq_affinity_state_setup_mask_unlock();
        }
        rollback(Entry::Setup, target);
        return EINVAL;
    }

    // SAFETY: The validated descriptor owns live IRQ data.
    let data = unsafe { desc_data(desc) };
    let state = // SAFETY: The setup lock stabilizes this shared state path.
        unsafe { data_state(data) };
    let current = // SAFETY: The descriptor owns the live affinity mask.
        unsafe {
            bindings::rust_helper_irq_affinity_state_data_affinity(data)
        };
    if state & STATE_MANAGED != 0 || state & STATE_AFFINITY_SET != 0 {
        // SAFETY: Both masks are live during the setup policy selection.
        if unsafe { bindings::rust_helper_irq_affinity_state_cpumask_intersects(current, online) } {
            selected = current;
        } else {
            // SAFETY: The setup lock protects the descriptor affinity state.
            unsafe {
                bindings::rust_helper_irq_affinity_state_clear_state(data, STATE_AFFINITY_SET);
            }
        }
    }

    let mask = // SAFETY: The setup lock owns this retained scratch mask.
        unsafe { bindings::rust_helper_irq_affinity_state_setup_mask() };
    // SAFETY: `mask`, `online`, and `selected` are live cpumasks.
    unsafe {
        bindings::rust_helper_irq_affinity_state_cpumask_and(mask, online, selected);
    }
    // SAFETY: `mask` is an initialized live cpumask.
    if unsafe { bindings::rust_helper_irq_affinity_state_cpumask_empty(mask) } {
        // SAFETY: The fallback copy uses retained online CPU storage.
        unsafe {
            bindings::rust_helper_irq_affinity_state_cpumask_copy(mask, online);
        }
    }

    if node != NUMA_NO_NODE {
        let node_mask = // SAFETY: The node value came from live descriptor data.
            unsafe {
                bindings::rust_helper_irq_affinity_state_node_mask(node)
            };
        if !node_mask.is_null()
            && // SAFETY: The node mask and selected scratch mask are live.
            unsafe {
                bindings::rust_helper_irq_affinity_state_cpumask_intersects(
                    mask,
                    node_mask,
                )
            }
        {
            // SAFETY: Intersecting masks can narrow the scratch mask in place.
            unsafe {
                bindings::rust_helper_irq_affinity_state_cpumask_and(mask, mask, node_mask);
            }
        }
    }

    // SAFETY: The descriptor data and finalized scratch mask are valid.
    let ret = unsafe { irq_do_set_affinity(data, mask, false) };
    // SAFETY: Release the setup lock after chip programming completes.
    unsafe {
        bindings::rust_helper_irq_affinity_state_setup_mask_unlock();
    }
    complete(Entry::Setup, target);
    ret
}

/// Programs vCPU affinity through the first capable chip in the hierarchy.
///
/// # Safety
///
/// `irq` must identify a valid descriptor. `vcpu_info` follows the selected
/// irqchip callback contract.
#[export]
unsafe extern "C" fn irq_set_vcpu_affinity(irq: c_uint, vcpu_info: *mut c_void) -> c_int {
    let target = Target::Irq(irq);
    if check_entry(Entry::Vcpu, target) {
        rollback(Entry::Vcpu, target);
        return EINVAL;
    }

    let mut flags: c_ulong = 0;
    // SAFETY: The helper validates the descriptor and acquires its lock.
    let desc = unsafe {
        bindings::rust_helper_irq_affinity_state_get_desc_lock(irq, &mut flags, false, 0)
    };
    if desc.is_null() {
        complete(Entry::Vcpu, target);
        return EINVAL;
    }
    if check_progress(Entry::Vcpu, target) {
        // SAFETY: Release the descriptor lock acquired above.
        unsafe {
            bindings::rust_helper_irq_affinity_state_put_desc_unlock(desc, flags, false);
        }
        rollback(Entry::Vcpu, target);
        return EINVAL;
    }

    let mut data = // SAFETY: The locked descriptor owns live IRQ data.
        unsafe { desc_data(desc) };
    let mut ret = ENOSYS;
    while !data.is_null() {
        let chip = // SAFETY: The hierarchy node owns live chip storage.
            unsafe { data_chip(data) };
        if !chip.is_null()
            && // SAFETY: A present chip may expose the vCPU callback.
            unsafe {
                bindings::rust_helper_irq_affinity_state_chip_has_vcpu_affinity(
                    chip,
                )
            }
        {
            // SAFETY: The selected callback receives its own live IRQ data.
            ret = unsafe {
                bindings::rust_helper_irq_affinity_state_chip_set_vcpu_affinity(data, vcpu_info)
            };
            break;
        }
        // SAFETY: The current hierarchy node has a declared parent relation.
        data = unsafe { bindings::rust_helper_irq_affinity_state_data_parent(data) };
    }

    // SAFETY: Release the descriptor lock acquired above.
    unsafe {
        bindings::rust_helper_irq_affinity_state_put_desc_unlock(desc, flags, false);
    }
    complete(Entry::Vcpu, target);
    ret
}

#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
/// Resets native IRQ affinity state-test observations.
///
/// # Safety
///
/// KUnit must call this only while no observed affinity operation is active.
#[export]
unsafe extern "C" fn rust_irq_affinity_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
/// Selects one entry-stage failure.
///
/// # Safety
///
/// `entry` must use a documented entry value.
#[export]
unsafe extern "C" fn rust_irq_affinity_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
/// Selects one entry-stage failure.
///
/// # Safety
///
/// `entry` and `stage` must use documented enum values.
#[export]
unsafe extern "C" fn rust_irq_affinity_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
/// Returns the injected-failure count.
///
/// # Safety
///
/// KUnit serializes reads with test setup and observation.
#[export]
unsafe extern "C" fn rust_irq_affinity_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
/// Returns one entry-stage counter.
///
/// # Safety
///
/// `entry` and `stage` must use documented enum values.
#[export]
unsafe extern "C" fn rust_irq_affinity_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry as usize - 1) * STAGE_COUNT + stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
/// Checks that no injected failure remains pending.
///
/// # Safety
///
/// KUnit serializes reads and injections.
#[export]
unsafe extern "C" fn rust_irq_affinity_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Relaxed) == 0 && FAIL_STAGE.load(Ordering::Relaxed) == u32::MAX
}

#[cfg(CONFIG_IRQ_AFFINITY_STATE_KUNIT_TEST)]
/// Checks that every direct entry recorded one completion.
///
/// # Safety
///
/// KUnit invokes every entry before the observation.
#[export]
unsafe extern "C" fn rust_irq_affinity_state_test_observe_all() -> bool {
    for entry in 1..=ENTRY_COUNT {
        let index = (entry - 1) * STAGE_COUNT + STAGE_COMPLETE as usize;
        if COUNTS[index].load(Ordering::Acquire) == 0 {
            return false;
        }
    }
    true
}
