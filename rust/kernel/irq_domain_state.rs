// SPDX-License-Identifier: GPL-2.0-only

//! Native IRQ domain lifecycle state.
//!
//! Rust directly defines domain instantiation, simple and legacy creation,
//! removal, bus-token updates, fwspec matching, and default-domain
//! selection. Rust owns validation, lifecycle order, publication, hierarchy
//! linking, rollback, lookup policy, and final release. C retains domain
//! and firmware-node layouts, allocation, locks, lists, radix-tree storage,
//! callbacks, descriptor allocation, association, debug output, and the
//! complete fallback implementations.

use crate::bindings;
use crate::ffi::{c_char, c_int, c_uint};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Domain = bindings::irq_domain;
type DomainInfo = bindings::irq_domain_info;
type Fwnode = bindings::fwnode_handle;
type Fwspec = bindings::irq_fwspec;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Instantiate = 1,
    Remove = 2,
    Update = 3,
    CreateSimple = 4,
    CreateLegacy = 5,
    Find = 6,
    SetDefault = 7,
    GetDefault = 8,
}

#[cfg_attr(not(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST), allow(dead_code))]
#[derive(Clone, Copy)]
enum Target {
    Info(*const DomainInfo),
    Fwnode(*mut Fwnode),
    Domain(*mut Domain),
    Fwspec(*mut Fwspec),
}

const STAGE_ENTRY: u32 = bindings::RUST_IRQ_DOMAIN_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_IRQ_DOMAIN_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_IRQ_DOMAIN_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_IRQ_DOMAIN_STAGE_COMPLETE;

#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 8;
#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg_attr(not(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST), allow(dead_code))]
#[inline]
fn test_active(target: Target) -> bool {
    #[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
    {
        match target {
            Target::Info(info) => {
                // SAFETY: The entry caller supplies a valid domain info.
                unsafe { bindings::irq_domain_state_test_active_info(info) }
            }
            Target::Fwnode(fwnode) => {
                // SAFETY: The entry caller supplies a nullable firmware node.
                unsafe { bindings::irq_domain_state_test_active_fwnode(fwnode) }
            }
            Target::Domain(domain) => {
                // SAFETY: The entry caller supplies a nullable live domain.
                unsafe { bindings::irq_domain_state_test_active_domain(domain) }
            }
            Target::Fwspec(fwspec) => {
                // SAFETY: The entry caller supplies a valid firmware spec.
                unsafe { bindings::irq_domain_state_test_active_fwspec(fwspec) }
            }
        }
    }

    #[cfg(not(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST))]
    {
        let _ = target;
        false
    }
}

#[inline]
fn record(entry: Entry, stage: u32, target: Target) {
    #[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
    if test_active(target) {
        let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST))]
    let _ = (entry, stage, target);
}

