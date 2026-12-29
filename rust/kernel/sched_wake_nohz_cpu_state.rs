// SPDX-License-Identifier: GPL-2.0-or-later

//! Native scheduler NOHZ CPU wake state machine.
//!
//! Rust directly defines `wake_up_nohz_cpu()` and owns offline suppression,
//! full-NOHZ selection, idle-task reschedule publication, and the choice
//! between a reschedule IPI and a no-IPI trace. C helpers retain the CPU,
//! NOHZ, scheduler-layout, atomic, IRQ-work, architecture, and trace
//! boundaries.

use crate::{
    bindings,
    ffi::{c_int, c_uint},
};
use macros::export;

type Task = bindings::task_struct;

const FAILURE_BEFORE_FULL_KICK: c_uint =
    bindings::RUST_SCHED_WAKE_NOHZ_CPU_STATE_FAILURE_BEFORE_FULL_KICK as c_uint;
const FAILURE_BEFORE_IDLE_PUBLISH: c_uint =
    bindings::RUST_SCHED_WAKE_NOHZ_CPU_STATE_FAILURE_BEFORE_IDLE_PUBLISH as c_uint;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Entry = 0,
    OfflineCheck,
    OfflineReturn,
    FullCheck,
    FullLocalCheck,
    FullStoppedCheck,
    FullKickSelected,
    FullKickDelivered,
    FullNoKick,
    FullReturn,
    IdleCurrentCheck,
    IdleCurrentReturn,
    IdleTaskSelected,
    ReschedPublished,
    IpiSendSelected,
    IpiSent,
    TraceEmitSelected,
    TraceEmitted,
    FailureFullKick,
    FailureIdlePublish,
}

#[derive(Clone, Copy)]
#[repr(u32)]
enum Outcome {
    OfflineReturned = 0,
    FullKicked = 1,
    FullNoKick = 2,
    IdleCurrentReturned = 3,
    IdleIpiSent = 4,
    IdleTraceEmitted = 5,
    InjectedFailure = 6,
}

trait Backend {
    fn cpu_is_offline(&self, cpu: c_int) -> bool;
    fn current_cpu(&self) -> c_int;
    fn tick_nohz_full_cpu(&self, cpu: c_int) -> bool;
    fn tick_nohz_tick_stopped(&self) -> bool;
    fn idle_task(&self, cpu: c_int) -> *mut Task;
    fn set_remote(&self, task: *mut Task) -> bool;
    fn full_kick(&self, cpu: c_int);
    fn send_ipi(&self, cpu: c_int);
    fn trace_without_ipi(&self, cpu: c_int);
}

struct KernelBackend;

impl Backend for KernelBackend {
    fn cpu_is_offline(&self, cpu: c_int) -> bool {
        // SAFETY: `cpu` is a possible CPU under the public entry contract.
        unsafe { bindings::rust_helper_sched_wake_nohz_cpu_is_offline(cpu) }
    }

    fn current_cpu(&self) -> c_int {
        // SAFETY: This helper has no pointer or ownership preconditions.
        unsafe { bindings::rust_helper_sched_wake_nohz_cpu_current_cpu() }
    }

    fn tick_nohz_full_cpu(&self, cpu: c_int) -> bool {
        // SAFETY: `cpu` is a possible CPU under the public entry contract.
        unsafe { bindings::rust_helper_sched_wake_nohz_cpu_is_full_nohz(cpu) }
    }

    fn tick_nohz_tick_stopped(&self) -> bool {
        // SAFETY: This helper queries the current CPU's retained tick state.
        unsafe { bindings::rust_helper_sched_wake_nohz_cpu_tick_stopped() }
    }

    fn idle_task(&self, cpu: c_int) -> *mut Task {
        // SAFETY: The decision core calls this only after offline suppression
        // and uses the pointer only through the retained atomic helper.
        unsafe { bindings::rust_helper_sched_wake_nohz_cpu_idle_task(cpu) }
    }

    fn set_remote(&self, task: *mut Task) -> bool {
        // SAFETY: `task` is the online target implementation's persistent
        // idle task and remains live while it is republished.
        unsafe { bindings::rust_helper_sched_wake_nohz_cpu_set_remote(task) }
    }

    fn full_kick(&self, cpu: c_int) {
        // SAFETY: The decision core selected a full-NOHZ possible CPU.
        unsafe { bindings::rust_helper_sched_wake_nohz_cpu_full_kick(cpu) };
    }

    fn send_ipi(&self, cpu: c_int) {
        // SAFETY: The atomic helper reported a non-polling remote idle task.
        unsafe { bindings::rust_helper_sched_wake_nohz_cpu_send_ipi(cpu) };
    }

    fn trace_without_ipi(&self, cpu: c_int) {
        // SAFETY: Observability uses the retained tracepoint ABI.
        unsafe { bindings::rust_helper_sched_wake_nohz_cpu_trace_without_ipi(cpu) };
    }
}

#[cfg(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; 20] = [
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
];

#[cfg(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[cfg(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)]
#[inline(always)]
fn record(stage: Stage) {
    if let Some(counter) = STAGE_COUNTS.get(stage as usize) {
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST))]
#[inline(always)]
fn record(_stage: Stage) {}

#[cfg(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)]
#[inline(always)]
fn take_failure(failure: c_uint) -> bool {
    let armed =
        NEXT_FAILURE.compare_exchange(failure, u32::MAX, Ordering::AcqRel, Ordering::Relaxed);
    if armed.is_ok() {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST))]
#[inline(always)]
fn take_failure(_failure: c_uint) -> bool {
    false
}

