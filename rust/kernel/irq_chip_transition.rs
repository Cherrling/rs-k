// SPDX-License-Identifier: GPL-2.0-only

//! Native IRQ chip transition state.
//!
//! Rust directly defines descriptor activation, startup, managed startup,
//! masking, acknowledgment, unmasking, threaded unmasking, disabling,
//! shutdown, and per-CPU enable/disable transitions. C retains the descriptor
//! and irqchip layouts, state storage, chip callback ABI, masks, locks,
//! frozen domain/affinity/resend entry calls, diagnostics, and complete C
//! fallback and C-only implementations.

use crate::bindings;
use crate::ffi::{c_int, c_ulong, c_void};
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use macros::export;

const CALLBACK_STARTUP: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_STARTUP;
const CALLBACK_SHUTDOWN: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_SHUTDOWN;
const CALLBACK_ENABLE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ENABLE;
const CALLBACK_DISABLE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_DISABLE;
const CALLBACK_MASK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK;
const CALLBACK_UNMASK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_UNMASK;
const CALLBACK_MASK_ACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK_ACK;
const CALLBACK_ACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ACK;
const CALLBACK_EOI: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_EOI;

const WARN_MANAGED_FORCE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_WARN_MANAGED_FORCE;
const WARN_MANAGED_ACTIVATE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_WARN_MANAGED_ACTIVATE;
const WARN_UNACTIVATED: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_WARN_UNACTIVATED;
const WARN_ACTIVATE_FAILED: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_WARN_ACTIVATE_FAILED;

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const FAIL_MASK_AFTER_PUBLISH: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_MASK_AFTER_PUBLISH;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const FAIL_MASK_ACK_AFTER_PUBLISH: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_MASK_ACK_AFTER_PUBLISH;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const FAIL_UNMASK_AFTER_CLEAR: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_UNMASK_AFTER_CLEAR;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const FAIL_STARTUP_AFTER_PUBLISH: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_STARTUP_AFTER_PUBLISH;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const FAIL_DISABLE_AFTER_PUBLISH: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_DISABLE_AFTER_PUBLISH;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const FAIL_PERCPU_ENABLE_AFTER_PUBLISH: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_PERCPU_ENABLE_AFTER_PUBLISH;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const FAIL_PERCPU_DISABLE_AFTER_PUBLISH: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_PERCPU_DISABLE_AFTER_PUBLISH;

const STATE_DISABLED: u32 = bindings::IRQD_IRQ_DISABLED;
const STATE_MASKED: u32 = bindings::IRQD_IRQ_MASKED;
const STATE_STARTED: u32 = bindings::IRQD_IRQ_STARTED;
const STATE_ACTIVATED: u32 = bindings::IRQD_ACTIVATED;
const STATE_MANAGED: u32 = bindings::IRQD_AFFINITY_MANAGED;
const STATE_MANAGED_SHUTDOWN: u32 = bindings::IRQD_MANAGED_SHUTDOWN;

const CHIP_PRE_STARTUP: c_ulong = bindings::IRQCHIP_AFFINITY_PRE_STARTUP as c_ulong;
const CHIP_EOI_THREADED: c_ulong = bindings::IRQCHIP_EOI_THREADED as c_ulong;

const S_STARTUP_ENTRY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_ENTRY;
const S_STARTUP_DEPTH_ZERO: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_DEPTH_ZERO;
const S_STARTUP_STARTED: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_STARTED;
const S_STARTUP_MANAGED_NORMAL: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_MANAGED_NORMAL;
const S_STARTUP_MANAGED_ABORT: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_MANAGED_ABORT;
const S_STARTUP_PRE_AFFINITY: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_PRE_AFFINITY;
const S_STARTUP_ENABLE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_ENABLE;
const S_STARTUP_PUBLISH_DISABLED: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_PUBLISH_DISABLED;
const S_STARTUP_PUBLISH_MASKED: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_PUBLISH_MASKED;
const S_STARTUP_POST_AFFINITY: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_POST_AFFINITY;
const S_STARTUP_RESEND: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_RESEND;
const S_STARTUP_COMPLETE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_COMPLETE;
const S_MANAGED_ENTRY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MANAGED_ENTRY;
const S_MANAGED_CLEAR_SHUTDOWN: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MANAGED_CLEAR_SHUTDOWN;
const S_MANAGED_DEPTH: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MANAGED_DEPTH;
const S_MANAGED_RESTART: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MANAGED_RESTART;
const S_MANAGED_COMPLETE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MANAGED_COMPLETE;
const S_ACTIVATE_ENTRY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_ENTRY;
const S_ACTIVATE_MANAGED: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_MANAGED;
const S_ACTIVATE_DOMAIN: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_DOMAIN;
const S_ACTIVATE_FAILED: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_FAILED;
const S_ACTIVATE_COMPLETE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_COMPLETE;
const S_ACTIVATE_STARTUP_ENTRY: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_STARTUP_ENTRY;
const S_ACTIVATE_STARTUP_FAILED: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_STARTUP_FAILED;
const S_ACTIVATE_STARTUP_COMPLETE: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_STARTUP_COMPLETE;
const S_SHUTDOWN_ENTRY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_ENTRY;
const S_SHUTDOWN_RESEND_CLEARED: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_RESEND_CLEARED;
const S_SHUTDOWN_DEPTH: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_DEPTH;
const S_SHUTDOWN_CALLBACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_CALLBACK;
const S_SHUTDOWN_DISABLE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_DISABLE;
const S_SHUTDOWN_PUBLISH_DISABLED: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_PUBLISH_DISABLED;
const S_SHUTDOWN_PUBLISH_MASKED: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_PUBLISH_MASKED;
const S_SHUTDOWN_CLEAR_STARTED: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_CLEAR_STARTED;
const S_SHUTDOWN_COMPLETE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_COMPLETE;
const S_DEACTIVATE_ENTRY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DEACTIVATE_ENTRY;
const S_DEACTIVATE_DOMAIN: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DEACTIVATE_DOMAIN;
const S_DEACTIVATE_COMPLETE: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DEACTIVATE_COMPLETE;
const S_DISABLE_ENTRY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_ENTRY;
const S_DISABLE_ALREADY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_ALREADY;
const S_DISABLE_CALLBACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_CALLBACK;
const S_DISABLE_MASK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_MASK;
const S_DISABLE_PUBLISH_DISABLED: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_PUBLISH_DISABLED;
const S_DISABLE_PUBLISH_MASKED: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_PUBLISH_MASKED;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const S_DISABLE_ROLLBACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_ROLLBACK;
const S_DISABLE_COMPLETE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_COMPLETE;
const S_MASK_ENTRY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ENTRY;
const S_MASK_SKIP: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_SKIP;
const S_MASK_CALLBACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_CALLBACK;
const S_MASK_PUBLISH: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_PUBLISH;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const S_MASK_ROLLBACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ROLLBACK;
const S_MASK_COMPLETE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_COMPLETE;
const S_MASK_ACK_ENTRY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_ENTRY;
const S_MASK_ACK_CALLBACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_CALLBACK;
const S_MASK_ACK_FALLBACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_FALLBACK;
const S_MASK_ACK_ACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_ACK;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const S_MASK_ACK_ROLLBACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_ROLLBACK;
const S_MASK_ACK_COMPLETE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_COMPLETE;
const S_UNMASK_ENTRY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_ENTRY;
const S_UNMASK_SKIP: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_SKIP;
const S_UNMASK_CALLBACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_CALLBACK;
const S_UNMASK_CLEAR: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_CLEAR;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const S_UNMASK_ROLLBACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_ROLLBACK;
const S_UNMASK_COMPLETE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_COMPLETE;
const S_THREADED_ENTRY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_THREADED_ENTRY;
const S_THREADED_EOI: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_THREADED_EOI;
const S_THREADED_UNMASK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_THREADED_UNMASK;
const S_THREADED_COMPLETE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_THREADED_COMPLETE;
const S_PERCPU_ENABLE_ENTRY: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_ENTRY;
const S_PERCPU_ENABLE_CALLBACK: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_CALLBACK;
const S_PERCPU_ENABLE_FALLBACK: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_FALLBACK;
const S_PERCPU_ENABLE_MASK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_MASK;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const S_PERCPU_ENABLE_ROLLBACK: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_ROLLBACK;
const S_PERCPU_ENABLE_COMPLETE: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_COMPLETE;
const S_PERCPU_DISABLE_ENTRY: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_ENTRY;
const S_PERCPU_DISABLE_CALLBACK: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_CALLBACK;
const S_PERCPU_DISABLE_FALLBACK: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_FALLBACK;
const S_PERCPU_DISABLE_MASK: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_MASK;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const S_PERCPU_DISABLE_ROLLBACK: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_ROLLBACK;
const S_PERCPU_DISABLE_COMPLETE: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_COMPLETE;
const S_ENABLE_ENTRY: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ENABLE_ENTRY;
const S_ENABLE_UNMASK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ENABLE_UNMASK;
const S_ENABLE_CALLBACK: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ENABLE_CALLBACK;
const S_ENABLE_CLEAR_MASKED: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ENABLE_CLEAR_MASKED;
const S_ENABLE_COMPLETE: u32 = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ENABLE_COMPLETE;
const S_PRIVATE_STARTUP_ENTRY: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_ENTRY;
const S_PRIVATE_STARTUP_WARN: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_WARN;
const S_PRIVATE_STARTUP_CALLBACK: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_CALLBACK;
const S_PRIVATE_STARTUP_PUBLISH: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_PUBLISH;
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const S_PRIVATE_STARTUP_ROLLBACK: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_ROLLBACK;
const S_PRIVATE_STARTUP_COMPLETE: u32 =
    bindings::RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_COMPLETE;

