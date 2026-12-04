// SPDX-License-Identifier: GPL-2.0-only

//! Native IRQ descriptor action state queries.
//!
//! Rust owns descriptor state classification. Each production query loads the
//! shared state word once and tests only the state bit named by the entry.
//!
//! C retains descriptor and action layouts, locking, callbacks, tracing,
//! irqchip operations, and the state-word access used by every query.

use crate::bindings;
use macros::export;

type Data = bindings::irq_data;

const ENABLED_ON_SUSPEND: u32 = bindings::IRQD_IRQ_ENABLED_ON_SUSPEND;
const WAKEUP_STATE: u32 = bindings::IRQD_WAKEUP_STATE;
const IRQ_DISABLED: u32 = bindings::IRQD_IRQ_DISABLED;
const IRQ_MASKED: u32 = bindings::IRQD_IRQ_MASKED;
const IRQ_INPROGRESS: u32 = bindings::IRQD_IRQ_INPROGRESS;
const WAKEUP_ARMED: u32 = bindings::IRQD_WAKEUP_ARMED;
const FORWARDED_TO_VCPU: u32 = bindings::IRQD_FORWARDED_TO_VCPU;
const CAN_RESERVE: u32 = bindings::IRQD_CAN_RESERVE;

/// Tests one descriptor state bit.
///
/// # Safety
///
/// `data` must point to valid IRQ descriptor data for the duration of the
/// call.
#[inline]
unsafe fn has_state(data: *mut Data, state: u32) -> bool {
    // SAFETY: The caller guarantees that `data` is valid.
    let value = unsafe { bindings::rust_irq_data_state(data) };
    value & state != 0
}

/// Returns whether the interrupt remains enabled during suspend.
///
/// # Safety
///
/// `data` must point to valid IRQ descriptor data for the duration of the
/// call.
#[export]
unsafe extern "C" fn irqd_is_enabled_on_suspend(data: *mut Data) -> bool {
    // SAFETY: The caller guarantees that `data` is valid.
    unsafe { has_state(data, ENABLED_ON_SUSPEND) }
}

/// Returns whether the interrupt is configured as a wakeup source.
///
/// # Safety
///
/// `data` must point to valid IRQ descriptor data for the duration of the
/// call.
#[export]
unsafe extern "C" fn irqd_is_wakeup_set(data: *mut Data) -> bool {
    // SAFETY: The caller guarantees that `data` is valid.
    unsafe { has_state(data, WAKEUP_STATE) }
}

/// Returns whether the interrupt descriptor is disabled.
///
/// # Safety
///
/// `data` must point to valid IRQ descriptor data for the duration of the
/// call.
#[export]
unsafe extern "C" fn irqd_irq_disabled(data: *mut Data) -> bool {
    // SAFETY: The caller guarantees that `data` is valid.
    unsafe { has_state(data, IRQ_DISABLED) }
}

/// Returns whether the interrupt is masked in the irqchip.
///
/// # Safety
///
/// `data` must point to valid IRQ descriptor data for the duration of the
/// call.
#[export]
unsafe extern "C" fn irqd_irq_masked(data: *mut Data) -> bool {
    // SAFETY: The caller guarantees that `data` is valid.
    unsafe { has_state(data, IRQ_MASKED) }
}

/// Returns whether interrupt handling is in progress.
///
/// # Safety
///
/// `data` must point to valid IRQ descriptor data for the duration of the
/// call.
#[export]
unsafe extern "C" fn irqd_irq_inprogress(data: *mut Data) -> bool {
    // SAFETY: The caller guarantees that `data` is valid.
    unsafe { has_state(data, IRQ_INPROGRESS) }
}

/// Returns whether wakeup mode is armed.
///
/// # Safety
///
/// `data` must point to valid IRQ descriptor data for the duration of the
/// call.
#[export]
unsafe extern "C" fn irqd_is_wakeup_armed(data: *mut Data) -> bool {
    // SAFETY: The caller guarantees that `data` is valid.
    unsafe { has_state(data, WAKEUP_ARMED) }
}

/// Returns whether the interrupt is forwarded to a VCPU.
///
/// # Safety
///
/// `data` must point to valid IRQ descriptor data for the duration of the
/// call.
#[export]
unsafe extern "C" fn irqd_is_forwarded_to_vcpu(data: *mut Data) -> bool {
    // SAFETY: The caller guarantees that `data` is valid.
    unsafe { has_state(data, FORWARDED_TO_VCPU) }
}

/// Returns whether the interrupt can use reservation mode.
///
/// # Safety
///
/// `data` must point to valid IRQ descriptor data for the duration of the
/// call.
#[export]
unsafe extern "C" fn irqd_can_reserve(data: *mut Data) -> bool {
    // SAFETY: The caller guarantees that `data` is valid.
    unsafe { has_state(data, CAN_RESERVE) }
}
