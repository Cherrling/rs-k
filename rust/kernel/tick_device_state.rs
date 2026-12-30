// SPDX-License-Identifier: GPL-2.0

//! Native timer tick-device state machine.
//!
//! Rust directly defines tick-device selection, replacement, periodic and
//! oneshot transitions, programming, suspend and resume, freeze and unfreeze,
//! shutdown, and CPU-hotplug entries. C retains the shared layouts, per-CPU
//! lookup, raw locks and seqcounts, CPU masks, IRQ affinity, clock-event field
//! access, timekeeping and scheduler bridges, diagnostics, module references,
//! and the complete fallback implementation.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use macros::export;

type EventDevice = bindings::clock_event_device;
type TickDevice = bindings::tick_device;
type Handler = Option<unsafe extern "C" fn(*mut EventDevice)>;

const TICKDEV_MODE_PERIODIC: c_uint = 0;
const TICKDEV_MODE_ONESHOT: c_uint = 1;
const TICK_DO_TIMER_BOOT: c_int = -2;

const FEAT_C3STOP: c_uint = bindings::CLOCK_EVT_FEAT_C3STOP;
const FEAT_DUMMY: c_uint = bindings::CLOCK_EVT_FEAT_DUMMY;
const FEAT_ONESHOT: c_uint = bindings::CLOCK_EVT_FEAT_ONESHOT;
const FEAT_PERIODIC: c_uint = bindings::CLOCK_EVT_FEAT_PERIODIC;

const STATE_ONESHOT: c_int = bindings::clock_event_state_CLOCK_EVT_STATE_ONESHOT as c_int;
const STATE_ONESHOT_STOPPED: c_int =
    bindings::clock_event_state_CLOCK_EVT_STATE_ONESHOT_STOPPED as c_int;

const KTIME_MAX: i64 = i64::MAX;
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
#[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST))]
const EBUSY: c_int = -(bindings::EBUSY as c_int);

const ENTRY_GET_DEVICE: usize = 0;
const ENTRY_IS_ONESHOT_AVAILABLE: usize = 1;
const ENTRY_HANDLE_PERIODIC: usize = 2;
const ENTRY_SETUP_PERIODIC: usize = 3;
const ENTRY_INSTALL_REPLACEMENT: usize = 4;
const ENTRY_CHECK_REPLACEMENT: usize = 5;
const ENTRY_CHECK_NEW_DEVICE: usize = 6;
const ENTRY_BROADCAST_ONESHOT_CONTROL: usize = 7;
const ENTRY_CPU_DYING: usize = 8;
const ENTRY_SHUTDOWN: usize = 9;
const ENTRY_SUSPEND_LOCAL: usize = 10;
const ENTRY_RESUME_LOCAL: usize = 11;
const ENTRY_SUSPEND: usize = 12;
const ENTRY_RESUME: usize = 13;
const ENTRY_FREEZE: usize = 14;
const ENTRY_UNFREEZE: usize = 15;
const ENTRY_PROGRAM_EVENT: usize = 16;
const ENTRY_RESUME_ONESHOT: usize = 17;
const ENTRY_SETUP_ONESHOT: usize = 18;
const ENTRY_SWITCH_TO_ONESHOT: usize = 19;
const ENTRY_ONESHOT_MODE_ACTIVE: usize = 20;
const ENTRY_INIT_HIGHRES: usize = 21;

const STAGE_ENTRY: usize = 0;
const STAGE_PROGRESS: usize = 1;
const STAGE_ROLLBACK: usize = 2;
const STAGE_COMPLETE: usize = 3;
#[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
const STAGE_FAILURE_INJECTED: usize = 4;
#[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 5;
#[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 22;
#[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
const STAT_COUNT: usize = ENTRY_COUNT * STAGE_COUNT;

const FAILURE_MODULE_GET: u32 = 0;
const FAILURE_EXCHANGE: u32 = 1;
const FAILURE_PROGRAM_EVENT: u32 = 2;
const FAILURE_SWITCH_ONESHOT: u32 = 3;

#[inline(always)]
fn record(_entry: usize, _stage: usize) {
    #[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
    {
        let index = _entry * STAGE_COUNT + _stage;
        if test_active() {
            if let Some(counter) = STAGE_COUNTS.get(index) {
                counter.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAT_COUNT] = [const { AtomicU32::new(0) }; STAT_COUNT];

#[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[inline(always)]
fn take_failure(_entry: usize, _failure: u32) -> bool {
    #[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
    {
        if test_active() {
            let armed = NEXT_FAILURE.compare_exchange(
                _failure,
                u32::MAX,
                Ordering::AcqRel,
                Ordering::Relaxed,
            );
            if armed.is_ok() {
                FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
                record(_entry, STAGE_FAILURE_INJECTED);
                return true;
            }
        }
        false
    }
    #[cfg(not(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST))]
    {
        false
    }
}

#[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
/// Tests whether the calling KUnit task owns an active tick fixture.
fn test_active() -> bool {
    // SAFETY: This test-only helper reads the attached KUnit context.
    unsafe { bindings::tick_device_state_test_active() }
}

/// Applies the retained current tick device boundary.
///
/// # Safety
///
/// The caller must be in a serialized tick context and keep the current per-CPU tick-
/// device state live until the returned pointer is no longer used.
unsafe fn current_tick_device() -> *mut TickDevice {
    // SAFETY: The helper returns the live current-CPU or attached KUnit state.
    unsafe { bindings::rust_helper_tick_device_state_this() }
}

/// Applies the retained current event device boundary.
///
/// # Safety
///
/// `td` must identify live tick-device storage whose published event-device pointer
/// remains live.
unsafe fn current_event_device(td: *mut TickDevice) -> *mut EventDevice {
    // SAFETY: The caller supplies live tick-device state.
    unsafe { bindings::rust_helper_tick_device_state_event(td) }
}

/// Returns the bounded identifier of the current CPU.
fn current_cpu() -> c_uint {
    // SAFETY: The helper queries the bounded current CPU identifier.
    unsafe { bindings::rust_helper_clockevent_state_current_cpu() }
}

/// Applies the retained features boundary.
///
/// # Safety
///
/// `dev` must identify a live clock-event device.
unsafe fn features(dev: *mut EventDevice) -> c_uint {
    // SAFETY: The caller supplies a live device.
    unsafe { bindings::rust_helper_clockevent_state_features(dev) }
}

/// Applies the retained rating boundary.
///
/// # Safety
///
/// `dev` must identify a live clock-event device.
unsafe fn rating(dev: *mut EventDevice) -> c_int {
    // SAFETY: The caller supplies a live device.
    unsafe { bindings::rust_helper_tick_device_state_rating(dev) }
}

/// Applies the retained device cpumask boundary.
///
/// # Safety
///
/// `dev` must identify a live clock-event device with a published CPU mask.
unsafe fn device_cpumask(dev: *mut EventDevice) -> *const bindings::cpumask {
    // SAFETY: The caller supplies a live device with a published mask.
    unsafe { bindings::rust_helper_clockevent_state_device_cpumask(dev) }
}

/// Applies the retained cpumask single boundary.
///
/// # Safety
///
/// `cpu` must identify a possible CPU.
unsafe fn cpumask_single(cpu: c_uint) -> *const bindings::cpumask {
    // SAFETY: `cpu` is a valid possible CPU identifier.
    unsafe { bindings::rust_helper_clockevent_state_cpumask_single(cpu) }
}

/// Applies the retained cpumasks equal boundary.
///
/// # Safety
///
/// Both pointers must identify live CPU masks.
unsafe fn cpumasks_equal(
    first: *const bindings::cpumask,
    second: *const bindings::cpumask,
) -> bool {
    // SAFETY: Both pointers identify live CPU masks.
    unsafe { bindings::rust_helper_tick_device_state_cpumask_equal(first, second) }
}

/// Applies the retained handler boundary.
///
/// # Safety
///
/// `dev` must identify a live clock-event device.
unsafe fn handler(dev: *mut EventDevice) -> Handler {
    // SAFETY: The caller supplies a live device.
    unsafe { bindings::rust_helper_tick_device_state_handler(dev) }
}

/// Applies the retained set handler boundary.
///
/// # Safety
///
/// `dev` must identify live, serialized clock-event storage and `value` must satisfy
/// the clock-event callback ABI.
unsafe fn set_handler(dev: *mut EventDevice, value: Handler) {
    // SAFETY: The caller supplies a live device.
    unsafe { bindings::rust_helper_tick_device_state_handler_set(dev, value) }
}

/// Applies the retained set handler noop boundary.
///
/// # Safety
///
/// `dev` must identify live, serialized clock-event storage.
unsafe fn set_handler_noop(dev: *mut EventDevice) {
    // SAFETY: The caller supplies a live device.
    unsafe { bindings::rust_helper_tick_device_state_handler_noop_set(dev) }
}

/// Applies the retained handler is periodic boundary.
///
/// # Safety
///
/// `dev` must identify a live clock-event device.
unsafe fn handler_is_periodic(dev: *const EventDevice) -> bool {
    // SAFETY: The caller supplies a live device.
    unsafe { bindings::rust_helper_tick_device_state_handler_is_periodic(dev) }
}

/// Applies the retained next event boundary.
///
/// # Safety
///
/// `dev` must identify a live clock-event device.
unsafe fn next_event(dev: *mut EventDevice) -> i64 {
    // SAFETY: The caller supplies a live device.
    unsafe { bindings::rust_helper_clockevent_state_next_event(dev) }
}

/// Applies the retained set next event boundary.
///
/// # Safety
///
/// `dev` must identify live, serialized clock-event storage.
unsafe fn set_next_event(dev: *mut EventDevice, next: i64) {
    // SAFETY: The caller supplies a live device.
    unsafe { bindings::rust_helper_clockevent_state_next_event_set(dev, next) }
}

/// Applies the retained clear forced boundary.
///
/// # Safety
///
/// `dev` must identify live, serialized clock-event storage.
unsafe fn clear_forced(dev: *mut EventDevice) {
    // SAFETY: The caller supplies a live device.
    unsafe { bindings::rust_helper_clockevent_state_next_event_forced_set(dev, 0) }
}

/// Applies the retained device state boundary.
///
/// # Safety
///
/// `dev` must identify a live clock-event device.
unsafe fn device_state(dev: *mut EventDevice) -> c_int {
    // SAFETY: The caller supplies a live device.
    unsafe { bindings::rust_helper_clockevent_state_get_state(dev) }
}

/// Advances one tick expiry using the retained TICK_NSEC primitive.
fn advance_expiry(expires: i64) -> i64 {
    // SAFETY: The helper performs the retained TICK_NSEC addition primitive.
    unsafe { bindings::rust_helper_tick_device_state_advance_next_period(expires) }
}

/// Applies the retained uses broadcast boundary.
///
/// # Safety
///
/// `dev` must identify a live clock-event device and `cpu` must identify a possible CPU
/// in the serialized tick context.
unsafe fn uses_broadcast(dev: *mut EventDevice, cpu: c_int) -> c_int {
    #[cfg(all(
        CONFIG_TICK_DEVICE_STATE_KUNIT_TEST,
        CONFIG_GENERIC_CLOCKEVENTS_BROADCAST
    ))]
    if test_active() {
        // SAFETY: The active KUnit context records the simulated callback.
        return unsafe { bindings::tick_device_state_test_device_uses_broadcast(dev, cpu) };
    }
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    {
        // SAFETY: The caller supplies a live device and CPU identifier.
        unsafe { bindings::tick_device_uses_broadcast(dev, cpu) }
    }
    #[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST))]
    {
        let _ = (dev, cpu);
        0
    }
}