#[derive(Clone, Copy, PartialEq, Eq)]
enum StartupMode {
    Normal,
    Managed,
    Abort,
}

/// Provides retained descriptor, chip, mask, and frozen-entry primitives.
trait Backend {
    /// Reads the published IRQ-data state word.
    ///
    /// # Safety
    ///
    /// `target` must identify a live descriptor protected by its caller's
    /// existing lock contract.
    unsafe fn state(&self, target: *mut c_void) -> u32;

    /// Publishes IRQ-data state bits.
    ///
    /// # Safety
    ///
    /// `target` must identify a live descriptor and `mask` must contain only
    /// state bits owned by this transition.
    unsafe fn set_state(&self, target: *mut c_void, mask: u32);

    /// Clears IRQ-data state bits.
    ///
    /// # Safety
    ///
    /// `target` must identify a live descriptor and `mask` must contain only
    /// state bits owned by this transition.
    unsafe fn clear_state(&self, target: *mut c_void, mask: u32);

    /// Reads descriptor disable depth.
    ///
    /// # Safety
    ///
    /// `target` must identify a live descriptor.
    unsafe fn depth(&self, target: *mut c_void) -> c_int;

    /// Publishes descriptor disable depth.
    ///
    /// # Safety
    ///
    /// `target` must identify a live descriptor under the caller's lock.
    unsafe fn set_depth(&self, target: *mut c_void, depth: c_int);

    /// Reads chip flags.
    ///
    /// # Safety
    ///
    /// `target` must identify a descriptor with an installed chip.
    unsafe fn chip_flags(&self, target: *mut c_void) -> c_ulong;

    /// Returns whether the selected chip callback is installed.
    ///
    /// # Safety
    ///
    /// `target` must identify a descriptor with an installed chip.
    unsafe fn callback_present(&self, target: *mut c_void, callback: u32) -> bool;

    /// Invokes the callback selected by Rust.
    ///
    /// # Safety
    ///
    /// `target` must identify a descriptor with the selected callback
    /// installed, and the caller must satisfy that callback's context
    /// contract.
    unsafe fn call_callback(&self, target: *mut c_void, callback: u32) -> c_int;

    /// Tests the managed affinity mask against online CPUs.
    ///
    /// # Safety
    ///
    /// `target` must identify a live descriptor and the online CPU mask must
    /// remain stable for this synchronous test.
    unsafe fn affinity_intersects_online(&self, target: *mut c_void) -> bool;

    /// Sets one per-CPU enabled-mask bit.
    ///
    /// # Safety
    ///
    /// `target` must own its per-CPU mask and the caller must serialize its
    /// mutation as in the original entry.
    unsafe fn percpu_set(&self, target: *mut c_void, cpu: u32);

    /// Clears one per-CPU enabled-mask bit.
    ///
    /// # Safety
    ///
    /// `target` must own its per-CPU mask and the caller must serialize its
    /// mutation as in the original entry.
    unsafe fn percpu_clear(&self, target: *mut c_void, cpu: u32);

    /// Tests one per-CPU enabled-mask bit.
    ///
    /// # Safety
    ///
    /// `target` must own a stable per-CPU mask for this read.
    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    unsafe fn percpu_test(&self, target: *mut c_void, cpu: u32) -> bool;

    /// Returns whether lazy disable is forbidden for this descriptor.
    ///
    /// # Safety
    ///
    /// `target` must identify a stable live descriptor.
    unsafe fn disable_unlazy(&self, target: *mut c_void) -> bool;

    /// Calls the frozen domain activation entry.
    ///
    /// # Safety
    ///
    /// `target` must be prepared for domain activation under its existing
    /// descriptor locks.
    unsafe fn domain_activate(&self, target: *mut c_void) -> c_int;

    /// Calls the frozen domain deactivation entry.
    ///
    /// # Safety
    ///
    /// `target` must be prepared for unconditional domain deactivation under
    /// its existing descriptor locks.
    unsafe fn domain_deactivate(&self, target: *mut c_void);

    /// Calls frozen automatic affinity setup.
    ///
    /// # Safety
    ///
    /// `target` must satisfy the frozen affinity entry's descriptor-lock
    /// contract.
    unsafe fn setup_affinity(&self, target: *mut c_void) -> c_int;

    /// Programs the descriptor's selected managed affinity.
    ///
    /// # Safety
    ///
    /// `target` must satisfy the frozen affinity entry's descriptor-lock and
    /// managed-mask contract.
    unsafe fn set_affinity(&self, target: *mut c_void) -> c_int;

    /// Calls the frozen resend check.
    ///
    /// # Safety
    ///
    /// `target` must be activated or started as required by the frozen resend
    /// entry, with its existing lock and interrupt-state contract.
    unsafe fn check_resend(&self, target: *mut c_void) -> c_int;

    /// Calls the frozen resend clear.
    ///
    /// # Safety
    ///
    /// `target` must satisfy the frozen resend entry's lock contract.
    unsafe fn clear_resend(&self, target: *mut c_void);

    /// Emits one retained warning selected by Rust.
    ///
    /// # Safety
    ///
    /// `kind` must identify one warning constant owned by this package.
    unsafe fn warn(&self, kind: u32);

    /// Records one transition stage for tests.
    ///
    /// # Safety
    ///
    /// `stage` must identify one fixed stage owned by this package.
    unsafe fn note(&self, stage: u32) {
        let _ = stage;
    }

    /// Consumes one armed test failure.
    ///
    /// # Safety
    ///
    /// `failure` must identify one fixed failure point owned by this package.
    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    unsafe fn take_failure(&self, failure: u32) -> bool {
        let _ = failure;
        false
    }
}

/// Maps transition primitives to retained IRQ-core C helpers.
struct KernelBackend;

impl Backend for KernelBackend {
    unsafe fn state(&self, target: *mut c_void) -> u32 {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one live descriptor.
        unsafe { bindings::rust_helper_irq_chip_tr_state(desc) }
    }

    unsafe fn set_state(&self, target: *mut c_void, mask: u32) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one live descriptor and reviewed bits.
        unsafe { bindings::rust_helper_irq_chip_tr_set_state(desc, mask) };
    }

    unsafe fn clear_state(&self, target: *mut c_void, mask: u32) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one live descriptor and reviewed bits.
        unsafe { bindings::rust_helper_irq_chip_tr_clear_state(desc, mask) };
    }

    unsafe fn depth(&self, target: *mut c_void) -> c_int {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one live descriptor.
        unsafe { bindings::rust_helper_irq_chip_tr_depth(desc) }
    }

    unsafe fn set_depth(&self, target: *mut c_void, depth: c_int) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller owns the descriptor transition under its lock.
        unsafe { bindings::rust_helper_irq_chip_tr_set_depth(desc, depth) };
    }

    unsafe fn chip_flags(&self, target: *mut c_void) -> c_ulong {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one descriptor with a chip.
        unsafe { bindings::rust_helper_irq_chip_tr_chip_flags(desc) }
    }

    unsafe fn callback_present(&self, target: *mut c_void, callback: u32) -> bool {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one installed chip and a fixed kind.
        unsafe { bindings::rust_helper_irq_chip_tr_callback_present(desc, callback) }
    }

    unsafe fn call_callback(&self, target: *mut c_void, callback: u32) -> c_int {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: Rust already selected an installed callback and retains the
        // original callback context contract.
        unsafe { bindings::rust_helper_irq_chip_tr_call_callback(desc, callback) }
    }

    unsafe fn affinity_intersects_online(&self, target: *mut c_void) -> bool {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The descriptor owns its affinity mask and the online mask is
        // stable for this managed-startup decision.
        let mask = unsafe { bindings::rust_helper_irq_chip_tr_affinity_mask(desc) };

        // SAFETY: The retained helper returned the descriptor-owned mask.
        unsafe { bindings::rust_helper_irq_chip_tr_intersects_online(mask) }
    }

    unsafe fn percpu_set(&self, target: *mut c_void, cpu: u32) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one descriptor owning a per-CPU mask.
        unsafe { bindings::rust_helper_irq_chip_tr_percpu_set(desc, cpu) };
    }

    unsafe fn percpu_clear(&self, target: *mut c_void, cpu: u32) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one descriptor owning a per-CPU mask.
        unsafe { bindings::rust_helper_irq_chip_tr_percpu_clear(desc, cpu) };
    }

    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    unsafe fn percpu_test(&self, target: *mut c_void, cpu: u32) -> bool {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one stable descriptor-owned per-CPU mask.
        unsafe { bindings::rust_helper_irq_chip_tr_percpu_test(desc, cpu) }
    }

    unsafe fn disable_unlazy(&self, target: *mut c_void) -> bool {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one stable live descriptor.
        unsafe { bindings::rust_helper_irq_chip_tr_disable_unlazy(desc) }
    }

    unsafe fn domain_activate(&self, target: *mut c_void) -> c_int {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller retains the descriptor lock contract required by
        // the frozen domain activation entry.
        unsafe { bindings::rust_helper_irq_chip_tr_domain_activate(desc) }
    }

    unsafe fn domain_deactivate(&self, target: *mut c_void) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller retains the descriptor lock contract required by
        // the frozen domain deactivation entry.
        unsafe { bindings::rust_helper_irq_chip_tr_domain_deactivate(desc) };
    }

    unsafe fn setup_affinity(&self, target: *mut c_void) -> c_int {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller retains the descriptor lock required by automatic
        // affinity setup, as in the original transition.
        unsafe { bindings::rust_helper_irq_chip_tr_setup_affinity(desc) }
    }

    unsafe fn set_affinity(&self, target: *mut c_void) -> c_int {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller retains the descriptor lock and managed affinity
        // mask required by the frozen affinity entry.
        unsafe { bindings::rust_helper_irq_chip_tr_set_affinity(desc) }
    }

    unsafe fn check_resend(&self, target: *mut c_void) -> c_int {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller retains the lock and interrupt-state contract
        // required by the frozen resend entry.
        unsafe { bindings::rust_helper_irq_chip_tr_check_resend(desc) }
    }

    unsafe fn clear_resend(&self, target: *mut c_void) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller retains the descriptor lock required by resend
        // state clearing.
        unsafe { bindings::rust_helper_irq_chip_tr_clear_resend(desc) };
    }

    unsafe fn warn(&self, kind: u32) {
        // SAFETY: The caller selected one fixed warning kind.
        unsafe { bindings::rust_helper_irq_chip_tr_warn(kind) };
    }
}

