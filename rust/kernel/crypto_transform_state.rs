// SPDX-License-Identifier: GPL-2.0-only

//! Native crypto transform lifecycle state.
//!
//! Rust directly defines transform allocation, frontend initialization,
//! algorithm callback ordering, lookup retries, spawn transform creation,
//! failure rollback, and final sensitive release. C retains the shared crypto
//! layouts, algorithm registry and lookup locking, module references,
//! frontend callbacks, allocation and error-pointer primitives, and the
//! complete fallback.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_char, c_int, c_uint, c_void};
use core::mem::size_of;
use core::ptr::{read, write};
use macros::export;

#[cfg(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type CryptoAlg = bindings::crypto_alg;
type CryptoFrontend = bindings::crypto_type;
type CryptoSpawn = bindings::crypto_spawn;
type CryptoTfm = bindings::crypto_tfm;

const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EINTR: c_int = -(bindings::EINTR as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const NUMA_NO_NODE: c_int = bindings::NUMA_NO_NODE;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    AllocBaseEntry = 0,
    AllocBaseAllocate,
    AllocBaseAlgorithmInit,
    AllocBaseRollback,
    AllocNamedEntry,
    AllocNamedLookupRetry,
    CreateEntry,
    CreateFrontendAlloc,
    CreateFrontendInit,
    CreateAlgorithmInit,
    CreateRollback,
    DestroyEntry,
    SpawnTfmEntry,
    SpawnTfmFlags,
    SpawnTfmRollback,
    SpawnTfm2Entry,
    SpawnTfm2Rollback,
    BaseEntry,
    BaseLookupRetry,
    BaseRollback,
}

#[derive(Clone, Copy)]
#[repr(u32)]
enum Failure {
    AllocBase = 0,
    FrontendAlloc,
    FrontendInit,
    AlgorithmInit,
}

#[cfg(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 20;
#[cfg(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[inline]
fn gate(failure: Failure) -> bool {
    #[cfg(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST)]
    if NEXT_FAILURE
        .compare_exchange(
            failure as u32,
            u32::MAX,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }

    #[cfg(not(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST))]
    let _ = failure;

    false
}

fn error_ptr<T>(error: c_int) -> *mut T {
    unsafe { bindings::rust_helper_crypto_error_ptr(error) }.cast()
}

fn is_error<T>(ptr: *const T) -> bool {
    unsafe { bindings::rust_helper_crypto_is_error(ptr.cast()) }
}

fn error_value<T>(ptr: *const T) -> c_int {
    unsafe { bindings::rust_helper_crypto_error_value(ptr.cast()) }
}

unsafe fn alloc_memory(size: usize) -> *mut c_void {
    unsafe { bindings::rust_helper_crypto_alloc(size) }
}

unsafe fn alloc_memory_node(size: usize, node: c_int) -> *mut c_void {
    unsafe { bindings::rust_helper_crypto_alloc_node(size, node) }
}

unsafe fn free_memory(mem: *mut c_void) {
    unsafe { bindings::rust_helper_crypto_free(mem) };
}

unsafe fn free_memory_sensitive(mem: *mut c_void) {
    unsafe { bindings::rust_helper_crypto_free_sensitive(mem) };
}

unsafe fn context_size(alg: *mut CryptoAlg, type_: c_uint, mask: c_uint) -> c_uint {
    unsafe { bindings::rust_helper_crypto_ctxsize(alg, type_, mask) }
}

unsafe fn exit_frontend(tfm: *mut CryptoTfm) {
    unsafe { bindings::rust_helper_crypto_exit_ops(tfm) };
}

unsafe fn spawn_algorithm(spawn: *mut CryptoSpawn) -> *mut CryptoAlg {
    unsafe { bindings::rust_helper_crypto_spawn_alg(spawn) }
}

unsafe fn frontend_extsize(alg: *mut CryptoAlg, frontend: *const CryptoFrontend) -> c_uint {
    let callback = unsafe { read(&raw const (*frontend).extsize) }
        .expect("crypto frontend must provide extsize");
    unsafe { callback(alg) }
}

unsafe fn frontend_init(tfm: *mut CryptoTfm, frontend: *const CryptoFrontend) -> c_int {
    let callback = unsafe { read(&raw const (*frontend).init_tfm) }
        .expect("crypto frontend must provide init_tfm");
    unsafe { callback(tfm) }
}