/// Applies the retained install broadcast boundary.
///
/// # Safety
///
/// `dev` must identify live clock-event storage and `cpu` must identify a possible CPU
/// in the serialized tick context.
unsafe fn install_broadcast(dev: *mut EventDevice, cpu: c_int) {
    #[cfg(all(
        CONFIG_TICK_DEVICE_STATE_KUNIT_TEST,
        CONFIG_GENERIC_CLOCKEVENTS_BROADCAST
    ))]
    if test_active() {
        // SAFETY: The active KUnit context records the simulated callback.
        unsafe { bindings::tick_device_state_test_install_broadcast_device(dev, cpu) };
        return;
    }
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    {
        // SAFETY: The caller supplies a live device and CPU identifier.
        unsafe { bindings::tick_install_broadcast_device(dev, cpu) };
    }
    #[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST))]
    {
        let _ = (dev, cpu);
    }
}

/// Applies the retained suspend broadcast boundary.
///
/// # Safety
///
/// The caller must be in the serialized suspend sequence and the frozen broadcast state
/// must be initialized.
unsafe fn suspend_broadcast() {
    #[cfg(all(
        CONFIG_TICK_DEVICE_STATE_KUNIT_TEST,
        CONFIG_GENERIC_CLOCKEVENTS_BROADCAST
    ))]
    if test_active() {
        // SAFETY: The active KUnit context records the simulated callback.
        unsafe { bindings::tick_device_state_test_suspend_broadcast() };
        return;
    }
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    // SAFETY: Broadcast state is owned by the frozen Rust implementation.
    unsafe {
        bindings::tick_suspend_broadcast()
    };
}

/// Applies the retained resume check broadcast boundary.
///
/// # Safety
///
/// The caller must be in the serialized resume sequence and the frozen broadcast state
/// must be initialized.
unsafe fn resume_check_broadcast() -> bool {
    #[cfg(all(
        CONFIG_TICK_DEVICE_STATE_KUNIT_TEST,
        CONFIG_GENERIC_CLOCKEVENTS_BROADCAST
    ))]
    if test_active() {
        // SAFETY: The active KUnit context returns its configured answer.
        return unsafe { bindings::tick_device_state_test_resume_check_broadcast() };
    }
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    {
        // SAFETY: Broadcast state is owned by the frozen Rust implementation.
        unsafe { bindings::tick_resume_check_broadcast() }
    }
    #[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST))]
    {
        false
    }
}

/// Applies the retained resume broadcast boundary.
///
/// # Safety
///
/// The caller must be in the serialized resume sequence and the frozen broadcast state
/// must be initialized.
unsafe fn resume_broadcast() {
    #[cfg(all(
        CONFIG_TICK_DEVICE_STATE_KUNIT_TEST,
        CONFIG_GENERIC_CLOCKEVENTS_BROADCAST
    ))]
    if test_active() {
        // SAFETY: The active KUnit context records the simulated callback.
        unsafe { bindings::tick_device_state_test_resume_broadcast() };
        return;
    }
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    // SAFETY: Broadcast state is owned by the frozen Rust implementation.
    unsafe {
        bindings::tick_resume_broadcast()
    };
}

/// Applies the retained broadcast switch to oneshot boundary.
///
/// # Safety
///
/// The caller must own the serialized tick-mode transition and the frozen broadcast
/// state must be initialized.
unsafe fn broadcast_switch_to_oneshot() {
    #[cfg(all(
        CONFIG_TICK_DEVICE_STATE_KUNIT_TEST,
        CONFIG_GENERIC_CLOCKEVENTS_BROADCAST
    ))]
    if test_active() {
        // SAFETY: The active KUnit context records the simulated callback.
        unsafe { bindings::tick_device_state_test_broadcast_switch_to_oneshot() };
        return;
    }
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    // SAFETY: Broadcast state is owned by the frozen Rust implementation.
    unsafe {
        bindings::tick_broadcast_switch_to_oneshot()
    };
}

/// Queries whether the frozen broadcast state is in oneshot mode.
fn broadcast_oneshot_active() -> c_int {
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    // SAFETY: Broadcast state is owned by the frozen Rust implementation.
    unsafe {
        bindings::tick_broadcast_oneshot_active()
    }
    #[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST))]
    {
        0
    }
}