/// Restores the changed descriptor-state bits after an injected failure.
///
/// # Safety
///
/// `target` must still own the serialized transition and `changed` must cover
/// every state bit modified by that transition.
#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
unsafe fn restore_state<B: Backend>(backend: &B, target: *mut c_void, previous: u32, changed: u32) {
    // SAFETY: The transition has not released its descriptor ownership.
    unsafe { backend.clear_state(target, changed) };
    // SAFETY: `previous` is the exact state observed before the transition.
    unsafe { backend.set_state(target, previous) };
}

/// Performs the retained mask transition.
///
/// # Safety
///
/// `target` must identify a live descriptor under the caller's existing lock
/// contract.
unsafe fn mask_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns this mask attempt.
    unsafe { backend.note(S_MASK_ENTRY) };
    // SAFETY: The caller owns the live descriptor under its lock contract.
    let previous = unsafe { backend.state(target) };

    if previous & STATE_MASKED != 0 {
        // SAFETY: An already masked descriptor is already in the final state.
        unsafe { backend.note(S_MASK_SKIP) };
        return;
    }
    // SAFETY: The callback probe reads the installed chip under that contract.
    if !unsafe { backend.callback_present(target, CALLBACK_MASK) } {
        // SAFETY: The original entry changes no state without a mask callback.
        unsafe { backend.note(S_MASK_COMPLETE) };
        return;
    }

    // SAFETY: Rust selected the installed mask callback.
    unsafe { backend.note(S_MASK_CALLBACK) };
    // SAFETY: The caller retains the original chip callback context.
    unsafe { backend.call_callback(target, CALLBACK_MASK) };
    // SAFETY: The callback completed and Rust publishes masked state.
    unsafe { backend.set_state(target, STATE_MASKED) };
    // SAFETY: Masked publication is complete.
    unsafe { backend.note(S_MASK_PUBLISH) };

    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    // SAFETY: The active fixture owns this transition.
    if unsafe { backend.take_failure(FAIL_MASK_AFTER_PUBLISH) } {
        // SAFETY: Only the published mask bit changed in this path.
        unsafe { restore_state(backend, target, previous, STATE_MASKED) };
        // SAFETY: Rollback restored the pre-transition state.
        unsafe { backend.note(S_MASK_ROLLBACK) };
        // SAFETY: The failed transition has completed cleanup.
        unsafe { backend.note(S_MASK_COMPLETE) };
        return;
    }

    // SAFETY: The mask transition is complete.
    unsafe { backend.note(S_MASK_COMPLETE) };
}

/// Performs the retained unmask transition.
///
/// # Safety
///
/// `target` must identify a live descriptor under the caller's existing lock
/// contract.
unsafe fn unmask_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns this unmask attempt.
    unsafe { backend.note(S_UNMASK_ENTRY) };
    // SAFETY: The caller owns the live descriptor under its lock contract.
    let previous = unsafe { backend.state(target) };

    if previous & STATE_MASKED == 0 {
        // SAFETY: An unmasked descriptor is already in the final state.
        unsafe { backend.note(S_UNMASK_SKIP) };
        return;
    }
    // SAFETY: The callback probe reads the installed chip under that contract.
    if !unsafe { backend.callback_present(target, CALLBACK_UNMASK) } {
        // SAFETY: The original entry changes no state without an unmask
        // callback.
        unsafe { backend.note(S_UNMASK_COMPLETE) };
        return;
    }

    // SAFETY: Rust selected the installed unmask callback.
    unsafe { backend.note(S_UNMASK_CALLBACK) };
    // SAFETY: The caller retains the original chip callback context.
    unsafe { backend.call_callback(target, CALLBACK_UNMASK) };
    // SAFETY: The callback completed and Rust clears masked state.
    unsafe { backend.clear_state(target, STATE_MASKED) };
    // SAFETY: The mask bit has been published as clear.
    unsafe { backend.note(S_UNMASK_CLEAR) };

    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    // SAFETY: The active fixture owns this transition.
    if unsafe { backend.take_failure(FAIL_UNMASK_AFTER_CLEAR) } {
        // SAFETY: Only the published mask bit changed in this path.
        unsafe { restore_state(backend, target, previous, STATE_MASKED) };
        // SAFETY: Rollback restored the pre-transition state.
        unsafe { backend.note(S_UNMASK_ROLLBACK) };
        // SAFETY: The failed transition has completed cleanup.
        unsafe { backend.note(S_UNMASK_COMPLETE) };
        return;
    }

    // SAFETY: The unmask transition is complete.
    unsafe { backend.note(S_UNMASK_COMPLETE) };
}

/// Enables a descriptor or re-applies a non-disabled mask transition.
///
/// # Safety
///
/// `target` must identify a live descriptor under its caller's lock.
unsafe fn enable_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns this enable transition.
    unsafe { backend.note(S_ENABLE_ENTRY) };
    // SAFETY: The caller owns the live descriptor under its lock contract.
    let previous = unsafe { backend.state(target) };

    if previous & STATE_DISABLED == 0 {
        // SAFETY: A non-disabled descriptor only requires unmasking.
        unsafe { backend.note(S_ENABLE_UNMASK) };
        // SAFETY: The descriptor remains under the caller's state contract.
        unsafe { unmask_state(backend, target) };
        // SAFETY: The enable transition is complete.
        unsafe { backend.note(S_ENABLE_COMPLETE) };
        return;
    }

    // SAFETY: Rust clears disabled before selecting the enable fallback.
    unsafe { backend.clear_state(target, STATE_DISABLED) };
    // SAFETY: The callback probe reads the installed chip under that contract.
    if unsafe { backend.callback_present(target, CALLBACK_ENABLE) } {
        // SAFETY: Rust selected the installed enable callback.
        unsafe { backend.note(S_ENABLE_CALLBACK) };
        // SAFETY: The caller retains the original chip callback context.
        unsafe { backend.call_callback(target, CALLBACK_ENABLE) };
        // SAFETY: A successful enable callback clears the mask state.
        unsafe { backend.clear_state(target, STATE_MASKED) };
        // SAFETY: The cleared mask state is published.
        unsafe { backend.note(S_ENABLE_CLEAR_MASKED) };
    } else {
        // SAFETY: The original fallback unmask operation is selected.
        unsafe { backend.note(S_ENABLE_UNMASK) };
        // SAFETY: The descriptor remains under the caller's state contract.
        unsafe { unmask_state(backend, target) };
    }

    // SAFETY: The enable transition is complete.
    unsafe { backend.note(S_ENABLE_COMPLETE) };
}

/// Performs the retained mask-and-acknowledge transition.
///
/// # Safety
///
/// `target` must identify a live descriptor under the caller's existing lock
/// contract.
unsafe fn mask_ack_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns this mask-ack attempt.
    unsafe { backend.note(S_MASK_ACK_ENTRY) };
    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    // SAFETY: The active failure fixture owns this transition.
    let previous = unsafe { backend.state(target) };

    // SAFETY: The callback probe reads the installed chip under that contract.
    if unsafe { backend.callback_present(target, CALLBACK_MASK_ACK) } {
        // SAFETY: Rust selected the installed combined callback.
        unsafe { backend.note(S_MASK_ACK_CALLBACK) };
        // SAFETY: The caller retains the original chip callback context.
        unsafe { backend.call_callback(target, CALLBACK_MASK_ACK) };
        // SAFETY: The combined callback completed and publishes masked state.
        unsafe { backend.set_state(target, STATE_MASKED) };

        #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
        // SAFETY: The active fixture owns this transition.
        if unsafe { backend.take_failure(FAIL_MASK_ACK_AFTER_PUBLISH) } {
            // SAFETY: Only the published mask bit changed in this path.
            unsafe { restore_state(backend, target, previous, STATE_MASKED) };
            // SAFETY: Rollback restored the pre-transition state.
            unsafe { backend.note(S_MASK_ACK_ROLLBACK) };
            // SAFETY: The failed transition has completed cleanup.
            unsafe { backend.note(S_MASK_ACK_COMPLETE) };
            return;
        }
    } else {
        // SAFETY: The original fallback is selected only without the combined
        // callback.
        unsafe { backend.note(S_MASK_ACK_FALLBACK) };
        // SAFETY: The descriptor remains under the caller's state contract.
        unsafe { mask_state(backend, target) };
        // SAFETY: The fallback callback probe reads the installed chip.
        if unsafe { backend.callback_present(target, CALLBACK_ACK) } {
            // SAFETY: The original fallback acknowledges only an installed
            // callback.
            unsafe { backend.note(S_MASK_ACK_ACK) };
            // SAFETY: The caller retains the original chip callback context.
            unsafe { backend.call_callback(target, CALLBACK_ACK) };
        }
    }

    // SAFETY: The mask-ack transition is complete.
    unsafe { backend.note(S_MASK_ACK_COMPLETE) };
}

