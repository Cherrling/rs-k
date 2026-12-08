// SPDX-License-Identifier: GPL-2.0-only

//! Native memory-cgroup object charge state.
//!
//! Rust directly defines object charge and uncharge, per-CPU stock consume and
//! refill, cached slab-statistic folding, slot rotation, drain ordering, and
//! subtree flush selection. C retains the object-cgroup and stock layouts,
//! local locks, per-CPU storage, page charge primitives, references, RCU, and
//! the complete fallback.

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

type ObjCgroup = bindings::obj_cgroup;
type ObjStock = bindings::obj_stock_pcp;
type Memcg = bindings::mem_cgroup;
type Pgdata = bindings::pglist_data;
type NodeStat = bindings::node_stat_item;

const STOCK_SLOTS: usize = bindings::RUST_MEMCG_OBJ_STOCK_SLOTS as usize;
const PAGE_SHIFT: u32 = bindings::PAGE_SHIFT;
const PAGE_SIZE: u32 = bindings::PAGE_SIZE as u32;
const U16_MAX: u32 = u16::MAX as u32;
const NUMA_NO_NODE: c_int = bindings::NUMA_NO_NODE as c_int;
const NR_SLAB_RECLAIMABLE_B: NodeStat = bindings::node_stat_item_NR_SLAB_RECLAIMABLE_B;
const NR_SLAB_UNRECLAIMABLE_B: NodeStat = bindings::node_stat_item_NR_SLAB_UNRECLAIMABLE_B;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Consume = bindings::RUST_MEMCG_OBJ_CHARGE_STAGE_CONSUME,
    ChargePages = bindings::RUST_MEMCG_OBJ_CHARGE_STAGE_CHARGE_PAGES,
    Refill = bindings::RUST_MEMCG_OBJ_CHARGE_STAGE_REFILL,
    Account = bindings::RUST_MEMCG_OBJ_CHARGE_STAGE_ACCOUNT,
    DrainStats = bindings::RUST_MEMCG_OBJ_CHARGE_STAGE_DRAIN_STATS,
    DrainSlot = bindings::RUST_MEMCG_OBJ_CHARGE_STAGE_DRAIN_SLOT,
    Drain = bindings::RUST_MEMCG_OBJ_CHARGE_STAGE_DRAIN,
    FlushCheck = bindings::RUST_MEMCG_OBJ_CHARGE_STAGE_FLUSH_CHECK,
    UnchargePages = bindings::RUST_MEMCG_OBJ_CHARGE_STAGE_UNCHARGE_PAGES,
    Done = bindings::RUST_MEMCG_OBJ_CHARGE_STAGE_DONE,
}

#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_MEMCG_OBJ_CHARGE_STAGE_COUNT as usize;
#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
static EXPECTED_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
    {
        // SAFETY: This helper only reads the current task pointer in test builds.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn stock_trylock() -> *mut ObjStock {
    // SAFETY: This acquires the current CPU stock lock on success.
    unsafe { bindings::rust_helper_memcg_obj_stock_trylock() }
}