/// Allocates and initializes a base transform from an owned algorithm reference.
///
/// # Safety
///
/// `alg` must own a live algorithm and module reference and must remain valid
/// for the call. On success ownership transfers to the returned transform.
#[export]
unsafe extern "C" fn __crypto_alloc_tfm(
    alg: *mut CryptoAlg,
    type_: c_uint,
    mask: c_uint,
) -> *mut CryptoTfm {
    record(Stage::AllocBaseEntry);
    record(Stage::AllocBaseAllocate);
    if gate(Failure::AllocBase) {
        return error_ptr(ENOMEM);
    }

    let tfm_size = size_of::<CryptoTfm>() + unsafe { context_size(alg, type_, mask) } as usize;
    let tfm = unsafe { alloc_memory(tfm_size) }.cast::<CryptoTfm>();
    if tfm.is_null() {
        return error_ptr(ENOMEM);
    }

    unsafe { write(&raw mut (*tfm).__crt_alg, alg) };

    let mut err = 0;
    let has_exit = unsafe { (*tfm).exit.is_some() };
    if !has_exit {
        record(Stage::AllocBaseAlgorithmInit);
        if gate(Failure::AlgorithmInit) {
            err = EIO;
        } else if let Some(callback) = unsafe { read(&raw const (*alg).cra_init) } {
            err = unsafe { callback(tfm) };
        }
    }

    if err != 0 {
        record(Stage::AllocBaseRollback);
        unsafe { exit_frontend(tfm) };
        if err == EAGAIN {
            unsafe { bindings::crypto_shoot_alg(alg) };
        }
        unsafe { free_memory(tfm.cast()) };
        return error_ptr(err);
    }

    tfm
}

/// Locates an algorithm and allocates a base transform.
///
/// # Safety
///
/// `alg_name` must be a valid NUL-terminated algorithm name.
#[export]
unsafe extern "C" fn crypto_alloc_base(
    alg_name: *const c_char,
    type_: c_uint,
    mask: c_uint,
) -> *mut CryptoTfm {
    record(Stage::BaseEntry);
    loop {
        let alg = unsafe { bindings::crypto_alg_mod_lookup(alg_name, type_, mask) };
        if is_error(alg) {
            let err = error_value(alg);
            if err != EAGAIN {
                record(Stage::BaseRollback);
                return error_ptr(err);
            }
            if unsafe { bindings::rust_helper_crypto_fatal_signal_pending() } {
                record(Stage::BaseRollback);
                return error_ptr(EINTR);
            }
            record(Stage::BaseLookupRetry);
            continue;
        }

        let tfm = unsafe { __crypto_alloc_tfm(alg, type_, mask) };
        if !is_error(tfm) {
            return tfm;
        }

        unsafe { bindings::crypto_mod_put(alg) };
        let err = error_value(tfm);
        if err != EAGAIN {
            record(Stage::BaseRollback);
            return error_ptr(err);
        }
        if unsafe { bindings::rust_helper_crypto_fatal_signal_pending() } {
            record(Stage::BaseRollback);
            return error_ptr(EINTR);
        }
        record(Stage::BaseLookupRetry);
    }
}

/// Creates and initializes a frontend transform in the requested NUMA node.
///
/// # Safety
///
/// `alg` must own a live algorithm and module reference. `frontend` must
/// remain valid and provide its required size and initialization callbacks.
#[export]
unsafe extern "C" fn crypto_create_tfm_node(
    alg: *mut CryptoAlg,
    frontend: *const CryptoFrontend,
    node: c_int,
) -> *mut c_void {
    record(Stage::CreateEntry);
    record(Stage::CreateFrontendAlloc);
    if gate(Failure::FrontendAlloc) {
        return error_ptr(ENOMEM);
    }

    let extsize = unsafe { frontend_extsize(alg, frontend) } as usize;
    let tfmsize = unsafe { (*frontend).tfmsize } as usize;
    let size = tfmsize + size_of::<CryptoTfm>() + extsize;
    let mem = unsafe { alloc_memory_node(size, node) };
    if mem.is_null() {
        return error_ptr(ENOMEM);
    }

    let tfm = unsafe { mem.cast::<u8>().add(tfmsize) }.cast::<CryptoTfm>();
    unsafe {
        write(&raw mut (*tfm).__crt_alg, alg);
        write(&raw mut (*tfm).node, node);
        write(&raw mut (*tfm).fb, tfm);
    }

    record(Stage::CreateFrontendInit);
    if gate(Failure::FrontendInit) {
        unsafe { free_memory(mem) };
        return error_ptr(EIO);
    }
    let err = unsafe { frontend_init(tfm, frontend) };
    if err != 0 {
        record(Stage::CreateRollback);
        if err == EAGAIN {
            unsafe { bindings::crypto_shoot_alg(alg) };
        }
        unsafe { free_memory(mem) };
        return error_ptr(err);
    }

    let has_exit = unsafe { (*tfm).exit.is_some() };
    if !has_exit {
        record(Stage::CreateAlgorithmInit);
        let mut init_err = 0;
        if gate(Failure::AlgorithmInit) {
            init_err = EIO;
        } else if let Some(callback) = unsafe { read(&raw const (*alg).cra_init) } {
            init_err = unsafe { callback(tfm) };
        }
        if init_err != 0 {
            record(Stage::CreateRollback);
            unsafe { exit_frontend(tfm) };
            if init_err == EAGAIN {
                unsafe { bindings::crypto_shoot_alg(alg) };
            }
            unsafe { free_memory(mem) };
            return error_ptr(init_err);
        }
    }

    mem
}

