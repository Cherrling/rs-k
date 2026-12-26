// SPDX-License-Identifier: GPL-2.0-only

//! Native BPF program reference and final-release state.
//!
//! Rust directly defines program reference arithmetic, conditional reference
//! acquisition, fd/type admission, stable ID lookup, the exported final put
//! and free entries, deferred work and RCU callbacks, and final allocation
//! release. C retains shared layouts, allocation, IDR and fd publication,
//! JIT, map, BTF, module, security, workqueue, RCU, and complete fallback
//! boundaries.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_long, c_uint};
use core::ptr;
use macros::export;

#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Aux = bindings::bpf_prog_aux;
type FdHandle = bindings::rust_bpf_prog_fd_handle;
type File = bindings::file;
type Inode = bindings::inode;
type Prog = bindings::bpf_prog;
type ProgType = bindings::bpf_prog_type;
type RcuHead = bindings::callback_head;
type Work = bindings::work_struct;

const EBADF: c_int = bindings::EBADF as c_int;
const EINVAL: c_int = bindings::EINVAL as c_int;
const ENOENT: c_int = bindings::ENOENT as c_int;
const ENOMEM: c_int = bindings::ENOMEM as c_int;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    ProgAdd = 0,
    ProgSub = 1,
    ProgInc = 2,
    ProgIncNotZero = 3,
    ProgGetTypeDev = 4,
    ProgPut = 5,
    ProgFree = 6,
    ProgGet = 7,
    ProgGetOk = 8,
    ProgGetCurrOrNext = 9,
    ProgById = 10,
    ProgRelease = 11,
    ProgPutInner = 12,
    ProgPutNoref = 13,
    ProgPutRcu = 14,
    ProgPutRcuTasks = 15,
    ProgPutDeferred = 16,
    ProgFreeDeferred = 17,
    CoreFree = 18,
    GetFdRollback = 19,
    GetIncRollback = 20,
    CurrLockRollback = 21,
    ByIdLockRollback = 22,
}

#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 23;
#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
fn failure_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

#[cfg(not(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST))]
fn failure_requested(_stage: Stage) -> bool {
    false
}

