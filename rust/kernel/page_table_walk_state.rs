// SPDX-License-Identifier: GPL-2.0

//! Direct production entries for page-table range walks.
//!
//! Rust owns range bounds, hierarchy selection, callback dispatch, action
//! transitions, error propagation, and lock-state selection. C retains the
//! architecture page-table layout and primitives, PTE mapping, allocation,
//! huge-page splitting, locking, and hugetlb operations.

use crate::bindings;
use crate::ffi::{c_int, c_ulong, c_void};
use core::cmp;
use core::mem::MaybeUninit;
use core::ptr;
#[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

const PAGE_BYTES: c_ulong = bindings::PAGE_SIZE as c_ulong;
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const ACTION_SUBTREE: bindings::page_walk_action = bindings::page_walk_action_ACTION_SUBTREE;
const ACTION_CONTINUE: bindings::page_walk_action = bindings::page_walk_action_ACTION_CONTINUE;
const ACTION_AGAIN: bindings::page_walk_action = bindings::page_walk_action_ACTION_AGAIN;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    RangeUnsafe = 1,
    Range = 2,
    Kernel = 3,
    KernelLockless = 4,
    RangeDebug = 5,
    VmaRangeUnsafe = 6,
    VmaRange = 7,
    Vma = 8,
    Mapping = 9,
}

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Complete = 1,
}

#[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 9;
#[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 2;
#[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
static FAIL_NEXT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: Stage) {
    #[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
    {
        let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage);
    }
}