/// Queries whether the frozen broadcast state offers oneshot mode.
fn broadcast_oneshot_available() -> bool {
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    // SAFETY: Broadcast state is owned by the frozen Rust implementation.
    unsafe {
        bindings::tick_broadcast_oneshot_available()
    }
    #[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST))]
    {
        true
    }
}

/// Applies the retained is broadcast device boundary.
///
/// # Safety
///
/// `dev` must identify a live clock-event device.
unsafe fn is_broadcast_device(dev: *mut EventDevice) -> bool {
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    // SAFETY: Broadcast state is owned by the frozen Rust implementation.
    unsafe {
        bindings::tick_is_broadcast_device(dev) != 0
    }
    #[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST))]
    {
        let _ = dev;
        false
    }
}

/// Applies the retained exchange devices boundary.
///
/// # Safety
///
/// Both device arguments must identify live clock-event storage as permitted by the
/// frozen exchange contract, and the caller must hold `clockevents_lock`.
unsafe fn exchange_devices(olddev: *mut EventDevice, newdev: *mut EventDevice) {
    #[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
    if test_active() {
        // SAFETY: The active KUnit context records the simulated callback.
        unsafe { bindings::tick_device_state_test_clockevents_exchange(olddev, newdev) };
        return;
    }
    // SAFETY: The caller serializes the live clock-event lists and devices.
    unsafe { bindings::clockevents_exchange_device(olddev, newdev) };
}

/// Applies the retained take tick offline boundary.
///
/// # Safety
///
/// `cpu` must identify the outgoing CPU in the serialized CPU-teardown sequence.
unsafe fn take_tick_offline(cpu: c_uint) {
    #[cfg(all(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST, CONFIG_HOTPLUG_CPU))]
    if test_active() {
        // SAFETY: The active KUnit context records the simulated callback.
        unsafe { bindings::tick_device_state_test_tick_offline_cpu(cpu) };
        return;
    }
    #[cfg(CONFIG_HOTPLUG_CPU)]
    // SAFETY: The caller serializes CPU teardown.
    unsafe {
        bindings::tick_offline_cpu(cpu)
    };
}

/// Reads the retained tick timekeeping-owner value.
fn read_do_timer_cpu() -> c_int {
    // SAFETY: The helper preserves the shared READ_ONCE contract.
    unsafe { bindings::rust_helper_tick_device_state_do_timer_cpu() }
}

/// Applies the retained write do timer cpu boundary.
///
/// # Safety
///
/// The caller must own the serialized timekeeping-owner handoff.
unsafe fn write_do_timer_cpu(cpu: c_int) {
    // SAFETY: The helper preserves the shared WRITE_ONCE contract.
    unsafe { bindings::rust_helper_tick_device_state_set_do_timer_cpu(cpu) }
}

/// Applies the retained tick periodic boundary.
///
/// # Safety
///
/// The caller must supply the current CPU in the appropriate tick accounting context
/// and hold the callback preconditions.
unsafe fn tick_periodic(cpu: c_uint) {
    if read_do_timer_cpu() == cpu as c_int {
        // SAFETY: This acquires the retained jiffies raw lock.
        unsafe { bindings::rust_helper_tick_device_state_lock_jiffies() };
        // SAFETY: This opens the retained jiffies seqcount section.
        unsafe { bindings::rust_helper_tick_device_state_jiffies_seq_write_begin() };
        record(ENTRY_HANDLE_PERIODIC, STAGE_PROGRESS);

        // SAFETY: The helper reads the tick deadline under the shared lock.
        let next = unsafe { bindings::rust_helper_tick_device_state_next_period() };
        // SAFETY: The helper applies the retained TICK_NSEC addition.
        let next = unsafe { bindings::rust_helper_tick_device_state_advance_next_period(next) };
        // SAFETY: The sequence lock serializes publication of the tick deadline.
        unsafe { bindings::rust_helper_tick_device_state_set_next_period(next) };
        // SAFETY: The callback preserves do_timer(1).
        unsafe { bindings::rust_helper_tick_device_state_do_timer_once() };

        // SAFETY: This closes the retained jiffies seqcount section.
        unsafe { bindings::rust_helper_tick_device_state_jiffies_seq_end() };
        // SAFETY: This releases the acquired raw lock.
        unsafe { bindings::rust_helper_tick_device_state_unlock_jiffies() };
        // SAFETY: The callback performs the retained wall-time update.
        unsafe { bindings::rust_helper_tick_device_state_update_wall_time() };
    }

    // SAFETY: The helper computes the retained irq-register user-mode input.
    let user = unsafe { bindings::rust_helper_tick_device_state_user_mode() };
    // SAFETY: The callback consumes the retained process-tick input.
    unsafe { bindings::rust_helper_tick_device_state_update_process_times(user) };
    // SAFETY: The callback performs the retained CPU profiling update.
    unsafe { bindings::rust_helper_tick_device_state_profile_tick() };
}

/// Applies the retained setup device boundary.
///
/// # Safety
///
/// `td` and `newdev` must identify live tick and clock-event storage, `cpu_mask` must
/// be live, and the caller must serialize clock-event publication.
unsafe fn setup_device(
    td: *mut TickDevice,
    newdev: *mut EventDevice,
    cpu: c_uint,
    cpu_mask: *const bindings::cpumask,
) {
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let olddev = unsafe { current_event_device(td) };
    let mut saved_handler: Handler = None;
    let mut saved_next = 0;

    if olddev.is_null() {
        if read_do_timer_cpu() == TICK_DO_TIMER_BOOT {
            // SAFETY: The caller owns the serialized timekeeping-owner handoff.
            unsafe { write_do_timer_cpu(cpu as c_int) };
            // SAFETY: This initializes the serialized periodic baseline.
            let now = unsafe { bindings::rust_helper_tick_device_state_now() };
            // SAFETY: The helper publishes the baseline through the tick state.
            unsafe { bindings::rust_helper_tick_device_state_set_next_period(now) };
            #[cfg(CONFIG_NO_HZ_FULL)]
            // SAFETY: The bounded CPU and live candidate device satisfy the helper contract.
            if unsafe { bindings::rust_helper_tick_device_state_nohz_full_cpu(cpu as c_int) } {
                // SAFETY: The boot CPU owns a valid CPU identifier.
                unsafe {
                    bindings::rust_helper_tick_device_state_set_do_timer_boot_cpu(cpu as c_int)
                };
            }
        } else {
            #[cfg(CONFIG_NO_HZ_FULL)]
            {
                // SAFETY: The helper preserves READ_ONCE for the boot-CPU owner.
                let boot_cpu =
// SAFETY: The bounded CPU and live candidate device satisfy the helper contract.
                    unsafe { bindings::rust_helper_tick_device_state_do_timer_boot_cpu() };
                if boot_cpu != -1
// SAFETY: The bounded CPU and live candidate device satisfy the helper contract.
                    && !unsafe {
                        bindings::rust_helper_tick_device_state_nohz_full_cpu(cpu as c_int)
                    }
                {
                    // SAFETY: The transition clears the retained boot-CPU owner.
                    unsafe { bindings::rust_helper_tick_device_state_set_do_timer_boot_cpu(-1) };
                    // SAFETY: Serialize publication exactly as the C sequence.
                    unsafe { write_do_timer_cpu(cpu as c_int) };
                }
            }
        }
        // SAFETY: The caller supplies live tick-device state.
        unsafe { bindings::rust_helper_tick_device_state_mode_set(td, TICKDEV_MODE_PERIODIC) };
    } else {
        // SAFETY: The entry contract keeps this clock-event device live.
        saved_handler = unsafe { handler(olddev) };
        // SAFETY: The entry contract keeps this clock-event device live.
        saved_next = unsafe { next_event(olddev) };
        // SAFETY: This detaches the old callback before publication.
        unsafe { set_handler_noop(olddev) };
    }

    // SAFETY: Publication is serialized by clockevents_lock.
    unsafe { bindings::rust_helper_tick_device_state_event_set(td, newdev) };
    record(ENTRY_SETUP_PERIODIC, STAGE_PROGRESS);

    // SAFETY: Both masks belong to live device/CPU state.
    if !unsafe { cpumasks_equal(device_cpumask(newdev), cpu_mask) } {
        // SAFETY: The helper invokes the retained IRQ affinity primitive.
        unsafe { bindings::rust_helper_tick_device_state_irq_set_affinity(newdev, cpu_mask) };
    }

    // SAFETY: The enclosing entry contract keeps the referenced state live and serialized.
    if unsafe { uses_broadcast(newdev, cpu as c_int) } != 0 {
        return;
    }

    // SAFETY: The mode belongs to the live selected tick device.
    if unsafe { bindings::rust_helper_tick_device_state_mode(td) } == TICKDEV_MODE_PERIODIC {
        // SAFETY: The same live tick/device contract and caller serialization still apply.
        unsafe { tick_setup_periodic(newdev, 0) };
    } else {
        // SAFETY: The same live tick/device contract and caller serialization still apply.
        unsafe { tick_setup_oneshot(newdev, saved_handler, saved_next) };
    }
}