#[inline]
fn stock_unlock() {
    // SAFETY: The caller holds the current CPU stock lock.
    unsafe { bindings::rust_helper_memcg_obj_stock_unlock() };
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked, and `slot` must be in range.
unsafe fn cached(stock: *mut ObjStock, slot: usize) -> *mut ObjCgroup {
    // SAFETY: The caller supplies a valid stock and in-range slot.
    unsafe { bindings::rust_helper_memcg_obj_stock_cached(stock, slot as u32) }
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked, and `slot` must be in range.
unsafe fn set_cached(stock: *mut ObjStock, slot: usize, objcg: *mut ObjCgroup) {
    // SAFETY: The caller supplies a valid stock and in-range slot.
    unsafe { bindings::rust_helper_memcg_obj_stock_set_cached(stock, slot as u32, objcg) };
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked, and `slot` must be in range.
unsafe fn nr_bytes(stock: *mut ObjStock, slot: usize) -> u32 {
    // SAFETY: The caller supplies a valid stock and in-range slot.
    unsafe { bindings::rust_helper_memcg_obj_stock_nr_bytes(stock, slot as u32) }
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked, and `slot` must be in range.
unsafe fn set_nr_bytes(stock: *mut ObjStock, slot: usize, bytes: u32) {
    // SAFETY: The caller supplies a valid stock and in-range slot.
    unsafe { bindings::rust_helper_memcg_obj_stock_set_nr_bytes(stock, slot as u32, bytes) };
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked.
unsafe fn drain_idx(stock: *mut ObjStock) -> u32 {
    // SAFETY: The caller supplies a locked stock.
    unsafe { bindings::rust_helper_memcg_obj_stock_drain_idx(stock) }
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked.
unsafe fn set_drain_idx(stock: *mut ObjStock, index: u32) {
    // SAFETY: The caller supplies a locked stock.
    unsafe { bindings::rust_helper_memcg_obj_stock_set_drain_idx(stock, index) };
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked.
unsafe fn stats_index(stock: *mut ObjStock) -> c_int {
    // SAFETY: The caller supplies a locked stock.
    unsafe { bindings::rust_helper_memcg_obj_stock_index(stock) }
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked.
unsafe fn set_stats_index(stock: *mut ObjStock, index: c_int) {
    // SAFETY: The caller supplies a locked stock.
    unsafe { bindings::rust_helper_memcg_obj_stock_set_index(stock, index) };
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked.
unsafe fn stats_node(stock: *mut ObjStock) -> c_int {
    // SAFETY: The caller supplies a locked stock.
    unsafe { bindings::rust_helper_memcg_obj_stock_node_id(stock) }
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked.
unsafe fn set_stats_node(stock: *mut ObjStock, node: c_int) {
    // SAFETY: The caller supplies a locked stock.
    unsafe { bindings::rust_helper_memcg_obj_stock_set_node_id(stock, node) };
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked.
unsafe fn reclaimable(stock: *mut ObjStock) -> c_int {
    // SAFETY: The caller supplies a locked stock.
    unsafe { bindings::rust_helper_memcg_obj_stock_reclaimable(stock) }
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked.
unsafe fn set_reclaimable(stock: *mut ObjStock, nr: c_int) {
    // SAFETY: The caller supplies a locked stock.
    unsafe { bindings::rust_helper_memcg_obj_stock_set_reclaimable(stock, nr) };
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked.
unsafe fn unreclaimable(stock: *mut ObjStock) -> c_int {
    // SAFETY: The caller supplies a locked stock.
    unsafe { bindings::rust_helper_memcg_obj_stock_unreclaimable(stock) }
}

#[inline]
/// # Safety
///
/// `stock` must be valid and locked.
unsafe fn set_unreclaimable(stock: *mut ObjStock, nr: c_int) {
    // SAFETY: The caller supplies a locked stock.
    unsafe { bindings::rust_helper_memcg_obj_stock_set_unreclaimable(stock, nr) };
}

#[inline]
/// # Safety
///
/// `node` must identify an online NUMA node.
unsafe fn node_data(node: c_int) -> *mut Pgdata {
    // SAFETY: The caller supplies a valid NUMA node identifier.
    unsafe { bindings::rust_helper_memcg_obj_node_data(node) }
}

#[inline]
/// # Safety
///
/// `objcg` must be live and `pgdat` must identify a valid node.
unsafe fn account_mlstate(objcg: *mut ObjCgroup, pgdat: *mut Pgdata, idx: NodeStat, nr: c_int) {
    // SAFETY: The caller supplies a live object cgroup and node.
    unsafe { bindings::rust_helper_memcg_obj_account_mlstate(objcg, pgdat, idx, nr) };
}

#[inline]
/// # Safety
///
/// `objcg` must be live.
unsafe fn charge_pages(objcg: *mut ObjCgroup, gfp: u32, nr_pages: u32) -> c_int {
    // SAFETY: The caller supplies a live object cgroup.
    unsafe { bindings::rust_helper_memcg_obj_charge_pages(objcg, gfp, nr_pages) }
}

#[inline]
/// # Safety
///
/// `objcg` must be live and own the page charges.
unsafe fn uncharge_pages(objcg: *mut ObjCgroup, nr_pages: u32) {
    // SAFETY: The caller supplies a live object cgroup.
    unsafe { bindings::rust_helper_memcg_obj_uncharge_pages(objcg, nr_pages) };
}

#[inline]
/// # Safety
///
/// `objcg` must be live and own the kmem charges.
unsafe fn uncharge_kmem(objcg: *mut ObjCgroup, nr_pages: u32) {
    // SAFETY: The caller supplies a live object cgroup.
    unsafe { bindings::rust_helper_memcg_obj_uncharge_kmem(objcg, nr_pages) };
}

#[inline]
/// # Safety
///
/// `objcg` must be live.
unsafe fn charged_bytes(objcg: *mut ObjCgroup) -> u32 {
    // SAFETY: The caller supplies a live object cgroup.
    unsafe { bindings::rust_helper_memcg_obj_charged_bytes(objcg) }
}

#[inline]
/// # Safety
///
/// `objcg` must be live.
unsafe fn xchg_charged_bytes(objcg: *mut ObjCgroup) -> u32 {
    // SAFETY: The caller supplies a live object cgroup.
    unsafe { bindings::rust_helper_memcg_obj_xchg_charged_bytes(objcg) }
}

#[inline]
/// # Safety
///
/// `objcg` must be live.
unsafe fn add_charged_bytes(objcg: *mut ObjCgroup, nr_bytes: u32) {
    // SAFETY: The caller supplies a live object cgroup.
    unsafe { bindings::rust_helper_memcg_obj_add_charged_bytes(objcg, nr_bytes) };
}

#[inline]
/// # Safety
///
/// `objcg` must be live.
unsafe fn objcg_get(objcg: *mut ObjCgroup) {
    // SAFETY: The caller supplies a live object cgroup.
    unsafe { bindings::rust_helper_memcg_obj_get(objcg) };
}

#[inline]
/// # Safety
///
/// The caller must own one reference to `objcg`.
unsafe fn objcg_put(objcg: *mut ObjCgroup) {
    // SAFETY: The caller owns one reference to the object cgroup.
    unsafe { bindings::rust_helper_memcg_obj_put(objcg) };
}

#[inline]
/// # Safety
///
/// `objcg` must be live and remain valid in the current RCU section.
unsafe fn objcg_memcg(objcg: *mut ObjCgroup) -> *mut Memcg {
    // SAFETY: The caller supplies a live object cgroup.
    unsafe { bindings::rust_helper_memcg_obj_memcg(objcg) }
}

#[inline]
/// # Safety
///
/// `memcg` and `root` must be live and remain valid in the current RCU
/// section.
unsafe fn memcg_is_descendant(memcg: *mut Memcg, root: *mut Memcg) -> bool {
    // SAFETY: The caller supplies live memory cgroups.
    unsafe { bindings::rust_helper_memcg_obj_is_descendant(memcg, root) }
}

#[inline]
fn rcu_read_lock() {
    // SAFETY: The caller pairs this operation with `rcu_read_unlock`.
    unsafe { bindings::rust_helper_memcg_obj_rcu_read_lock() };
}

#[inline]
fn rcu_read_unlock() {
    // SAFETY: This releases a read-side critical section.
    unsafe { bindings::rust_helper_memcg_obj_rcu_read_unlock() };
}

/// Attempts to consume one object charge from a locked per-CPU stock.
///
/// # Safety
///
/// `objcg` must remain live and `stock` must be the locked current-CPU stock.
#[export]
unsafe extern "C" fn rust_memcg_obj_consume_stock_locked(
    objcg: *mut ObjCgroup,
    stock: *mut ObjStock,
    requested: u32,
) -> bool {
    record(Stage::Consume);
    for slot in 0..STOCK_SLOTS {
        // SAFETY: The stock is locked and `slot` is in range.
        if unsafe { cached(stock, slot) } != objcg {
            continue;
        }
        // SAFETY: The stock is locked and `slot` is in range.
        let available = unsafe { nr_bytes(stock, slot) };
        if available < requested {
            return false;
        }
        // SAFETY: The stock is locked and `slot` is in range.
        unsafe { set_nr_bytes(stock, slot, available - requested) };
        return true;
    }

    false
}

/// # Safety
///
/// `objcg` must be live.
unsafe fn consume_stock(objcg: *mut ObjCgroup, nr_bytes: u32) -> bool {
    let stock = stock_trylock();
    if stock.is_null() {
        return false;
    }

    // SAFETY: `stock` is the locked current-CPU stock.
    let consumed = unsafe { rust_memcg_obj_consume_stock_locked(objcg, stock, nr_bytes) };
    stock_unlock();
    consumed
}

/// # Safety
///
/// `stock` must be valid and locked.
unsafe fn drain_stats(stock: *mut ObjStock) {
    // SAFETY: The caller owns the stock lock.
    let index = unsafe { stats_index(stock) };
    if index < 0 {
        return;
    }

    record(Stage::DrainStats);
    // SAFETY: The stats slot is active while the stock lock is held.
    let old = unsafe { cached(stock, index as usize) };
    // SAFETY: The active stats slot stores a valid node identifier.
    let oldpg = unsafe { node_data(stats_node(stock)) };

    // SAFETY: These fields and objects belong to the locked stock.
    let reclaimable = unsafe { reclaimable(stock) };
    if reclaimable != 0 {
        // SAFETY: The statistics slot refers to a live object cgroup and node.
        unsafe {
            account_mlstate(old, oldpg, NR_SLAB_RECLAIMABLE_B, reclaimable);
            set_reclaimable(stock, 0);
        }
    }
    // SAFETY: These fields and objects belong to the locked stock.
    let unreclaimable = unsafe { unreclaimable(stock) };
    if unreclaimable != 0 {
        // SAFETY: The statistics slot refers to a live object cgroup and node.
        unsafe {
            account_mlstate(old, oldpg, NR_SLAB_UNRECLAIMABLE_B, unreclaimable);
            set_unreclaimable(stock, 0);
        }
    }

    // SAFETY: The caller owns the stock lock.
    unsafe {
        set_stats_index(stock, -1);
        set_stats_node(stock, NUMA_NO_NODE);
    }
}

/// # Safety
///
/// `stock` must be valid and locked, and `slot` must be in range.
unsafe fn drain_slot(stock: *mut ObjStock, slot: usize) {
    // SAFETY: The caller owns the stock lock and `slot` is in range.
    let old = unsafe { cached(stock, slot) };
    if old.is_null() {
        return;
    }

    record(Stage::DrainSlot);
    // SAFETY: The caller owns the stock lock and the slot is live.
    let bytes = unsafe { nr_bytes(stock, slot) };
    if bytes != 0 {
        let pages = bytes >> PAGE_SHIFT;
        let remainder = bytes & (PAGE_SIZE - 1);

        if pages != 0 {
            record(Stage::UnchargePages);
            // SAFETY: The cached object cgroup owns the charge.
            unsafe { uncharge_kmem(old, pages) };
        }
        // SAFETY: The cached object cgroup remains referenced by this slot.
        unsafe { add_charged_bytes(old, remainder) };
        // SAFETY: The caller owns the stock lock and `slot` is in range.
        unsafe { set_nr_bytes(stock, slot, 0) };
    }

    // SAFETY: The caller owns the stock lock.
    if unsafe { stats_index(stock) } == slot as c_int {
        // SAFETY: The caller owns the stock lock.
        unsafe { drain_stats(stock) };
    }

    // SAFETY: The slot owns one object-cgroup reference.
    unsafe {
        set_cached(stock, slot, core::ptr::null_mut());
        objcg_put(old);
    }
}

/// Drains every object-charge stock slot.
///
/// # Safety
///
/// `stock` must be locked or targeted exclusively by a CPU hotplug callback.
#[export]
unsafe extern "C" fn rust_memcg_obj_drain_stock(stock: *mut ObjStock) {
    record(Stage::Drain);
    for slot in 0..STOCK_SLOTS {
        // SAFETY: The caller provides exclusive access to `stock`.
        unsafe { drain_slot(stock, slot) };
    }
}

/// Checks whether a stock contains accounting for a memory-cgroup subtree.
///
/// # Safety
///
/// `stock` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn rust_memcg_obj_stock_flush_required(
    stock: *mut ObjStock,
    root: *mut Memcg,
) -> bool {
    record(Stage::FlushCheck);
    let mut flush = false;

    rcu_read_lock();
    for slot in 0..STOCK_SLOTS {
        // SAFETY: The stock remains live and the slot is in range.
        let objcg = unsafe { cached(stock, slot) };
        if objcg.is_null() {
            continue;
        }
        // SAFETY: `objcg` remains referenced by the stock slot.
        let memcg = unsafe { objcg_memcg(objcg) };
        // SAFETY: Both memory cgroups remain valid in the RCU critical section.
        if !memcg.is_null() && unsafe { memcg_is_descendant(memcg, root) } {
            flush = true;
            break;
        }
    }
    rcu_read_unlock();

    flush
}

/// Refills one object-charge stock while its lock is held.
///
/// # Safety
///
/// `objcg` must remain live. `stock` must be null or the locked current-CPU
/// stock. `remainder` must point to writable storage.
#[export]
unsafe extern "C" fn rust_memcg_obj_refill_stock_locked(
    objcg: *mut ObjCgroup,
    stock: *mut ObjStock,
    requested: u32,
    mut allow_uncharge: bool,
) {
    record(Stage::Refill);
    let mut pages = 0;
    let mut bytes = requested;

    if stock.is_null() {
        pages = bytes >> PAGE_SHIFT;
        bytes &= PAGE_SIZE - 1;
        // SAFETY: The object cgroup remains live.
        unsafe { add_charged_bytes(objcg, bytes) };
    } else {
        let mut slot = None;
        let mut empty_slot = None;

        for index in 0..STOCK_SLOTS {
            // SAFETY: The stock is locked and `index` is in range.
            let cached = unsafe { cached(stock, index) };
            if cached.is_null() {
                if empty_slot.is_none() {
                    empty_slot = Some(index);
                }
                continue;
            }
            if cached == objcg {
                slot = Some(index);
                break;
            }
        }

        let slot = if let Some(slot) = slot {
            // SAFETY: The stock is locked and `slot` is in range.
            bytes = bytes.wrapping_add(unsafe { nr_bytes(stock, slot) });
            slot
        } else {
            let slot = if let Some(slot) = empty_slot {
                slot
            } else {
                // SAFETY: The caller owns the stock lock.
                let slot = unsafe { drain_idx(stock) } as usize;
                let next = if slot + 1 == STOCK_SLOTS { 0 } else { slot + 1 };
                // SAFETY: The caller owns the stock lock.
                unsafe { set_drain_idx(stock, next as u32) };
                // SAFETY: The selected slot is owned by this locked stock.
                unsafe { drain_slot(stock, slot) };
                slot
            };

            // SAFETY: The object cgroup remains live and gains a stock reference.
            unsafe { objcg_get(objcg) };
            bytes = {
                // SAFETY: The object cgroup remains live.
                let charged = unsafe { charged_bytes(objcg) };
                if charged != 0 {
                    // SAFETY: This atomically transfers the centralized bytes.
                    unsafe { xchg_charged_bytes(objcg) }
                } else {
                    0
                }
            };
            // SAFETY: The stock is locked and `slot` is in range.
            unsafe { set_cached(stock, slot, objcg) };
            bytes = bytes.wrapping_add(requested);
            allow_uncharge = true;
            slot
        };

        let should_uncharge = (allow_uncharge && bytes > PAGE_SIZE) || bytes > U16_MAX;
        if should_uncharge {
            pages = bytes >> PAGE_SHIFT;
            bytes &= PAGE_SIZE - 1;
        }
        // SAFETY: The stock is locked and `slot` is in range.
        unsafe { set_nr_bytes(stock, slot, bytes) };
    }

    if pages != 0 {
        record(Stage::UnchargePages);
        // SAFETY: The object cgroup owns the excess page charges.
        unsafe { uncharge_pages(objcg, pages) };
    }
}

/// # Safety
///
/// `objcg` must be live.
unsafe fn refill_stock(objcg: *mut ObjCgroup, nr_bytes: u32, allow_uncharge: bool) {
    let stock = stock_trylock();
    // SAFETY: The stock is null or locked by this task.
    unsafe { rust_memcg_obj_refill_stock_locked(objcg, stock, nr_bytes, allow_uncharge) };
    if !stock.is_null() {
        stock_unlock();
    }
}

/// Charges one page-aligned object size and returns unused remainder bytes.
///
/// # Safety
///
/// `objcg` must remain live and `remainder` must point to writable storage.
#[export]
unsafe extern "C" fn rust_memcg_obj_charge_rounded(
    objcg: *mut ObjCgroup,
    gfp: u32,
    size: usize,
    remainder: *mut usize,
) -> c_int {
    record(Stage::ChargePages);
    if injected_failure(Stage::ChargePages) {
        return -(bindings::EAGAIN as c_int);
    }

    let size = size as u32;
    let charge_size = size.wrapping_add(PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    // SAFETY: The object cgroup remains live for the page charge.
    let result = unsafe { charge_pages(objcg, gfp, charge_size >> PAGE_SHIFT) };
    if result == 0 {
        // SAFETY: The caller supplied writable remainder storage.
        unsafe { *remainder = (charge_size - size) as usize };
    }

    result
}

/// Charges an object to a memory cgroup.
///
/// # Safety
///
/// `objcg` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn obj_cgroup_charge(objcg: *mut ObjCgroup, gfp: u32, size: usize) -> c_int {
    if objcg.is_null() {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The object cgroup remains live.
    if unsafe { consume_stock(objcg, size as u32) } {
        record(Stage::Done);
        return 0;
    }

    let mut remainder = 0;
    // SAFETY: The object cgroup remains live and stash state is writable.
    let result = unsafe { rust_memcg_obj_charge_rounded(objcg, gfp, size, &mut remainder) };
    if result == 0 && remainder != 0 {
        // SAFETY: The successful page charge leaves valid remainder accounting.
        unsafe { refill_stock(objcg, remainder as u32, false) };
    }
    record(Stage::Done);
    result
}

/// Uncharges object bytes from a memory cgroup.
///
/// # Safety
///
/// `objcg` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn obj_cgroup_uncharge(objcg: *mut ObjCgroup, size: usize) {
    if objcg.is_null() {
        return;
    }

    // SAFETY: The object cgroup remains live.
    unsafe { refill_stock(objcg, size as u32, true) };
    record(Stage::Done);
}

fn account_stock_direct(objcg: *mut ObjCgroup, nr: c_int, pgdat: *mut Pgdata, idx: NodeStat) {
    if nr != 0 {
        // SAFETY: The caller supplied a live object cgroup and node.
        unsafe { account_mlstate(objcg, pgdat, idx, nr) };
    }
}

/// Folds object slab statistics into one locked stock slot.
///
/// # Safety
///
/// `objcg` and `pgdat` must remain live. `stock` must be null or the locked
/// current-CPU stock.
#[export]
unsafe extern "C" fn rust_memcg_obj_account_stock(
    objcg: *mut ObjCgroup,
    stock: *mut ObjStock,
    nr: c_int,
    pgdat: *mut Pgdata,
    idx: NodeStat,
) {
    record(Stage::Account);
    if stock.is_null() {
        account_stock_direct(objcg, nr, pgdat, idx);
        return;
    }

    let mut matching = None;
    for slot in 0..STOCK_SLOTS {
        // SAFETY: The stock is locked and `slot` is in range.
        if unsafe { cached(stock, slot) } == objcg {
            matching = Some(slot);
            break;
        }
    }
    let Some(slot) = matching else {
        account_stock_direct(objcg, nr, pgdat, idx);
        return;
    };

    // SAFETY: The stock is locked.
    let index = unsafe { stats_index(stock) };
    // SAFETY: The caller guarantees that `pgdat` is live.
    let requested_node = unsafe { (*pgdat).node_id };
    if index < 0 {
        // SAFETY: The stock is locked and `pgdat` is live.
        unsafe {
            set_stats_index(stock, slot as c_int);
            set_stats_node(stock, requested_node);
        }
    } else {
        // SAFETY: The active stats slot is valid while the stock is locked.
        let recorded_node = unsafe { stats_node(stock) };
        if index as usize != slot || recorded_node != requested_node {
            // SAFETY: The active stats slot still owns a live object cgroup.
            let old = unsafe { cached(stock, index as usize) };
            // SAFETY: The recorded node identifier is valid while locked.
            let oldpg = unsafe { node_data(recorded_node) };
            // SAFETY: These fields and objects belong to the locked stock.
            let old_reclaimable = unsafe { reclaimable(stock) };
            if old_reclaimable != 0 {
                // SAFETY: The cached statistics refer to a live object and node.
                unsafe {
                    account_mlstate(old, oldpg, NR_SLAB_RECLAIMABLE_B, old_reclaimable);
                    set_reclaimable(stock, 0);
                }
            }
            // SAFETY: These fields and objects belong to the locked stock.
            let old_unreclaimable = unsafe { unreclaimable(stock) };
            if old_unreclaimable != 0 {
                // SAFETY: The cached statistics refer to a live object and node.
                unsafe {
                    account_mlstate(old, oldpg, NR_SLAB_UNRECLAIMABLE_B, old_unreclaimable);
                    set_unreclaimable(stock, 0);
                }
            }
            // SAFETY: The stock is locked and `requested_node` was recorded
            // from a live node.
            unsafe {
                set_stats_index(stock, slot as c_int);
                set_stats_node(stock, requested_node);
            }
        }
    }

    let old_bytes = if idx == NR_SLAB_RECLAIMABLE_B {
        // SAFETY: The stock is locked.
        unsafe { reclaimable(stock) }
    } else {
        // SAFETY: The stock is locked.
        unsafe { unreclaimable(stock) }
    };
    let mut combined = nr.wrapping_add(old_bytes);
    let magnitude = combined.unsigned_abs();
    if magnitude <= i16::MAX as u32 && (old_bytes == 0 || magnitude <= PAGE_SIZE) {
        if idx == NR_SLAB_RECLAIMABLE_B {
            // SAFETY: The stock is locked.
            unsafe { set_reclaimable(stock, combined) };
        } else {
            // SAFETY: The stock is locked.
            unsafe { set_unreclaimable(stock, combined) };
        }
        combined = 0;
    } else if idx == NR_SLAB_RECLAIMABLE_B {
        // SAFETY: The stock is locked.
        unsafe { set_reclaimable(stock, 0) };
    } else {
        // SAFETY: The stock is locked.
        unsafe { set_unreclaimable(stock, 0) };
    }

    account_stock_direct(objcg, combined, pgdat, idx);
}

#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_memcg_obj_charge_state_test_reset() {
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

#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_memcg_obj_charge_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_memcg_obj_charge_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_MEMCG_OBJ_CHARGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_memcg_obj_charge_state_test_fail_next(stage: c_uint) {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    EXPECTED_TASK.store(current, Ordering::Release);
    NEXT_FAILURE.store(stage, Ordering::Release);
}
