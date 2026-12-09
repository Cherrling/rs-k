// SPDX-License-Identifier: GPL-2.0-only

//! Native capability transition state.
//!
//! Rust directly defines capability set replacement, exec credential
//! construction, set-user-ID fixup, and process-control capability and
//! securebits transitions. C retains shared layouts, file capability
//! decoding, credential allocation and commit, namespace and ptrace checks,
//! audit and diagnostic callbacks, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Bprm = bindings::linux_binprm;
type Cap = bindings::kernel_cap_t;
type CapIds = bindings::rust_capability_ids;
type CapState = bindings::rust_capability_state;
type Cred = bindings::cred;
type File = bindings::file;
type FileCaps = bindings::rust_capability_file_caps;

const CAP_LAST_CAP: u32 = bindings::CAP_LAST_CAP;
const CAP_VALID_MASK: u64 = (1u64 << (CAP_LAST_CAP + 1)) - 1;
const CAP_FS_SET_MASK: u64 = bit(bindings::CAP_CHOWN)
    | bit(bindings::CAP_MKNOD)
    | bit(bindings::CAP_DAC_OVERRIDE)
    | bit(bindings::CAP_DAC_READ_SEARCH)
    | bit(bindings::CAP_FOWNER)
    | bit(bindings::CAP_FSETID)
    | bit(bindings::CAP_MAC_OVERRIDE)
    | bit(bindings::CAP_LINUX_IMMUTABLE);

const SECURE_NOROOT: u32 = bindings::SECURE_NOROOT;
const SECURE_NO_SETUID_FIXUP: u32 = bindings::SECURE_NO_SETUID_FIXUP;
const SECURE_KEEP_CAPS: u32 = bindings::SECURE_KEEP_CAPS;
const SECURE_KEEP_CAPS_LOCKED: u32 = bindings::SECURE_KEEP_CAPS_LOCKED;
const SECURE_NO_CAP_AMBIENT_RAISE: u32 = bindings::SECURE_NO_CAP_AMBIENT_RAISE;
const SECURE_EXEC_RESTRICT_FILE: u32 = bindings::SECURE_EXEC_RESTRICT_FILE;
const SECURE_EXEC_DENY_INTERACTIVE: u32 = bindings::SECURE_EXEC_DENY_INTERACTIVE;
const SECURE_ALL_BITS: u64 = bit(SECURE_NOROOT)
    | bit(SECURE_NO_SETUID_FIXUP)
    | bit(SECURE_KEEP_CAPS)
    | bit(SECURE_NO_CAP_AMBIENT_RAISE)
    | bit(SECURE_EXEC_RESTRICT_FILE)
    | bit(SECURE_EXEC_DENY_INTERACTIVE);
const SECURE_ALL_LOCKS: u64 = SECURE_ALL_BITS << 1;
const SECURE_ALL_UNPRIVILEGED: u64 =
    bit(SECURE_EXEC_RESTRICT_FILE) | bit(SECURE_EXEC_DENY_INTERACTIVE);

const LSM_SETID_RE: c_int = bindings::LSM_SETID_RE as c_int;
const LSM_SETID_ID: c_int = bindings::LSM_SETID_ID as c_int;
const LSM_SETID_RES: c_int = bindings::LSM_SETID_RES as c_int;
const LSM_SETID_FS: c_int = bindings::LSM_SETID_FS as c_int;