#[inline]
fn gate(stage: Stage) -> bool {
    record(stage);
    if failure_requested(stage) {
        #[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[inline]
fn error_ptr(error: c_int) -> *mut Prog {
    unsafe { bindings::rust_helper_bpf_prog_from_error(-(error as c_long)) }
}

#[inline]
fn is_error(prog: *const Prog) -> bool {
    unsafe { bindings::rust_helper_bpf_prog_is_error(prog) }
}

unsafe fn ref_add(prog: *mut Prog, value: i64) {
    unsafe { bindings::rust_helper_bpf_prog_ref_add(prog, value) };
}

unsafe fn ref_sub_return(prog: *mut Prog, value: i64) -> i64 {
    unsafe { bindings::rust_helper_bpf_prog_ref_sub_return(prog, value) }
}

unsafe fn ref_inc(prog: *mut Prog) {
    unsafe { bindings::rust_helper_bpf_prog_ref_inc(prog) };
}

unsafe fn ref_fetch_add_unless(prog: *mut Prog, value: i64, unless: i64) -> i64 {
    unsafe { bindings::rust_helper_bpf_prog_ref_fetch_add_unless(prog, value, unless) }
}

unsafe fn ref_dec_and_test(prog: *mut Prog) -> bool {
    unsafe { bindings::rust_helper_bpf_prog_ref_dec_and_test(prog) }
}

unsafe fn prog_aux(prog: *const Prog) -> *mut Aux {
    unsafe { bindings::rust_helper_bpf_prog_aux(prog) }
}

unsafe fn aux_prog(aux: *const Aux) -> *mut Prog {
    unsafe { bindings::rust_helper_bpf_prog_aux_prog(aux) }
}

unsafe fn work_aux(work: *const Work) -> *mut Aux {
    unsafe { bindings::rust_helper_bpf_prog_work_aux(work) }
}

unsafe fn rcu_aux(rcu: *const RcuHead) -> *mut Aux {
    unsafe { bindings::rust_helper_bpf_prog_rcu_aux(rcu) }
}

unsafe fn aux_work(aux: *mut Aux) -> *mut Work {
    unsafe { bindings::rust_helper_bpf_prog_aux_work(aux) }
}

unsafe fn prog_type(prog: *const Prog) -> ProgType {
    unsafe { bindings::rust_helper_bpf_prog_type(prog) }
}

unsafe fn prog_offloaded(aux: *const Aux) -> bool {
    unsafe { bindings::rust_helper_bpf_prog_is_offloaded(aux) }
}

unsafe fn prog_sleepable(prog: *const Prog) -> bool {
    unsafe { bindings::rust_helper_bpf_prog_sleepable(prog) }
}

unsafe fn prog_tramp_linked(aux: *const Aux) -> bool {
    unsafe { bindings::rust_helper_bpf_prog_tramp_linked(aux) }
}

unsafe fn prog_in_hardirq() -> bool {
    unsafe { bindings::rust_helper_bpf_prog_in_hardirq() }
}

unsafe fn init_work(work: *mut Work, func: unsafe extern "C" fn(*mut Work)) {
    unsafe { bindings::rust_helper_bpf_prog_init_work(work, Some(func)) };
}

unsafe fn schedule_work(work: *mut Work) {
    let _ = unsafe { bindings::rust_helper_bpf_prog_schedule_work(work) };
}

unsafe fn call_rcu(aux: *mut Aux, func: unsafe extern "C" fn(*mut RcuHead)) {
    unsafe { bindings::rust_helper_bpf_prog_call_rcu(aux, Some(func)) };
}

unsafe fn call_rcu_tasks(aux: *mut Aux, func: unsafe extern "C" fn(*mut RcuHead)) {
    unsafe { bindings::rust_helper_bpf_prog_call_rcu_tasks(aux, Some(func)) };
}

unsafe fn call_rcu_tasks_trace(aux: *mut Aux, func: unsafe extern "C" fn(*mut RcuHead)) {
    unsafe { bindings::rust_helper_bpf_prog_call_rcu_tasks_trace(aux, Some(func)) };
}

/// Adds a caller-owned bulk reference count.
///
/// # Safety
///
/// `prog` and its auxiliary record must be live.
#[export]
unsafe extern "C" fn bpf_prog_add(prog: *mut Prog, value: c_int) {
    if gate(Stage::ProgAdd) {
        return;
    }
    unsafe { ref_add(prog, i64::from(value)) };
}

/// Removes a caller-owned bulk reference count.
///
/// # Safety
///
/// `prog` and its auxiliary record must be live, and another owned reference
/// must prevent the count from reaching zero.
#[export]
unsafe extern "C" fn bpf_prog_sub(prog: *mut Prog, value: c_int) {
    if gate(Stage::ProgSub) {
        return;
    }
    let remaining = unsafe { ref_sub_return(prog, i64::from(value)) };
    unsafe { bindings::rust_helper_bpf_prog_warn(remaining == 0) };
}

/// Adds one unconditional live reference.
///
/// # Safety
///
/// `prog` and its auxiliary record must be live.
#[export]
unsafe extern "C" fn bpf_prog_inc(prog: *mut Prog) {
    if gate(Stage::ProgInc) {
        return;
    }
    unsafe { ref_inc(prog) };
}

/// Adds one reference unless the count is zero.
///
/// # Safety
///
/// `prog` and its auxiliary record must remain allocated during the atomic
/// acquisition attempt.
#[export]
unsafe extern "C" fn bpf_prog_inc_not_zero(prog: *mut Prog) -> *mut Prog {
    if gate(Stage::ProgIncNotZero) {
        return error_ptr(ENOMEM);
    }
    if unsafe { ref_fetch_add_unless(prog, 1, 0) } == 0 {
        error_ptr(ENOENT)
    } else {
        prog
    }
}

/// Checks whether a program may be attached for the requested type.
///
/// # Safety
///
/// `prog` must be a live program when `attach_type` is non-null.
#[export]
unsafe extern "C" fn bpf_prog_get_ok(
    prog: *mut Prog,
    attach_type: *mut ProgType,
    attach_drv: bool,
) -> bool {
    if gate(Stage::ProgGetOk) {
        return false;
    }
    if attach_type.is_null() {
        return true;
    }
    if unsafe { prog_type(prog) } != unsafe { *attach_type } {
        return false;
    }
    let aux = unsafe { prog_aux(prog) };
    !unsafe { prog_offloaded(aux) } || attach_drv
}

unsafe fn get_from_fd(ufd: u32, attach_type: *mut ProgType, attach_drv: bool) -> *mut Prog {
    let mut handle = FdHandle { word: 0 };
    unsafe { bindings::rust_helper_bpf_prog_fd_get(ufd, &mut handle) };
    if gate(Stage::GetFdRollback) {
        unsafe { bindings::rust_helper_bpf_prog_fd_put(&mut handle) };
        return error_ptr(ENOMEM);
    }
    if unsafe { bindings::rust_helper_bpf_prog_fd_empty(&handle) } {
        unsafe { bindings::rust_helper_bpf_prog_fd_put(&mut handle) };
        return error_ptr(EBADF);
    }
    if !unsafe { bindings::rust_helper_bpf_prog_file_is_prog(&handle) } {
        unsafe { bindings::rust_helper_bpf_prog_fd_put(&mut handle) };
        return error_ptr(EINVAL);
    }
    let prog = unsafe { bindings::rust_helper_bpf_prog_file_private(&handle) };
    if !unsafe { bpf_prog_get_ok(prog, attach_type, attach_drv) } {
        unsafe { bindings::rust_helper_bpf_prog_fd_put(&mut handle) };
        return error_ptr(EINVAL);
    }
    if gate(Stage::GetIncRollback) {
        unsafe { bindings::rust_helper_bpf_prog_fd_put(&mut handle) };
        return error_ptr(ENOMEM);
    }
    unsafe {
        bpf_prog_inc(prog);
        bindings::rust_helper_bpf_prog_fd_put(&mut handle);
    }
    prog
}

/// Gets a program reference by fd without type admission.
///
/// # Safety
///
/// The caller must consume the returned reference or error pointer.
#[export]
unsafe extern "C" fn bpf_prog_get(ufd: u32) -> *mut Prog {
    if gate(Stage::ProgGet) {
        return error_ptr(ENOMEM);
    }
    unsafe { get_from_fd(ufd, ptr::null_mut(), false) }
}

/// Gets a program reference by fd with type and driver-offload admission.
///
/// # Safety
///
/// The caller must consume the returned reference or error pointer.
#[export]
unsafe extern "C" fn bpf_prog_get_type_dev(
    ufd: u32,
    kind: ProgType,
    attach_drv: bool,
) -> *mut Prog {
    if gate(Stage::ProgGetTypeDev) {
        return error_ptr(ENOMEM);
    }
    let mut expected = kind;
    unsafe { get_from_fd(ufd, &mut expected, attach_drv) }
}

/// Returns the next live program at or after the requested ID and advances it.
///
/// # Safety
///
/// `id` must point to writable caller storage.
#[export]
unsafe extern "C" fn bpf_prog_get_curr_or_next(id: *mut c_uint) -> *mut Prog {
    if gate(Stage::ProgGetCurrOrNext) {
        return error_ptr(ENOMEM);
    }
    unsafe { bindings::rust_helper_bpf_prog_lock_idr() };
    if gate(Stage::CurrLockRollback) {
        unsafe { bindings::rust_helper_bpf_prog_unlock_idr() };
        return error_ptr(ENOMEM);
    }

    loop {
        let prog = unsafe { bindings::rust_helper_bpf_prog_idr_get_next(id) };
        if prog.is_null() {
            unsafe { bindings::rust_helper_bpf_prog_unlock_idr() };
            return prog;
        }
        let acquired = unsafe { bpf_prog_inc_not_zero(prog) };
        if !is_error(acquired) {
            unsafe { bindings::rust_helper_bpf_prog_unlock_idr() };
            return acquired;
        }
        unsafe { *id = (*id).wrapping_add(1) };
    }
}

/// Acquires a reference to a program by nonzero ID.
///
/// # Safety
///
/// The caller must consume the returned reference or error pointer.
#[export]
unsafe extern "C" fn bpf_prog_by_id(id: u32) -> *mut Prog {
    if gate(Stage::ProgById) {
        return error_ptr(ENOMEM);
    }
    if id == 0 {
        return error_ptr(ENOENT);
    }

    unsafe { bindings::rust_helper_bpf_prog_lock_idr() };
    if gate(Stage::ByIdLockRollback) {
        unsafe { bindings::rust_helper_bpf_prog_unlock_idr() };
        return error_ptr(ENOMEM);
    }
    let prog = unsafe { bindings::rust_helper_bpf_prog_idr_find(id) };
    let result = if prog.is_null() {
        error_ptr(ENOENT)
    } else {
        unsafe { bpf_prog_inc_not_zero(prog) }
    };
    unsafe { bindings::rust_helper_bpf_prog_unlock_idr() };
    result
}

/// Releases the program reference owned by a BPF program file.
///
/// # Safety
///
/// `file` must carry one program reference as its private data.
#[export]
unsafe extern "C" fn bpf_prog_release(_inode: *mut Inode, file: *mut File) -> c_int {
    if gate(Stage::ProgRelease) {
        return 0;
    }
    let prog = unsafe { (*file).private_data.cast::<Prog>() };
    unsafe { bpf_prog_put(prog) };
    0
}

unsafe fn put_inner(prog: *mut Prog) {
    let aux = unsafe { prog_aux(prog) };
    if unsafe { ref_dec_and_test(prog) } {
        let work = unsafe { aux_work(aux) };
        if unsafe { prog_in_hardirq() } {
            unsafe {
                init_work(work, bpf_prog_put_deferred);
                schedule_work(work);
            }
        } else {
            unsafe { bpf_prog_put_deferred(work) };
        }
    }
}

/// Performs the final-reference decision and deferred-release admission.
///
/// # Safety
///
/// `prog` must own a live caller reference.
#[export]
unsafe extern "C" fn __bpf_prog_put(prog: *mut Prog) {
    if gate(Stage::ProgPutInner) {
        return;
    }
    unsafe { put_inner(prog) };
}

/// Releases one caller-owned program reference.
///
/// # Safety
///
/// `prog` must own a live caller reference.
#[export]
unsafe extern "C" fn bpf_prog_put(prog: *mut Prog) {
    if gate(Stage::ProgPut) {
        return;
    }
    unsafe { __bpf_prog_put(prog) };
}

/// Finishes unload diagnostics, ID removal, and unreferenced cleanup.
///
/// # Safety
///
/// `work` must be the work item embedded in a dead program auxiliary record.
#[export]
unsafe extern "C" fn bpf_prog_put_deferred(work: *mut Work) {
    if gate(Stage::ProgPutDeferred) {
        return;
    }
    let aux = unsafe { work_aux(work) };
    let prog = unsafe { aux_prog(aux) };
    unsafe {
        bindings::rust_helper_bpf_prog_unload_perf(prog);
        bindings::rust_helper_bpf_prog_audit_unload(prog);
        bindings::rust_helper_bpf_prog_remove_id(prog);
        __bpf_prog_put_noref(prog, true);
    }
}

/// Releases metadata that is independent of the final RCU grace period.
///
/// # Safety
///
/// `prog` must have no remaining references and `deferred` must select the
/// required final grace-period primitive.
#[export]
unsafe extern "C" fn __bpf_prog_put_noref(prog: *mut Prog, deferred: bool) {
    if gate(Stage::ProgPutNoref) {
        return;
    }
    let aux = unsafe { prog_aux(prog) };
    unsafe {
        bindings::rust_helper_bpf_prog_kallsyms_del_all(prog);
        bindings::rust_helper_bpf_prog_btf_put(aux);
        bindings::rust_helper_bpf_prog_module_put(aux);
        bindings::rust_helper_bpf_prog_free_jited_linfo(aux);
        bindings::rust_helper_bpf_prog_free_linfo(aux);
        bindings::rust_helper_bpf_prog_free_kfunc_tab(aux);
        bindings::rust_helper_bpf_prog_free_ctx_arg(aux);
        bindings::rust_helper_bpf_prog_attach_btf_put(aux);
    }

    if deferred {
        #[cfg(CONFIG_TASKS_RCU)]
        if unsafe { prog_tramp_linked(aux) } {
            unsafe { call_rcu_tasks(aux, __bpf_prog_put_rcu_tasks) };
            return;
        }
        if unsafe { prog_sleepable(prog) } {
            unsafe { call_rcu_tasks_trace(aux, __bpf_prog_put_rcu) };
        } else {
            unsafe { call_rcu(aux, __bpf_prog_put_rcu) };
        }
    } else {
        unsafe { __bpf_prog_put_rcu(ptr::addr_of_mut!((*aux).__bindgen_anon_1.rcu)) };
    }
}

/// Performs RCU-protected final metadata and release order.
///
/// # Safety
///
/// `rcu` must be the head embedded in an unreferenced program auxiliary record.
#[export]
unsafe extern "C" fn __bpf_prog_put_rcu(rcu: *mut RcuHead) {
    if gate(Stage::ProgPutRcu) {
        return;
    }
    let aux = unsafe { rcu_aux(rcu) };
    let prog = unsafe { aux_prog(aux) };
    unsafe {
        bindings::rust_helper_bpf_prog_free_func_info(aux);
        bindings::rust_helper_bpf_prog_free_func_info_aux(aux);
        bindings::rust_helper_bpf_prog_free_user(aux);
        bindings::rust_helper_bpf_prog_security_free(prog);
        bpf_prog_free(prog);
    }
}

/// Completes trampoline-safe tasks-RCU handoff to the final RCU mode.
///
/// # Safety
///
/// `rcu` must be the head embedded in an unreferenced program auxiliary record.
#[export]
unsafe extern "C" fn __bpf_prog_put_rcu_tasks(rcu: *mut RcuHead) {
    if gate(Stage::ProgPutRcuTasks) {
        return;
    }
    let aux = unsafe { rcu_aux(rcu) };
    let prog = unsafe { aux_prog(aux) };
    if unsafe { prog_sleepable(prog) } {
        unsafe { call_rcu_tasks_trace(aux, __bpf_prog_put_rcu) };
    } else {
        unsafe { call_rcu(aux, __bpf_prog_put_rcu) };
    }
}

/// Consumes destination and token ownership, then queues final free work.
///
/// # Safety
///
/// `prog` and its auxiliary record must be live and unreferenced.
#[export]
unsafe extern "C" fn bpf_prog_free(prog: *mut Prog) {
    if gate(Stage::ProgFree) {
        return;
    }
    let aux = unsafe { prog_aux(prog) };
    let dst = unsafe { bindings::rust_helper_bpf_prog_dst(aux) };
    if !dst.is_null() {
        unsafe { bpf_prog_put(dst) };
    }
    let work = unsafe { aux_work(aux) };
    unsafe {
        bindings::rust_helper_bpf_prog_token_put(aux);
        init_work(work, bpf_prog_free_deferred);
        schedule_work(work);
    }
}

/// Releases all auxiliary, subprogram, JIT, and hardware-bound state.
///
/// # Safety
///
/// `work` must be the work item embedded in a live unreferenced auxiliary
/// record.
#[export]
unsafe extern "C" fn bpf_prog_free_deferred(work: *mut Work) {
    if gate(Stage::ProgFreeDeferred) {
        return;
    }
    let aux = unsafe { work_aux(work) };
    let prog = unsafe { aux_prog(aux) };
    unsafe {
        bindings::rust_helper_bpf_prog_free_kfunc_btf_tab(aux);
        bindings::rust_helper_bpf_prog_stream_free(prog);
    }
    #[cfg(CONFIG_CGROUP_BPF)]
    {
        let attach_type = unsafe { bindings::rust_helper_bpf_prog_cgroup_atype(aux) };
        if attach_type != bindings::cgroup_bpf_attach_type_CGROUP_BPF_ATTACH_TYPE_INVALID as c_int {
            unsafe { bindings::rust_helper_bpf_prog_cgroup_atype_put(attach_type) };
        }
    }
    unsafe {
        bindings::rust_helper_bpf_prog_free_used_maps(aux);
        bindings::rust_helper_bpf_prog_free_used_btfs(aux);
        bindings::rust_helper_bpf_prog_disassoc_struct_ops(prog);
    }
    if unsafe { bindings::rust_helper_bpf_prog_is_dev_bound(aux) } {
        unsafe { bindings::rust_helper_bpf_prog_dev_bound_destroy(prog) };
    }
    #[cfg(CONFIG_PERF_EVENTS)]
    if unsafe { bindings::rust_helper_bpf_prog_has_callchain(prog) } {
        unsafe { bindings::rust_helper_bpf_prog_put_callchain() };
    }
    let tramp = unsafe { bindings::rust_helper_bpf_prog_dst_trampoline(aux) };
    if !tramp.is_null() {
        unsafe { bindings::rust_helper_bpf_prog_trampoline_put(tramp) };
    }

    let count = unsafe { bindings::rust_helper_bpf_prog_real_func_cnt(aux) };
    let mut index = 0;
    while index < count {
        let function = unsafe { bindings::rust_helper_bpf_prog_func_at(aux, index) };
        unsafe {
            bindings::rust_helper_bpf_prog_clear_poke_tab(function);
            bindings::rust_helper_bpf_prog_jit_free(function);
        }
        index += 1;
    }
    if count != 0 {
        unsafe {
            bindings::rust_helper_bpf_prog_free_func_array(aux);
            bindings::rust_helper_bpf_prog_unlock_free(prog);
        }
    } else {
        unsafe { bindings::rust_helper_bpf_prog_jit_free(prog) };
    }
}

/// Releases auxiliary mutexes, auxiliary storage, and the program allocation.
///
/// # Safety
///
/// `prog` must be unreferenced and ready for final allocation release.
#[export]
unsafe extern "C" fn __bpf_prog_free(prog: *mut Prog) {
    if gate(Stage::CoreFree) {
        return;
    }
    if unsafe { bindings::rust_helper_bpf_prog_has_aux(prog) } {
        let aux = unsafe { prog_aux(prog) };
        unsafe {
            bindings::rust_helper_bpf_prog_destroy_aux_mutexes(aux);
            bindings::rust_helper_bpf_prog_free_poke_tab(aux);
            bindings::rust_helper_bpf_prog_free_aux(aux);
        }
    }
    unsafe {
        bindings::rust_helper_bpf_prog_free_stats(prog);
        bindings::rust_helper_bpf_prog_free_active(prog);
        bindings::rust_helper_bpf_prog_vfree(prog);
    }
}

#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; STAGE_COUNT] = [
    Stage::ProgAdd,
    Stage::ProgSub,
    Stage::ProgInc,
    Stage::ProgIncNotZero,
    Stage::ProgGetTypeDev,
    Stage::ProgPut,
    Stage::ProgFree,
    Stage::ProgGet,
    Stage::ProgGetOk,
    Stage::ProgGetCurrOrNext,
    Stage::ProgById,
    Stage::ProgRelease,
    Stage::ProgPutInner,
    Stage::ProgPutNoref,
    Stage::ProgPutRcu,
    Stage::ProgPutRcuTasks,
    Stage::ProgPutDeferred,
    Stage::ProgFreeDeferred,
    Stage::CoreFree,
    Stage::GetFdRollback,
    Stage::GetIncRollback,
    Stage::CurrLockRollback,
    Stage::ByIdLockRollback,
];

#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
/// Resets all native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bpf_prog_ref_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
/// Returns the observation count for one operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bpf_prog_ref_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bpf_prog_ref_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
/// Requests one failure at an operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bpf_prog_ref_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
/// Observes one declared stage without running a production entry.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bpf_prog_ref_state_test_simulate_failure(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return -EINVAL;
    }
    record(STAGE_VALUES[stage as usize]);
    if failure_requested(STAGE_VALUES[stage as usize]) {
        #[cfg(CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST)]
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        -ENOMEM
    } else {
        -EINVAL
    }
}