/// Applies the retained check percpu boundary.
///
/// # Safety
///
/// Both optional device pointers must identify live detached devices and `cpu` must
/// identify a possible CPU.
unsafe fn check_percpu(curdev: *mut EventDevice, newdev: *mut EventDevice, cpu: c_uint) -> bool {
    // SAFETY: The current CPU identifier is bounded and its mask is live.
    let single = unsafe { cpumask_single(cpu) };
    // SAFETY: Both clock-event objects and their CPU masks remain live.
    if !unsafe { bindings::rust_helper_clockevent_state_device_cpumask_test_cpu(newdev, cpu) } {
        return false;
    }
    // SAFETY: Both clock-event objects and their CPU masks remain live.
    if unsafe { cpumasks_equal(device_cpumask(newdev), single) } {
        return true;
    }
    // SAFETY: The live device and retained IRQ-affinity boundary are valid.
    if unsafe { bindings::rust_helper_tick_device_state_irq(newdev) } >= 0
// SAFETY: The live device and retained IRQ-affinity boundary are valid.
        && !unsafe { bindings::rust_helper_tick_device_state_irq_can_set_affinity(newdev) }
    {
        return false;
    }
    // SAFETY: Both clock-event objects and their CPU masks remain live.
    if !curdev.is_null() && unsafe { cpumasks_equal(device_cpumask(curdev), single) } {
        return false;
    }
    true
}

/// Applies the retained check preferred boundary.
///
/// # Safety
///
/// Both optional device pointers must identify live detached devices.
unsafe fn check_preferred(curdev: *mut EventDevice, newdev: *mut EventDevice) -> bool {
    // SAFETY: The entry contract keeps this clock-event device live.
    let new_features = unsafe { features(newdev) };
    if new_features & FEAT_ONESHOT == 0 {
        // SAFETY: The entry contract keeps this clock-event device live.
        if !curdev.is_null() && unsafe { features(curdev) } & FEAT_ONESHOT != 0 {
            return false;
        }
        // SAFETY: The caller supplies the live current-CPU tick-device state.
        if unsafe { tick_oneshot_mode_active() } != 0 {
            return false;
        }
    }

    curdev.is_null()
// SAFETY: Both clock-event objects and their CPU masks remain live.
        || unsafe { rating(newdev) > rating(curdev) }
// SAFETY: Both clock-event objects and their CPU masks remain live.
        || !unsafe { cpumasks_equal(device_cpumask(curdev), device_cpumask(newdev)) }
}

/// Queries whether a live device is oneshot-capable on the current CPU.
///
/// # Safety
///
/// The current per-CPU tick-device state must remain live for this call.
#[export]
pub(crate) unsafe extern "C" fn tick_is_oneshot_available() -> c_int {
    record(ENTRY_IS_ONESHOT_AVAILABLE, STAGE_ENTRY);
    // SAFETY: The entry contract keeps the current per-CPU tick device live.
    let td = unsafe { current_tick_device() };
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let dev = unsafe { current_event_device(td) };
    // SAFETY: The entry contract keeps this clock-event device live.
    if dev.is_null() || unsafe { features(dev) } & FEAT_ONESHOT == 0 {
        record(ENTRY_IS_ONESHOT_AVAILABLE, STAGE_COMPLETE);
        return 0;
    }
    // SAFETY: The entry contract keeps this clock-event device live.
    if unsafe { features(dev) } & FEAT_C3STOP == 0 {
        record(ENTRY_IS_ONESHOT_AVAILABLE, STAGE_COMPLETE);
        return 1;
    }
    let ret = c_int::from(broadcast_oneshot_available());
    record(ENTRY_IS_ONESHOT_AVAILABLE, STAGE_COMPLETE);
    ret
}

/// Returns the live per-CPU tick-device allocation for a valid CPU.
///
/// # Safety
///
/// `cpu` must be a bounded CPU identifier.
#[export]
pub(crate) unsafe extern "C" fn tick_get_device(cpu: c_int) -> *mut TickDevice {
    record(ENTRY_GET_DEVICE, STAGE_ENTRY);
    // SAFETY: The caller supplies a bounded CPU identifier.
    let td = unsafe { bindings::rust_helper_tick_device_state_for_cpu(cpu) };
    record(ENTRY_GET_DEVICE, STAGE_COMPLETE);
    td
}

/// Handles one periodic tick event and programs a continuation if required.
///
/// # Safety
///
/// `dev` must be the live current-CPU clock-event device.
#[export]
pub(crate) unsafe extern "C" fn tick_handle_periodic(dev: *mut EventDevice) {
    record(ENTRY_HANDLE_PERIODIC, STAGE_ENTRY);
    let cpu = current_cpu();
    // SAFETY: The entry contract keeps this clock-event device live.
    let mut next = unsafe { next_event(dev) };
    // SAFETY: The callback publishes the forced bit clear before accounting.
    unsafe { clear_forced(dev) };
    // SAFETY: The callback context and serialized tick lock permit this accounting update.
    unsafe { tick_periodic(cpu) };
    record(ENTRY_HANDLE_PERIODIC, STAGE_PROGRESS);

    // SAFETY: The handler pointer belongs to the supplied live device.
    if !unsafe { handler_is_periodic(dev) } {
        record(ENTRY_HANDLE_PERIODIC, STAGE_COMPLETE);
        return;
    }
    // SAFETY: The entry contract keeps this clock-event device live.
    if unsafe { device_state(dev) } != STATE_ONESHOT {
        record(ENTRY_HANDLE_PERIODIC, STAGE_COMPLETE);
        return;
    }

    loop {
        next = advance_expiry(next);
        // SAFETY: The callback owns event programming for this live device.
        if unsafe { bindings::clockevents_program_event(dev, next, false) } == 0 {
            record(ENTRY_HANDLE_PERIODIC, STAGE_COMPLETE);
            return;
        }
        // SAFETY: The helper preserves the retained hrtimer time validity query.
        if unsafe { bindings::rust_helper_tick_device_state_timekeeping_valid_for_hres() } {
            // SAFETY: The callback context and serialized tick lock permit this accounting update.
            unsafe { tick_periodic(cpu) };
        }
    }
}