const PR_CAPBSET_READ: c_int = bindings::PR_CAPBSET_READ as c_int;
const PR_CAPBSET_DROP: c_int = bindings::PR_CAPBSET_DROP as c_int;
const PR_SET_SECUREBITS: c_int = bindings::PR_SET_SECUREBITS as c_int;
const PR_GET_SECUREBITS: c_int = bindings::PR_GET_SECUREBITS as c_int;
const PR_GET_KEEPCAPS: c_int = bindings::PR_GET_KEEPCAPS as c_int;
const PR_SET_KEEPCAPS: c_int = bindings::PR_SET_KEEPCAPS as c_int;
const PR_CAP_AMBIENT: c_int = bindings::PR_CAP_AMBIENT as c_int;
const PR_CAP_AMBIENT_IS_SET: c_ulong = bindings::PR_CAP_AMBIENT_IS_SET as c_ulong;
const PR_CAP_AMBIENT_RAISE: c_ulong = bindings::PR_CAP_AMBIENT_RAISE as c_ulong;
const PR_CAP_AMBIENT_LOWER: c_ulong = bindings::PR_CAP_AMBIENT_LOWER as c_ulong;
const PR_CAP_AMBIENT_CLEAR_ALL: c_ulong = bindings::PR_CAP_AMBIENT_CLEAR_ALL as c_ulong;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    CapsetEntry = 0,
    CapsetCapped = 1,
    CapsetInheritablePermitted = 2,
    CapsetInheritableBound = 3,
    CapsetPermitted = 4,
    CapsetEffective = 5,
    CapsetAmbient = 6,
    CapsetInvariant = 7,
    FixSetuidEntry = 8,
    FixSetuidUid = 9,
    FixSetuidFsUid = 10,
    PrctlEntry = 11,
    PrctlBounding = 12,
    PrctlSecurebits = 13,
    PrctlKeepcaps = 14,
    PrctlAmbient = 15,
    BprmEntry = 16,
    BprmOldInvariant = 17,
    BprmFileCaps = 18,
    BprmRoot = 19,
    BprmPersonality = 20,
    BprmIds = 21,
    BprmPtrace = 22,
    BprmAmbient = 23,
    BprmPermitted = 24,
    BprmEffective = 25,
    BprmNewInvariant = 26,
    BprmAudit = 27,
    BprmSecurebits = 28,
    BprmFinalInvariant = 29,
    BprmSecureexec = 30,
}

#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 31] = [
    Stage::CapsetEntry,
    Stage::CapsetCapped,
    Stage::CapsetInheritablePermitted,
    Stage::CapsetInheritableBound,
    Stage::CapsetPermitted,
    Stage::CapsetEffective,
    Stage::CapsetAmbient,
    Stage::CapsetInvariant,
    Stage::FixSetuidEntry,
    Stage::FixSetuidUid,
    Stage::FixSetuidFsUid,
    Stage::PrctlEntry,
    Stage::PrctlBounding,
    Stage::PrctlSecurebits,
    Stage::PrctlKeepcaps,
    Stage::PrctlAmbient,
    Stage::BprmEntry,
    Stage::BprmOldInvariant,
    Stage::BprmFileCaps,
    Stage::BprmRoot,
    Stage::BprmPersonality,
    Stage::BprmIds,
    Stage::BprmPtrace,
    Stage::BprmAmbient,
    Stage::BprmPermitted,
    Stage::BprmEffective,
    Stage::BprmNewInvariant,
    Stage::BprmAudit,
    Stage::BprmSecurebits,
    Stage::BprmFinalInvariant,
    Stage::BprmSecureexec,
];

#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 31;
#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn injected_failure() -> c_int {
    #[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

const fn bit(cap: u32) -> u64 {
    1u64 << cap
}

fn cap_bit(cap: c_ulong) -> u64 {
    bit(cap as u32)
}

fn valid_cap(cap: c_ulong) -> bool {
    cap <= CAP_LAST_CAP as c_ulong
}

#[derive(Clone, Copy)]
struct Caps(u64);

impl Caps {
    fn subset(self, other: Caps) -> bool {
        self.0 & !other.0 == 0
    }

    fn full(self) -> bool {
        self.0 & CAP_VALID_MASK == CAP_VALID_MASK
    }
}

fn secure(state: &CapState, bit: u32) -> bool {
    state.securebits & (1u32 << bit) != 0
}

fn ambient_invariant(state: &CapState) -> bool {
    Caps(state.ambient).subset(Caps(state.permitted & state.inheritable))
}

/// Takes one consistent snapshot of a credential's capability state.
///
/// # Safety
///
/// `cred` must point to a live credential for the duration of the call.
unsafe fn state(cred: *const Cred) -> CapState {
    let mut state = MaybeUninit::<CapState>::uninit();
    // SAFETY: The caller guarantees a live credential and the output is
    // writable for one state snapshot.
    unsafe { bindings::rust_helper_capability_state(cred, state.as_mut_ptr()) };
    // SAFETY: The helper initialized every field.
    unsafe { state.assume_init() }
}