/// Executes the complete scheduler NOHZ CPU wake decision in its original
/// query, publication, and action order.
fn wake_nohz_cpu_impl<B: Backend>(cpu: c_int, backend: &B) -> Outcome {
    record(Stage::Entry);
    record(Stage::OfflineCheck);
    if backend.cpu_is_offline(cpu) {
        record(Stage::OfflineReturn);
        return Outcome::OfflineReturned;
    }

    record(Stage::FullCheck);
    if backend.tick_nohz_full_cpu(cpu) {
        let current_cpu = backend.current_cpu();
        record(Stage::FullLocalCheck);
        let kick = if cpu != current_cpu {
            true
        } else {
            record(Stage::FullStoppedCheck);
            backend.tick_nohz_tick_stopped()
        };

        if kick {
            record(Stage::FullKickSelected);
            if take_failure(FAILURE_BEFORE_FULL_KICK) {
                record(Stage::FailureFullKick);
                return Outcome::InjectedFailure;
            }
            backend.full_kick(cpu);
            record(Stage::FullKickDelivered);
        } else {
            record(Stage::FullNoKick);
        }

        record(Stage::FullReturn);
        return if kick {
            Outcome::FullKicked
        } else {
            Outcome::FullNoKick
        };
    }

    let current_cpu = backend.current_cpu();
    record(Stage::IdleCurrentCheck);
    if cpu == current_cpu {
        record(Stage::IdleCurrentReturn);
        return Outcome::IdleCurrentReturned;
    }

    let idle = backend.idle_task(cpu);
    record(Stage::IdleTaskSelected);
    if take_failure(FAILURE_BEFORE_IDLE_PUBLISH) {
        record(Stage::FailureIdlePublish);
        return Outcome::InjectedFailure;
    }

    record(Stage::ReschedPublished);
    if backend.set_remote(idle) {
        record(Stage::IpiSendSelected);
        backend.send_ipi(cpu);
        record(Stage::IpiSent);
        Outcome::IdleIpiSent
    } else {
        record(Stage::TraceEmitSelected);
        backend.trace_without_ipi(cpu);
        record(Stage::TraceEmitted);
        Outcome::IdleTraceEmitted
    }
}

/// Wakes an idle NOHZ CPU or requests a full-NOHZ tick re-evaluation.
///
/// # Safety
///
/// `cpu` must be a possible CPU. As with the original C entry, the caller
/// accepts the documented race between the online check and CPU teardown.
#[export]
unsafe extern "C" fn wake_up_nohz_cpu(cpu: c_int) {
    let _ = wake_nohz_cpu_impl(cpu, &KernelBackend);
}

#[cfg(CONFIG_SCHED_WAKE_NOHZ_CPU_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    const SCENARIO_OFFLINE: c_uint =
        bindings::RUST_SCHED_WAKE_NOHZ_CPU_STATE_TEST_SCENARIO_OFFLINE as c_uint;
    const SCENARIO_FULL_NOHZ: c_uint =
        bindings::RUST_SCHED_WAKE_NOHZ_CPU_STATE_TEST_SCENARIO_FULL_NOHZ as c_uint;
    const SCENARIO_TICK_STOPPED: c_uint =
        bindings::RUST_SCHED_WAKE_NOHZ_CPU_STATE_TEST_SCENARIO_TICK_STOPPED as c_uint;
    const SCENARIO_SET_REMOTE: c_uint =
        bindings::RUST_SCHED_WAKE_NOHZ_CPU_STATE_TEST_SCENARIO_SET_REMOTE as c_uint;

    struct MockBackend {
        current_cpu: c_int,
        scenario: c_uint,
    }

    impl Backend for MockBackend {
        fn cpu_is_offline(&self, _cpu: c_int) -> bool {
            self.scenario & SCENARIO_OFFLINE != 0
        }

        fn current_cpu(&self) -> c_int {
            self.current_cpu
        }

        fn tick_nohz_full_cpu(&self, _cpu: c_int) -> bool {
            self.scenario & SCENARIO_FULL_NOHZ != 0
        }

        fn tick_nohz_tick_stopped(&self) -> bool {
            self.scenario & SCENARIO_TICK_STOPPED != 0
        }

        fn idle_task(&self, _cpu: c_int) -> *mut Task {
            core::ptr::null_mut()
        }

        fn set_remote(&self, _task: *mut Task) -> bool {
            self.scenario & SCENARIO_SET_REMOTE != 0
        }

        fn full_kick(&self, _cpu: c_int) {}

        fn send_ipi(&self, _cpu: c_int) {}

        fn trace_without_ipi(&self, _cpu: c_int) {}
    }

    /// Resets native scheduler NOHZ wake-state test observations.
    #[export]
    pub(crate) extern "C" fn rust_sched_wake_nohz_cpu_test_reset() {
        for counter in &STAGE_COUNTS {
            counter.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    }

    /// Reads one native scheduler NOHZ wake-state stage count.
    #[export]
    pub(crate) extern "C" fn rust_sched_wake_nohz_cpu_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed native scheduler NOHZ injected failures.
    #[export]
    pub(crate) extern "C" fn rust_sched_wake_nohz_cpu_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native scheduler NOHZ wake-state failure point.
    #[export]
    pub(crate) extern "C" fn rust_sched_wake_nohz_cpu_test_fail_next(failure: c_uint) {
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }

    /// Runs the shared native decision engine with explicit test inputs.
    #[export]
    pub(crate) extern "C" fn rust_sched_wake_nohz_cpu_test_run(
        cpu: c_int,
        current_cpu: c_int,
        scenario: c_uint,
    ) -> c_uint {
        let backend = MockBackend {
            current_cpu,
            scenario,
        };
        wake_nohz_cpu_impl(cpu, &backend) as c_uint
    }
}