/// Configures a live clock-event device for the periodic tick.
///
/// # Safety
///
/// `dev` must remain live and `broadcast` must be the original configuration.
#[export]
pub(crate) unsafe extern "C" fn tick_setup_periodic(dev: *mut EventDevice, broadcast: c_int) {
    record(ENTRY_SETUP_PERIODIC, STAGE_ENTRY);
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    // SAFETY: The frozen broadcast module owns handler selection.
    unsafe {
        bindings::tick_set_periodic_handler(dev, broadcast)
    };
    #[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST))]
    {
        let _ = broadcast;
        // SAFETY: The retained layout helper publishes the same direct Rust
        // handler used by the original no-broadcast inline path.
        let handler: Handler = Some(tick_handle_periodic);
        // SAFETY: The entry contract keeps this clock-event device live.
        unsafe { set_handler(dev, handler) };
    }
    // SAFETY: The entry contract keeps this clock-event device live.
    if unsafe { features(dev) } & FEAT_DUMMY != 0 {
        record(ENTRY_SETUP_PERIODIC, STAGE_COMPLETE);
        return;
    }
    record(ENTRY_SETUP_PERIODIC, STAGE_PROGRESS);

    // SAFETY: The entry contract keeps this clock-event device live.
    if unsafe { features(dev) } & FEAT_PERIODIC != 0 && broadcast_oneshot_active() == 0 {
        // SAFETY: The frozen clock-event state validates the transition.
        unsafe {
            bindings::clockevents_switch_state(
                dev,
                bindings::clock_event_state_CLOCK_EVT_STATE_PERIODIC,
            )
        };
        record(ENTRY_SETUP_PERIODIC, STAGE_COMPLETE);
        return;
    }

    let mut next;
    loop {
        // SAFETY: This opens the retained seqcount read section.
        let seq = unsafe { bindings::rust_helper_tick_device_state_jiffies_seq_begin() };
        // SAFETY: The snapshot is protected by the shared jiffies seqcount.
        next = unsafe { bindings::rust_helper_tick_device_state_next_period() };
        // SAFETY: This retries the snapshot if a tick update raced it.
        if !unsafe { bindings::rust_helper_tick_device_state_jiffies_seq_retry(seq) } {
            break;
        }
    }

    // SAFETY: The frozen clock-event state selects and validates oneshot mode.
    unsafe {
        bindings::clockevents_switch_state(dev, bindings::clock_event_state_CLOCK_EVT_STATE_ONESHOT)
    };
    loop {
        // SAFETY: The callback owns event programming for this live device.
        if unsafe { bindings::clockevents_program_event(dev, next, false) } == 0 {
            record(ENTRY_SETUP_PERIODIC, STAGE_COMPLETE);
            return;
        }
        next = advance_expiry(next);
    }
}

/// Installs a replacement tick device and announces the transition.
///
/// # Safety
///
/// `newdev` must be a live detached device and the caller holds
/// `clockevents_lock`.
#[export]
pub(crate) unsafe extern "C" fn tick_install_replacement(newdev: *mut EventDevice) {
    record(ENTRY_INSTALL_REPLACEMENT, STAGE_ENTRY);
    // SAFETY: The entry contract keeps the current per-CPU tick device live.
    let td = unsafe { current_tick_device() };
    let cpu = current_cpu();
    if take_failure(ENTRY_INSTALL_REPLACEMENT, FAILURE_EXCHANGE) {
        record(ENTRY_INSTALL_REPLACEMENT, STAGE_ROLLBACK);
        return;
    }
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let olddev = unsafe { current_event_device(td) };
    // SAFETY: The current CPU identifier is bounded and its mask is live.
    unsafe { exchange_devices(olddev, newdev) };
    record(ENTRY_INSTALL_REPLACEMENT, STAGE_PROGRESS);
    // SAFETY: The caller owns serialized tick and clock-event state.
    unsafe { setup_device(td, newdev, cpu, cpumask_single(cpu)) };
    // SAFETY: The entry contract keeps this clock-event device live.
    if unsafe { features(newdev) } & FEAT_ONESHOT != 0 {
        // SAFETY: The retained callback announces the mode capability.
        unsafe { bindings::rust_helper_tick_device_state_tick_oneshot_notify() };
    }
    record(ENTRY_INSTALL_REPLACEMENT, STAGE_COMPLETE);
}

/// Tests whether a candidate device better fits the current CPU.
///
/// # Safety
///
/// The two optional device pointers must identify live detached devices.
#[export]
pub(crate) unsafe extern "C" fn tick_check_replacement(
    curdev: *mut EventDevice,
    newdev: *mut EventDevice,
) -> bool {
    record(ENTRY_CHECK_REPLACEMENT, STAGE_ENTRY);
    let cpu = current_cpu();
    // SAFETY: Both optional devices are live and detached under the caller contract.
    if !unsafe { check_percpu(curdev, newdev, cpu) } {
        record(ENTRY_CHECK_REPLACEMENT, STAGE_COMPLETE);
        return false;
    }
    // SAFETY: Both optional devices are live and detached under the caller contract.
    let ret = unsafe { check_preferred(curdev, newdev) };
    record(ENTRY_CHECK_REPLACEMENT, STAGE_COMPLETE);
    ret
}

/// Accepts, exchanges, or offers a newly registered clock-event device.
///
/// # Safety
///
/// `newdev` must be a live detached device and the caller must hold
/// `clockevents_lock` with interrupts disabled.
#[export]
pub(crate) unsafe extern "C" fn tick_check_new_device(newdev: *mut EventDevice) {
    record(ENTRY_CHECK_NEW_DEVICE, STAGE_ENTRY);
    let cpu = current_cpu();
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let td = unsafe { bindings::rust_helper_tick_device_state_for_cpu(cpu as c_int) };
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let mut curdev = unsafe { current_event_device(td) };

    // SAFETY: The bounded CPU and live candidate device satisfy the helper contract.
    if unsafe { tick_check_replacement(curdev, newdev) } {
        record(ENTRY_CHECK_NEW_DEVICE, STAGE_PROGRESS);
        if take_failure(ENTRY_CHECK_NEW_DEVICE, FAILURE_MODULE_GET)
// SAFETY: The bounded CPU and live candidate device satisfy the helper contract.
            || !unsafe { bindings::rust_helper_tick_device_state_module_get(newdev) }
        {
            record(ENTRY_CHECK_NEW_DEVICE, STAGE_ROLLBACK);
            return;
        }
        if take_failure(ENTRY_CHECK_NEW_DEVICE, FAILURE_EXCHANGE) {
            // SAFETY: Roll back the module reference acquired immediately above.
            #[cfg(CONFIG_TICK_DEVICE_STATE_KUNIT_TEST)]
            // SAFETY: The KUnit rollback releases the module reference acquired above.
            unsafe {
                bindings::tick_device_state_test_module_put(newdev)
            };
            record(ENTRY_CHECK_NEW_DEVICE, STAGE_ROLLBACK);
            return;
        }

        // SAFETY: Broadcast ownership is queried by the frozen Rust module.
        if unsafe { is_broadcast_device(curdev) } {
            // SAFETY: The current broadcast placeholder is not returned to
            // clockevents after shutdown.
            // SAFETY: Live device storage and `clockevents_lock` satisfy the exchange contract.
            unsafe { bindings::clockevents_shutdown(curdev) };
            curdev = core::ptr::null_mut();
        }
        // SAFETY: The current CPU identifier is bounded and its mask is live.
        unsafe { exchange_devices(curdev, newdev) };
        // SAFETY: The caller serializes tick and clock-event state.
        unsafe { setup_device(td, newdev, cpu, cpumask_single(cpu)) };
        // SAFETY: The entry contract keeps this clock-event device live.
        if unsafe { features(newdev) } & FEAT_ONESHOT != 0 {
            // SAFETY: The retained callback announces the mode capability.
            unsafe { bindings::rust_helper_tick_device_state_tick_oneshot_notify() };
        }
        record(ENTRY_CHECK_NEW_DEVICE, STAGE_COMPLETE);
        return;
    }

    record(ENTRY_CHECK_NEW_DEVICE, STAGE_PROGRESS);
    // SAFETY: The live device, bounded CPU, and serialized tick context are valid.
    unsafe { install_broadcast(newdev, cpu as c_int) };
    record(ENTRY_CHECK_NEW_DEVICE, STAGE_COMPLETE);
}