/// Takes one consistent snapshot of a credential's identity fields.
///
/// # Safety
///
/// `cred` must point to a live credential for the duration of the call.
unsafe fn ids(cred: *const Cred) -> CapIds {
    let mut ids = MaybeUninit::<CapIds>::uninit();
    // SAFETY: The caller guarantees a live credential and the output is
    // writable for one identity snapshot.
    unsafe { bindings::rust_helper_capability_ids(cred, ids.as_mut_ptr()) };
    // SAFETY: The helper initialized every field.
    unsafe { ids.assume_init() }
}

/// Publishes all four transition-controlled capability sets to a private
/// credential.
///
/// # Safety
///
/// `cred` must point to a writable credential owned by this transition.
unsafe fn publish_sets(cred: *mut Cred, state: &CapState) {
    // SAFETY: The caller owns the writable credential.
    unsafe {
        bindings::rust_helper_capability_set_sets(
            cred,
            state.effective,
            state.permitted,
            state.inheritable,
            state.ambient,
        )
    };
}

/// Publishes all six identity fields to a private credential.
///
/// # Safety
///
/// `cred` must point to a writable credential owned by this transition.
unsafe fn publish_ids(cred: *mut Cred, ids: &CapIds) {
    // SAFETY: The caller owns the writable credential.
    unsafe { bindings::rust_helper_capability_set_ids(cred, ids) };
}