/// Locates and allocates a named frontend transform.
///
/// # Safety
///
/// `alg_name` must be a valid NUL-terminated name, and `frontend` must remain
/// valid and provide its required callbacks.
#[export]
unsafe extern "C" fn crypto_alloc_tfm_node(
    alg_name: *const c_char,
    frontend: *const CryptoFrontend,
    type_: c_uint,
    mask: c_uint,
    node: c_int,
) -> *mut c_void {
    record(Stage::AllocNamedEntry);
    loop {
        let alg = unsafe { bindings::crypto_find_alg(alg_name, frontend, type_, mask) };
        if is_error(alg) {
            let err = error_value(alg);
            record(Stage::AllocNamedLookupRetry);
            if err != EAGAIN {
                return error_ptr(err);
            }
            if unsafe { bindings::rust_helper_crypto_fatal_signal_pending() } {
                return error_ptr(EINTR);
            }
            continue;
        }

        let tfm = unsafe { crypto_create_tfm_node(alg, frontend, node) };
        if !is_error(tfm) {
            return tfm;
        }

        unsafe { bindings::crypto_mod_put(alg) };
        let err = error_value(tfm);
        if err != EAGAIN {
            record(Stage::AllocNamedLookupRetry);
            return error_ptr(err);
        }
        if unsafe { bindings::rust_helper_crypto_fatal_signal_pending() } {
            record(Stage::AllocNamedLookupRetry);
            return error_ptr(EINTR);
        }
        record(Stage::AllocNamedLookupRetry);
    }
}

/// Destroys one live transform and releases its final allocation.
///
/// # Safety
///
/// `mem` must be the original allocation base and `tfm` its embedded or
/// leading transform. Error pointers and null are accepted as no-ops.
#[export]
unsafe extern "C" fn crypto_destroy_tfm(mem: *mut c_void, tfm: *mut CryptoTfm) {
    record(Stage::DestroyEntry);
    if mem.is_null() || is_error(mem) {
        return;
    }

    let alg = unsafe { (*tfm).__crt_alg };
    if unsafe { (*tfm).exit.is_none() } {
        if let Some(callback) = unsafe { read(&raw const (*alg).cra_exit) } {
            unsafe { callback(tfm) };
        }
    }
    unsafe { exit_frontend(tfm) };
    unsafe { bindings::crypto_mod_put(alg) };
    unsafe { free_memory_sensitive(mem) };
}

/// Creates a flags-checked base transform from a spawn.
///
/// # Safety
///
/// `spawn` must remain valid for the call. Its algorithm reference ownership
/// transfers to the returned transform on success.
#[export]
unsafe extern "C" fn crypto_spawn_tfm(
    spawn: *mut CryptoSpawn,
    type_: c_uint,
    mask: c_uint,
) -> *mut CryptoTfm {
    record(Stage::SpawnTfmEntry);
    let alg = unsafe { spawn_algorithm(spawn) };
    if is_error(alg) {
        return alg.cast();
    }

    if (unsafe { (*alg).cra_flags } ^ type_) & mask != 0 {
        record(Stage::SpawnTfmFlags);
        unsafe { bindings::crypto_mod_put(alg) };
        return error_ptr(EINVAL);
    }

    let tfm = unsafe { __crypto_alloc_tfm(alg, type_, mask) };
    if is_error(tfm) {
        record(Stage::SpawnTfmRollback);
        unsafe { bindings::crypto_mod_put(alg) };
    }
    tfm
}

/// Creates a frontend transform from a spawn.
///
/// # Safety
///
/// `spawn` must remain valid and provide a live algorithm and frontend. The
/// acquired algorithm reference transfers on success.
#[export]
unsafe extern "C" fn crypto_spawn_tfm2(spawn: *mut CryptoSpawn) -> *mut c_void {
    record(Stage::SpawnTfm2Entry);
    let alg = unsafe { spawn_algorithm(spawn) };
    if is_error(alg) {
        return alg.cast();
    }

    let frontend = unsafe { (*spawn).frontend };
    let tfm = unsafe { crypto_create_tfm_node(alg, frontend, NUMA_NO_NODE) };
    if is_error(tfm) {
        record(Stage::SpawnTfm2Rollback);
        unsafe { bindings::crypto_mod_put(alg) };
    }
    tfm
}

#[cfg(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_crypto_transform_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_crypto_transform_state_test_count(stage: c_uint) -> c_uint {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_crypto_transform_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_CRYPTO_TRANSFORM_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_crypto_transform_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Relaxed);
}