/// Performs the retained disable state machine.
///
/// # Safety
///
/// `target` must identify a live descriptor under its caller's lock.
unsafe fn disable_state<B: Backend>(backend: &B, target: *mut c_void, mask: bool) {
    // SAFETY: The caller owns this disable attempt.
    unsafe { backend.note(S_DISABLE_ENTRY) };
    // SAFETY: The caller owns the live descriptor under its lock contract.
    let previous = unsafe { backend.state(target) };

    if previous & STATE_DISABLED != 0 {
        // SAFETY: An already disabled descriptor only applies a recursive
        // mask when requested.
        unsafe { backend.note(S_DISABLE_ALREADY) };
        if mask {
            // SAFETY: The descriptor remains under the caller's state
            // contract.
            unsafe { mask_state(backend, target) };
        }
        // SAFETY: The idempotent disable transition is complete.
        unsafe { backend.note(S_DISABLE_COMPLETE) };
        return;
    }

    // SAFETY: Rust publishes disabled before choosing a hardware callback.
    unsafe { backend.set_state(target, STATE_DISABLED) };
    // SAFETY: The disabled bit has been published.
    unsafe { backend.note(S_DISABLE_PUBLISH_DISABLED) };

    // SAFETY: The callback probe reads the installed chip under that contract.
    if unsafe { backend.callback_present(target, CALLBACK_DISABLE) } {
        // SAFETY: Rust selected the installed disable callback.
        unsafe { backend.note(S_DISABLE_CALLBACK) };
        // SAFETY: The caller retains the original chip callback context.
        unsafe { backend.call_callback(target, CALLBACK_DISABLE) };
        // SAFETY: A successful disable callback also publishes mask state.
        unsafe { backend.set_state(target, STATE_MASKED) };
        // SAFETY: The masked state is published.
        unsafe { backend.note(S_DISABLE_PUBLISH_MASKED) };
    } else if mask {
        // SAFETY: Lazy disable was forbidden and the original fallback masks.
        unsafe { backend.note(S_DISABLE_MASK) };
        // SAFETY: The descriptor remains under the caller's state contract.
        unsafe { mask_state(backend, target) };
    }

    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    // SAFETY: The active fixture owns this transition.
    if unsafe { backend.take_failure(FAIL_DISABLE_AFTER_PUBLISH) } {
        // SAFETY: This transition can modify only disabled and masked bits.
        unsafe { restore_state(backend, target, previous, STATE_DISABLED | STATE_MASKED) };
        // SAFETY: Rollback restored the pre-transition state.
        unsafe { backend.note(S_DISABLE_ROLLBACK) };
        // SAFETY: The failed transition has completed cleanup.
        unsafe { backend.note(S_DISABLE_COMPLETE) };
        return;
    }

    // SAFETY: The disable transition is complete.
    unsafe { backend.note(S_DISABLE_COMPLETE) };
}

/// Performs the private chip-startup transition.
///
/// # Safety
///
/// `target` must identify an activated or starting live descriptor under its
/// caller's lock contract.
unsafe fn private_startup_state<B: Backend>(backend: &B, target: *mut c_void) -> c_int {
    // SAFETY: The caller owns this startup transition.
    unsafe { backend.note(S_PRIVATE_STARTUP_ENTRY) };
    // SAFETY: The caller owns the live descriptor under its lock contract.
    let previous = unsafe { backend.state(target) };

    if previous & STATE_ACTIVATED == 0 {
        // SAFETY: Rust owns the warning decision and emits the retained
        // warning only for an unactivated descriptor.
        unsafe { backend.note(S_PRIVATE_STARTUP_WARN) };
        // SAFETY: The warning helper emits the retained diagnostic.
        unsafe { backend.warn(WARN_UNACTIVATED) };
    }

    let result;

    // SAFETY: The callback probe reads the installed chip under that contract.
    if unsafe { backend.callback_present(target, CALLBACK_STARTUP) } {
        // SAFETY: Rust selected the installed startup callback.
        unsafe { backend.note(S_PRIVATE_STARTUP_CALLBACK) };
        // SAFETY: The caller retains the original chip callback context.
        result = unsafe { backend.call_callback(target, CALLBACK_STARTUP) };
        // SAFETY: The original order clears disabled after the callback.
        unsafe { backend.clear_state(target, STATE_DISABLED) };
        // SAFETY: The cleared disabled state is published.
        unsafe { backend.note(S_STARTUP_PUBLISH_DISABLED) };
        // SAFETY: The original order clears masked after disabled.
        unsafe { backend.clear_state(target, STATE_MASKED) };
        // SAFETY: The cleared masked state is published.
        unsafe { backend.note(S_STARTUP_PUBLISH_MASKED) };
    } else {
        // SAFETY: Rust selects the original enable fallback.
        unsafe { backend.note(S_STARTUP_ENABLE) };
        // SAFETY: The descriptor remains under the caller's state contract.
        unsafe { enable_state(backend, target) };
        result = 0;
    }

    // SAFETY: Started state is published after callback or enable completion.
    unsafe { backend.set_state(target, STATE_STARTED) };
    // SAFETY: The complete started state is published.
    unsafe { backend.note(S_PRIVATE_STARTUP_PUBLISH) };

    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    // SAFETY: The active fixture owns this transition.
    if unsafe { backend.take_failure(FAIL_STARTUP_AFTER_PUBLISH) } {
        // SAFETY: This path can modify only the three published transition
        // bits.
        unsafe {
            restore_state(
                backend,
                target,
                previous,
                STATE_DISABLED | STATE_MASKED | STATE_STARTED,
            )
        };
        // SAFETY: Rollback restored the pre-transition state.
        unsafe { backend.note(S_PRIVATE_STARTUP_ROLLBACK) };
        // SAFETY: The failed transition has completed cleanup.
        unsafe { backend.note(S_PRIVATE_STARTUP_COMPLETE) };
        return result;
    }

    // SAFETY: The private startup transition is complete.
    unsafe { backend.note(S_PRIVATE_STARTUP_COMPLETE) };
    result
}

/// Selects the managed-startup mode and performs any retained activation.
///
/// # Safety
///
/// `target` must identify a live descriptor under its caller's lock contract.
#[cfg(CONFIG_SMP)]
unsafe fn select_startup_mode<B: Backend>(
    backend: &B,
    target: *mut c_void,
    force: bool,
) -> StartupMode {
    // SAFETY: The caller owns the live descriptor under its lock contract.
    let state = unsafe { backend.state(target) };

    if state & STATE_MANAGED == 0 {
        return StartupMode::Normal;
    }

    // SAFETY: Rust clears the managed-shutdown state before online checks.
    unsafe { backend.clear_state(target, STATE_MANAGED_SHUTDOWN) };
    // SAFETY: Descriptor and online affinity masks are stable for the probe.
    if !unsafe { backend.affinity_intersects_online(target) } {
        if force {
            // SAFETY: Rust owns the warning decision and its retained
            // primitive.
            unsafe { backend.warn(WARN_MANAGED_FORCE) };
        }
        return StartupMode::Abort;
    }

    // SAFETY: The mask contains an online CPU and may activate the managed
    // domain through the frozen entry.
    if unsafe { backend.domain_activate(target) } != 0 {
        // SAFETY: Rust owns the warning decision and its retained primitive.
        unsafe { backend.warn(WARN_MANAGED_ACTIVATE) };
        return StartupMode::Abort;
    }
    StartupMode::Managed
}