#[inline]
fn inject_failure(entry: Entry) -> bool {
    #[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
    {
        if FAIL_NEXT
            .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    #[cfg(not(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST))]
    let _ = entry;

    false
}

#[inline]
fn enter(entry: Entry) -> bool {
    record(entry, Stage::Entry);
    inject_failure(entry)
}

#[inline]
fn leave(entry: Entry) {
    record(entry, Stage::Complete);
}

#[inline]
/// Applies the architecture's folded-level mapping to a nominal depth.
///
/// # Safety
///
/// `depth` must be a page-table depth selected by this module.
unsafe fn real_depth(depth: c_int) -> c_int {
    // SAFETY: The depth is an architecture level selected by the caller.
    unsafe { bindings::rust_helper_page_table_walk_real_depth(depth) }
}

#[inline]
/// Checks that an operation set cannot install page-table entries.
///
/// # Safety
///
/// `ops` must be null or point to a readable `mm_walk_ops` object.
unsafe fn check_ops_safe(ops: *const bindings::mm_walk_ops) -> bool {
    if ops.is_null() {
        return false;
    }

    // SAFETY: `ops` is non-null and describes a complete walk operation set.
    unsafe { (*ops).install_pte.is_none() }
}

/// Walks one PTE page after its mapping and lock span have been established.
///
/// # Safety
///
/// `pte` must point to the first entry for `addr`, `end` must not precede
/// `addr`, and `walk` must contain valid operation and MM pointers.
unsafe fn walk_pte_range_inner(
    mut pte: *mut bindings::pte_t,
    mut addr: c_ulong,
    end: c_ulong,
    walk: *mut bindings::mm_walk,
) -> c_int {
    // SAFETY: The caller supplies a complete walk operation set.
    let ops = unsafe { (*walk).ops };

    loop {
        // SAFETY: `ops` belongs to the active walk.
        let install_pte = unsafe { (*ops).install_pte };
        // SAFETY: `pte` identifies a mapped PTE slot.
        let empty = unsafe { bindings::rust_helper_page_table_walk_pte_slot_empty(pte) };
        let mut handled = false;

        if empty {
            if let Some(install_pte) = install_pte {
                let next = addr.wrapping_add(PAGE_BYTES);
                let mut new_pte = MaybeUninit::<bindings::pte_t>::uninit();

                // SAFETY: The callback receives the selected range and
                // writable storage for the replacement entry.
                let err = unsafe { install_pte(addr, next, new_pte.as_mut_ptr(), walk) };
                if err != 0 {
                    return err;
                }

                // SAFETY: A successful install callback initialized
                // `new_pte`.
                let value = unsafe { new_pte.assume_init() };
                // SAFETY: The caller supplied a valid MM and protected PTE
                // slot.
                unsafe {
                    bindings::rust_helper_page_table_walk_set_pte_at((*walk).mm, addr, pte, value);
                }

                // SAFETY: The diagnostic and cache update operate on this
                // walk.
                let no_vma = unsafe { (*walk).no_vma };
                // SAFETY: The helper performs the retained no-VMA
                // diagnostic.
                let warned =
                    unsafe { bindings::rust_helper_page_table_walk_warn_on_no_vma(no_vma) };
                if !warned {
                    // SAFETY: A VMA-backed walk supplies the matching VMA.
                    unsafe {
                        bindings::rust_helper_page_table_walk_update_mmu_cache(
                            (*walk).vma,
                            addr,
                            pte,
                        );
                    }
                }
                handled = true;
            }
        }

        if !handled {
            // SAFETY: `ops` belongs to the active walk.
            let Some(pte_entry) = (unsafe { (*ops).pte_entry }) else {
                return EINVAL;
            };
            let next = addr.wrapping_add(PAGE_BYTES);
            // SAFETY: The callback receives the protected PTE slot and range.
            let err = unsafe { pte_entry(pte, addr, next, walk) };
            if err != 0 {
                return err;
            }
        }

        if addr >= end.wrapping_sub(PAGE_BYTES) {
            break;
        }
        addr = addr.wrapping_add(PAGE_BYTES);
        // SAFETY: `addr` remains within the PTE page described by the caller.
        pte = unsafe { pte.add(1) };
    }

    0
}

/// Selects and walks one PTE page.
///
/// # Safety
///
/// `pmd` must identify the current PMD slot for the range, and `walk` must
/// contain valid operation and MM pointers.
unsafe fn walk_pte_range(
    pmd: *mut bindings::pmd_t,
    addr: c_ulong,
    end: c_ulong,
    walk: *mut bindings::mm_walk,
) -> c_int {
    // SAFETY: The caller supplies a complete walk state.
    let no_vma = unsafe { (*walk).no_vma };
    let pte;

    if no_vma {
        // SAFETY: The caller supplies a valid MM pointer.
        let mm = unsafe { (*walk).mm };
        let init_mm = ptr::eq(mm.cast_const(), ptr::addr_of!(bindings::init_mm));
        // SAFETY: The helper reads the architecture user-address limit.
        let kernel_addr = unsafe { bindings::rust_helper_page_table_walk_is_kernel_addr(addr) };

        // SAFETY: The selected mapping primitive matches the MM and address.
        pte = unsafe {
            if init_mm || kernel_addr {
                bindings::rust_helper_page_table_walk_pte_offset_kernel(pmd, addr)
            } else {
                bindings::rust_helper_page_table_walk_pte_offset_map(pmd, addr)
            }
        };

        if !pte.is_null() {
            // SAFETY: `pte` is mapped for the complete requested range.
            let err = unsafe { walk_pte_range_inner(pte, addr, end, walk) };
            if !init_mm && !kernel_addr {
                // SAFETY: The user mapping above established the matching
                // unmap obligation.
                unsafe {
                    bindings::rust_helper_page_table_walk_pte_unmap(pte);
                }
            }
            return err;
        }
    } else {
        // SAFETY: The helper acquires the PTE mapping and its page-table lock.
        let map = unsafe {
            bindings::rust_helper_page_table_walk_pte_offset_map_lock((*walk).mm, pmd, addr)
        };
        pte = map.pte;

        if !pte.is_null() {
            // SAFETY: `pte` is mapped and protected for the requested range.
            let err = unsafe { walk_pte_range_inner(pte, addr, end, walk) };
            // SAFETY: The mapping helper acquired `map.ptl` and mapping `pte`.
            unsafe {
                bindings::rust_helper_page_table_walk_pte_unmap_unlock(pte, map.ptl);
            }
            return err;
        }
    }

    if pte.is_null() {
        // SAFETY: The current walk owns its action state.
        unsafe { (*walk).action = ACTION_AGAIN };
    }

    0
}

/// Walks all PMD entries in a PUD slot.
///
/// # Safety
///
/// `pud` must identify the current PUD slot and `walk` must contain a valid
/// protected walk state.
unsafe fn walk_pmd_range(
    pud: *mut bindings::pud_t,
    mut addr: c_ulong,
    end: c_ulong,
    walk: *mut bindings::mm_walk,
) -> c_int {
    // SAFETY: The helper snapshots and classifies the retained PUD entry.
    if !unsafe { bindings::rust_helper_page_table_walk_pud_points_to_table(pud) } {
        // SAFETY: The current walk owns its action state.
        unsafe { (*walk).action = ACTION_AGAIN };
        return 0;
    }

    // SAFETY: The caller supplies a complete walk state.
    let ops = unsafe { (*walk).ops };
    // SAFETY: `ops` belongs to the active walk.
    let has_handler = unsafe { (*ops).pte_entry.is_some() };
    // SAFETY: `ops` belongs to the active walk.
    let has_install = unsafe { (*ops).install_pte.is_some() };
    // SAFETY: The depth is the fixed architecture PMD level.
    let depth = unsafe { real_depth(3) };
    // SAFETY: The helper resolves the PMD table for this protected PUD.
    let mut pmd = unsafe { bindings::rust_helper_page_table_walk_pmd_offset(pud, addr) };

    loop {
        // SAFETY: The helper computes the architecture PMD range boundary.
        let next = unsafe { bindings::rust_helper_page_table_walk_pmd_addr_end(addr, end) };
        loop {
            // SAFETY: The current walk owns its action state.
            unsafe { (*walk).action = ACTION_SUBTREE };

            // SAFETY: `pmd` identifies the current protected PMD slot.
            if unsafe { bindings::rust_helper_page_table_walk_pmd_none(pmd) } {
                if has_install {
                    // SAFETY: The caller permits PTE installation.
                    let err =
                        unsafe { bindings::rust_helper_page_table_walk_alloc_pte((*walk).mm, pmd) };
                    if err != 0 {
                        return err;
                    }
                } else {
                    // SAFETY: `ops` belongs to the active walk.
                    if let Some(pte_hole) = unsafe { (*ops).pte_hole } {
                        // SAFETY: The callback receives the complete PMD hole.
                        let err = unsafe { pte_hole(addr, next, depth, walk) };
                        if err != 0 {
                            return err;
                        }
                    }
                    break;
                }
            }

            // SAFETY: `ops` belongs to the active walk.
            if let Some(pmd_entry) = unsafe { (*ops).pmd_entry } {
                // SAFETY: The callback receives the protected PMD slot.
                let err = unsafe { pmd_entry(pmd, addr, next, walk) };
                if err != 0 {
                    return err;
                }
            }

            // SAFETY: The current walk owns its action state.
            let action = unsafe { (*walk).action };
            if action == ACTION_AGAIN {
                continue;
            }
            if action == ACTION_CONTINUE {
                break;
            }

            if !has_handler {
                if !has_install {
                    break;
                }

                // SAFETY: The predicates inspect this PMD slot.
                let present = unsafe { bindings::rust_helper_page_table_walk_pmd_present(pmd) };
                // SAFETY: The predicate inspects this PMD slot.
                let trans_huge =
                    unsafe { bindings::rust_helper_page_table_walk_pmd_trans_huge(pmd) };
                if present && trans_huge {
                    break;
                }
            }

            // SAFETY: The current walk state owns the optional VMA pointer.
            let vma = unsafe { (*walk).vma };
            if !vma.is_null() {
                // SAFETY: Splitting retains VMA, PMD, and range ownership.
                unsafe {
                    bindings::rust_helper_page_table_walk_split_huge_pmd(vma, pmd, addr);
                }
            } else {
                // SAFETY: The predicates inspect this PMD slot.
                let leaf = unsafe { bindings::rust_helper_page_table_walk_pmd_leaf(pmd) };
                // SAFETY: The predicate inspects this PMD slot.
                let present = unsafe { bindings::rust_helper_page_table_walk_pmd_present(pmd) };
                if leaf || !present {
                    break;
                }
            }

            // SAFETY: The lower range is protected by the walk contract.
            let err = unsafe { walk_pte_range(pmd, addr, next, walk) };
            if err != 0 {
                return err;
            }

            // SAFETY: The current walk owns its action state.
            if unsafe { (*walk).action } == ACTION_AGAIN {
                continue;
            }

            break;
        }

        if next == end {
            break;
        }
        addr = next;
        // SAFETY: The requested range still selects the next PMD slot.
        pmd = unsafe { pmd.add(1) };
    }

    0
}

/// Walks all PUD entries in a P4D slot.
///
/// # Safety
///
/// `p4d` must identify the current P4D slot and `walk` must contain a valid
/// protected walk state.
unsafe fn walk_pud_range(
    p4d: *mut bindings::p4d_t,
    mut addr: c_ulong,
    end: c_ulong,
    walk: *mut bindings::mm_walk,
) -> c_int {
    // SAFETY: The caller supplies a complete walk state.
    let ops = unsafe { (*walk).ops };
    // SAFETY: `ops` belongs to the active walk.
    let has_handler = unsafe { (*ops).pmd_entry.is_some() || (*ops).pte_entry.is_some() };
    // SAFETY: `ops` belongs to the active walk.
    let has_install = unsafe { (*ops).install_pte.is_some() };
    // SAFETY: The depth is the fixed architecture PUD level.
    let depth = unsafe { real_depth(2) };
    // SAFETY: The helper resolves the PUD slot from this P4D entry.
    let mut pud = unsafe { bindings::rust_helper_page_table_walk_pud_offset(p4d, addr) };

    loop {
        // SAFETY: The helper computes the architecture PUD range boundary.
        let next = unsafe { bindings::rust_helper_page_table_walk_pud_addr_end(addr, end) };
        loop {
            // SAFETY: The current walk owns its action state.
            unsafe { (*walk).action = ACTION_SUBTREE };

            // SAFETY: The predicate inspects this protected PUD slot.
            if unsafe { bindings::rust_helper_page_table_walk_pud_none(pud) } {
                if has_install {
                    // SAFETY: The caller permits PTE installation.
                    let err = unsafe {
                        bindings::rust_helper_page_table_walk_alloc_pmd((*walk).mm, pud, addr)
                    };
                    if err != 0 {
                        return err;
                    }
                } else {
                    // SAFETY: `ops` belongs to the active walk.
                    if let Some(pte_hole) = unsafe { (*ops).pte_hole } {
                        // SAFETY: The callback receives the complete PUD hole.
                        let err = unsafe { pte_hole(addr, next, depth, walk) };
                        if err != 0 {
                            return err;
                        }
                    }
                    break;
                }
            }

            // SAFETY: `ops` belongs to the active walk.
            if let Some(pud_entry) = unsafe { (*ops).pud_entry } {
                // SAFETY: The callback receives the protected PUD slot.
                let err = unsafe { pud_entry(pud, addr, next, walk) };
                if err != 0 {
                    return err;
                }
            }

            // SAFETY: The current walk owns its action state.
            let action = unsafe { (*walk).action };
            if action == ACTION_AGAIN {
                continue;
            }
            if action == ACTION_CONTINUE {
                break;
            }

            if !has_handler {
                if !has_install {
                    break;
                }

                // SAFETY: The predicate inspects this PUD slot.
                let present = unsafe { bindings::rust_helper_page_table_walk_pud_present(pud) };
                // SAFETY: The predicate inspects this PUD slot.
                let trans_huge =
                    unsafe { bindings::rust_helper_page_table_walk_pud_trans_huge(pud) };
                if present && trans_huge {
                    break;
                }
            }

            // SAFETY: The current walk state owns the optional VMA pointer.
            let vma = unsafe { (*walk).vma };
            if !vma.is_null() {
                // SAFETY: Splitting retains VMA, PUD, and range ownership.
                unsafe {
                    bindings::rust_helper_page_table_walk_split_huge_pud(vma, pud, addr);
                }
            } else {
                // SAFETY: The predicate inspects this PUD slot.
                let leaf = unsafe { bindings::rust_helper_page_table_walk_pud_leaf(pud) };
                // SAFETY: The predicate inspects this PUD slot.
                let present = unsafe { bindings::rust_helper_page_table_walk_pud_present(pud) };
                if leaf || !present {
                    break;
                }
            }

            // SAFETY: The lower range is protected by the walk contract.
            let err = unsafe { walk_pmd_range(pud, addr, next, walk) };
            if err != 0 {
                return err;
            }

            // SAFETY: The current walk owns its action state.
            if unsafe { (*walk).action } == ACTION_AGAIN {
                continue;
            }

            break;
        }

        if next == end {
            break;
        }
        addr = next;
        // SAFETY: The requested range still selects the next PUD slot.
        pud = unsafe { pud.add(1) };
    }

    0
}

/// Walks all P4D entries in a PGD slot.
///
/// # Safety
///
/// `pgd` must identify the current PGD slot and `walk` must contain a valid
/// walk state whose MM remains protected by the caller.
unsafe fn walk_p4d_range(
    pgd: *mut bindings::pgd_t,
    mut addr: c_ulong,
    end: c_ulong,
    walk: *mut bindings::mm_walk,
) -> c_int {
    // SAFETY: The caller supplies a complete walk state.
    let ops = unsafe { (*walk).ops };
    // SAFETY: `ops` belongs to the active walk.
    let has_handler = unsafe {
        (*ops).pud_entry.is_some() || (*ops).pmd_entry.is_some() || (*ops).pte_entry.is_some()
    };
    // SAFETY: `ops` belongs to the active walk.
    let has_install = unsafe { (*ops).install_pte.is_some() };
    // SAFETY: The depth is the fixed architecture P4D level.
    let depth = unsafe { real_depth(1) };
    // SAFETY: The helper resolves the P4D slot from this PGD entry.
    let mut p4d = unsafe { bindings::rust_helper_page_table_walk_p4d_offset(pgd, addr) };

    loop {
        // SAFETY: The helper computes the architecture P4D range boundary.
        let next = unsafe { bindings::rust_helper_page_table_walk_p4d_addr_end(addr, end) };
        // SAFETY: The helper reads or clears this PGD's P4D entry.
        let empty = unsafe { bindings::rust_helper_page_table_walk_p4d_none_or_clear_bad(p4d) };

        if empty {
            let err = if has_install {
                // SAFETY: The caller permits PTE installation.
                unsafe { bindings::rust_helper_page_table_walk_alloc_pud((*walk).mm, p4d, addr) }
            } else {
                // SAFETY: `ops` belongs to the active walk.
                let Some(pte_hole) = (unsafe { (*ops).pte_hole }) else {
                    if next == end {
                        break;
                    }
                    addr = next;
                    // SAFETY: The range still selects the next P4D slot.
                    p4d = unsafe { p4d.add(1) };
                    continue;
                };
                // SAFETY: The callback receives the complete P4D hole.
                unsafe { pte_hole(addr, next, depth, walk) }
            };
            if err != 0 {
                return err;
            }
            if !has_install {
                if next == end {
                    break;
                }
                addr = next;
                // SAFETY: The range still selects the next P4D slot.
                p4d = unsafe { p4d.add(1) };
                continue;
            }
        }

        // SAFETY: `ops` belongs to the active walk.
        if let Some(p4d_entry) = unsafe { (*ops).p4d_entry } {
            // SAFETY: The callback receives the protected P4D slot.
            let err = unsafe { p4d_entry(p4d, addr, next, walk) };
            if err != 0 {
                return err;
            }
        }

        if has_handler || has_install {
            // SAFETY: The lower range is protected by the walk contract.
            let err = unsafe { walk_pud_range(p4d, addr, next, walk) };
            if err != 0 {
                return err;
            }
        }

        if next == end {
            break;
        }
        addr = next;
        // SAFETY: The requested range still selects the next P4D slot.
        p4d = unsafe { p4d.add(1) };
    }

    0
}

/// Walks all PGD entries in the requested range.
///
/// # Safety
///
/// `walk` must contain a valid MM or explicit PGD root and a protected walk
/// state.
unsafe fn walk_pgd_range(mut addr: c_ulong, end: c_ulong, walk: *mut bindings::mm_walk) -> c_int {
    // SAFETY: The caller supplies a complete walk state.
    let ops = unsafe { (*walk).ops };
    // SAFETY: `ops` belongs to the active walk.
    let has_handler = unsafe {
        (*ops).p4d_entry.is_some()
            || (*ops).pud_entry.is_some()
            || (*ops).pmd_entry.is_some()
            || (*ops).pte_entry.is_some()
    };
    // SAFETY: `ops` belongs to the active walk.
    let has_install = unsafe { (*ops).install_pte.is_some() };
    // SAFETY: The current walk owns its root pointer.
    let root = unsafe { (*walk).pgd };
    // SAFETY: The helper resolves the selected root or MM PGD.
    let mut pgd = unsafe {
        if root.is_null() {
            bindings::rust_helper_page_table_walk_pgd_offset((*walk).mm, addr)
        } else {
            bindings::rust_helper_page_table_walk_pgd_from_root(root, addr)
        }
    };

    loop {
        // SAFETY: The helper computes the architecture PGD range boundary.
        let next = unsafe { bindings::rust_helper_page_table_walk_pgd_addr_end(addr, end) };
        // SAFETY: The helper reads or clears this PGD entry.
        let empty = unsafe { bindings::rust_helper_page_table_walk_pgd_none_or_clear_bad(pgd) };

        if empty {
            let err = if has_install {
                // SAFETY: The caller permits PTE installation.
                unsafe { bindings::rust_helper_page_table_walk_alloc_p4d((*walk).mm, pgd, addr) }
            } else {
                // SAFETY: `ops` belongs to the active walk.
                let Some(pte_hole) = (unsafe { (*ops).pte_hole }) else {
                    if next == end {
                        break;
                    }
                    addr = next;
                    // SAFETY: The range still selects the next PGD slot.
                    pgd = unsafe { pgd.add(1) };
                    continue;
                };
                // SAFETY: The callback receives the complete PGD hole.
                unsafe { pte_hole(addr, next, 0, walk) }
            };
            if err != 0 {
                return err;
            }
            if !has_install {
                if next == end {
                    break;
                }
                addr = next;
                // SAFETY: The range still selects the next PGD slot.
                pgd = unsafe { pgd.add(1) };
                continue;
            }
        }

        // SAFETY: `ops` belongs to the active walk.
        if let Some(pgd_entry) = unsafe { (*ops).pgd_entry } {
            // SAFETY: The callback receives the protected PGD slot.
            let err = unsafe { pgd_entry(pgd, addr, next, walk) };
            if err != 0 {
                return err;
            }
        }

        if has_handler || has_install {
            // SAFETY: The lower range is protected by the walk contract.
            let err = unsafe { walk_p4d_range(pgd, addr, next, walk) };
            if err != 0 {
                return err;
            }
        }

        if next == end {
            break;
        }
        addr = next;
        // SAFETY: The requested range still selects the next PGD slot.
        pgd = unsafe { pgd.add(1) };
    }

    0
}

#[cfg(CONFIG_HUGETLB_PAGE)]
/// Walks a hugetlb VMA range.
///
/// # Safety
///
/// `walk` must contain a valid hugetlb VMA and protected walk state.
unsafe fn walk_hugetlb_range(
    mut addr: c_ulong,
    end: c_ulong,
    walk: *mut bindings::mm_walk,
) -> c_int {
    // SAFETY: The caller supplies a hugetlb-backed walk state.
    let vma = unsafe { (*walk).vma };
    // SAFETY: `walk` contains its operation set.
    let ops = unsafe { (*walk).ops };
    // SAFETY: The helpers read the retained hugetlb VMA geometry.
    let hmask = unsafe { bindings::rust_helper_page_table_walk_hugetlb_vma_mask(vma) };
    // SAFETY: The helper reads the retained hugetlb page size.
    let size = unsafe { bindings::rust_helper_page_table_walk_hugetlb_vma_size(vma) };
    let mut err = 0;

    // SAFETY: The retained VMA read lock owns the hugetlb entries below.
    unsafe {
        bindings::rust_helper_page_table_walk_hugetlb_vma_lock_read(vma);
    }

    loop {
        let boundary = (addr & hmask).wrapping_add(size);
        let next = cmp::min(boundary, end);
        // SAFETY: The helper looks up the entry under the hugetlb VMA lock.
        let pte =
            unsafe { bindings::rust_helper_page_table_walk_hugetlb_walk(vma, addr & hmask, size) };

        if !pte.is_null() {
            // SAFETY: `ops` belongs to the active hugetlb walk.
            if let Some(hugetlb_entry) = unsafe { (*ops).hugetlb_entry } {
                // SAFETY: The callback receives the protected hugetlb entry.
                err = unsafe { hugetlb_entry(pte, hmask, addr, next, walk) };
            } else {
                err = EINVAL;
            }
        } else {
            // SAFETY: `ops` belongs to the active hugetlb walk.
            if let Some(pte_hole) = unsafe { (*ops).pte_hole } {
                // SAFETY: The callback receives the complete hugetlb hole.
                err = unsafe { pte_hole(addr, next, -1, walk) };
            }
        }

        if err != 0 {
            break;
        }
        if next == end {
            break;
        }
        addr = next;
    }

    // SAFETY: The matching read lock was acquired above.
    unsafe {
        bindings::rust_helper_page_table_walk_hugetlb_vma_unlock_read(vma);
    }
    err
}

#[cfg(not(CONFIG_HUGETLB_PAGE))]
unsafe fn walk_hugetlb_range(addr: c_ulong, end: c_ulong, walk: *mut bindings::mm_walk) -> c_int {
    let _ = (addr, end, walk);
    0
}

/// Applies the caller's VMA filter before walking page tables.
///
/// # Safety
///
/// `walk` must contain a valid VMA, operation set, and MM.
unsafe fn walk_page_test(start: c_ulong, end: c_ulong, walk: *mut bindings::mm_walk) -> c_int {
    // SAFETY: The caller supplies a VMA-backed walk state.
    let vma = unsafe { (*walk).vma };
    // SAFETY: The caller supplies a complete operation set.
    let ops = unsafe { (*walk).ops };

    // SAFETY: `ops` belongs to the active walk.
    if let Some(test_walk) = unsafe { (*ops).test_walk } {
        // SAFETY: The callback receives the complete VMA range.
        return unsafe { test_walk(start, end, walk) };
    }

    // SAFETY: The helper tests the retained VMA flags.
    if unsafe { bindings::rust_helper_page_table_walk_is_pfnmap(vma) } {
        let mut err = 1;
        // SAFETY: `ops` belongs to the active walk.
        if let Some(pte_hole) = unsafe { (*ops).pte_hole } {
            // SAFETY: The callback receives the complete PFNMAP range.
            err = unsafe { pte_hole(start, end, -1, walk) };
        }
        return if err != 0 { err } else { 1 };
    }

    0
}

/// Performs one VMA-backed range walk.
///
/// # Safety
///
/// `walk` must contain a valid VMA and the caller must satisfy its declared
/// lock requirements.
unsafe fn walk_vma_span(start: c_ulong, end: c_ulong, walk: *mut bindings::mm_walk) -> c_int {
    // SAFETY: The caller supplies a VMA-backed walk state.
    let vma = unsafe { (*walk).vma };
    // SAFETY: The caller supplies a complete operation set.
    let ops = unsafe { (*walk).ops };
    // SAFETY: The helper reads the retained VMA flags.
    let is_hugetlb = unsafe { bindings::rust_helper_page_table_walk_is_vm_hugetlb_page(vma) };

    // SAFETY: `ops` belongs to the active walk.
    if unsafe { (*ops).install_pte.is_some() } && is_hugetlb {
        return EINVAL;
    }

    // SAFETY: `ops` belongs to the active walk.
    if let Some(pre_vma) = unsafe { (*ops).pre_vma } {
        // SAFETY: The callback receives the current VMA range.
        let err = unsafe { pre_vma(start, end, walk) };
        if err != 0 {
            return err;
        }
    }

    let err = if is_hugetlb {
        // SAFETY: `ops` belongs to the active walk.
        if unsafe { (*ops).hugetlb_entry.is_some() } {
            // SAFETY: The caller established a hugetlb walk.
            unsafe { walk_hugetlb_range(start, end, walk) }
        } else {
            0
        }
    } else {
        // SAFETY: The ordinary range is protected by the walk contract.
        unsafe { walk_pgd_range(start, end, walk) }
    };

    // SAFETY: `ops` belongs to the active walk.
    if let Some(post_vma) = unsafe { (*ops).post_vma } {
        // SAFETY: Completion always invokes the retained post-VMA callback.
        unsafe { post_vma(walk) };
    }

    err
}

/// Verifies the MM-level lock selected by the operation set.
///
/// # Safety
///
/// `mm` and `ops` must describe the active protected walk.
unsafe fn process_mm_walk_lock(mm: *mut bindings::mm_struct, lock: bindings::page_walk_lock) {
    if lock == bindings::page_walk_lock_PGWALK_RDLOCK {
        // SAFETY: The helper performs the retained read-lock assertion.
        unsafe {
            bindings::rust_helper_page_table_walk_mmap_assert_locked(mm);
        }
    } else if lock != bindings::page_walk_lock_PGWALK_VMA_RDLOCK_VERIFY {
        // SAFETY: The helper performs the retained write-lock assertion.
        unsafe {
            bindings::rust_helper_page_table_walk_mmap_assert_write_locked(mm);
        }
    }
}

/// Applies the per-VMA lock state selected by the operation set.
///
/// # Safety
///
/// `vma` must be valid for the active walk and its MM lock contract.
unsafe fn process_vma_walk_lock(
    vma: *mut bindings::vm_area_struct,
    lock: bindings::page_walk_lock,
) {
    match lock {
        bindings::page_walk_lock_PGWALK_WRLOCK => {
            // SAFETY: The helper acquires the retained per-VMA write lock.
            unsafe {
                bindings::rust_helper_page_table_walk_vma_start_write(vma);
            }
        }
        bindings::page_walk_lock_PGWALK_WRLOCK_VERIFY => {
            // SAFETY: The helper performs the retained write-lock assertion.
            unsafe {
                bindings::rust_helper_page_table_walk_vma_assert_write_locked(vma);
            }
        }
        bindings::page_walk_lock_PGWALK_VMA_RDLOCK_VERIFY => {
            // SAFETY: The helper performs the retained read-lock assertion.
            unsafe {
                bindings::rust_helper_page_table_walk_vma_assert_locked(vma);
            }
        }
        _ => {}
    }
}

/// Implements the unrestricted MM range walk.
///
/// # Safety
///
/// `mm`, `ops`, and `private` must satisfy the original walk contract.
unsafe fn walk_page_range_mm_impl(
    mm: *mut bindings::mm_struct,
    start: c_ulong,
    end: c_ulong,
    ops: *const bindings::mm_walk_ops,
    private: *mut c_void,
) -> c_int {
    if start >= end || mm.is_null() {
        return EINVAL;
    }

    // SAFETY: `mm` and `ops` belong to the requested protected walk.
    let lock = unsafe { (*ops).walk_lock };
    // SAFETY: The caller owns the MM lock required by `lock`.
    unsafe { process_mm_walk_lock(mm, lock) };

    let mut walk = bindings::mm_walk {
        ops,
        mm,
        private,
        ..Default::default()
    };
    // SAFETY: The caller owns the MM lock required by `find_vma`.
    let mut vma = unsafe { bindings::find_vma(mm, start) };
    let mut addr = start;

    loop {
        let next;
        let mut err;

        if vma.is_null() {
            walk.vma = ptr::null_mut();
            next = end;
            err = 0;
            // SAFETY: `ops` belongs to the active walk.
            if let Some(pte_hole) = unsafe { (*ops).pte_hole } {
                // SAFETY: The callback receives the remaining hole.
                err = unsafe { pte_hole(addr, next, -1, &mut walk) };
            }
            if err != 0 {
                return err;
            }
        } else {
            // SAFETY: `vma` is a VMA returned by the protected lookup.
            let vma_start = unsafe { bindings::rust_helper_page_table_walk_vma_start(vma) };

            if addr < vma_start {
                walk.vma = ptr::null_mut();
                next = cmp::min(end, vma_start);
                err = 0;
                // SAFETY: `ops` belongs to the active walk.
                if let Some(pte_hole) = unsafe { (*ops).pte_hole } {
                    // SAFETY: The callback receives the gap before `vma`.
                    err = unsafe { pte_hole(addr, next, -1, &mut walk) };
                }
                if err != 0 {
                    return err;
                }
            } else {
                // SAFETY: The VMA and operation set belong to this walk.
                unsafe { process_vma_walk_lock(vma, lock) };
                walk.vma = vma;
                // SAFETY: `vma` is the current protected VMA.
                let vma_end = unsafe { bindings::rust_helper_page_table_walk_vma_end(vma) };
                next = cmp::min(end, vma_end);
                // SAFETY: The MM lock protects the next VMA lookup.
                vma = unsafe { bindings::find_vma(mm, vma_end) };

                // SAFETY: The current VMA is fully protected.
                err = unsafe { walk_page_test(addr, next, &mut walk) };
                if err > 0 {
                    if next >= end {
                        break;
                    }
                    addr = next;
                    continue;
                }
                if err < 0 {
                    return err;
                }

                // SAFETY: The current VMA span is fully protected.
                err = unsafe { walk_vma_span(addr, next, &mut walk) };
                if err != 0 {
                    return err;
                }
            }
        }

        if next >= end {
            break;
        }
        addr = next;
    }

    0
}

/// Implements a walk restricted to one explicit VMA and range.
///
/// # Safety
///
/// `vma`, `ops`, and `private` must satisfy the original VMA walk contract.
unsafe fn walk_page_range_vma_impl(
    vma: *mut bindings::vm_area_struct,
    start: c_ulong,
    end: c_ulong,
    ops: *const bindings::mm_walk_ops,
    private: *mut c_void,
) -> c_int {
    if vma.is_null() || start >= end {
        return EINVAL;
    }

    // SAFETY: `vma` belongs to the requested protected walk.
    let mm = unsafe { bindings::rust_helper_page_table_walk_vma_mm(vma) };
    if mm.is_null() {
        return EINVAL;
    }

    // SAFETY: The helpers read the retained VMA bounds.
    let vma_start = unsafe { bindings::rust_helper_page_table_walk_vma_start(vma) };
    // SAFETY: The helper reads the retained VMA end.
    let vma_end = unsafe { bindings::rust_helper_page_table_walk_vma_end(vma) };
    if start < vma_start || end > vma_end {
        return EINVAL;
    }

    // SAFETY: `ops` belongs to the requested walk.
    let lock = unsafe { (*ops).walk_lock };
    // SAFETY: The caller owns the MM lock required by `lock`.
    unsafe { process_mm_walk_lock(mm, lock) };
    // SAFETY: The caller owns the VMA lock required by `lock`.
    unsafe { process_vma_walk_lock(vma, lock) };

    let mut walk = bindings::mm_walk {
        ops,
        mm,
        vma,
        private,
        ..Default::default()
    };
    // SAFETY: The explicit VMA and range are fully protected.
    unsafe { walk_vma_span(start, end, &mut walk) }
}

/// Implements a lockless kernel page-table walk.
///
/// # Safety
///
/// The caller must own exclusive access to the requested kernel page-table
/// range and supply a valid operation set.
unsafe fn walk_kernel_page_table_range_lockless_impl(
    start: c_ulong,
    end: c_ulong,
    ops: *const bindings::mm_walk_ops,
    pgd: *mut bindings::pgd_t,
    private: *mut c_void,
) -> c_int {
    if start >= end {
        return EINVAL;
    }
    // SAFETY: `ops` must describe a usable kernel walk.
    if !unsafe { check_ops_safe(ops) } {
        return EINVAL;
    }

    let mut walk = bindings::mm_walk {
        ops,
        mm: ptr::addr_of_mut!(bindings::init_mm),
        pgd,
        no_vma: true,
        private,
        ..Default::default()
    };
    // SAFETY: The caller owns the complete requested kernel range.
    unsafe { walk_pgd_range(start, end, &mut walk) }
}

/// Implements a page-table walk not backed by VMAs.
///
/// # Safety
///
/// The caller must hold the locks required by the original debug contract.
unsafe fn walk_page_range_debug_impl(
    mm: *mut bindings::mm_struct,
    start: c_ulong,
    end: c_ulong,
    ops: *const bindings::mm_walk_ops,
    pgd: *mut bindings::pgd_t,
    private: *mut c_void,
) -> c_int {
    // SAFETY: The helper verifies the caller's MM write-lock contract.
    unsafe {
        bindings::rust_helper_page_table_walk_mmap_assert_write_locked(mm);
    }
    // SAFETY: The helper verifies the retained init_mm write-lock contract.
    unsafe {
        bindings::rust_helper_page_table_walk_mmap_assert_write_locked(ptr::addr_of_mut!(
            bindings::init_mm
        ));
    }
    if start >= end {
        return EINVAL;
    }
    // SAFETY: `ops` must describe a usable debug walk.
    if !unsafe { check_ops_safe(ops) } {
        return EINVAL;
    }

    let mut walk = bindings::mm_walk {
        ops,
        mm,
        pgd,
        no_vma: true,
        private,
        ..Default::default()
    };
    // SAFETY: The caller owns the locks required by the debug walk.
    unsafe { walk_pgd_range(start, end, &mut walk) }
}

/// Implements a walk over the VMAs mapping an address space.
///
/// # Safety
///
/// `mapping`, `ops`, and `private` must satisfy the original mapping-walk
/// contract, including the retained mapping lock.
unsafe fn walk_page_mapping_impl(
    mapping: *mut bindings::address_space,
    first_index: c_ulong,
    nr: c_ulong,
    ops: *const bindings::mm_walk_ops,
    private: *mut c_void,
) -> c_int {
    // SAFETY: `ops` must describe a usable mapping walk.
    if !unsafe { check_ops_safe(ops) } {
        return EINVAL;
    }
    // SAFETY: The helper verifies the retained mapping lock.
    unsafe {
        bindings::rust_helper_page_table_walk_mapping_assert_locked(mapping);
    }

    let mut walk = bindings::mm_walk {
        ops,
        private,
        ..Default::default()
    };
    let last_index = first_index.wrapping_add(nr).wrapping_sub(1);
    let limit_index = first_index.wrapping_add(nr);
    // SAFETY: The mapping lock protects the retained reverse-map tree.
    let mut vma =
        unsafe { bindings::mapping_rmap_tree_iter_first(mapping, first_index, last_index) };

    while !vma.is_null() {
        // SAFETY: The helper reads the retained VMA page offset.
        let vba = unsafe { bindings::rust_helper_page_table_walk_vma_pgoff(vma) };
        // SAFETY: The helpers read the retained VMA bounds.
        let vma_start = unsafe { bindings::rust_helper_page_table_walk_vma_start(vma) };
        // SAFETY: The helper reads the retained VMA end.
        let vma_end = unsafe { bindings::rust_helper_page_table_walk_vma_end(vma) };
        let pages = (vma_end.wrapping_sub(vma_start)) >> bindings::PAGE_SHIFT;
        let vea = vba.wrapping_add(pages);
        let cba = cmp::max(first_index, vba);
        let cea = cmp::min(limit_index, vea);
        let start_addr = (cba.wrapping_sub(vba))
            .wrapping_shl(bindings::PAGE_SHIFT)
            .wrapping_add(vma_start);
        let end_addr = (cea.wrapping_sub(vba))
            .wrapping_shl(bindings::PAGE_SHIFT)
            .wrapping_add(vma_start);

        if start_addr < end_addr {
            // SAFETY: The mapping lock protects both VMA metadata fields.
            let mm = unsafe { bindings::rust_helper_page_table_walk_vma_mm(vma) };
            walk.vma = vma;
            walk.mm = mm;

            // SAFETY: The mapping lock protects the full VMA metadata.
            let err = unsafe { walk_page_test(vma_start, vma_end, &mut walk) };
            if err > 0 {
                break;
            }
            if err < 0 {
                return err;
            }

            // SAFETY: The mapping lock protects the clipped range.
            let err = unsafe { walk_vma_span(start_addr, end_addr, &mut walk) };
            if err != 0 {
                return err;
            }
        }

        // SAFETY: The mapping lock protects the reverse-map iterator.
        vma = unsafe { bindings::mapping_rmap_tree_iter_next(vma, first_index, last_index) };
    }

    0
}

/// Walk a page-table range with caller-specific callbacks.
///
/// # Safety
///
/// `mm`, `ops`, and `private` must satisfy `walk_page_range()`'s contract.
#[export]
unsafe extern "C" fn walk_page_range_mm_unsafe(
    mm: *mut bindings::mm_struct,
    start: c_ulong,
    end: c_ulong,
    ops: *const bindings::mm_walk_ops,
    private: *mut c_void,
) -> c_int {
    let id = Entry::RangeUnsafe;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The caller supplies the unrestricted walk contract.
    let ret = unsafe { walk_page_range_mm_impl(mm, start, end, ops, private) };
    leave(id);
    ret
}

/// Walk a page-table range with caller-specific callbacks.
///
/// # Safety
///
/// `mm`, `ops`, and `private` must satisfy the public walk contract.
#[export]
unsafe extern "C" fn walk_page_range(
    mm: *mut bindings::mm_struct,
    start: c_ulong,
    end: c_ulong,
    ops: *const bindings::mm_walk_ops,
    private: *mut c_void,
) -> c_int {
    let id = Entry::Range;
    if enter(id) {
        return EIO;
    }

    // SAFETY: `ops` must describe a safe public walk.
    if unsafe { check_ops_safe(ops) } {
        // SAFETY: The public contract is a subset of the unrestricted walk.
        let ret = unsafe { walk_page_range_mm_impl(mm, start, end, ops, private) };
        leave(id);
        ret
    } else {
        leave(id);
        EINVAL
    }
}

/// Walk a range of kernel page tables under the retained MM lock.
///
/// # Safety
///
/// The caller must hold the retained `init_mm` lock and supply valid
/// operation and PGD pointers.
#[export]
unsafe extern "C" fn walk_kernel_page_table_range(
    start: c_ulong,
    end: c_ulong,
    ops: *const bindings::mm_walk_ops,
    pgd: *mut bindings::pgd_t,
    private: *mut c_void,
) -> c_int {
    let id = Entry::Kernel;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The helper verifies the retained init_mm lock.
    unsafe {
        bindings::rust_helper_page_table_walk_mmap_assert_locked(ptr::addr_of_mut!(
            bindings::init_mm
        ));
    }
    // SAFETY: The caller supplies exclusive ownership of the range.
    let ret = unsafe { walk_kernel_page_table_range_lockless_impl(start, end, ops, pgd, private) };
    leave(id);
    ret
}

/// Walk a range of kernel page tables without an MM lock.
///
/// # Safety
///
/// The caller must own exclusive access to the requested kernel range.
#[export]
unsafe extern "C" fn walk_kernel_page_table_range_lockless(
    start: c_ulong,
    end: c_ulong,
    ops: *const bindings::mm_walk_ops,
    pgd: *mut bindings::pgd_t,
    private: *mut c_void,
) -> c_int {
    let id = Entry::KernelLockless;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The caller supplies exclusive ownership of the range.
    let ret = unsafe { walk_kernel_page_table_range_lockless_impl(start, end, ops, pgd, private) };
    leave(id);
    ret
}

/// Walk an arbitrary protected page-table range for debugging.
///
/// # Safety
///
/// The caller must hold both MM write locks and supply valid pointers.
#[export]
unsafe extern "C" fn walk_page_range_debug(
    mm: *mut bindings::mm_struct,
    start: c_ulong,
    end: c_ulong,
    ops: *const bindings::mm_walk_ops,
    pgd: *mut bindings::pgd_t,
    private: *mut c_void,
) -> c_int {
    let id = Entry::RangeDebug;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The caller supplies both write-lock spans.
    let ret = unsafe { walk_page_range_debug_impl(mm, start, end, ops, pgd, private) };
    leave(id);
    ret
}

/// Walk one VMA with unrestricted operation validation.
///
/// # Safety
///
/// `vma`, `ops`, and `private` must satisfy the original unsafe contract.
#[export]
unsafe extern "C" fn walk_page_range_vma_unsafe(
    vma: *mut bindings::vm_area_struct,
    start: c_ulong,
    end: c_ulong,
    ops: *const bindings::mm_walk_ops,
    private: *mut c_void,
) -> c_int {
    let id = Entry::VmaRangeUnsafe;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The caller supplies the unrestricted VMA contract.
    let ret = unsafe { walk_page_range_vma_impl(vma, start, end, ops, private) };
    leave(id);
    ret
}

/// Walk one VMA with public operation validation.
///
/// # Safety
///
/// `vma`, `ops`, and `private` must satisfy the public VMA walk contract.
#[export]
unsafe extern "C" fn walk_page_range_vma(
    vma: *mut bindings::vm_area_struct,
    start: c_ulong,
    end: c_ulong,
    ops: *const bindings::mm_walk_ops,
    private: *mut c_void,
) -> c_int {
    let id = Entry::VmaRange;
    if enter(id) {
        return EIO;
    }

    // SAFETY: `ops` must describe a safe public walk.
    if unsafe { check_ops_safe(ops) } {
        // SAFETY: The public contract is a subset of the unsafe walk.
        let ret = unsafe { walk_page_range_vma_impl(vma, start, end, ops, private) };
        leave(id);
        ret
    } else {
        leave(id);
        EINVAL
    }
}

/// Walk all page tables covered by one VMA.
///
/// # Safety
///
/// `vma`, `ops`, and `private` must satisfy the public VMA walk contract.
#[export]
unsafe extern "C" fn walk_page_vma(
    vma: *mut bindings::vm_area_struct,
    ops: *const bindings::mm_walk_ops,
    private: *mut c_void,
) -> c_int {
    let id = Entry::Vma;
    if enter(id) {
        return EIO;
    }

    if vma.is_null() {
        leave(id);
        return EINVAL;
    }
    // SAFETY: `vma` belongs to the requested walk.
    let mm = unsafe { bindings::rust_helper_page_table_walk_vma_mm(vma) };
    if mm.is_null() {
        leave(id);
        return EINVAL;
    }
    // SAFETY: `ops` must describe a safe public walk.
    if !unsafe { check_ops_safe(ops) } {
        leave(id);
        return EINVAL;
    }

    // SAFETY: The helpers read the retained VMA range.
    let start = unsafe { bindings::rust_helper_page_table_walk_vma_start(vma) };
    // SAFETY: The helper reads the retained VMA end.
    let end = unsafe { bindings::rust_helper_page_table_walk_vma_end(vma) };
    // SAFETY: `ops` belongs to the requested walk.
    let lock = unsafe { (*ops).walk_lock };
    // SAFETY: The caller owns the MM lock required by `lock`.
    unsafe { process_mm_walk_lock(mm, lock) };
    // SAFETY: The caller owns the VMA lock required by `lock`.
    unsafe { process_vma_walk_lock(vma, lock) };

    let mut walk = bindings::mm_walk {
        ops,
        mm,
        vma,
        private,
        ..Default::default()
    };
    // SAFETY: The explicit VMA is fully protected.
    let ret = unsafe { walk_vma_span(start, end, &mut walk) };
    leave(id);
    ret
}

/// Walk all VMAs mapping an address-space page range.
///
/// # Safety
///
/// `mapping`, `ops`, and `private` must satisfy the original mapping contract.
#[export]
unsafe extern "C" fn walk_page_mapping(
    mapping: *mut bindings::address_space,
    first_index: c_ulong,
    nr: c_ulong,
    ops: *const bindings::mm_walk_ops,
    private: *mut c_void,
) -> c_int {
    let id = Entry::Mapping;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The caller supplies the mapping walk contract.
    let ret = unsafe { walk_page_mapping_impl(mapping, first_index, nr, ops, private) };
    leave(id);
    ret
}

#[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_table_walk_state_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_NEXT.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_table_walk_state_test_fail_next(entry: u32) {
    FAIL_NEXT.store(entry, Ordering::Relaxed);
}

#[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_table_walk_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_PAGE_TABLE_WALK_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_table_walk_state_test_count(entry: u32, stage: u32) -> u32 {
    let Some(entry) = (entry as usize).checked_sub(1) else {
        return 0;
    };
    let Some(index) = entry
        .checked_mul(STAGE_COUNT)
        .and_then(|index| index.checked_add(stage as usize))
    else {
        return 0;
    };

    COUNTS
        .get(index)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}