/// Validates and applies a mass replacement of the current capability sets.
///
/// # Safety
///
/// `new` must be a writable, uncommitted credential. `old` must remain live
/// for the call, and each set pointer must be valid for one read.
#[export]
unsafe extern "C" fn cap_capset(
    new: *mut Cred,
    old: *const Cred,
    effective: *const Cap,
    inheritable: *const Cap,
    permitted: *const Cap,
) -> c_int {
    record(Stage::CapsetEntry);
    if fail_requested(Stage::CapsetEntry) {
        return injected_failure();
    }

    // SAFETY: The entry contract provides one live old credential.
    let old_state = unsafe { state(old) };
    // SAFETY: The entry contract provides one writable private credential.
    let new_state = unsafe { state(new) };
    // SAFETY: The effective-set pointer is valid for one read.
    let effective = Caps(unsafe { bindings::rust_helper_capability_value(effective) });
    // SAFETY: The inheritable-set pointer is valid for one read.
    let inheritable = Caps(unsafe { bindings::rust_helper_capability_value(inheritable) });
    // SAFETY: The permitted-set pointer is valid for one read.
    let permitted = Caps(unsafe { bindings::rust_helper_capability_value(permitted) });

    record(Stage::CapsetCapped);
    if fail_requested(Stage::CapsetCapped) {
        return injected_failure();
    }
    // SAFETY: This query uses the current task and credential namespaces.
    let capped = !unsafe { bindings::rust_helper_capability_current_has_setpcap() };

    record(Stage::CapsetInheritablePermitted);
    if fail_requested(Stage::CapsetInheritablePermitted) {
        return injected_failure();
    }
    if capped && !inheritable.subset(Caps(old_state.inheritable | old_state.permitted)) {
        return -(bindings::EPERM as c_int);
    }

    record(Stage::CapsetInheritableBound);
    if fail_requested(Stage::CapsetInheritableBound) {
        return injected_failure();
    }
    if !inheritable.subset(Caps(old_state.inheritable | old_state.bset)) {
        return -(bindings::EPERM as c_int);
    }

    record(Stage::CapsetPermitted);
    if fail_requested(Stage::CapsetPermitted) {
        return injected_failure();
    }
    if !permitted.subset(Caps(old_state.permitted)) {
        return -(bindings::EPERM as c_int);
    }

    record(Stage::CapsetEffective);
    if fail_requested(Stage::CapsetEffective) {
        return injected_failure();
    }
    if !effective.subset(permitted) {
        return -(bindings::EPERM as c_int);
    }

    record(Stage::CapsetAmbient);
    if fail_requested(Stage::CapsetAmbient) {
        return injected_failure();
    }
    let mut published = new_state;
    published.effective = effective.0;
    published.inheritable = inheritable.0;
    published.permitted = permitted.0;
    published.ambient &= permitted.0 & inheritable.0;

    record(Stage::CapsetInvariant);
    if fail_requested(Stage::CapsetInvariant) {
        return injected_failure();
    }
    if !ambient_invariant(&published) {
        // SAFETY: This path only emits the retained diagnostic.
        unsafe { bindings::rust_helper_capability_warn_invariant() };
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: `new` is the private writable credential supplied by capset.
    unsafe { publish_sets(new, &published) };
    0
}

fn root_uid(cred: *const Cred) -> u32 {
    // SAFETY: The caller supplies a live credential.
    unsafe { bindings::rust_helper_capability_root_uid(cred) }
}

/// Applies the traditional set-user-ID capability fixup to a private
/// credential.
///
/// # Safety
///
/// `new` must be a writable, uncommitted credential. `old` must remain live
/// for the call.
#[export]
unsafe extern "C" fn cap_task_fix_setuid(new: *mut Cred, old: *const Cred, flags: c_int) -> c_int {
    record(Stage::FixSetuidEntry);
    if fail_requested(Stage::FixSetuidEntry) {
        return injected_failure();
    }

    // SAFETY: Both credentials satisfy the entry contract.
    let old_state = unsafe { state(old) };
    // SAFETY: The new credential is writable for this transition.
    let mut new_state = unsafe { state(new) };
    // SAFETY: The old credential remains live for this call.
    let old_ids = unsafe { ids(old) };
    // SAFETY: The new credential remains live for this call.
    let new_ids = unsafe { ids(new) };
    let root = root_uid(old);

    match flags {
        LSM_SETID_RE | LSM_SETID_ID | LSM_SETID_RES => {
            if !secure(&old_state, SECURE_NO_SETUID_FIXUP) {
                record(Stage::FixSetuidUid);
                if fail_requested(Stage::FixSetuidUid) {
                    return injected_failure();
                }
                let old_had_root =
                    old_ids.uid == root || old_ids.euid == root || old_ids.suid == root;
                let new_has_root =
                    new_ids.uid == root || new_ids.euid == root || new_ids.suid == root;
                if old_had_root && !new_has_root {
                    if !secure(&old_state, SECURE_KEEP_CAPS) {
                        new_state.permitted = 0;
                        new_state.effective = 0;
                    }
                    new_state.ambient = 0;
                }
                if old_ids.euid == root && new_ids.euid != root {
                    new_state.effective = 0;
                }
                if old_ids.euid != root && new_ids.euid == root {
                    new_state.effective = new_state.permitted;
                }
            }
        }
        LSM_SETID_FS => {
            if !secure(&old_state, SECURE_NO_SETUID_FIXUP) {
                record(Stage::FixSetuidFsUid);
                if fail_requested(Stage::FixSetuidFsUid) {
                    return injected_failure();
                }
                if old_ids.fsuid == root && new_ids.fsuid != root {
                    new_state.effective &= !CAP_FS_SET_MASK;
                }
                if old_ids.fsuid != root && new_ids.fsuid == root {
                    new_state.effective |= new_state.permitted & CAP_FS_SET_MASK;
                }
            }
        }
        _ => return -(bindings::EINVAL as c_int),
    }

    // SAFETY: The changes are complete and `new` remains private and
    // writable. The identity fields are unchanged by this fixup.
    unsafe { publish_sets(new, &new_state) };
    0
}

fn prepare_creds() -> *mut Cred {
    // SAFETY: The helper acquires the current task's live credential state.
    unsafe { bindings::rust_helper_capability_prepare_creds() }
}

/// Commits one prepared credential.
///
/// # Safety
///
/// `cred` must be an uncommitted allocation returned by `prepare_creds()`.
unsafe fn commit_creds(cred: *mut Cred) -> c_int {
    // SAFETY: The caller transfers one prepared credential allocation.
    unsafe { bindings::rust_helper_capability_commit_creds(cred) }
}

fn set_securebits(cred: *mut Cred, securebits: u32) {
    // SAFETY: The caller owns the private writable credential.
    unsafe { bindings::rust_helper_capability_set_securebits(cred, securebits) };
}

fn set_bset(cred: *mut Cred, bset: u64) {
    // SAFETY: The caller owns the private writable credential.
    unsafe { bindings::rust_helper_capability_set_bset(cred, bset) };
}

fn change_securebit(cred: *mut Cred, state: &CapState, mask: u32, raise: bool) -> c_int {
    let mut securebits = state.securebits;
    if raise {
        securebits |= mask;
    } else {
        securebits &= !mask;
    }
    set_securebits(cred, securebits);
    // SAFETY: The prepared credential is uncommitted and owned by this path.
    unsafe { commit_creds(cred) }
}

fn change_bset(cred: *mut Cred, state: &CapState, cap: c_ulong) -> c_int {
    set_bset(cred, state.bset & !cap_bit(cap));
    // SAFETY: The prepared credential is uncommitted and owned by this path.
    unsafe { commit_creds(cred) }
}

fn change_ambient(cred: *mut Cred, state: &CapState, cap: Option<c_ulong>, raise: bool) -> c_int {
    let mut changed = *state;
    if let Some(cap) = cap {
        if raise {
            changed.ambient |= cap_bit(cap);
        } else {
            changed.ambient &= !cap_bit(cap);
        }
    } else {
        changed.ambient = 0;
    }
    // SAFETY: The caller owns the private writable credential.
    unsafe { publish_sets(cred, &changed) };
    // SAFETY: The prepared credential is uncommitted and owned by this path.
    unsafe { commit_creds(cred) }
}

/// Implements the capability module's process-control transitions.
///
/// # Safety
///
/// This entry point must run in the current task context.
#[export]
unsafe extern "C" fn cap_task_prctl(
    option: c_int,
    arg2: c_ulong,
    arg3: c_ulong,
    arg4: c_ulong,
    arg5: c_ulong,
) -> c_int {
    record(Stage::PrctlEntry);
    if fail_requested(Stage::PrctlEntry) {
        return injected_failure();
    }

    // SAFETY: The current task's credential is live for the call.
    let old = unsafe { bindings::rust_helper_capability_current_cred() };
    // SAFETY: The current credential is live.
    let old_state = unsafe { state(old) };

    match option {
        PR_CAPBSET_READ => {
            if !valid_cap(arg2) {
                return -(bindings::EINVAL as c_int);
            }
            if old_state.bset & cap_bit(arg2) != 0 {
                1
            } else {
                0
            }
        }
        PR_CAPBSET_DROP => {
            record(Stage::PrctlBounding);
            if fail_requested(Stage::PrctlBounding) {
                return injected_failure();
            }
            // SAFETY: This checks the current task's namespace.
            if !unsafe { bindings::rust_helper_capability_current_has_setpcap() } {
                return -(bindings::EPERM as c_int);
            }
            if !valid_cap(arg2) {
                return -(bindings::EINVAL as c_int);
            }
            let new = prepare_creds();
            if new.is_null() {
                return -(bindings::ENOMEM as c_int);
            }
            change_bset(new, &old_state, arg2)
        }
        PR_SET_SECUREBITS => {
            record(Stage::PrctlSecurebits);
            if fail_requested(Stage::PrctlSecurebits) {
                return injected_failure();
            }
            let Ok(requested) = u32::try_from(arg2) else {
                return -(bindings::EPERM as c_int);
            };
            let requested64 = u64::from(requested);
            let old_securebits = u64::from(old_state.securebits);
            if (((old_securebits & SECURE_ALL_LOCKS) >> 1) & (old_securebits ^ requested64) != 0)
                || (old_securebits & SECURE_ALL_LOCKS & !requested64 != 0)
                || (requested64 & !(SECURE_ALL_LOCKS | SECURE_ALL_BITS) != 0)
            {
                return -(bindings::EPERM as c_int);
            }

            // SAFETY: This checks the current task's namespace.
            if !unsafe { bindings::rust_helper_capability_current_has_setpcap() } {
                let unprivileged_and_locks =
                    SECURE_ALL_UNPRIVILEGED | (SECURE_ALL_UNPRIVILEGED << 1);
                let changed = old_securebits ^ requested64;
                if changed == 0 || changed & !unprivileged_and_locks != 0 {
                    return -(bindings::EPERM as c_int);
                }
            }

            let new = prepare_creds();
            if new.is_null() {
                return -(bindings::ENOMEM as c_int);
            }
            set_securebits(new, requested);
            // SAFETY: The prepared credential is owned by this path.
            unsafe { commit_creds(new) }
        }
        PR_GET_SECUREBITS => old_state.securebits as c_int,
        PR_GET_KEEPCAPS => {
            if secure(&old_state, SECURE_KEEP_CAPS) {
                1
            } else {
                0
            }
        }
        PR_SET_KEEPCAPS => {
            record(Stage::PrctlKeepcaps);
            if fail_requested(Stage::PrctlKeepcaps) {
                return injected_failure();
            }
            if arg2 > 1 {
                return -(bindings::EINVAL as c_int);
            }
            if secure(&old_state, SECURE_KEEP_CAPS_LOCKED) {
                return -(bindings::EPERM as c_int);
            }
            let new = prepare_creds();
            if new.is_null() {
                return -(bindings::ENOMEM as c_int);
            }
            change_securebit(new, &old_state, 1u32 << SECURE_KEEP_CAPS, arg2 != 0)
        }
        PR_CAP_AMBIENT => {
            record(Stage::PrctlAmbient);
            if fail_requested(Stage::PrctlAmbient) {
                return injected_failure();
            }
            if arg2 == PR_CAP_AMBIENT_CLEAR_ALL {
                if arg3 | arg4 | arg5 != 0 {
                    return -(bindings::EINVAL as c_int);
                }
                let new = prepare_creds();
                if new.is_null() {
                    return -(bindings::ENOMEM as c_int);
                }
                return change_ambient(new, &old_state, None, false);
            }

            if !valid_cap(arg3) || arg4 | arg5 != 0 {
                return -(bindings::EINVAL as c_int);
            }
            if arg2 == PR_CAP_AMBIENT_IS_SET {
                return if old_state.ambient & cap_bit(arg3) != 0 {
                    1
                } else {
                    0
                };
            }
            if arg2 != PR_CAP_AMBIENT_RAISE && arg2 != PR_CAP_AMBIENT_LOWER {
                return -(bindings::EINVAL as c_int);
            }
            if arg2 == PR_CAP_AMBIENT_RAISE
                && (old_state.permitted & cap_bit(arg3) == 0
                    || old_state.inheritable & cap_bit(arg3) == 0
                    || secure(&old_state, SECURE_NO_CAP_AMBIENT_RAISE))
            {
                return -(bindings::EPERM as c_int);
            }

            let new = prepare_creds();
            if new.is_null() {
                return -(bindings::ENOMEM as c_int);
            }
            change_ambient(new, &old_state, Some(arg3), arg2 == PR_CAP_AMBIENT_RAISE)
        }
        _ => -(bindings::ENOSYS as c_int),
    }
}

fn nonroot_raised(
    new_state: &CapState,
    old_state: &CapState,
    new_ids: &CapIds,
    old_ids: &CapIds,
    root: u32,
    has_fcap: bool,
    root_privileged: bool,
) -> bool {
    let effective_grew = !Caps(new_state.effective).subset(Caps(new_state.ambient));
    let effective_full = Caps(new_state.effective).full();
    let is_eff_or_real = new_ids.euid == root || new_ids.uid == root;
    let is_suid = new_ids.euid != new_ids.uid && new_ids.euid == root;
    let permitted_gained = !Caps(new_state.permitted).subset(Caps(old_state.permitted));
    let ambient_gained = !Caps(new_state.ambient).subset(Caps(old_state.ambient));

    (effective_grew && !(effective_full && is_eff_or_real && root_privileged))
        || (root_privileged && is_suid && !effective_full)
        || (new_ids.euid == old_ids.euid && ((has_fcap && permitted_gained) || ambient_gained))
}

/// Constructs the proposed capability state for an exec transition.
///
/// # Safety
///
/// `bprm` and `file` must remain live for the call. `bprm->cred` must be a
/// writable credential owned by the exec transaction.
#[export]
unsafe extern "C" fn cap_bprm_creds_from_file(bprm: *mut Bprm, file: *const File) -> c_int {
    record(Stage::BprmEntry);
    if fail_requested(Stage::BprmEntry) {
        return injected_failure();
    }

    // SAFETY: The exec transaction keeps the current and proposed
    // credentials live, and the helper returns that proposed credential.
    let old = unsafe { bindings::rust_helper_capability_current_cred() };
    // SAFETY: The exec transaction keeps the proposed credential live.
    let new = unsafe { bindings::rust_helper_capability_bprm_cred(bprm) };
    // SAFETY: Both credential pointers satisfy the entry contract.
    let old_state = unsafe { state(old) };
    // SAFETY: The proposed credential is writable for this transition.
    let mut new_state = unsafe { state(new) };
    // SAFETY: Both credential pointers satisfy the entry contract.
    let old_ids = unsafe { ids(old) };
    // SAFETY: The proposed credential remains live for this transition.
    let mut new_ids = unsafe { ids(new) };

    record(Stage::BprmOldInvariant);
    if fail_requested(Stage::BprmOldInvariant) {
        return injected_failure();
    }
    if !ambient_invariant(&old_state) {
        // SAFETY: This path only emits the retained diagnostic.
        unsafe { bindings::rust_helper_capability_warn_invariant() };
        return -(bindings::EPERM as c_int);
    }

    new_state.permitted = 0;
    // SAFETY: The exec transaction owns this private writable credential.
    unsafe { publish_sets(new, &new_state) };
    record(Stage::BprmFileCaps);
    if fail_requested(Stage::BprmFileCaps) {
        return injected_failure();
    }
    let mut file_caps = MaybeUninit::<FileCaps>::uninit();
    // SAFETY: The binary parameters and file remain live, and the output is
    // writable for one decoded file-capability snapshot.
    let file_caps_error =
        unsafe { bindings::rust_helper_capability_file_caps(bprm, file, file_caps.as_mut_ptr()) };
    if file_caps_error != 0 {
        return file_caps_error;
    }
    // SAFETY: A successful helper call initialized the output.
    let file_caps = unsafe { file_caps.assume_init() };
    let mut effective = file_caps.magic_etc & bindings::VFS_CAP_FLAGS_EFFECTIVE != 0;
    let has_fcap = file_caps.magic_etc & bindings::VFS_CAP_REVISION_MASK != 0;
    new_state.permitted =
        (new_state.bset & file_caps.permitted) | (new_state.inheritable & file_caps.inheritable);
    if file_caps.permitted & !new_state.permitted != 0 && effective {
        new_state.permitted = 0;
        // SAFETY: The failed transition still owns this private credential.
        unsafe { publish_sets(new, &new_state) };
        return -(bindings::EPERM as c_int);
    }

    record(Stage::BprmRoot);
    if fail_requested(Stage::BprmRoot) {
        return injected_failure();
    }
    let root = root_uid(old);
    let root_privileged = !secure(&old_state, SECURE_NOROOT);
    let is_suid = new_ids.euid != new_ids.uid && new_ids.euid == root;
    if root_privileged {
        if has_fcap && is_suid {
            // SAFETY: The exec transaction keeps the filename live.
            unsafe { bindings::rust_helper_capability_warn_mixed(bprm) };
        } else {
            if new_ids.euid == root || new_ids.uid == root {
                new_state.permitted = old_state.bset | old_state.inheritable;
            }
            if new_ids.euid == root {
                effective = true;
            }
        }
    }

    record(Stage::BprmPersonality);
    if fail_requested(Stage::BprmPersonality) {
        return injected_failure();
    }
    if !Caps(new_state.permitted).subset(Caps(old_state.permitted)) {
        // SAFETY: The binary parameters remain live for this transaction.
        unsafe { bindings::rust_helper_capability_bprm_set_per_clear(bprm) };
    }

    record(Stage::BprmIds);
    if fail_requested(Stage::BprmIds) {
        return injected_failure();
    }
    // SAFETY: The proposed identity belongs to this exec transaction.
    let id_changed = new_ids.euid != old_ids.euid
        || !unsafe { bindings::rust_helper_capability_in_group(new_ids.egid) };
    let permitted_gained = !Caps(new_state.permitted).subset(Caps(old_state.permitted));

    record(Stage::BprmPtrace);
    if fail_requested(Stage::BprmPtrace) {
        return injected_failure();
    }
    if id_changed || permitted_gained {
        // SAFETY: The binary parameters remain live for this transaction.
        let unsafe_flags = unsafe { bindings::rust_helper_capability_bprm_unsafe(bprm) };
        // SAFETY: The proposed credential and namespace remain live.
        let ptracer_capable = unsafe { bindings::rust_helper_capability_ptracer_capable(new) };
        if (unsafe_flags & !(bindings::LSM_UNSAFE_PTRACE as c_int)) != 0 || !ptracer_capable {
            // SAFETY: The proposed credential and namespace remain live.
            let setuid_capable = unsafe { bindings::rust_helper_capability_ns_capable_setuid(new) };
            if !setuid_capable || unsafe_flags & bindings::LSM_UNSAFE_NO_NEW_PRIVS as c_int != 0 {
                new_ids.euid = new_ids.uid;
                new_ids.egid = new_ids.gid;
            }
            new_state.permitted &= old_state.permitted;
        }
    }

    record(Stage::BprmAmbient);
    if fail_requested(Stage::BprmAmbient) {
        return injected_failure();
    }
    new_ids.suid = new_ids.euid;
    new_ids.fsuid = new_ids.euid;
    new_ids.sgid = new_ids.egid;
    new_ids.fsgid = new_ids.egid;
    if has_fcap || id_changed {
        new_state.ambient = 0;
    }

    record(Stage::BprmPermitted);
    if fail_requested(Stage::BprmPermitted) {
        return injected_failure();
    }
    new_state.permitted |= new_state.ambient;

    record(Stage::BprmEffective);
    if fail_requested(Stage::BprmEffective) {
        return injected_failure();
    }
    new_state.effective = if effective {
        new_state.permitted
    } else {
        new_state.ambient
    };

    record(Stage::BprmNewInvariant);
    if fail_requested(Stage::BprmNewInvariant) {
        return injected_failure();
    }
    if !ambient_invariant(&new_state) {
        // SAFETY: This path only emits the retained diagnostic.
        unsafe { bindings::rust_helper_capability_warn_invariant() };
        return -(bindings::EPERM as c_int);
    }

    // Publish the proposed transition before callbacks that observe it.
    // SAFETY: The exec transaction owns this private writable credential.
    unsafe {
        publish_sets(new, &new_state);
        publish_ids(new, &new_ids);
    };

    record(Stage::BprmAudit);
    if fail_requested(Stage::BprmAudit) {
        return injected_failure();
    }
    if nonroot_raised(
        &new_state,
        &old_state,
        &new_ids,
        &old_ids,
        root,
        has_fcap,
        root_privileged,
    ) {
        // SAFETY: All three callback inputs remain live for the exec
        // transaction.
        let audit = unsafe { bindings::rust_helper_capability_audit(bprm, new, old) };
        if audit != 0 {
            return audit;
        }
    }

    record(Stage::BprmSecurebits);
    if fail_requested(Stage::BprmSecurebits) {
        return injected_failure();
    }
    new_state.securebits &= !(1u32 << SECURE_KEEP_CAPS);
    set_securebits(new, new_state.securebits);

    record(Stage::BprmFinalInvariant);
    if fail_requested(Stage::BprmFinalInvariant) {
        return injected_failure();
    }
    if !ambient_invariant(&new_state) {
        // SAFETY: This path only emits the retained diagnostic.
        unsafe { bindings::rust_helper_capability_warn_invariant() };
        return -(bindings::EPERM as c_int);
    }

    record(Stage::BprmSecureexec);
    let secureexec = id_changed
        || new_ids.euid != old_ids.uid
        || new_ids.egid != old_ids.gid
        || (new_ids.uid != root
            && (effective || !Caps(new_state.permitted).subset(Caps(new_state.ambient))));
    // SAFETY: The binary parameters remain live for this transaction.
    unsafe { bindings::rust_helper_capability_bprm_set_secureexec(bprm, secureexec) };
    0
}

#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
/// Resets all native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_capability_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
/// Returns the observation count for one transition stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_capability_test_count(stage: c_uint) -> u32 {
    if stage >= STAGE_COUNT as c_uint {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_capability_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
/// Requests one failure at a transition stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_capability_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST)]
/// Simulates one transition-stage failure.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_capability_test_simulate_failure(stage: c_uint) -> c_int {
    if stage >= STAGE_COUNT as c_uint {
        return -(bindings::EINVAL as c_int);
    }
    let stage = STAGE_VALUES[stage as usize];
    record(stage);
    if fail_requested(stage) {
        injected_failure()
    } else {
        -(bindings::EINVAL as c_int)
    }
}
