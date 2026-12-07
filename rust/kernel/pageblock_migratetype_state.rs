// SPDX-License-Identifier: GPL-2.0-only

//! Native pageblock migratetype state.
//!
//! Rust directly defines `get_pfnblock_migratetype()`,
//! `get_pfnblock_bit()`, `set_pfnblock_bit()`, `clear_pfnblock_bit()`,
//! `set_pageblock_migratetype()`, and `init_pageblock_migratetype()`. Rust
//! owns bit classification, isolation guards, mobility normalization, masked
//! flag updates, and standalone bit updates. C retains pageblock bit-map
//! geometry, atomic bitmap primitives, diagnostics, policy reads, shared
//! constants, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use macros::export;

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

type Page = bindings::page;

const MIGRATE_UNMOVABLE: c_int = bindings::migratetype_MIGRATE_UNMOVABLE;
const MIGRATE_PCPTYPES: c_int = bindings::migratetype_MIGRATE_PCPTYPES;
const MIGRATETYPE_MASK: c_ulong = bindings::RUST_PAGEBLOCK_MIGRATETYPE_MASK as c_ulong;
const ISO_MASK: c_ulong = bindings::RUST_PAGEBLOCK_ISO_MASK as c_ulong;
#[cfg(CONFIG_MEMORY_ISOLATION)]
const ISO_BIT: c_ulong = bindings::RUST_PAGEBLOCK_ISO_BIT as c_ulong;
const STANDALONE_START: c_uint = bindings::RUST_PAGEBLOCK_STANDALONE_START as c_uint;
const NR_PAGEBLOCK_BITS: c_uint = bindings::RUST_PAGEBLOCK_NR_BITS as c_uint;