/// Enters or exits broadcast oneshot mode for the current CPU.
///
/// # Safety
///
/// The current tick-device state must remain live and the caller's state must
/// match `state`.
#[export]
pub(crate) unsafe extern "C" fn tick_broadcast_oneshot_control(state: c_uint) -> c_int {
    record(ENTRY_BROADCAST_ONESHOT_CONTROL, STAGE_ENTRY);
    // SAFETY: The entry contract keeps the current per-CPU tick device live.
    let td = unsafe { current_tick_device() };
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let dev = unsafe { current_event_device(td) };
    // SAFETY: The entry contract keeps this clock-event device live.
    if unsafe { features(dev) } & FEAT_C3STOP == 0 {
        record(ENTRY_BROADCAST_ONESHOT_CONTROL, STAGE_COMPLETE);
        return 0;
    }
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    // SAFETY: The current CPU state and broadcast contract are live for this transition.
    let ret = unsafe { bindings::__tick_broadcast_oneshot_control(state) };
    #[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST))]
    let ret = {
        let _ = state;
        EBUSY
    };
    record(ENTRY_BROADCAST_ONESHOT_CONTROL, STAGE_COMPLETE);
    ret
}

/// Hands over timekeeping and stops local tick state on a dying CPU.
///
/// # Safety
///
/// This runs inside the serialized CPU teardown stop machine.
#[cfg(CONFIG_HOTPLUG_CPU)]
#[export]
pub(crate) unsafe extern "C" fn tick_cpu_dying(dying_cpu: c_uint) -> c_int {
    record(ENTRY_CPU_DYING, STAGE_ENTRY);
    if read_do_timer_cpu() == dying_cpu as c_int {
        // SAFETY: The helper selects the first live online CPU.
        let successor = unsafe { bindings::rust_helper_tick_device_state_first_online_cpu() };
        // SAFETY: The caller owns the serialized timekeeping-owner handoff.
        unsafe { write_do_timer_cpu(successor) };
    }
    record(ENTRY_CPU_DYING, STAGE_PROGRESS);
    // SAFETY: The retained callback stops this CPU's sched timer.
    unsafe { bindings::rust_helper_tick_device_state_tick_sched_timer_dying(dying_cpu) };
    // SAFETY: The enclosing entry contract keeps the referenced state live and serialized.
    unsafe { take_tick_offline(dying_cpu) };
    record(ENTRY_CPU_DYING, STAGE_COMPLETE);
    0
}

/// Shuts down the local tick device on an outgoing CPU.
///
/// # Safety
///
/// The caller must hold `clockevents_lock` with interrupts disabled on the
/// outgoing CPU.
#[cfg(CONFIG_HOTPLUG_CPU)]
#[export]
pub(crate) unsafe extern "C" fn tick_shutdown() {
    record(ENTRY_SHUTDOWN, STAGE_ENTRY);
    // SAFETY: The entry contract keeps the current per-CPU tick device live.
    let td = unsafe { current_tick_device() };
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let dev = unsafe { current_event_device(td) };
    // SAFETY: The caller supplies the live local tick device.
    unsafe { bindings::rust_helper_tick_device_state_mode_set(td, TICKDEV_MODE_PERIODIC) };
    if !dev.is_null() {
        // SAFETY: Clock-event publication and mutation are serialized by the caller.
        unsafe { exchange_devices(dev, core::ptr::null_mut()) };
        record(ENTRY_SHUTDOWN, STAGE_PROGRESS);
        // SAFETY: Publication follows the completed exchange.
        unsafe { set_handler_noop(dev) };
        // SAFETY: The enclosing entry contract keeps the referenced state live and serialized.
        unsafe { bindings::rust_helper_tick_device_state_event_set(td, core::ptr::null_mut()) };
    }
    record(ENTRY_SHUTDOWN, STAGE_COMPLETE);
}

/// Shuts down the current CPU's tick device.
///
/// # Safety
///
/// The current tick device must remain live and interrupts disabled as
/// required by the caller.
#[export]
pub(crate) unsafe extern "C" fn tick_suspend_local() {
    record(ENTRY_SUSPEND_LOCAL, STAGE_ENTRY);
    // SAFETY: The entry contract keeps the current per-CPU tick device live.
    let td = unsafe { current_tick_device() };
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let dev = unsafe { current_event_device(td) };
    // SAFETY: The frozen clock-event state owns shutdown.
    unsafe { bindings::clockevents_shutdown(dev) };
    record(ENTRY_SUSPEND_LOCAL, STAGE_COMPLETE);
}

/// Resumes local tick-device state and wakes hrtimers.
///
/// # Safety
///
/// The current tick device must remain live and the CPU is resuming from the
/// original retained suspend boundary.
#[export]
pub(crate) unsafe extern "C" fn tick_resume_local() {
    record(ENTRY_RESUME_LOCAL, STAGE_ENTRY);
    // SAFETY: The entry contract keeps the current per-CPU tick device live.
    let td = unsafe { current_tick_device() };
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let dev = unsafe { current_event_device(td) };
    // SAFETY: The serialized lifecycle entry owns the initialized broadcast state.
    let broadcast = unsafe { resume_check_broadcast() };
    // SAFETY: The frozen clock-event state owns device resume.
    unsafe { bindings::clockevents_tick_resume(dev) };
    record(ENTRY_RESUME_LOCAL, STAGE_PROGRESS);
    if !broadcast {
        // SAFETY: The same live tick/device contract and caller serialization still apply.
        if unsafe { bindings::rust_helper_tick_device_state_mode(td) } == TICKDEV_MODE_PERIODIC {
            // SAFETY: The same live tick/device contract and caller serialization still apply.
            unsafe { tick_setup_periodic(dev, 0) };
        } else {
            // SAFETY: The enclosing lifecycle entry preserves live tick state and ordering.
            unsafe { tick_resume_oneshot() };
        }
    }
    // SAFETY: The retained bridge wakes hrtimer state after tick resume.
    unsafe { bindings::rust_helper_tick_device_state_hrtimers_resume_local() };
    record(ENTRY_RESUME_LOCAL, STAGE_COMPLETE);
}

/// Suspends local and broadcast tick devices in the original order.
///
/// # Safety
///
/// This runs from the retained syscore suspension sequence.
#[export]
pub(crate) unsafe extern "C" fn tick_suspend() {
    record(ENTRY_SUSPEND, STAGE_ENTRY);
    // SAFETY: The enclosing lifecycle entry preserves live tick state and ordering.
    unsafe { tick_suspend_local() };
    record(ENTRY_SUSPEND, STAGE_PROGRESS);
    // SAFETY: The serialized lifecycle entry owns the initialized broadcast state.
    unsafe { suspend_broadcast() };
    record(ENTRY_SUSPEND, STAGE_COMPLETE);
}

/// Resumes broadcast and local tick devices in the original order.
///
/// # Safety
///
/// This runs from the retained syscore resume sequence.
#[export]
pub(crate) unsafe extern "C" fn tick_resume() {
    record(ENTRY_RESUME, STAGE_ENTRY);
    // SAFETY: The enclosing lifecycle entry preserves live tick state and ordering.
    unsafe { resume_broadcast() };
    record(ENTRY_RESUME, STAGE_PROGRESS);
    // SAFETY: The enclosing lifecycle entry preserves live tick state and ordering.
    unsafe { tick_resume_local() };
    record(ENTRY_RESUME, STAGE_COMPLETE);
}

