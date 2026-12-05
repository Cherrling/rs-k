// SPDX-License-Identifier: GPL-2.0-only

//! Native VMA construction and flag state.
//!
//! Rust directly defines `vma_init()`, `vm_flags_init()`, `vm_flags_reset()`,
//! `vma_flags_reset_once()`, `vm_flags_set()`, `vm_flags_clear()`,
//! `__vm_flags_mod()`, and `vm_flags_mod()`. Rust owns VMA storage
//! construction, flag bitmap transitions, write-lock admission, diagnostic
//! order, and complete-word clearing. C retains the VMA layout, list and lock
//! primitives, architecture predicates, `WRITE_ONCE`, and the complete
//! fallback.

use crate::bindings;
use crate::ffi::c_ulong;
use core::ptr;
use macros::export;

#[cfg(CONFIG_VMA_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Flags = bindings::vma_flags_t;
type Mm = bindings::mm_struct;
type Vma = bindings::vm_area_struct;
type Word = c_ulong;

const BITS: usize = bindings::BITS_PER_LONG as usize;
const WORDS: usize = (bindings::NUM_VMA_FLAG_BITS as usize).div_ceil(BITS);

const _: () = assert!(
    bindings::NUM_VMA_FLAG_BITS != 0,
    "VMA flag bitmap must contain at least one bit",
);

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    VmaInitEntry = 0,
    VmaInitReturn = 1,
    FlagsInitEntry = 2,
    FlagsInitReturn = 3,
    FlagsResetEntry = 4,
    FlagsResetReturn = 5,
    FlagsResetOnceEntry = 6,
    FlagsResetOnceReturn = 7,
    FlagsSetEntry = 8,
    FlagsSetReturn = 9,
    FlagsClearEntry = 10,
    FlagsClearReturn = 11,
    FlagsModEntry = 12,
    FlagsModReturn = 13,
    FlagsModUnlockedEntry = 14,
    FlagsModUnlockedReturn = 15,
}

#[cfg(CONFIG_VMA_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 16;
#[cfg(CONFIG_VMA_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_VMA_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_VMA_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_VMA_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_VMA_STATE_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        if NEXT_FAILURE
            .compare_exchange(
                stage as u32,
                NO_FAILURE,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_VMA_STATE_KUNIT_TEST))]
    let _ = stage;
}

/// Returns the mutable VMA flag bitmap.
///
/// # Safety
///
/// `vma` must remain writable and live for the duration of the returned
/// pointer's use.
unsafe fn bitmap(vma: *mut Vma) -> *mut Word {
    // SAFETY: The caller provides writable live VMA storage.
    unsafe { bindings::vma_flags_bitmap(vma) }
}

/// Returns an immutable VMA flag bitmap.
///
/// # Safety
///
/// `vma` must remain live for the duration of the returned pointer's use.
unsafe fn bitmap_const(vma: *const Vma) -> *const Word {
    // SAFETY: The caller provides live VMA storage.
    unsafe { bindings::vma_flags_bitmap_const(vma) }
}

/// Returns an immutable flag mask bitmap.
///
/// # Safety
///
/// `flags` must remain live for the duration of the returned pointer's use.
unsafe fn mask_bitmap(flags: *const Flags) -> *const Word {
    // SAFETY: The caller provides live flag-mask storage.
    unsafe { bindings::vma_mask_bitmap(flags) }
}

/// Warns when a VMA requests unsupported soft-dirty tracking.
///
/// # Safety
///
/// The caller must be in a context where the architecture diagnostic is valid.
unsafe fn warn_softdirty(flags: Word) {
    // SAFETY: The caller permits the architecture diagnostic.
    unsafe { bindings::vma_warn_softdirty(flags) };
}

/// Replaces every VMA flag word with the supplied first word.
///
/// # Safety
///
/// `vma` must be writable, live, and exclusively owned for this update.
unsafe fn write_flags(vma: *mut Vma, flags: Word) {
    // SAFETY: The caller provides writable live VMA storage.
    let words = unsafe { bitmap(vma) };
    for index in 0..WORDS {
        // SAFETY: The loop bound matches the complete bitmap storage.
        unsafe { ptr::write_volatile(words.add(index), 0) };
    }
    // SAFETY: The first word is part of the complete bitmap storage.
    unsafe { ptr::write_volatile(words, flags) };
}

/// Initializes flags after checking the soft-dirty architecture contract.
///
/// # Safety
///
/// The requirements of [`write_flags`] apply.
unsafe fn init_flags(vma: *mut Vma, flags: Word) {
    // SAFETY: The caller permits the architecture diagnostic.
    unsafe { warn_softdirty(flags) };
    // SAFETY: The caller provides exclusive writable VMA storage.
    unsafe { write_flags(vma, flags) };
}

/// Sets or clears bits in the first VMA flag word.
///
/// # Safety
///
/// `vma` must be live and writable. The caller must hold the mmap write lock
/// and must have excluded concurrent VMA users for this update.
unsafe fn modify_word(vma: *mut Vma, set: Word, clear: Word) {
    // SAFETY: The caller provides writable live VMA storage.
    let word = unsafe { bitmap(vma) };
    // SAFETY: The first word is part of the live VMA flag bitmap.
    let current = unsafe { ptr::read_volatile(word) };
    // SAFETY: The caller exclusively owns the VMA for this update.
    unsafe { ptr::write_volatile(word, (current | set) & !clear) };
}