#[inline]
fn fail_point(entry: Entry, stage: u32, target: Target) -> bool {
    #[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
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

    #[cfg(not(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST))]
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
fn error_pointer(error: c_int) -> *mut Domain {
    (error as isize) as usize as *mut Domain
}

/// Releases every resource owned by a resolved domain.
///
/// # Safety
///
/// `domain` must be a live resolved domain that is no longer published or
/// reachable by other callers.
unsafe fn free_domain(domain: *mut Domain) {
    let fwnode = // SAFETY: The domain owns a resolved firmware-node reference.
        unsafe { bindings::rust_helper_irq_domain_state_domain_fwnode(domain) };
    let name = // SAFETY: The domain owns its live name string.
        unsafe { bindings::rust_helper_irq_domain_state_domain_name(domain) };
    let allocated = // SAFETY: The domain flags remain live during release.
        unsafe {
            bindings::rust_helper_irq_domain_state_name_allocated(domain)
        };

    // SAFETY: The firmware node was published by this domain.
    unsafe {
        bindings::rust_helper_irq_domain_state_mark_fwnode(fwnode, false);
        bindings::rust_helper_irq_domain_state_put_fwnode(fwnode);
    }
    if allocated {
        // SAFETY: The allocated-name flag proves Rust-sized C storage ownership.
        unsafe {
            bindings::rust_helper_irq_domain_state_free_name(name.cast_mut());
        }
    }
    // SAFETY: The domain no longer owns live external resources.
    unsafe {
        bindings::rust_helper_irq_domain_state_free_domain(domain);
    }
}

/// Creates and publishes one domain from retained input metadata.
///
/// # Safety
///
/// `info` must point to readable domain metadata for the duration of the call.
unsafe fn instantiate_core(
    info: *const DomainInfo,
    cond_alloc_descs: bool,
    force_associate: bool,
) -> *mut Domain {
    let invalid = // SAFETY: The caller supplied valid input metadata storage.
        unsafe { bindings::rust_helper_irq_domain_state_warn_invalid_info(info) };
    if invalid {
        return error_pointer(-(bindings::EINVAL as c_int));
    }

    let domain = // SAFETY: The retained allocator reads only live input metadata.
        unsafe { bindings::rust_helper_irq_domain_state_alloc_domain(info) };
    if domain.is_null() {
        return error_pointer(-(bindings::ENOMEM as c_int));
    }

    let name_error = // SAFETY: The new domain is private and writable.
        unsafe {
            bindings::rust_helper_irq_domain_state_resolve_name(domain, info)
        };
    if name_error != 0 {
        // SAFETY: No name or firmware-node reference was published.
        unsafe {
            bindings::rust_helper_irq_domain_state_free_domain(domain);
        }
        return error_pointer(name_error);
    }

    let input_fwnode = // SAFETY: The input metadata remains live.
        unsafe { bindings::rust_helper_irq_domain_state_info_fwnode(info) };
    let fwnode = // SAFETY: The retained reference operation accepts a live node.
        unsafe { bindings::rust_helper_irq_domain_state_fwnode_get(input_fwnode) };
    // SAFETY: The new domain is private before publication.
    unsafe {
        bindings::rust_helper_irq_domain_state_set_fwnode(domain, fwnode);
        bindings::rust_helper_irq_domain_state_mark_fwnode(fwnode, true);
        bindings::rust_helper_irq_domain_state_init_revmap(domain);
    }

    let ops = // SAFETY: Input metadata remains readable.
        unsafe { bindings::rust_helper_irq_domain_state_info_ops(info) };
    let host_data = // SAFETY: Input metadata remains readable.
        unsafe {
            bindings::rust_helper_irq_domain_state_info_host_data(info)
        };
    let bus_token = // SAFETY: Input metadata remains readable.
        unsafe {
            bindings::rust_helper_irq_domain_state_info_bus_token(info)
        };
    let hwirq_max = // SAFETY: Input metadata remains readable.
        unsafe {
            bindings::rust_helper_irq_domain_state_info_hwirq_max(info)
        };
    let direct_max = // SAFETY: Input metadata remains readable.
        unsafe {
            bindings::rust_helper_irq_domain_state_info_direct_max(info)
        };
    let size = // SAFETY: Input metadata remains readable.
        unsafe { bindings::rust_helper_irq_domain_state_info_size(info) };
    // SAFETY: The new domain is private and all input values are live.
    unsafe {
        bindings::rust_helper_irq_domain_state_set_ops(domain, ops);
        bindings::rust_helper_irq_domain_state_set_host_data(domain, host_data);
        bindings::rust_helper_irq_domain_state_set_bus_token(domain, bus_token);
        bindings::rust_helper_irq_domain_state_set_hwirq_max(domain, hwirq_max);
        bindings::rust_helper_irq_domain_state_set_revmap_size(domain, size);
    }
    if direct_max != 0 {
        // SAFETY: The new domain flags are private.
        unsafe {
            bindings::rust_helper_irq_domain_state_or_flags(
                domain,
                bindings::IRQ_DOMAIN_FLAG_NO_MAP,
            );
        }
    }

    // SAFETY: The private domain owns initialized retained fields.
    unsafe {
        bindings::rust_helper_irq_domain_state_init_mutex(domain);
        bindings::rust_helper_irq_domain_state_check_hierarchy(domain);
    }

    let flags = // SAFETY: Input metadata remains readable.
        unsafe {
            bindings::rust_helper_irq_domain_state_info_domain_flags(info)
        };
    // SAFETY: The private domain can receive its requested flags and fields.
    unsafe {
        bindings::rust_helper_irq_domain_state_or_flags(domain, flags);
        bindings::rust_helper_irq_domain_state_set_exit(domain, info);
        bindings::rust_helper_irq_domain_state_set_dev(domain, info);
    }

    let parent = // SAFETY: Input metadata remains readable.
        unsafe { bindings::rust_helper_irq_domain_state_info_parent(info) };
    if !parent.is_null() {
        // SAFETY: A non-NULL parent is live and owns its root relation.
        unsafe {
            bindings::rust_helper_irq_domain_state_set_parent(domain, parent);
        }
    }

    let dgc_info = // SAFETY: Input metadata remains readable.
        unsafe { bindings::rust_helper_irq_domain_state_info_dgc_info(info) };
    let gc_error = // SAFETY: The private domain owns no published gc state yet.
        unsafe {
            bindings::rust_helper_irq_domain_state_alloc_generic_chips(domain, info)
        };
    if gc_error != 0 {
        // SAFETY: Generic-chip allocation failed before publication.
        unsafe { free_domain(domain) };
        return error_pointer(gc_error);
    }

    let init_error = // SAFETY: The private domain is live for its initializer.
        unsafe {
            bindings::rust_helper_irq_domain_state_call_initializer(info, domain)
        };
    if init_error != 0 {
        if !dgc_info.is_null() {
            // SAFETY: Generic chips were allocated for this private domain.
            unsafe {
                bindings::rust_helper_irq_domain_state_remove_generic_chips(domain);
            }
        }
        // SAFETY: Initializer failed before publication.
        unsafe { free_domain(domain) };
        return error_pointer(init_error);
    }

    if check_progress(Entry::Instantiate, Target::Info(info)) {
        if !dgc_info.is_null() {
            // SAFETY: Generic chips belong to this unpublished domain.
            unsafe {
                bindings::rust_helper_irq_domain_state_remove_generic_chips(domain);
            }
        }
        rollback(Entry::Instantiate, Target::Info(info));
        // SAFETY: The unpublished domain still owns all allocated resources.
        unsafe { free_domain(domain) };
        return error_pointer(-(bindings::ENOMEM as c_int));
    }

    // SAFETY: Publication locks the global list and adds the private domain.
    unsafe {
        bindings::rust_helper_irq_domain_state_lock();
        bindings::rust_helper_irq_domain_state_debugfs_add(domain);
        bindings::rust_helper_irq_domain_state_list_add(domain);
        bindings::rust_helper_irq_domain_state_unlock();
        bindings::rust_helper_irq_domain_state_log_added(domain);
    }

    let virq_base = // SAFETY: Input metadata remains readable.
        unsafe {
            bindings::rust_helper_irq_domain_state_info_virq_base(info)
        };
    if cond_alloc_descs && virq_base > 0 {
        // SAFETY: The published domain requests retained descriptor allocation.
        unsafe {
            bindings::rust_helper_irq_domain_state_instantiate_descs(info);
        }
    }

    if force_associate || virq_base > 0 {
        let hwirq_base = // SAFETY: Input metadata remains readable.
            unsafe {
                bindings::rust_helper_irq_domain_state_info_hwirq_base(info)
            };
        let count = size.wrapping_sub(hwirq_base) as c_int;
        // SAFETY: The published domain owns the requested terminal range.
        unsafe {
            bindings::rust_helper_irq_domain_state_associate_range(
                domain,
                virq_base,
                hwirq_base as bindings::irq_hw_number_t,
                count,
            );
        }
    }

    domain
}

/// Defines direct IRQ domain instantiation.
///
/// # Safety
///
/// `info` must point to readable domain metadata for the duration of the call.
#[export]
unsafe extern "C" fn irq_domain_instantiate(info: *const DomainInfo) -> *mut Domain {
    let target = Target::Info(info);
    if check_entry(Entry::Instantiate, target) {
        rollback(Entry::Instantiate, target);
        return error_pointer(-(bindings::ENOMEM as c_int));
    }

    // SAFETY: The exported entry receives validated retained metadata.
    let domain = unsafe { instantiate_core(info, false, false) };
    if !// SAFETY: IS_ERR() accepts any pointer returned by the core.
        unsafe { bindings::IS_ERR(domain.cast()) }
    {
        complete(Entry::Instantiate, target);
    }
    domain
}

/// Defines direct simple IRQ domain creation.
///
/// # Safety
///
/// The firmware node, callback table, and host data must remain valid while
/// the returned domain is live.
#[export]
unsafe extern "C" fn irq_domain_create_simple(
    fwnode: *mut Fwnode,
    size: c_uint,
    first_irq: c_uint,
    ops: *const bindings::irq_domain_ops,
    host_data: *mut crate::ffi::c_void,
) -> *mut Domain {
    let target = Target::Fwnode(fwnode);
    if check_entry(Entry::CreateSimple, target) {
        rollback(Entry::CreateSimple, target);
        return core::ptr::null_mut();
    }
    if check_progress(Entry::CreateSimple, target) {
        rollback(Entry::CreateSimple, target);
        return core::ptr::null_mut();
    }

    let mut info = MaybeUninit::<DomainInfo>::uninit();
    // SAFETY: The private output storage accepts the retained layout fill.
    unsafe {
        bindings::rust_helper_irq_domain_state_init_simple_info(
            info.as_mut_ptr(),
            fwnode,
            size,
            first_irq,
            ops,
            host_data,
        );
    }
    let domain = // SAFETY: The private metadata remains live during creation.
        unsafe { instantiate_core(info.as_ptr(), true, false) };
    if
    // SAFETY: IS_ERR() accepts the returned pointer.
    unsafe { bindings::IS_ERR(domain.cast()) } {
        return core::ptr::null_mut();
    }
    complete(Entry::CreateSimple, target);
    domain
}

/// Defines direct legacy IRQ domain creation.
///
/// # Safety
///
/// The firmware node, callback table, and host data must remain valid while
/// the returned domain is live.
#[export]
unsafe extern "C" fn irq_domain_create_legacy(
    fwnode: *mut Fwnode,
    size: c_uint,
    first_irq: c_uint,
    first_hwirq: bindings::irq_hw_number_t,
    ops: *const bindings::irq_domain_ops,
    host_data: *mut crate::ffi::c_void,
) -> *mut Domain {
    let target = Target::Fwnode(fwnode);
    if check_entry(Entry::CreateLegacy, target) {
        rollback(Entry::CreateLegacy, target);
        return core::ptr::null_mut();
    }
    if check_progress(Entry::CreateLegacy, target) {
        rollback(Entry::CreateLegacy, target);
        return core::ptr::null_mut();
    }

    let mut info = MaybeUninit::<DomainInfo>::uninit();
    // SAFETY: The private output storage accepts the retained layout fill.
    unsafe {
        bindings::rust_helper_irq_domain_state_init_legacy_info(
            info.as_mut_ptr(),
            fwnode,
            size,
            first_irq,
            first_hwirq,
            ops,
            host_data,
        );
    }
    let domain = // SAFETY: The private metadata remains live during creation.
        unsafe { instantiate_core(info.as_ptr(), false, true) };
    if
    // SAFETY: IS_ERR() accepts the returned pointer.
    unsafe { bindings::IS_ERR(domain.cast()) } {
        return core::ptr::null_mut();
    }
    complete(Entry::CreateLegacy, target);
    domain
}

/// Defines direct IRQ domain removal.
///
/// # Safety
///
/// `domain` must be published, drained, and serialized against new users.
#[export]
unsafe extern "C" fn irq_domain_remove(domain: *mut Domain) {
    let target = Target::Domain(domain);
    if check_entry(Entry::Remove, target) {
        rollback(Entry::Remove, target);
        return;
    }
    if check_progress(Entry::Remove, target) {
        rollback(Entry::Remove, target);
        return;
    }

    let has_exit = // SAFETY: domain is live during serialized teardown.
        unsafe { bindings::rust_helper_irq_domain_state_has_exit(domain) };
    if has_exit {
        // SAFETY: The exit callback belongs to the domain being removed.
        unsafe {
            bindings::rust_helper_irq_domain_state_call_exit(domain);
        }
    }

    // SAFETY: The list and debug output remain protected by the global mutex.
    unsafe {
        bindings::rust_helper_irq_domain_state_lock();
        bindings::rust_helper_irq_domain_state_debugfs_remove(domain);
        bindings::rust_helper_irq_domain_state_warn_radix_nonempty(domain);
        bindings::rust_helper_irq_domain_state_list_del(domain);
    }
    let is_default = // SAFETY: The default check executes under the list mutex.
        unsafe {
            bindings::rust_helper_irq_domain_state_default_is(domain)
        };
    if is_default {
        // SAFETY: Removal clears the default through the retained diagnostic
        // and storage helpers while the global list mutex is held.
        unsafe {
            bindings::rust_helper_irq_domain_state_log_default_domain(core::ptr::null_mut());
        }
        // SAFETY: Removing the default domain clears it under the list mutex.
        unsafe {
            bindings::rust_helper_irq_domain_state_set_default_domain(core::ptr::null_mut());
        }
    }
    // SAFETY: The list mutation is complete and the mutex can be released.
    unsafe {
        bindings::rust_helper_irq_domain_state_unlock();
    }

    let destroy_gc = // SAFETY: The domain is unpublished but still allocated.
        unsafe {
            bindings::rust_helper_irq_domain_state_has_destroy_gc(domain)
        };
    if destroy_gc {
        // SAFETY: The removal flag owns the attached generic chips.
        unsafe {
            bindings::rust_helper_irq_domain_state_remove_generic_chips(domain);
        }
    }
    // SAFETY: The domain remains live for its final diagnostic.
    unsafe {
        bindings::rust_helper_irq_domain_state_log_removed(domain);
    }
    complete(Entry::Remove, target);
    // SAFETY: The terminal release runs after all publication and diagnostic
    // effects complete.
    unsafe {
        free_domain(domain);
    }
}

/// Defines direct IRQ domain bus-token updates.
///
/// # Safety
///
/// `domain` must be published and serialized against removal.
#[export]
unsafe extern "C" fn irq_domain_update_bus_token(domain: *mut Domain, bus_token: c_uint) {
    let target = Target::Domain(domain);
    if check_entry(Entry::Update, target) {
        rollback(Entry::Update, target);
        return;
    }

    let current = // SAFETY: domain is published and readable by this caller.
        unsafe {
            bindings::rust_helper_irq_domain_state_domain_bus_token(domain)
        };
    if current == bus_token {
        complete(Entry::Update, target);
        return;
    }
    if check_progress(Entry::Update, target) {
        rollback(Entry::Update, target);
        return;
    }

    // SAFETY: Token and name changes execute under the global list mutex.
    unsafe {
        bindings::rust_helper_irq_domain_state_lock();
        bindings::rust_helper_irq_domain_state_set_bus_token(domain, bus_token);
    }
    let new_name = // SAFETY: The live domain name and token can be formatted.
        unsafe {
            bindings::rust_helper_irq_domain_state_format_bus_name(
                domain,
                bus_token,
            )
        };
    if new_name.is_null() {
        // SAFETY: The retained function preserves the updated token on failure.
        unsafe {
            bindings::rust_helper_irq_domain_state_unlock();
        }
        return;
    }

    let allocated = // SAFETY: The domain remains live under the list mutex.
        unsafe {
            bindings::rust_helper_irq_domain_state_name_allocated(domain)
        };
    let old_name = // SAFETY: The domain remains live under the list mutex.
        unsafe {
            bindings::rust_helper_irq_domain_state_domain_name(domain)
        };
    // SAFETY: Debug output and the symbolic name switch under the mutex.
    unsafe {
        bindings::rust_helper_irq_domain_state_debugfs_remove(domain);
    }
    if allocated {
        // SAFETY: The allocated-name flag proves C storage ownership.
        unsafe {
            bindings::rust_helper_irq_domain_state_free_name(old_name.cast_mut());
        }
    } else {
        // SAFETY: The domain remains private to the mutex-protected update.
        unsafe {
            bindings::rust_helper_irq_domain_state_set_name_allocated(domain);
        }
    }
    // SAFETY: The new allocation is live and becomes the published name.
    unsafe {
        bindings::rust_helper_irq_domain_state_set_name(domain, new_name.cast::<c_char>());
        bindings::rust_helper_irq_domain_state_debugfs_add(domain);
        bindings::rust_helper_irq_domain_state_unlock();
    }
    complete(Entry::Update, target);
}

/// Defines direct fwspec domain matching.
///
/// # Safety
///
/// `fwspec` must contain a valid firmware node for the duration of the call.
#[export]
unsafe extern "C" fn irq_find_matching_fwspec(
    fwspec: *mut Fwspec,
    bus_token: c_uint,
) -> *mut Domain {
    let target = Target::Fwspec(fwspec);
    if check_entry(Entry::Find, target) {
        rollback(Entry::Find, target);
        return core::ptr::null_mut();
    }
    if check_progress(Entry::Find, target) {
        rollback(Entry::Find, target);
        return core::ptr::null_mut();
    }

    let fwnode = // SAFETY: The caller supplied a valid firmware spec.
        unsafe {
            bindings::rust_helper_irq_domain_state_fwspec_fwnode(fwspec)
        };
    let any = bindings::irq_domain_bus_token_DOMAIN_BUS_ANY;
    let mut found = core::ptr::null_mut();

    // SAFETY: The global list is stable while the retained mutex is held.
    unsafe {
        bindings::rust_helper_irq_domain_state_lock();
    }
    let mut domain = // SAFETY: The first list entry is valid under the mutex.
        unsafe { bindings::rust_helper_irq_domain_state_first_domain() };
    while !domain.is_null() {
        let has_select = // SAFETY: Every published domain owns a live ops table.
            unsafe {
                bindings::rust_helper_irq_domain_state_has_select(domain)
            };
        let has_match = // SAFETY: Every published domain owns a live ops table.
            unsafe {
                bindings::rust_helper_irq_domain_state_has_match(domain)
            };
        let matched = if has_select && bus_token != any {
            // SAFETY: The selected and listed callback objects are both live.
            unsafe { bindings::rust_helper_irq_domain_state_call_select(domain, fwspec, bus_token) }
        } else if has_match {
            // SAFETY: The callback and firmware spec remain live.
            unsafe { bindings::rust_helper_irq_domain_state_call_match(domain, fwspec, bus_token) }
        } else {
            let domain_fwnode = // SAFETY: The published domain remains live.
                unsafe {
                    bindings::rust_helper_irq_domain_state_domain_fwnode(
                        domain,
                    )
                };
            let same = // SAFETY: Both firmware-node pointers are live or NULL.
                unsafe {
                    bindings::rust_helper_irq_domain_state_same_fwnode(
                        fwnode,
                        domain_fwnode,
                    )
                };
            let domain_token = // SAFETY: The published domain remains live.
                unsafe {
                    bindings::rust_helper_irq_domain_state_domain_bus_token(
                        domain,
                    )
                };
            i32::from(!fwnode.is_null() && same && (bus_token == any || domain_token == bus_token))
        };
        if matched != 0 {
            found = domain;
            break;
        }
        domain = // SAFETY: The current entry is linked under the held mutex.
            unsafe {
                bindings::rust_helper_irq_domain_state_next_domain(domain)
            };
    }
    // SAFETY: List traversal is complete before releasing the mutex.
    unsafe {
        bindings::rust_helper_irq_domain_state_unlock();
    }
    complete(Entry::Find, target);
    found
}

/// Defines direct default-domain selection.
///
/// # Safety
///
/// `domain` must remain valid while registered as the default domain.
#[export]
unsafe extern "C" fn irq_set_default_domain(domain: *mut Domain) {
    let target = Target::Domain(domain);
    if check_entry(Entry::SetDefault, target) {
        rollback(Entry::SetDefault, target);
        return;
    }
    if check_progress(Entry::SetDefault, target) {
        rollback(Entry::SetDefault, target);
        return;
    }
    // SAFETY: The selected domain is live or NULL by public contract.
    unsafe {
        bindings::rust_helper_irq_domain_state_log_default_domain(domain);
        bindings::rust_helper_irq_domain_state_set_default_domain(domain);
    }
    complete(Entry::SetDefault, target);
}

/// Defines direct default-domain retrieval.
///
/// # Safety
///
/// Concurrent default-domain updates follow the retained pointer contract.
#[export]
unsafe extern "C" fn irq_get_default_domain() -> *mut Domain {
    let domain = // SAFETY: The retained global stores only live domain pointers.
        unsafe {
            bindings::rust_helper_irq_domain_state_get_default_domain()
        };
    let target = Target::Domain(domain);
    if check_entry(Entry::GetDefault, target) {
        rollback(Entry::GetDefault, target);
        return core::ptr::null_mut();
    }
    if check_progress(Entry::GetDefault, target) {
        rollback(Entry::GetDefault, target);
        return core::ptr::null_mut();
    }
    complete(Entry::GetDefault, target);
    domain
}

#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
/// Resets native IRQ domain state-test observations.
///
/// # Safety
///
/// KUnit must call this only while no observed domain operation is active.
#[export]
unsafe extern "C" fn rust_irq_domain_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
/// Selects one entry-stage failure.
///
/// # Safety
///
/// `entry` must use a documented entry value.
#[export]
unsafe extern "C" fn rust_irq_domain_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
/// Selects one entry-stage failure.
///
/// # Safety
///
/// `entry` and `stage` must use documented enum values.
#[export]
unsafe extern "C" fn rust_irq_domain_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
/// Returns the injected-failure count.
///
/// # Safety
///
/// KUnit serializes reads with test setup and observation.
#[export]
unsafe extern "C" fn rust_irq_domain_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
/// Returns one entry-stage counter.
///
/// # Safety
///
/// `entry` and `stage` must use documented enum values.
#[export]
unsafe extern "C" fn rust_irq_domain_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry as usize - 1) * STAGE_COUNT + stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
/// Checks that no injected failure remains pending.
///
/// # Safety
///
/// KUnit serializes reads and injections.
#[export]
unsafe extern "C" fn rust_irq_domain_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Relaxed) == 0 && FAIL_STAGE.load(Ordering::Relaxed) == u32::MAX
}

#[cfg(CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST)]
/// Checks that every direct entry recorded one completion.
///
/// # Safety
///
/// KUnit invokes every entry before the observation.
#[export]
unsafe extern "C" fn rust_irq_domain_state_test_observe_all() -> bool {
    for entry in 1..=ENTRY_COUNT {
        let index = (entry - 1) * STAGE_COUNT + STAGE_COMPLETE as usize;
        if COUNTS[index].load(Ordering::Acquire) == 0 {
            return false;
        }
    }
    true
}