/// Suspends the local tick or timekeeping state at the last online CPU.
///
/// # Safety
///
/// The caller holds interrupts disabled and balances this call with
/// `tick_unfreeze()`.
#[cfg(CONFIG_SUSPEND)]
#[export]
pub(crate) unsafe extern "C" fn tick_freeze() {
    record(ENTRY_FREEZE, STAGE_ENTRY);
    // SAFETY: This acquires the retained freeze raw lock.
    unsafe { bindings::rust_helper_tick_device_state_lock_freeze() };
    // SAFETY: The getter projects the protected freeze count.
    let depth = unsafe { bindings::rust_helper_tick_device_state_freeze_depth() } + 1;
    // SAFETY: The setter remains under the acquired freeze lock.
    unsafe { bindings::rust_helper_tick_device_state_freeze_depth_set(depth) };
    record(ENTRY_FREEZE, STAGE_PROGRESS);

    // SAFETY: The helper reads the retained online-CPU count.
    if depth == unsafe { bindings::rust_helper_tick_device_state_num_online_cpus() } {
        let cpu = current_cpu();
        // SAFETY: The callback preserves the trace event and CPU value.
        unsafe { bindings::rust_helper_tick_device_state_trace_freeze(cpu, true) };
        // SAFETY: The helper enters the retained lockdep override scope.
        unsafe { bindings::rust_helper_tick_device_state_lockdep_freeze(true) };
        // SAFETY: The fixed enum value is the retained system state.
        unsafe {
            bindings::rust_helper_tick_device_state_set_system_state(
                bindings::system_states_SYSTEM_SUSPEND as c_uint,
            )
        };
        // SAFETY: The callback performs the retained suspend bridge.
        unsafe { bindings::rust_helper_tick_device_state_sched_clock_suspend() };
        // SAFETY: The enclosing suspend/resume lock sequence provides serialized state.
        unsafe { bindings::rust_helper_tick_device_state_timekeeping_suspend() };
        // SAFETY: This exits the retained lockdep override scope.
        unsafe { bindings::rust_helper_tick_device_state_lockdep_freeze(false) };
    } else {
        // SAFETY: The enclosing lifecycle entry preserves live tick state and ordering.
        unsafe { tick_suspend_local() };
    }

    // SAFETY: This releases the acquired freeze raw lock.
    unsafe { bindings::rust_helper_tick_device_state_unlock_freeze() };
    record(ENTRY_FREEZE, STAGE_COMPLETE);
}

/// Resumes the local tick or timekeeping state at the first online CPU.
///
/// # Safety
///
/// The caller holds interrupts disabled and balances this call with
/// `tick_freeze()`.
#[cfg(CONFIG_SUSPEND)]
#[export]
pub(crate) unsafe extern "C" fn tick_unfreeze() {
    record(ENTRY_UNFREEZE, STAGE_ENTRY);
    // SAFETY: This acquires the retained freeze raw lock.
    unsafe { bindings::rust_helper_tick_device_state_lock_freeze() };
    // SAFETY: The getter projects the protected freeze count.
    let depth = unsafe { bindings::rust_helper_tick_device_state_freeze_depth() };
    // SAFETY: The helper reads the retained online-CPU count.
    if depth == unsafe { bindings::rust_helper_tick_device_state_num_online_cpus() } {
        record(ENTRY_UNFREEZE, STAGE_PROGRESS);
        // SAFETY: The helper enters the retained lockdep override scope.
        unsafe { bindings::rust_helper_tick_device_state_lockdep_freeze(true) };
        // SAFETY: The callback performs the retained resume bridge.
        unsafe { bindings::rust_helper_tick_device_state_timekeeping_resume() };
        // SAFETY: The enclosing suspend/resume lock sequence provides serialized state.
        unsafe { bindings::rust_helper_tick_device_state_sched_clock_resume() };
        // SAFETY: This exits the retained lockdep override scope.
        unsafe { bindings::rust_helper_tick_device_state_lockdep_freeze(false) };
        // SAFETY: The fixed enum value is the retained running system state.
        unsafe {
            bindings::rust_helper_tick_device_state_set_system_state(
                bindings::system_states_SYSTEM_RUNNING as c_uint,
            )
        };
        let cpu = current_cpu();
        // SAFETY: The callback preserves the trace event and CPU value.
        unsafe { bindings::rust_helper_tick_device_state_trace_freeze(cpu, false) };
    } else {
        // SAFETY: The callback preserves the retained watchdog touch.
        unsafe { bindings::rust_helper_tick_device_state_touch_softlockup_watchdog() };
        // SAFETY: The enclosing lifecycle entry preserves live tick state and ordering.
        unsafe { tick_resume_local() };
    }

    // SAFETY: The decrement remains protected by the acquired freeze lock.
    unsafe { bindings::rust_helper_tick_device_state_freeze_depth_set(depth - 1) };
    // SAFETY: This releases the acquired freeze raw lock.
    unsafe { bindings::rust_helper_tick_device_state_unlock_freeze() };
    record(ENTRY_UNFREEZE, STAGE_COMPLETE);
}

/// Programs or stops the current CPU's clock-event device.
///
/// # Safety
///
/// The current tick device must remain live.
#[export]
pub(crate) unsafe extern "C" fn tick_program_event(expires: i64, force: c_int) -> c_int {
    record(ENTRY_PROGRAM_EVENT, STAGE_ENTRY);
    // SAFETY: The entry contract keeps the current per-CPU tick device live.
    let td = unsafe { current_tick_device() };
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let dev = unsafe { current_event_device(td) };

    if expires == KTIME_MAX {
        if take_failure(ENTRY_PROGRAM_EVENT, FAILURE_PROGRAM_EVENT) {
            record(ENTRY_PROGRAM_EVENT, STAGE_ROLLBACK);
            return EIO;
        }
        // SAFETY: The frozen clock-event state validates stopped mode.
        unsafe {
            bindings::clockevents_switch_state(
                dev,
                bindings::clock_event_state_CLOCK_EVT_STATE_ONESHOT_STOPPED,
            )
        };
        // SAFETY: The entry contract keeps this clock-event device live.
        unsafe { set_next_event(dev, KTIME_MAX) };
        record(ENTRY_PROGRAM_EVENT, STAGE_COMPLETE);
        return 0;
    }

    // SAFETY: The entry contract keeps this clock-event device live.
    if unsafe { device_state(dev) } == STATE_ONESHOT_STOPPED {
        if take_failure(ENTRY_PROGRAM_EVENT, FAILURE_PROGRAM_EVENT) {
            record(ENTRY_PROGRAM_EVENT, STAGE_ROLLBACK);
            return EIO;
        }
        // SAFETY: The frozen clock-event state reactivates oneshot mode.
        unsafe {
            bindings::clockevents_switch_state(
                dev,
                bindings::clock_event_state_CLOCK_EVT_STATE_ONESHOT,
            )
        };
    }
    if take_failure(ENTRY_PROGRAM_EVENT, FAILURE_PROGRAM_EVENT) {
        record(ENTRY_PROGRAM_EVENT, STAGE_ROLLBACK);
        return EIO;
    }
    record(ENTRY_PROGRAM_EVENT, STAGE_PROGRESS);
    // SAFETY: The frozen Rust clock-event state owns programming policy.
    let ret = unsafe { bindings::clockevents_program_event(dev, expires, force != 0) };
    record(
        ENTRY_PROGRAM_EVENT,
        if ret == 0 {
            STAGE_COMPLETE
        } else {
            STAGE_ROLLBACK
        },
    );
    ret
}

/// Resumes the current CPU's clock-event device in oneshot mode.
///
/// # Safety
///
/// The current tick device must remain live.
#[export]
pub(crate) unsafe extern "C" fn tick_resume_oneshot() {
    record(ENTRY_RESUME_ONESHOT, STAGE_ENTRY);
    // SAFETY: The entry contract keeps the current per-CPU tick device live.
    let td = unsafe { current_tick_device() };
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let dev = unsafe { current_event_device(td) };
    // SAFETY: The frozen clock-event state validates oneshot transition.
    unsafe {
        bindings::clockevents_switch_state(dev, bindings::clock_event_state_CLOCK_EVT_STATE_ONESHOT)
    };
    record(ENTRY_RESUME_ONESHOT, STAGE_PROGRESS);
    // SAFETY: The helper preserves the original current-time sample.
    let now = unsafe { bindings::rust_helper_tick_device_state_now() };
    // SAFETY: The frozen clock-event state owns forced programming.
    unsafe { bindings::clockevents_program_event(dev, now, true) };
    record(ENTRY_RESUME_ONESHOT, STAGE_COMPLETE);
}