/// Performs the retained public startup transition.
///
/// # Safety
///
/// `target` must identify a live descriptor under its caller's lock contract.
unsafe fn startup_state<B: Backend>(
    backend: &B,
    target: *mut c_void,
    resend: bool,
    force: bool,
) -> c_int {
    // SAFETY: The caller owns this startup attempt.
    unsafe { backend.note(S_STARTUP_ENTRY) };
    // SAFETY: The original entry resets disable depth before every branch.
    unsafe { backend.set_depth(target, 0) };
    // SAFETY: Disable depth has been reset.
    unsafe { backend.note(S_STARTUP_DEPTH_ZERO) };

    // SAFETY: The caller owns the live descriptor under its lock contract.
    let state = unsafe { backend.state(target) };
    let mut result = 0;

    if state & STATE_STARTED != 0 {
        // SAFETY: An already started descriptor only re-enables.
        unsafe { backend.note(S_STARTUP_STARTED) };
        // SAFETY: The descriptor remains under the caller's state contract.
        unsafe { enable_state(backend, target) };
    } else {
        #[cfg(CONFIG_SMP)]
        // SAFETY: The descriptor remains live under the caller's lock.
        let mode = unsafe { select_startup_mode(backend, target, force) };
        #[cfg(not(CONFIG_SMP))]
        let mode = StartupMode::Normal;

        match mode {
            StartupMode::Normal => {
                // SAFETY: The caller owns the descriptor's installed chip.
                let flags = unsafe { backend.chip_flags(target) };

                // SAFETY: Rust owns the pre-startup affinity decision.
                unsafe { backend.note(S_STARTUP_MANAGED_NORMAL) };
                if flags & CHIP_PRE_STARTUP != 0 {
                    // SAFETY: The installed chip requests pre-startup affinity.
                    unsafe { backend.note(S_STARTUP_PRE_AFFINITY) };
                    // SAFETY: The caller retains the frozen affinity setup
                    // contract.
                    let affinity_result = unsafe { backend.setup_affinity(target) };
                    let _ = affinity_result;
                }
                // SAFETY: The descriptor remains under the caller's state
                // contract.
                result = unsafe { private_startup_state(backend, target) };
                if flags & CHIP_PRE_STARTUP == 0 {
                    // SAFETY: The original order runs post-startup affinity
                    // only when pre-startup affinity is absent.
                    unsafe { backend.note(S_STARTUP_POST_AFFINITY) };
                    // SAFETY: The caller retains the frozen affinity setup
                    // contract.
                    let affinity_result = unsafe { backend.setup_affinity(target) };
                    let _ = affinity_result;
                }
            }
            StartupMode::Managed => {
                // SAFETY: Rust selected the managed startup branch.
                unsafe { backend.note(S_STARTUP_MANAGED_NORMAL) };
                // SAFETY: The caller retains the managed affinity contract.
                let affinity_result = unsafe { backend.set_affinity(target) };
                let _ = affinity_result;
                // SAFETY: The descriptor remains under the caller's state
                // contract.
                result = unsafe { private_startup_state(backend, target) };
            }
            StartupMode::Abort => {
                // SAFETY: Managed startup cannot proceed without an online
                // CPU or successful activation.
                unsafe { backend.note(S_STARTUP_MANAGED_ABORT) };
                // SAFETY: The original abort path restores disable depth one.
                unsafe { backend.set_depth(target, 1) };
                // SAFETY: The original abort path records managed shutdown.
                unsafe { backend.set_state(target, STATE_MANAGED_SHUTDOWN) };
                return 0;
            }
        }
    }

    if resend {
        // SAFETY: Rust owns the resend decision after successful startup.
        unsafe { backend.note(S_STARTUP_RESEND) };
        // SAFETY: The caller retains the frozen resend check contract.
        let resend_result = unsafe { backend.check_resend(target) };
        let _ = resend_result;
    }

    // SAFETY: The startup transition is complete.
    unsafe { backend.note(S_STARTUP_COMPLETE) };
    result
}

/// Performs the retained managed CPU-hotplug startup transition.
///
/// # Safety
///
/// `target` must identify a live managed descriptor under its caller's lock
/// contract.
unsafe fn startup_managed_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns this managed restart attempt.
    unsafe { backend.note(S_MANAGED_ENTRY) };
    // SAFETY: Rust clears managed shutdown before adjusting depth.
    unsafe { backend.clear_state(target, STATE_MANAGED_SHUTDOWN) };
    // SAFETY: Managed shutdown has been cleared.
    unsafe { backend.note(S_MANAGED_CLEAR_SHUTDOWN) };

    // SAFETY: The caller owns the live managed descriptor.
    let depth = unsafe { backend.depth(target) };
    let next_depth = depth - 1;
    // SAFETY: The original entry always decrements the retained disable
    // depth once.
    unsafe { backend.set_depth(target, next_depth) };
    // SAFETY: Disable depth has been published.
    unsafe { backend.note(S_MANAGED_DEPTH) };

    if next_depth == 0 {
        // SAFETY: Rust owns the depth-zero restart decision.
        unsafe { backend.note(S_MANAGED_RESTART) };
        // SAFETY: The descriptor remains under the caller's state contract.
        let result = unsafe { startup_state(backend, target, true, false) };
        let _ = result;
    }

    // SAFETY: The managed startup transition is complete.
    unsafe { backend.note(S_MANAGED_COMPLETE) };
}

/// Performs the retained domain-activation transition.
///
/// # Safety
///
/// `target` must identify a live descriptor under its caller's lock contract.
unsafe fn activate_state<B: Backend>(backend: &B, target: *mut c_void) -> c_int {
    // SAFETY: The caller owns this activation attempt.
    unsafe { backend.note(S_ACTIVATE_ENTRY) };
    // SAFETY: The caller owns the live descriptor under its lock contract.
    let state = unsafe { backend.state(target) };

    if state & STATE_MANAGED != 0 {
        // SAFETY: Managed activation is deferred to startup.
        unsafe { backend.note(S_ACTIVATE_MANAGED) };
        // SAFETY: The deferred activation completed without domain work.
        unsafe { backend.note(S_ACTIVATE_COMPLETE) };
        return 0;
    }

    // SAFETY: Rust selected the frozen domain activation entry.
    unsafe { backend.note(S_ACTIVATE_DOMAIN) };
    // SAFETY: The caller retains the original descriptor lock contract.
    let result = unsafe { backend.domain_activate(target) };
    if result != 0 {
        // SAFETY: Rust records the unchanged failure result.
        unsafe { backend.note(S_ACTIVATE_FAILED) };
    }
    // SAFETY: The synchronous activation attempt is complete.
    unsafe { backend.note(S_ACTIVATE_COMPLETE) };
    result
}

/// Performs activation followed by forced startup.
///
/// # Safety
///
/// `target` must identify a live descriptor under its caller's lock contract.
unsafe fn activate_and_startup_state<B: Backend>(
    backend: &B,
    target: *mut c_void,
    resend: bool,
) -> c_int {
    // SAFETY: The caller owns this combined transition.
    unsafe { backend.note(S_ACTIVATE_STARTUP_ENTRY) };
    // SAFETY: The descriptor remains under the caller's state contract.
    let result = unsafe { activate_state(backend, target) };

    if result != 0 {
        // SAFETY: Rust owns the warning and startup aborted decision.
        unsafe { backend.note(S_ACTIVATE_STARTUP_FAILED) };
        // SAFETY: The retained warning records activation failure.
        unsafe { backend.warn(WARN_ACTIVATE_FAILED) };
        return 0;
    }

    // SAFETY: Activation succeeded and forced startup is selected.
    let startup_result = unsafe { startup_state(backend, target, resend, true) };
    // SAFETY: The combined transition is complete.
    unsafe { backend.note(S_ACTIVATE_STARTUP_COMPLETE) };
    startup_result
}

/// Performs the retained shutdown transition.
///
/// # Safety
///
/// `target` must identify a live descriptor under its caller's lock contract.
unsafe fn shutdown_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns this shutdown attempt.
    unsafe { backend.note(S_SHUTDOWN_ENTRY) };
    // SAFETY: The caller owns the live descriptor under its lock contract.
    let state = unsafe { backend.state(target) };

    if state & STATE_STARTED == 0 {
        // SAFETY: The idempotent shutdown changes no state or depth.
        unsafe { backend.note(S_SHUTDOWN_COMPLETE) };
        return;
    }

    // SAFETY: Rust clears resend state before increasing depth.
    unsafe { backend.clear_resend(target) };
    // SAFETY: Resend state has been cleared.
    unsafe { backend.note(S_SHUTDOWN_RESEND_CLEARED) };

    // SAFETY: The caller owns the live descriptor's retained depth.
    let depth = unsafe { backend.depth(target) };
    // SAFETY: The original shutdown path increments depth once.
    unsafe { backend.set_depth(target, depth + 1) };
    // SAFETY: The incremented depth has been published.
    unsafe { backend.note(S_SHUTDOWN_DEPTH) };

    // SAFETY: The callback probe reads the installed chip under that contract.
    if unsafe { backend.callback_present(target, CALLBACK_SHUTDOWN) } {
        // SAFETY: Rust selected the installed shutdown callback.
        unsafe { backend.note(S_SHUTDOWN_CALLBACK) };
        // SAFETY: The caller retains the original chip callback context.
        unsafe { backend.call_callback(target, CALLBACK_SHUTDOWN) };
        // SAFETY: The original order publishes disabled after the callback.
        unsafe { backend.set_state(target, STATE_DISABLED) };
        // SAFETY: The disabled state is published.
        unsafe { backend.note(S_SHUTDOWN_PUBLISH_DISABLED) };
        // SAFETY: The original order publishes masked after disabled.
        unsafe { backend.set_state(target, STATE_MASKED) };
        // SAFETY: The masked state is published.
        unsafe { backend.note(S_SHUTDOWN_PUBLISH_MASKED) };
    } else {
        // SAFETY: Rust selects the original recursive disable fallback.
        unsafe { backend.note(S_SHUTDOWN_DISABLE) };
        // SAFETY: The descriptor remains under the caller's state contract.
        unsafe { disable_state(backend, target, true) };
    }

    // SAFETY: Started state is cleared only after callback or disable
    // completion.
    unsafe { backend.clear_state(target, STATE_STARTED) };
    // SAFETY: The clear-started publication is complete.
    unsafe { backend.note(S_SHUTDOWN_CLEAR_STARTED) };
    // SAFETY: The shutdown transition is complete.
    unsafe { backend.note(S_SHUTDOWN_COMPLETE) };
}

/// Performs shutdown followed by unconditional domain deactivation.
///
/// # Safety
///
/// `target` must identify a live descriptor under its caller's lock contract.
unsafe fn shutdown_and_deactivate_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The descriptor remains under the caller's state contract.
    unsafe { shutdown_state(backend, target) };
    // SAFETY: Rust always selects domain deactivation after shutdown.
    unsafe { backend.note(S_DEACTIVATE_ENTRY) };
    // SAFETY: The caller retains the frozen deactivation contract.
    unsafe { backend.note(S_DEACTIVATE_DOMAIN) };
    // SAFETY: The descriptor lock satisfies the frozen deactivation entry.
    unsafe { backend.domain_deactivate(target) };
    // SAFETY: The combined transition is complete.
    unsafe { backend.note(S_DEACTIVATE_COMPLETE) };
}