#[cfg(CONFIG_MEMORY_ISOLATION)]
const MIGRATE_ISOLATE: c_int = bindings::migratetype_MIGRATE_ISOLATE;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = bindings::RUST_PAGEBLOCK_STAGE_ENTRY,
    Normalize = bindings::RUST_PAGEBLOCK_STAGE_NORMALIZE,
    #[cfg(CONFIG_MEMORY_ISOLATION)]
    IsolateGuard = bindings::RUST_PAGEBLOCK_STAGE_ISOLATE_GUARD,
    Map = bindings::RUST_PAGEBLOCK_STAGE_MAP,
    Read = bindings::RUST_PAGEBLOCK_STAGE_READ,
    Bit = bindings::RUST_PAGEBLOCK_STAGE_BIT,
    Write = bindings::RUST_PAGEBLOCK_STAGE_WRITE,
    Warning = bindings::RUST_PAGEBLOCK_STAGE_WARNING,
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_PAGEBLOCK_STAGE_COUNT as usize;
#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
static EXPECTED_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
    {
        // SAFETY: This helper only reads the current task pointer in test builds.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
fn injected_failure(stage: Stage) -> bool {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    if EXPECTED_TASK.load(Ordering::Acquire) != current {
        return false;
    }

    if NEXT_FAILURE
        .compare_exchange(
            stage as u32,
            NO_FAILURE,
            Ordering::AcqRel,
            Ordering::Relaxed,
        )
        .is_ok()
    {
        EXPECTED_TASK.store(0, Ordering::Release);
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

fn is_standalone_bit(pb_bit: c_uint) -> bool {
    (STANDALONE_START..NR_PAGEBLOCK_BITS).contains(&pb_bit)
}

fn normalize_migratetype(migratetype: c_int, mobility_disabled: bool) -> c_int {
    if mobility_disabled && migratetype < MIGRATE_PCPTYPES {
        MIGRATE_UNMOVABLE
    } else {
        migratetype
    }
}

fn decode_flags(flags: c_ulong) -> c_int {
    #[cfg(CONFIG_MEMORY_ISOLATION)]
    if flags & ISO_BIT != 0 {
        return MIGRATE_ISOLATE;
    }

    (flags & MIGRATETYPE_MASK) as c_int
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
fn merge_word(word: c_ulong, flags: c_ulong, mask: c_ulong, bitidx: c_ulong) -> c_ulong {
    let shifted_mask = mask << bitidx;
    let shifted_flags = flags << bitidx;
    (word & !shifted_mask) | shifted_flags
}

/// Maps a page and PFN to the bitmap word and in-word bit index.
///
/// # Safety
///
/// `page` must be live, and `pfn` must belong to its zone.
unsafe fn bitmap_word_and_bitidx(page: *const Page, pfn: c_ulong) -> (*mut c_ulong, c_ulong) {
    let mut bitmap_word: *mut c_ulong = core::ptr::null_mut();
    let mut bitidx: c_ulong = 0;

    // SAFETY: The caller guarantees a live page and a PFN in its zone.
    unsafe {
        bindings::rust_helper_pageblock_word_and_bitidx(page, pfn, &mut bitmap_word, &mut bitidx)
    };
    (bitmap_word, bitidx)
}

/// Reads one bitmap word with the kernel consistent-read primitive.
///
/// # Safety
///
/// `bitmap_word` must point to live writable pageblock bitmap storage.
unsafe fn read_word(bitmap_word: *mut c_ulong) -> c_ulong {
    // SAFETY: The caller guarantees a live bitmap word.
    unsafe { bindings::rust_helper_pageblock_read_word(bitmap_word) }
}

/// Writes masked pageblock flags with the kernel atomic update primitive.
///
/// # Safety
///
/// `bitmap_word` must point to live writable pageblock bitmap storage.
unsafe fn update_word(bitmap_word: *mut c_ulong, bitidx: c_ulong, flags: c_ulong, mask: c_ulong) {
    // SAFETY: The caller guarantees a live bitmap word.
    unsafe { bindings::rust_helper_pageblock_update_word(bitmap_word, bitidx, flags, mask) }
}

/// Returns the migration type stored for one pageblock.
///
/// # Safety
///
/// `page` must be live, and `pfn` must belong to its zone.
#[export]
unsafe extern "C" fn get_pfnblock_migratetype(page: *const Page, pfn: c_ulong) -> c_int {
    record(Stage::Entry);
    if page.is_null() {
        return MIGRATE_UNMOVABLE;
    }

    record(Stage::Map);
    if injected_failure(Stage::Map) {
        return MIGRATE_UNMOVABLE;
    }

    // SAFETY: The caller guarantees a live page and a PFN in its zone.
    let (bitmap_word, bitidx) = unsafe { bitmap_word_and_bitidx(page, pfn) };
    record(Stage::Read);
    if injected_failure(Stage::Read) {
        return MIGRATE_UNMOVABLE;
    }

    // SAFETY: The mapping helper returned a live pageblock bitmap word.
    let word = unsafe { read_word(bitmap_word) };
    decode_flags((word >> bitidx) & (MIGRATETYPE_MASK | ISO_MASK))
}

/// Returns one standalone pageblock bit.
///
/// # Safety
///
/// `page` must be live, and `pfn` must belong to its zone.
#[export]
unsafe extern "C" fn get_pfnblock_bit(page: *const Page, pfn: c_ulong, pb_bit: c_uint) -> bool {
    record(Stage::Entry);
    if !is_standalone_bit(pb_bit) {
        record(Stage::Warning);
        // SAFETY: The helper only emits a kernel warning.
        unsafe { bindings::rust_helper_pageblock_warn_invalid_bit() };
        return false;
    }

    if page.is_null() {
        return false;
    }

    record(Stage::Map);
    if injected_failure(Stage::Map) {
        return false;
    }

    // SAFETY: The caller guarantees a live page and a PFN in its zone.
    let (bitmap_word, bitidx) = unsafe { bitmap_word_and_bitidx(page, pfn) };
    record(Stage::Bit);
    if injected_failure(Stage::Bit) {
        return false;
    }

    // SAFETY: The mapping helper returned a live pageblock bitmap word.
    unsafe { bindings::rust_helper_pageblock_test_bit(bitmap_word, bitidx + pb_bit as c_ulong) }
}

/// Sets one standalone pageblock bit.
///
/// # Safety
///
/// `page` must be live, and `pfn` must belong to its zone.
#[export]
unsafe extern "C" fn set_pfnblock_bit(page: *const Page, pfn: c_ulong, pb_bit: c_uint) {
    record(Stage::Entry);
    if !is_standalone_bit(pb_bit) {
        record(Stage::Warning);
        // SAFETY: The helper only emits a kernel warning.
        unsafe { bindings::rust_helper_pageblock_warn_invalid_bit() };
        return;
    }

    if page.is_null() {
        return;
    }

    record(Stage::Map);
    if injected_failure(Stage::Map) {
        return;
    }

    // SAFETY: The caller guarantees a live page and a PFN in its zone.
    let (bitmap_word, bitidx) = unsafe { bitmap_word_and_bitidx(page, pfn) };
    record(Stage::Write);
    if injected_failure(Stage::Write) {
        return;
    }

    // SAFETY: The mapping helper returned a live pageblock bitmap word.
    unsafe {
        bindings::rust_helper_pageblock_set_bit(bitmap_word, bitidx + pb_bit as c_ulong);
    }
}

/// Clears one standalone pageblock bit.
///
/// # Safety
///
/// `page` must be live, and `pfn` must belong to its zone.
#[export]
unsafe extern "C" fn clear_pfnblock_bit(page: *const Page, pfn: c_ulong, pb_bit: c_uint) {
    record(Stage::Entry);
    if !is_standalone_bit(pb_bit) {
        record(Stage::Warning);
        // SAFETY: The helper only emits a kernel warning.
        unsafe { bindings::rust_helper_pageblock_warn_invalid_bit() };
        return;
    }

    if page.is_null() {
        return;
    }

    record(Stage::Map);
    if injected_failure(Stage::Map) {
        return;
    }

    // SAFETY: The caller guarantees a live page and a PFN in its zone.
    let (bitmap_word, bitidx) = unsafe { bitmap_word_and_bitidx(page, pfn) };
    record(Stage::Write);
    if injected_failure(Stage::Write) {
        return;
    }

    // SAFETY: The mapping helper returned a live pageblock bitmap word.
    unsafe {
        bindings::rust_helper_pageblock_clear_bit(bitmap_word, bitidx + pb_bit as c_ulong);
    }
}

/// Sets the migration type of a pageblock.
///
/// # Safety
///
/// `page` must be live and must be the first page of its pageblock.
#[export]
unsafe extern "C" fn set_pageblock_migratetype(page: *mut Page, migratetype: c_int) {
    record(Stage::Entry);
    // SAFETY: The helper only reads allocator policy state.
    let mobility_disabled = unsafe { bindings::rust_helper_pageblock_mobility_disabled() };
    record(Stage::Normalize);
    let migratetype = normalize_migratetype(migratetype, mobility_disabled);

    #[cfg(CONFIG_MEMORY_ISOLATION)]
    if migratetype == MIGRATE_ISOLATE {
        record(Stage::IsolateGuard);
        // SAFETY: The helper only emits a kernel warning.
        unsafe { bindings::rust_helper_pageblock_warn_isolate_migratetype() };
        return;
    }

    if page.is_null() {
        return;
    }

    record(Stage::Map);
    if injected_failure(Stage::Map) {
        return;
    }

    // SAFETY: The caller guarantees a live pageblock head.
    let pfn = unsafe { bindings::rust_helper_pageblock_pfn(page) };
    // SAFETY: The caller guarantees a live pageblock head.
    let (bitmap_word, bitidx) = unsafe { bitmap_word_and_bitidx(page, pfn) };

    #[cfg(CONFIG_MEMORY_ISOLATION)]
    {
        record(Stage::Read);
        if injected_failure(Stage::Read) {
            return;
        }
        // SAFETY: The mapping helper returned a live pageblock bitmap word.
        let word = unsafe { read_word(bitmap_word) };
        if (word >> bitidx) & ISO_MASK != 0 {
            record(Stage::IsolateGuard);
            // SAFETY: The helper only emits a kernel warning.
            unsafe { bindings::rust_helper_pageblock_warn_active_isolate() };
        }
    }

    record(Stage::Write);
    if injected_failure(Stage::Write) {
        return;
    }

    // SAFETY: The mapping helper returned a live pageblock bitmap word.
    unsafe {
        update_word(
            bitmap_word,
            bitidx,
            migratetype as c_ulong,
            MIGRATETYPE_MASK | ISO_MASK,
        )
    };
}

/// Initializes a pageblock migration type during memory setup.
///
/// # Safety
///
/// `page` must be live and must be the first page of its pageblock.
#[cfg_attr(not(CONFIG_MEMORY_HOTPLUG), link_section = ".init.text")]
#[export]
unsafe extern "C" fn init_pageblock_migratetype(
    page: *mut Page,
    migratetype: c_int,
    _isolate: bool,
) {
    record(Stage::Entry);
    // SAFETY: The helper only reads allocator policy state.
    let mobility_disabled = unsafe { bindings::rust_helper_pageblock_mobility_disabled() };
    record(Stage::Normalize);
    let migratetype = normalize_migratetype(migratetype, mobility_disabled);
    let flags = migratetype as c_ulong;

    #[cfg(CONFIG_MEMORY_ISOLATION)]
    if migratetype == MIGRATE_ISOLATE {
        record(Stage::IsolateGuard);
        // SAFETY: The helper only emits a kernel warning.
        unsafe { bindings::rust_helper_pageblock_warn_isolate_migratetype() };
        return;
    }

    #[cfg(CONFIG_MEMORY_ISOLATION)]
    let flags = if _isolate { flags | ISO_BIT } else { flags };

    if page.is_null() {
        return;
    }

    record(Stage::Map);
    if injected_failure(Stage::Map) {
        return;
    }

    // SAFETY: The caller guarantees a live pageblock head.
    let pfn = unsafe { bindings::rust_helper_pageblock_pfn(page) };
    // SAFETY: The caller guarantees a live pageblock head.
    let (bitmap_word, bitidx) = unsafe { bitmap_word_and_bitidx(page, pfn) };
    record(Stage::Write);
    if injected_failure(Stage::Write) {
        return;
    }

    // SAFETY: The mapping helper returned a live pageblock bitmap word.
    unsafe { update_word(bitmap_word, bitidx, flags, MIGRATETYPE_MASK | ISO_MASK) };
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pageblock_migratetype_state_test_is_standalone(pb_bit: c_uint) -> bool {
    is_standalone_bit(pb_bit)
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pageblock_migratetype_state_test_normalize(
    migratetype: c_int,
    mobility_disabled: bool,
) -> c_int {
    normalize_migratetype(migratetype, mobility_disabled)
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pageblock_migratetype_state_test_decode(flags: c_ulong) -> c_int {
    decode_flags(flags)
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pageblock_migratetype_state_test_merge(
    word: c_ulong,
    flags: c_ulong,
    mask: c_ulong,
    bitidx: c_uint,
) -> c_ulong {
    merge_word(word, flags, mask, bitidx as c_ulong)
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pageblock_migratetype_state_test_update(
    word: c_ulong,
    bitidx: c_ulong,
    flags: c_ulong,
    mask: c_ulong,
) -> c_ulong {
    let mut word = word;

    // SAFETY: The local word provides live writable bitmap storage.
    unsafe { update_word(&mut word, bitidx, flags, mask) };
    word
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pageblock_migratetype_state_test_reset() {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    TEST_TASK.store(current, Ordering::Release);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    EXPECTED_TASK.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pageblock_migratetype_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pageblock_migratetype_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_PAGEBLOCK_MIGRATETYPE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pageblock_migratetype_state_test_fail_next(stage: c_uint) {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    EXPECTED_TASK.store(current, Ordering::Release);
    NEXT_FAILURE.store(stage, Ordering::Release);
}