/// Configures an explicit device for the oneshot tick callback.
///
/// # Safety
///
/// `newdev` must be a live device and `handler` must preserve the callback ABI.
#[export]
pub(crate) unsafe extern "C" fn tick_setup_oneshot(
    newdev: *mut EventDevice,
    handler: Handler,
    next: i64,
) {
    record(ENTRY_SETUP_ONESHOT, STAGE_ENTRY);
    // SAFETY: The caller supplies a live device and callback pointer.
    unsafe { set_handler(newdev, handler) };
    // SAFETY: The frozen clock-event state validates oneshot transition.
    unsafe {
        bindings::clockevents_switch_state(
            newdev,
            bindings::clock_event_state_CLOCK_EVT_STATE_ONESHOT,
        )
    };
    record(ENTRY_SETUP_ONESHOT, STAGE_PROGRESS);
    // SAFETY: The frozen clock-event state owns forced programming.
    unsafe { bindings::clockevents_program_event(newdev, next, true) };
    record(ENTRY_SETUP_ONESHOT, STAGE_COMPLETE);
}

/// Switches the current CPU's tick device to oneshot mode.
///
/// # Safety
///
/// `handler` must preserve the tick callback ABI and the current tick-device
/// state must remain live.
#[export]
pub(crate) unsafe extern "C" fn tick_switch_to_oneshot(handler: Handler) -> c_int {
    record(ENTRY_SWITCH_TO_ONESHOT, STAGE_ENTRY);
    // SAFETY: The entry contract keeps the current per-CPU tick device live.
    let td = unsafe { current_tick_device() };
    // SAFETY: `td` is a live tick device published to this serialized caller.
    let dev = unsafe { current_event_device(td) };

    if dev.is_null()
// SAFETY: The entry contract keeps this clock-event device live.
        || unsafe { features(dev) } & FEAT_ONESHOT == 0
// SAFETY: The entry contract keeps this clock-event device live.
        || unsafe { features(dev) } & FEAT_DUMMY != 0
    {
        // SAFETY: The retained diagnostic helpers preserve the exact message.
        unsafe { bindings::rust_helper_tick_device_state_report_switch_failure() };
        if dev.is_null() {
            // SAFETY: The entry contract keeps this clock-event device live.
            unsafe { bindings::rust_helper_tick_device_state_report_no_device() };
        // SAFETY: The entry contract keeps this clock-event device live.
        } else if unsafe { features(dev) } & FEAT_DUMMY != 0 {
            // SAFETY: The retained diagnostic inspects the live device or current error state.
            unsafe { bindings::rust_helper_tick_device_state_report_not_functional(dev) };
        } else {
            // SAFETY: The retained diagnostic inspects the live device or current error state.
            unsafe { bindings::rust_helper_tick_device_state_report_no_oneshot(dev) };
        }
        record(ENTRY_SWITCH_TO_ONESHOT, STAGE_ROLLBACK);
        return EINVAL;
    }

    if take_failure(ENTRY_SWITCH_TO_ONESHOT, FAILURE_SWITCH_ONESHOT) {
        record(ENTRY_SWITCH_TO_ONESHOT, STAGE_ROLLBACK);
        return EIO;
    }

    // SAFETY: The state is unpublished until this serialized sequence starts.
    unsafe { bindings::rust_helper_tick_device_state_mode_set(td, TICKDEV_MODE_ONESHOT) };
    // SAFETY: The caller supplies the matching callback ABI.
    unsafe { set_handler(dev, handler) };
    // SAFETY: The frozen clock-event state validates oneshot transition.
    unsafe {
        bindings::clockevents_switch_state(dev, bindings::clock_event_state_CLOCK_EVT_STATE_ONESHOT)
    };
    record(ENTRY_SWITCH_TO_ONESHOT, STAGE_PROGRESS);
    // SAFETY: The serialized one-shot transition owns the initialized broadcast state.
    unsafe { broadcast_switch_to_oneshot() };
    record(ENTRY_SWITCH_TO_ONESHOT, STAGE_COMPLETE);
    0
}

/// Queries the current CPU's tick-device mode with interrupts disabled.
///
/// # Safety
///
/// The current tick-device state must remain live.
#[export]
pub(crate) unsafe extern "C" fn tick_oneshot_mode_active() -> c_int {
    record(ENTRY_ONESHOT_MODE_ACTIVE, STAGE_ENTRY);
    // SAFETY: The helper saves the caller's interrupt state.
    let flags = unsafe { bindings::rust_helper_clockevent_state_local_irq_save() };
    // SAFETY: The entry contract keeps the current per-CPU tick device live.
    let td = unsafe { current_tick_device() };
    // SAFETY: The helper reads the protected mode field.
    let active =
// SAFETY: The enclosing entry contract keeps the referenced state live and serialized.
        unsafe { bindings::rust_helper_tick_device_state_mode(td) } == TICKDEV_MODE_ONESHOT;
    // SAFETY: The helper restores the exact saved interrupt state.
    unsafe { bindings::rust_helper_clockevent_state_local_irq_restore(flags) };
    record(ENTRY_ONESHOT_MODE_ACTIVE, STAGE_COMPLETE);
    c_int::from(active)
}

/// Switches the current CPU's tick device to high-resolution mode.
///
/// # Safety
///
/// The caller must hold interrupts disabled and the live hrtimer interrupt
/// callback must match the current hrtimer implementation.
#[cfg(CONFIG_HIGH_RES_TIMERS)]
#[export]
pub(crate) unsafe extern "C" fn tick_init_highres() -> c_int {
    record(ENTRY_INIT_HIGHRES, STAGE_ENTRY);
    // SAFETY: The hrtimer interrupt function has the required clock-event ABI.
    let ret = unsafe { tick_switch_to_oneshot(Some(bindings::hrtimer_interrupt)) };
    record(
        ENTRY_INIT_HIGHRES,
        if ret == 0 {
            STAGE_COMPLETE
        } else {
            STAGE_ROLLBACK
        },
    );
    ret
}

/// Resets focused tick-device KUnit observations.
#[cfg(all(CONFIG_RUST_TICK_DEVICE_STATE, CONFIG_TICK_DEVICE_STATE_KUNIT_TEST))]
#[export]
pub(crate) extern "C" fn rust_tick_device_state_test_reset() {
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

/// Arms one deterministic focused KUnit failure ticket.
#[cfg(all(CONFIG_RUST_TICK_DEVICE_STATE, CONFIG_TICK_DEVICE_STATE_KUNIT_TEST))]
#[export]
pub(crate) extern "C" fn rust_tick_device_state_test_fail_next(failure: c_uint) {
    NEXT_FAILURE.store(failure, Ordering::Relaxed);
}

/// Returns the number of consumed focused KUnit failure tickets.
#[cfg(all(CONFIG_RUST_TICK_DEVICE_STATE, CONFIG_TICK_DEVICE_STATE_KUNIT_TEST))]
#[export]
pub(crate) extern "C" fn rust_tick_device_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

/// Returns one focused KUnit entry-stage observation count.
#[cfg(all(CONFIG_RUST_TICK_DEVICE_STATE, CONFIG_TICK_DEVICE_STATE_KUNIT_TEST))]
#[export]
pub(crate) extern "C" fn rust_tick_device_state_test_count(entry: c_uint, stage: c_uint) -> c_uint {
    STAGE_COUNTS
        .get(entry as usize * STAGE_COUNT + stage as usize)
        .map(|counter| counter.load(Ordering::Relaxed))
        .unwrap_or(0)
}