/// Performs the retained public disable transition.
///
/// # Safety
///
/// `target` must identify a live descriptor under its caller's lock contract.
unsafe fn disable_entry_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns a live descriptor with stable IRQ settings.
    let mask = unsafe { backend.disable_unlazy(target) };

    // SAFETY: The descriptor remains under the caller's state contract.
    unsafe { disable_state(backend, target, mask) };
}

/// Performs the retained per-CPU enable transition.
///
/// # Safety
///
/// `target` must identify a live per-CPU descriptor under its caller's lock
/// contract, and `cpu` must identify one valid CPU.
unsafe fn percpu_enable_state<B: Backend>(backend: &B, target: *mut c_void, cpu: u32) {
    // SAFETY: The caller owns this per-CPU enable attempt.
    unsafe { backend.note(S_PERCPU_ENABLE_ENTRY) };
    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    // SAFETY: The active failure fixture owns this transition.
    let previous = unsafe { backend.percpu_test(target, cpu) };

    // SAFETY: The callback probe reads the installed chip under that contract.
    if unsafe { backend.callback_present(target, CALLBACK_ENABLE) } {
        // SAFETY: Rust selected the installed enable callback.
        unsafe { backend.note(S_PERCPU_ENABLE_CALLBACK) };
        // SAFETY: The caller retains the original chip callback context.
        unsafe { backend.call_callback(target, CALLBACK_ENABLE) };
    } else {
        // SAFETY: The original fallback invokes unmask.
        unsafe { backend.note(S_PERCPU_ENABLE_FALLBACK) };
        // SAFETY: The caller retains the original chip callback context.
        unsafe { backend.call_callback(target, CALLBACK_UNMASK) };
    }

    // SAFETY: Rust publishes the per-CPU bit after the callback.
    unsafe { backend.percpu_set(target, cpu) };
    // SAFETY: The matching CPU bit is published.
    unsafe { backend.note(S_PERCPU_ENABLE_MASK) };

    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    // SAFETY: The active fixture owns this transition.
    if unsafe { backend.take_failure(FAIL_PERCPU_ENABLE_AFTER_PUBLISH) } {
        if previous {
            // SAFETY: Rollback restores the previously set bit.
            unsafe { backend.percpu_set(target, cpu) };
        } else {
            // SAFETY: Rollback clears the newly published bit.
            unsafe { backend.percpu_clear(target, cpu) };
        }
        // SAFETY: Rollback restored the pre-transition per-CPU bit.
        unsafe { backend.note(S_PERCPU_ENABLE_ROLLBACK) };
        // SAFETY: The failed transition has completed cleanup.
        unsafe { backend.note(S_PERCPU_ENABLE_COMPLETE) };
        return;
    }

    // SAFETY: The per-CPU enable transition is complete.
    unsafe { backend.note(S_PERCPU_ENABLE_COMPLETE) };
}

/// Performs the retained per-CPU disable transition.
///
/// # Safety
///
/// `target` must inherit the caller's per-CPU descriptor lock contract and
/// `cpu` must identify one valid CPU.
unsafe fn percpu_disable_state<B: Backend>(backend: &B, target: *mut c_void, cpu: u32) {
    // SAFETY: The caller owns this per-CPU disable attempt.
    unsafe { backend.note(S_PERCPU_DISABLE_ENTRY) };
    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    // SAFETY: The active failure fixture owns this transition.
    let previous = unsafe { backend.percpu_test(target, cpu) };

    // SAFETY: The callback probe reads the installed chip under that contract.
    if unsafe { backend.callback_present(target, CALLBACK_DISABLE) } {
        // SAFETY: Rust selected the installed disable callback.
        unsafe { backend.note(S_PERCPU_DISABLE_CALLBACK) };
        // SAFETY: The caller retains the original chip callback context.
        unsafe { backend.call_callback(target, CALLBACK_DISABLE) };
    } else {
        // SAFETY: The original fallback invokes mask.
        unsafe { backend.note(S_PERCPU_DISABLE_FALLBACK) };
        // SAFETY: The caller retains the original chip callback context.
        unsafe { backend.call_callback(target, CALLBACK_MASK) };
    }

    // SAFETY: Rust clears the per-CPU bit after the callback.
    unsafe { backend.percpu_clear(target, cpu) };
    // SAFETY: The matching CPU bit is cleared.
    unsafe { backend.note(S_PERCPU_DISABLE_MASK) };

    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    // SAFETY: The active fixture owns this transition.
    if unsafe { backend.take_failure(FAIL_PERCPU_DISABLE_AFTER_PUBLISH) } {
        if previous {
            // SAFETY: Rollback restores the previously set bit.
            unsafe { backend.percpu_set(target, cpu) };
        } else {
            // SAFETY: Rollback keeps the already-clear bit clear.
            unsafe { backend.percpu_clear(target, cpu) };
        }
        // SAFETY: The failed transition has completed cleanup.
        unsafe { backend.note(S_PERCPU_DISABLE_ROLLBACK) };
        // SAFETY: The failed transition has completed cleanup.
        unsafe { backend.note(S_PERCPU_DISABLE_COMPLETE) };
        return;
    }

    // SAFETY: The per-CPU disable transition is complete.
    unsafe { backend.note(S_PERCPU_DISABLE_COMPLETE) };
}

/// Performs the retained threaded unmask transition.
///
/// # Safety
///
/// `target` must identify a live descriptor under its caller's lock contract.
unsafe fn unmask_threaded_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns this threaded unmask attempt.
    unsafe { backend.note(S_THREADED_ENTRY) };
    // SAFETY: The caller owns the installed chip's immutable flags.
    let flags = unsafe { backend.chip_flags(target) };

    if flags & CHIP_EOI_THREADED != 0 {
        // SAFETY: Rust selected the threaded EOI callback before unmasking.
        unsafe { backend.note(S_THREADED_EOI) };
        // SAFETY: The caller retains the original chip callback context.
        unsafe { backend.call_callback(target, CALLBACK_EOI) };
    }

    // SAFETY: The original order always invokes the retained unmask state.
    unsafe { backend.note(S_THREADED_UNMASK) };
    // SAFETY: The descriptor remains live under the caller's state contract.
    unsafe { unmask_state(backend, target) };
    // SAFETY: The threaded unmask transition is complete.
    unsafe { backend.note(S_THREADED_COMPLETE) };
}

/// Marks an IRQ masked through Rust-owned callback selection.
///
/// # Safety
///
/// `desc` must identify a live descriptor with an installed chip under its
/// existing lock contract.
#[export]
unsafe extern "C" fn mask_irq(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original descriptor contract.
    unsafe { mask_state(&backend, desc.cast()) };
}

/// Marks and acknowledges an IRQ through Rust-owned callback selection.
///
/// # Safety
///
/// `desc` must identify a live descriptor with an installed chip under its
/// existing lock contract.
#[export]
unsafe extern "C" fn mask_ack_irq(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original descriptor contract.
    unsafe { mask_ack_state(&backend, desc.cast()) };
}

/// Unmasks an IRQ through Rust-owned callback selection.
///
/// # Safety
///
/// `desc` must identify a live descriptor with an installed chip under its
/// existing lock contract.
#[export]
unsafe extern "C" fn unmask_irq(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original descriptor contract.
    unsafe { unmask_state(&backend, desc.cast()) };
}

/// Unmasks a threaded IRQ after its retained EOI decision.
///
/// # Safety
///
/// `desc` must identify a live threaded descriptor with an installed chip
/// under its existing lock contract.
#[export]
unsafe extern "C" fn unmask_threaded_irq(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original descriptor contract.
    unsafe { unmask_threaded_state(&backend, desc.cast()) };
}

/// Activates one descriptor through the frozen domain entry.
///
/// # Safety
///
/// `desc` must identify a live descriptor under its existing lock contract.
#[export]
unsafe extern "C" fn irq_activate(desc: *mut bindings::irq_desc) -> c_int {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original descriptor contract.
    unsafe { activate_state(&backend, desc.cast()) }
}

/// Activates and starts one descriptor.
///
/// # Safety
///
/// `desc` must identify a live descriptor under its existing lock contract.
#[export]
unsafe extern "C" fn irq_activate_and_startup(
    desc: *mut bindings::irq_desc,
    resend: bool,
) -> c_int {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original descriptor contract.
    unsafe { activate_and_startup_state(&backend, desc.cast(), resend) }
}

/// Starts one descriptor with the original normal, managed, and resend rules.
///
/// # Safety
///
/// `desc` must identify a live descriptor under its existing lock contract.
#[export]
unsafe extern "C" fn irq_startup(
    desc: *mut bindings::irq_desc,
    resend: bool,
    force: bool,
) -> c_int {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original descriptor contract.
    unsafe { startup_state(&backend, desc.cast(), resend, force) }
}

/// Restarts a managed descriptor after a CPU-hotplug transition.
///
/// # Safety
///
/// `desc` must identify a live managed descriptor under its existing lock
/// contract.
#[export]
unsafe extern "C" fn irq_startup_managed(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original descriptor contract.
    unsafe { startup_managed_state(&backend, desc.cast()) };
}

/// Disables one descriptor with the configured lazy or unlazy mask rules.
///
/// # Safety
///
/// `desc` must identify a live descriptor under its existing lock contract.
#[export]
unsafe extern "C" fn irq_disable(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original descriptor contract.
    unsafe { disable_entry_state(&backend, desc.cast()) };
}

/// Shuts down one started descriptor without deactivating its domain.
///
/// # Safety
///
/// `desc` must identify a live descriptor under its existing lock contract.
#[export]
unsafe extern "C" fn irq_shutdown(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original descriptor contract.
    unsafe { shutdown_state(&backend, desc.cast()) };
}