/// Initializes all fields that define a fresh VMA.
///
/// # Safety
///
/// `vma` must point to writable storage for one `struct vm_area_struct`.
/// `mm` must remain live for as long as the VMA references it.
#[export]
unsafe extern "C" fn vma_init(vma: *mut Vma, mm: *mut Mm) {
    record(Stage::VmaInitEntry);
    // SAFETY: The caller provides exclusive writable VMA storage.
    unsafe { ptr::write_bytes(vma, 0, 1) };
    // SAFETY: The storage was cleared and the caller supplies a live mm.
    unsafe {
        (*vma).vm_mm = mm;
        (*vma).vm_ops = ptr::addr_of!(bindings::vma_dummy_vm_ops);
        bindings::vma_init_anon_vma_chain(vma);
        bindings::vma_lock_init(vma);
    }
    record(Stage::VmaInitReturn);
}

/// Initializes a detached VMA flag bitmap.
///
/// # Safety
///
/// `vma` must be live, writable, detached from the VMA tree, and have no
/// other users.
#[export]
unsafe extern "C" fn vm_flags_init(vma: *mut Vma, flags: Word) {
    record(Stage::FlagsInitEntry);
    // SAFETY: The caller provides exclusive writable VMA storage.
    unsafe { init_flags(vma, flags) };
    record(Stage::FlagsInitReturn);
}

/// Replaces the flags of a write-locked VMA.
///
/// # Safety
///
/// `vma` must be live and writable. The caller must hold both the mmap write
/// lock and the VMA write lock.
#[export]
unsafe extern "C" fn vm_flags_reset(vma: *mut Vma, flags: Word) {
    record(Stage::FlagsResetEntry);
    // SAFETY: The caller permits the architecture diagnostic.
    unsafe { warn_softdirty(flags) };
    // SAFETY: The caller holds the required VMA write lock.
    unsafe { bindings::vma_assert_write_locked(vma) };
    // SAFETY: The caller holds the write locks that stabilize the VMA.
    unsafe { write_flags(vma, flags) };
    record(Stage::FlagsResetReturn);
}

/// Copies a flag mask into a write-locked VMA.
///
/// # Safety
///
/// `vma` must be live and writable under the mmap write lock and VMA write
/// lock. `flags` must remain live for this call.
#[export]
unsafe extern "C" fn vma_flags_reset_once(vma: *mut Vma, flags: *mut Flags) {
    record(Stage::FlagsResetOnceEntry);
    // SAFETY: The caller provides a live flag mask.
    let source = unsafe { mask_bitmap(flags) };
    // SAFETY: The first source word is part of the live flag mask.
    let first = unsafe { ptr::read_volatile(source) };
    // SAFETY: The caller holds the locks required for this once-only update.
    unsafe { bindings::vma_overwrite_word_once(vma, first) };

    if WORDS > 1 {
        // SAFETY: The caller provides live flag storage and the copied range
        // remains within the complete bitmap.
        unsafe {
            let destination = bitmap(vma);
            ptr::copy_nonoverlapping(source.add(1), destination.add(1), WORDS - 1);
        }
    }
    record(Stage::FlagsResetOnceReturn);
}

/// Sets flags in a write-locked VMA.
///
/// # Safety
///
/// `vma` must be live and writable. The caller must hold the mmap write lock.
#[export]
unsafe extern "C" fn vm_flags_set(vma: *mut Vma, flags: Word) {
    record(Stage::FlagsSetEntry);
    // SAFETY: The caller holds the mmap write lock.
    unsafe { bindings::vma_start_write(vma) };
    // SAFETY: VMA write admission excludes concurrent users.
    unsafe { modify_word(vma, flags, 0) };
    record(Stage::FlagsSetReturn);
}

/// Clears flags in a write-locked VMA.
///
/// # Safety
///
/// `vma` must be live and writable. The caller must hold the mmap write lock.
#[export]
unsafe extern "C" fn vm_flags_clear(vma: *mut Vma, flags: Word) {
    record(Stage::FlagsClearEntry);
    // SAFETY: The caller permits the architecture diagnostic.
    unsafe { warn_softdirty(flags) };
    // SAFETY: The caller holds the mmap write lock.
    unsafe { bindings::vma_start_write(vma) };
    // SAFETY: VMA write admission excludes concurrent users.
    unsafe { modify_word(vma, 0, flags) };
    record(Stage::FlagsClearReturn);
}

/// Modifies a detached VMA without acquiring locks.
///
/// # Safety
///
/// `vma` must be live, writable, detached from the VMA tree, and have no
/// other users.
#[export]
unsafe extern "C" fn __vm_flags_mod(vma: *mut Vma, set: Word, clear: Word) {
    record(Stage::FlagsModUnlockedEntry);
    // SAFETY: The caller provides exclusive access to a live VMA.
    let current = unsafe { ptr::read_volatile(bitmap_const(vma)) };
    // SAFETY: The caller provides exclusive writable VMA storage.
    unsafe { init_flags(vma, (current | set) & !clear) };
    record(Stage::FlagsModUnlockedReturn);
}

/// Modifies a write-locked VMA.
///
/// # Safety
///
/// `vma` must be live and writable. The caller must hold the mmap write lock.
#[export]
unsafe extern "C" fn vm_flags_mod(vma: *mut Vma, set: Word, clear: Word) {
    record(Stage::FlagsModEntry);
    // SAFETY: The caller holds the mmap write lock.
    unsafe { bindings::vma_start_write(vma) };
    // SAFETY: VMA write admission excludes concurrent users.
    let current = unsafe { ptr::read_volatile(bitmap_const(vma)) };
    // SAFETY: The caller holds the write locks that stabilize the VMA.
    unsafe { init_flags(vma, (current | set) & !clear) };
    record(Stage::FlagsModReturn);
}

#[cfg(CONFIG_VMA_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_vma_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_VMA_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_vma_state_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }

    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_VMA_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_vma_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_VMA_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_vma_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}