/// Shuts down one descriptor and unconditionally deactivates its domain.
///
/// # Safety
///
/// `desc` must identify a live descriptor under its existing lock contract.
#[export]
unsafe extern "C" fn irq_shutdown_and_deactivate(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original descriptor contract.
    unsafe { shutdown_and_deactivate_state(&backend, desc.cast()) };
}

/// Enables one descriptor on a per-CPU interrupt.
///
/// # Safety
///
/// `desc` must identify a live per-CPU descriptor under its existing lock
/// contract, and `cpu` must be valid.
#[export]
unsafe extern "C" fn irq_percpu_enable(desc: *mut bindings::irq_desc, cpu: u32) {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original per-CPU descriptor contract.
    unsafe { percpu_enable_state(&backend, desc.cast(), cpu) };
}

/// Disables one descriptor on a per-CPU interrupt.
///
/// # Safety
///
/// `desc` must identify a live per-CPU descriptor under its existing lock
/// contract, and `cpu` must be valid.
#[export]
unsafe extern "C" fn irq_percpu_disable(desc: *mut bindings::irq_desc, cpu: u32) {
    let backend = KernelBackend;

    // SAFETY: The caller retains the original per-CPU descriptor contract.
    unsafe { percpu_disable_state(&backend, desc.cast(), cpu) };
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
type TestContext = bindings::irq_chip_ctx;

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Returns one atomic view over aligned fixture storage.
///
/// # Safety
///
/// `field` must point to aligned four-byte storage owned by a live context for
/// the returned borrow.
unsafe fn atomic_u32<'a>(field: *mut u32) -> &'a AtomicU32 {
    // The C ABI gives `unsigned int` the same size and alignment as
    // `AtomicU32`; the fixture remains live for this synchronous borrow.
    // SAFETY: The caller guarantees aligned live fixture storage.
    unsafe { &*field.cast::<AtomicU32>() }
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Returns one atomic view over aligned signed fixture storage.
///
/// # Safety
///
/// `field` must point to aligned four-byte storage owned by a live context for
/// the returned borrow.
unsafe fn atomic_i32<'a>(field: *mut c_int) -> &'a AtomicI32 {
    // The C ABI gives `int` the same size and alignment as `AtomicI32`; the
    // fixture remains live for this synchronous borrow.
    // SAFETY: The caller guarantees aligned live fixture storage.
    unsafe { &*field.cast::<AtomicI32>() }
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Uses isolated fixture storage for deterministic transition and failure
/// tests.
struct TestBackend {
    context: *mut TestContext,
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
impl TestBackend {
    /// Returns the fixture's state counter.
    ///
    /// # Safety
    ///
    /// `self.context` must remain live for the returned borrow.
    unsafe fn state_counter(&self) -> &AtomicU32 {
        // SAFETY: The caller owns one live task-local fixture.
        unsafe { atomic_u32(core::ptr::addr_of_mut!((*self.context).state)) }
    }

    /// Returns the fixture's disable-depth counter.
    ///
    /// # Safety
    ///
    /// `self.context` must remain live for the returned borrow.
    unsafe fn depth_counter(&self) -> &AtomicI32 {
        // SAFETY: The caller owns one live task-local fixture.
        unsafe { atomic_i32(core::ptr::addr_of_mut!((*self.context).depth)) }
    }

    /// Returns one selected fixture counter.
    ///
    /// # Safety
    ///
    /// `self.context` and `field` must remain live and aligned for the borrow.
    unsafe fn counter(&self, field: *mut u32) -> &AtomicU32 {
        // SAFETY: The caller owns the selected live fixture counter.
        unsafe { atomic_u32(field) }
    }

    /// Returns one selected signed fixture counter.
    ///
    /// # Safety
    ///
    /// `self.context` and `field` must remain live and aligned for the borrow.
    unsafe fn signed_counter(&self, field: *mut c_int) -> &AtomicI32 {
        // SAFETY: The caller owns the selected live fixture result.
        unsafe { atomic_i32(field) }
    }

    /// Returns one fixture stage counter.
    ///
    /// # Safety
    ///
    /// `self.context` must be live and `stage` must index its stage array.
    unsafe fn stage_counter(&self, stage: u32) -> &AtomicU32 {
        // SAFETY: `stage` is within the fixed fixture stage array.
        unsafe {
            atomic_u32(core::ptr::addr_of_mut!(
                (*self.context).stage_counts[stage as usize]
            ))
        }
    }

    /// Returns one fixture callback counter.
    ///
    /// # Safety
    ///
    /// `self.context` must be live and `callback` must index its callback array.
    unsafe fn callback_counter(&self, callback: u32) -> &AtomicU32 {
        // SAFETY: `callback` is within the fixed callback array.
        unsafe {
            atomic_u32(core::ptr::addr_of_mut!(
                (*self.context).callback_calls[callback as usize]
            ))
        }
    }

    /// Returns one fixture warning counter.
    ///
    /// # Safety
    ///
    /// `self.context` must be live and `kind` must index its warning array.
    unsafe fn warn_counter(&self, kind: u32) -> &AtomicU32 {
        // SAFETY: `kind` is within the fixed warning array.
        unsafe {
            atomic_u32(core::ptr::addr_of_mut!(
                (*self.context).warn_calls[kind as usize]
            ))
        }
    }

    /// Returns the fixture's injected failure point.
    ///
    /// # Safety
    ///
    /// `self.context` must remain live for the returned borrow.
    unsafe fn failure_point(&self) -> &AtomicU32 {
        // SAFETY: The fixture owns its task-local failure control.
        unsafe { atomic_u32(core::ptr::addr_of_mut!((*self.context).failure_point)) }
    }

    /// Returns the fixture's failure observation count.
    ///
    /// # Safety
    ///
    /// `self.context` must remain live for the returned borrow.
    unsafe fn failure_count(&self) -> &AtomicU32 {
        // SAFETY: The fixture owns its task-local failure observation.
        unsafe { atomic_u32(core::ptr::addr_of_mut!((*self.context).failure_count)) }
    }

    /// Returns the fixture's event observation count.
    ///
    /// # Safety
    ///
    /// `self.context` must remain live for the returned borrow.
    unsafe fn event_count(&self) -> &AtomicU32 {
        // SAFETY: The fixture owns its task-local event observation.
        unsafe { atomic_u32(core::ptr::addr_of_mut!((*self.context).event_order_count)) }
    }

    /// Records one fixture event in order.
    ///
    /// # Safety
    ///
    /// `self.context` must identify one live, task-local fixture.
    unsafe fn record_event(&self, event: u32) {
        // SAFETY: The caller owns one live task-local fixture.
        let count = unsafe { self.event_count() };
        let used = count.load(Ordering::Relaxed) as usize;

        if used < EVENT_COUNT {
            // SAFETY: `used` is bounded by the fixed event-order array.
            unsafe {
                atomic_u32(core::ptr::addr_of_mut!((*self.context).event_order[used]))
                    .store(event, Ordering::Release);
            }
            count.store((used + 1) as u32, Ordering::Release);
        }
    }

    /// Increments one fixture-local counter.
    ///
    /// # Safety
    ///
    /// `field` must identify an aligned live counter in this fixture.
    unsafe fn increment(&self, field: *mut u32) {
        // SAFETY: The caller supplies one fixture-local counter.
        unsafe { self.counter(field).fetch_add(1, Ordering::Relaxed) };
    }
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
impl Backend for TestBackend {
    unsafe fn state(&self, _target: *mut c_void) -> u32 {
        // SAFETY: The fixture owns its state word.
        unsafe { self.state_counter().load(Ordering::Acquire) }
    }

    unsafe fn set_state(&self, _target: *mut c_void, mask: u32) {
        // SAFETY: The fixture is serialized by its owning test or worker.
        unsafe {
            self.state_counter().fetch_or(mask, Ordering::Release);
        }
    }

    unsafe fn clear_state(&self, _target: *mut c_void, mask: u32) {
        // SAFETY: The fixture is serialized by its owning test or worker.
        unsafe {
            self.state_counter().fetch_and(!mask, Ordering::Release);
        }
    }

    unsafe fn depth(&self, _target: *mut c_void) -> c_int {
        // SAFETY: The fixture owns its depth field.
        unsafe { self.depth_counter().load(Ordering::Acquire) }
    }

    unsafe fn set_depth(&self, _target: *mut c_void, depth: c_int) {
        // SAFETY: The fixture is serialized by its owning test or worker.
        unsafe { self.depth_counter().store(depth, Ordering::Release) };
    }

    unsafe fn chip_flags(&self, _target: *mut c_void) -> c_ulong {
        // SAFETY: The fixture owns its chip-flags field.
        let flags = unsafe {
            atomic_u32(core::ptr::addr_of_mut!((*self.context).chip_flags).cast::<u32>())
                .load(Ordering::Acquire)
        };

        flags as c_ulong
    }

    unsafe fn callback_present(&self, _target: *mut c_void, callback: u32) -> bool {
        // SAFETY: The fixture owns its callback mask.
        let mask = unsafe {
            self.counter(core::ptr::addr_of_mut!((*self.context).callback_mask))
                .load(Ordering::Acquire)
        };

        mask & (1 << callback) != 0
    }

    unsafe fn call_callback(&self, _target: *mut c_void, callback: u32) -> c_int {
        // SAFETY: `callback` is one fixed callback kind in this fixture.
        unsafe {
            self.callback_counter(callback)
                .fetch_add(1, Ordering::Relaxed);
        }
        if callback != CALLBACK_STARTUP {
            return 0;
        }

        // SAFETY: The fixture owns its configured callback result.
        unsafe {
            self.signed_counter(core::ptr::addr_of_mut!((*self.context).callback_result))
                .load(Ordering::Acquire)
        }
    }

    unsafe fn affinity_intersects_online(&self, _target: *mut c_void) -> bool {
        // SAFETY: The fixture owns this read-only setup value.
        unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*self.context).affinity_online)) }
    }

    unsafe fn percpu_set(&self, _target: *mut c_void, cpu: u32) {
        // SAFETY: The fixture masks are restricted to valid test CPU indexes.
        unsafe {
            atomic_u32(core::ptr::addr_of_mut!((*self.context).percpu_mask))
                .fetch_or(1 << cpu, Ordering::Release);
        }
    }

    unsafe fn percpu_clear(&self, _target: *mut c_void, cpu: u32) {
        // SAFETY: The fixture masks are restricted to valid test CPU indexes.
        unsafe {
            atomic_u32(core::ptr::addr_of_mut!((*self.context).percpu_mask))
                .fetch_and(!(1 << cpu), Ordering::Release);
        }
    }

    #[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
    unsafe fn percpu_test(&self, _target: *mut c_void, cpu: u32) -> bool {
        // SAFETY: The fixture owns its per-CPU mask.
        let mask = unsafe {
            atomic_u32(core::ptr::addr_of_mut!((*self.context).percpu_mask)).load(Ordering::Acquire)
        };

        mask & (1 << cpu) != 0
    }

    unsafe fn disable_unlazy(&self, _target: *mut c_void) -> bool {
        // SAFETY: The fixture owns this read-only setup value.
        unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*self.context).disable_unlazy)) }
    }

    unsafe fn domain_activate(&self, _target: *mut c_void) -> c_int {
        // SAFETY: The fixture owns its domain-activation counter.
        unsafe {
            self.increment(core::ptr::addr_of_mut!(
                (*self.context).domain_activate_calls
            ))
        };
        // SAFETY: The fixture owns its configured domain result.
        let result = unsafe {
            self.signed_counter(core::ptr::addr_of_mut!((*self.context).domain_result))
                .load(Ordering::Acquire)
        };

        if result == 0 {
            // SAFETY: The frozen activation primitive publishes activated
            // state on success.
            unsafe { self.set_state(core::ptr::null_mut(), STATE_ACTIVATED) };
        }
        result
    }

    unsafe fn domain_deactivate(&self, _target: *mut c_void) {
        // SAFETY: The fixture owns its domain-deactivation counter.
        unsafe {
            self.increment(core::ptr::addr_of_mut!(
                (*self.context).domain_deactivate_calls
            ))
        };
        // SAFETY: The frozen deactivation primitive clears activated state.
        unsafe { self.clear_state(core::ptr::null_mut(), STATE_ACTIVATED) };
    }

    unsafe fn setup_affinity(&self, _target: *mut c_void) -> c_int {
        // SAFETY: The fixture owns its automatic-affinity counter.
        unsafe {
            self.increment(core::ptr::addr_of_mut!(
                (*self.context).setup_affinity_calls
            ))
        };
        // SAFETY: The fixture owns its configured affinity result.
        unsafe {
            self.signed_counter(core::ptr::addr_of_mut!((*self.context).affinity_result))
                .load(Ordering::Acquire)
        }
    }

    unsafe fn set_affinity(&self, _target: *mut c_void) -> c_int {
        // SAFETY: The fixture owns its managed-affinity counter.
        unsafe {
            self.increment(core::ptr::addr_of_mut!(
                (*self.context).managed_affinity_calls
            ))
        };
        // SAFETY: The fixture owns its configured affinity result.
        unsafe {
            self.signed_counter(core::ptr::addr_of_mut!((*self.context).affinity_result))
                .load(Ordering::Acquire)
        }
    }

    unsafe fn check_resend(&self, _target: *mut c_void) -> c_int {
        // SAFETY: The fixture owns its resend-check counter.
        unsafe { self.increment(core::ptr::addr_of_mut!((*self.context).resend_checks)) };
        0
    }

    unsafe fn clear_resend(&self, _target: *mut c_void) {
        // SAFETY: The fixture owns its resend-clear counter.
        unsafe { self.increment(core::ptr::addr_of_mut!((*self.context).resend_clears)) };
    }

    unsafe fn warn(&self, kind: u32) {
        // SAFETY: `kind` identifies one fixed warning kind in this fixture.
        unsafe {
            self.warn_counter(kind).fetch_add(1, Ordering::Relaxed);
        }
    }

    unsafe fn note(&self, stage: u32) {
        // SAFETY: The caller supplies one fixed stage of this live fixture.
        unsafe {
            self.stage_counter(stage).fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: The fixture serializes its event-order observation.
        unsafe { self.record_event(stage) };
    }

    unsafe fn take_failure(&self, failure: u32) -> bool {
        // SAFETY: The fixture owns its task-local failure control.
        let failure_point = unsafe { self.failure_point() };
        let armed = failure_point.load(Ordering::Relaxed);

        if armed != failure {
            return false;
        }
        if failure_point
            .compare_exchange(armed, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
            .is_err()
        {
            return false;
        }

        // SAFETY: The caller consumed one fixture-local failure point.
        unsafe {
            self.failure_count().fetch_add(1, Ordering::Relaxed);
        }
        true
    }
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
const EVENT_COUNT: usize = bindings::RUST_IRQ_CHIP_TRANSITION_STATE_EVENT_COUNT as usize;

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Resets one isolated transition context.
///
/// # Safety
///
/// `context` must identify writable, live, unshared fixture storage.
#[export]
unsafe extern "C" fn rust_irq_chip_test_reset(context: *mut TestContext, state: u32, depth: c_int) {
    // SAFETY: The caller owns this task-local fixture and excludes concurrent
    // access during reset.
    unsafe { core::ptr::write_bytes(context, 0, 1) };
    // SAFETY: The reset fixture is zeroed and task-owned.
    unsafe {
        atomic_u32(core::ptr::addr_of_mut!((*context).state)).store(state, Ordering::Release);
    }
    // SAFETY: The reset fixture is zeroed and task-owned.
    unsafe {
        atomic_i32(core::ptr::addr_of_mut!((*context).depth)).store(depth, Ordering::Release);
    }
    // SAFETY: No failure is armed for a freshly reset fixture.
    unsafe {
        atomic_u32(core::ptr::addr_of_mut!((*context).failure_point))
            .store(NO_FAILURE, Ordering::Release);
    }
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared mask transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture.
#[export]
unsafe extern "C" fn rust_irq_chip_test_mask(context: *mut TestContext) {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { mask_state(&backend, context.cast()) };
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared mask-ack transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture.
#[export]
unsafe extern "C" fn rust_irq_chip_test_mask_ack(context: *mut TestContext) {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { mask_ack_state(&backend, context.cast()) };
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared unmask transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture.
#[export]
unsafe extern "C" fn rust_irq_chip_test_unmask(context: *mut TestContext) {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { unmask_state(&backend, context.cast()) };
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared threaded-unmask transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture.
#[export]
unsafe extern "C" fn rust_irq_chip_test_unmask_threaded(context: *mut TestContext) {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { unmask_threaded_state(&backend, context.cast()) };
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared startup transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture.
#[export]
unsafe extern "C" fn rust_irq_chip_test_startup(
    context: *mut TestContext,
    resend: bool,
    force: bool,
) -> c_int {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { startup_state(&backend, context.cast(), resend, force) }
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared managed-startup transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture.
#[export]
unsafe extern "C" fn rust_irq_chip_test_startup_managed(context: *mut TestContext) {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { startup_managed_state(&backend, context.cast()) };
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared activation transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture.
#[export]
unsafe extern "C" fn rust_irq_chip_test_activate(context: *mut TestContext) -> c_int {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { activate_state(&backend, context.cast()) }
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared activation-and-startup transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture.
#[export]
unsafe extern "C" fn rust_irq_chip_test_activate_and_startup(
    context: *mut TestContext,
    resend: bool,
) -> c_int {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { activate_and_startup_state(&backend, context.cast(), resend) }
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared disable transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture.
#[export]
unsafe extern "C" fn rust_irq_chip_test_disable(context: *mut TestContext) {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { disable_entry_state(&backend, context.cast()) };
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared shutdown transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture.
#[export]
unsafe extern "C" fn rust_irq_chip_test_shutdown(context: *mut TestContext) {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { shutdown_state(&backend, context.cast()) };
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared shutdown-and-deactivate transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture.
#[export]
unsafe extern "C" fn rust_irq_chip_test_shutdown_and_deactivate(context: *mut TestContext) {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { shutdown_and_deactivate_state(&backend, context.cast()) };
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared per-CPU enable transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture and `cpu` must be a
/// fixture-supported CPU index.
#[export]
unsafe extern "C" fn rust_irq_chip_test_percpu_enable(context: *mut TestContext, cpu: u32) {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { percpu_enable_state(&backend, context.cast(), cpu) };
}

#[cfg(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)]
/// Runs the shared per-CPU disable transition against one fixture.
///
/// # Safety
///
/// `context` must identify a live task-owned fixture and `cpu` must be a
/// fixture-supported CPU index.
#[export]
unsafe extern "C" fn rust_irq_chip_test_percpu_disable(context: *mut TestContext, cpu: u32) {
    let backend = TestBackend { context };

    // SAFETY: The caller owns this isolated fixture transition.
    unsafe { percpu_disable_state(&backend, context.cast(), cpu) };
}
