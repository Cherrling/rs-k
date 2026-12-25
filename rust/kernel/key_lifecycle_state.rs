// SPDX-License-Identifier: GPL-2.0-only

//! Native key record lifecycle state.
//!
//! Rust directly defines quota reservation, key construction, negative
//! construction, update, creation, lookup, reference release, timeout,
//! revocation, invalidation, generic payload publication, and final graveyard
//! cleanup. C retains randomized and shared layouts, allocation, type
//! registration, locks and tree primitives, keyring edits, callbacks, LSM
//! hooks, GC scanning, and the complete fallback.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type AssocEdit = bindings::assoc_array_edit;
type IndexKey = bindings::keyring_index_key;
type Key = bindings::key;
type KeyRef = bindings::key_ref_t;
type KeySerial = bindings::key_serial_t;
type KeyType = bindings::key_type;
type KeyTypeView = bindings::rust_key_lifecycle_type_view;
type ListHead = bindings::list_head;
type Preparse = bindings::key_preparsed_payload;

const EINVAL: c_int = bindings::EINVAL as c_int;
const ENODEV: c_int = bindings::ENODEV as c_int;
const ENOTDIR: c_int = bindings::ENOTDIR as c_int;
const ENOKEY: c_int = bindings::ENOKEY as c_int;
const EBUSY: c_int = bindings::EBUSY as c_int;
const EEXIST: c_int = bindings::EEXIST as c_int;
const EOPNOTSUPP: c_int = bindings::EOPNOTSUPP as c_int;
const EPERM: c_int = bindings::EPERM as c_int;
const EDQUOT: c_int = bindings::EDQUOT as c_int;
const ENOMEM: c_int = bindings::ENOMEM as c_int;

const KEY_NEED_WRITE: u32 = bindings::key_need_perm_KEY_NEED_WRITE;
const KEY_PERM_UNDEF: u32 = bindings::KEY_PERM_UNDEF;
const KEY_ALLOC_BYPASS_RESTRICTION: c_ulong = bindings::KEY_ALLOC_BYPASS_RESTRICTION as c_ulong;

const KEY_TYPE_INSTANT_REAP: u32 = bindings::KEY_TYPE_INSTANT_REAP;
const KEY_STATE_UNINSTANTIATED: c_int = 0;
const KEY_STATE_POSITIVE: c_int = 1;
const KEY_FLAG_REVOKED: c_uint = bindings::KEY_LIFECYCLE_FLAG_REVOKED as c_uint;
const KEY_FLAG_IN_QUOTA: c_uint = bindings::KEY_LIFECYCLE_FLAG_IN_QUOTA as c_uint;
const KEY_FLAG_USER_CONSTRUCT: c_uint = bindings::KEY_LIFECYCLE_FLAG_USER_CONSTRUCT as c_uint;
const KEY_FLAG_INVALIDATED: c_uint = bindings::KEY_LIFECYCLE_FLAG_INVALIDATED as c_uint;
const KEY_FLAG_KEEP: c_uint = bindings::KEY_LIFECYCLE_FLAG_KEEP as c_uint;
const KEY_FLAG_USER_ALIVE: c_uint = bindings::KEY_LIFECYCLE_FLAG_USER_ALIVE as c_uint;
const NOTIFY_INSTANTIATED: c_uint = 0;
const NOTIFY_UPDATED: c_uint = 1;
const NOTIFY_REVOKED: c_uint = 5;
const NOTIFY_INVALIDATED: c_uint = 6;
const TIME64_MAX: bindings::time64_t = i64::MAX;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    PayloadEntry = 0,
    PayloadQuota = 1,
    InstantiateEntry = 2,
    InstantiatePreparse = 3,
    InstantiateLinked = 4,
    RejectEntry = 5,
    RejectConstruct = 6,
    PutEntry = 7,
    LookupEntry = 8,
    LookupAcquire = 9,
    SetTimeoutEntry = 10,
    CreateUpdateEntry = 11,
    CreateEntry = 12,
    CreateIndex = 13,
    CreateLink = 14,
    CreateAlloc = 15,
    UpdateEntry = 16,
    UpdateCallback = 17,
    RevokeEntry = 18,
    InvalidateEntry = 19,
    GenericEntry = 20,
    GenericCommit = 21,
    GcEntry = 22,
}

#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 23;
#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
fn failure_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

#[cfg(not(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST))]
fn failure_requested(_stage: Stage) -> bool {
    false
}

#[inline]
fn gate(stage: Stage) -> bool {
    record(stage);
    if failure_requested(stage) {
        #[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[inline]
fn injected_error() -> c_int {
    -ENOMEM
}

unsafe fn lock_serial() {
    unsafe { bindings::rust_helper_key_lifecycle_lock_serial() };
}

unsafe fn unlock_serial() {
    unsafe { bindings::rust_helper_key_lifecycle_unlock_serial() };
}

unsafe fn serial_root() -> *mut bindings::rb_node {
    unsafe { bindings::rust_helper_key_lifecycle_serial_root() }
}

unsafe fn serial_node_key(node: *const bindings::rb_node) -> *mut Key {
    unsafe { bindings::rust_helper_key_lifecycle_serial_node_key(node) }
}

unsafe fn ref_inc_not_zero(key: *mut Key) -> bool {
    unsafe { bindings::rust_helper_key_lifecycle_ref_inc_not_zero(key) }
}

unsafe fn ref_dec_and_test(key: *mut Key) -> bool {
    unsafe { bindings::rust_helper_key_lifecycle_ref_dec_and_test(key) }
}

unsafe fn lock_construction() {
    unsafe { bindings::rust_helper_key_lifecycle_lock_construction() };
}

unsafe fn unlock_construction() {
    unsafe { bindings::rust_helper_key_lifecycle_unlock_construction() };
}

unsafe fn sem_down_write(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_sem_down_write(key) };
}

unsafe fn sem_down_write_nested(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_sem_down_write_nested(key) };
}

unsafe fn sem_up_write(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_sem_up_write(key) };
}

unsafe fn flag_test(key: *const Key, bit: c_uint) -> bool {
    unsafe { bindings::rust_helper_key_lifecycle_flag_test(key, bit as c_uint) }
}

unsafe fn flag_test_and_set(key: *mut Key, bit: c_uint) -> bool {
    unsafe { bindings::rust_helper_key_lifecycle_flag_test_and_set(key, bit as c_uint) }
}

unsafe fn flag_test_and_clear(key: *mut Key, bit: c_uint) -> bool {
    unsafe { bindings::rust_helper_key_lifecycle_flag_test_and_clear(key, bit as c_uint) }
}

unsafe fn flag_set(key: *mut Key, bit: c_uint) {
    unsafe { bindings::rust_helper_key_lifecycle_flag_set(key, bit as c_uint) };
}

unsafe fn flag_clear_unlock(key: *mut Key, bit: c_uint) {
    unsafe { bindings::rust_helper_key_lifecycle_flag_clear_unlock(key, bit as c_uint) };
}

unsafe fn state_read(key: *mut Key) -> c_int {
    unsafe { bindings::rust_helper_key_lifecycle_state_read(key) }
}

unsafe fn state_store_release(key: *mut Key, state: c_int) {
    unsafe { bindings::rust_helper_key_lifecycle_state_store_release(key, state) };
}

unsafe fn wake_user_construct(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_wake_user_construct(key) };
}

unsafe fn user_lock(key: *mut Key) -> c_ulong {
    unsafe { bindings::rust_helper_key_lifecycle_user_lock(key) }
}

unsafe fn user_unlock(key: *mut Key, flags: c_ulong) {
    unsafe { bindings::rust_helper_key_lifecycle_user_unlock(key, flags) };
}

unsafe fn user_qnkeys(key: *const Key) -> c_int {
    unsafe { bindings::rust_helper_key_lifecycle_user_qnkeys(key) }
}

unsafe fn user_set_qnkeys(key: *mut Key, value: c_int) {
    unsafe { bindings::rust_helper_key_lifecycle_user_set_qnkeys(key, value) };
}

unsafe fn user_qnbytes(key: *const Key) -> c_int {
    unsafe { bindings::rust_helper_key_lifecycle_user_qnbytes(key) }
}

unsafe fn user_set_qnbytes(key: *mut Key, value: c_int) {
    unsafe { bindings::rust_helper_key_lifecycle_user_set_qnbytes(key, value) };
}

unsafe fn maxbytes(key: *const Key) -> c_uint {
    unsafe { bindings::rust_helper_key_lifecycle_maxbytes(key) }
}

unsafe fn quotalen(key: *const Key) -> u16 {
    unsafe { bindings::rust_helper_key_lifecycle_quotalen(key) }
}

unsafe fn set_quotalen(key: *mut Key, value: u16) {
    unsafe { bindings::rust_helper_key_lifecycle_set_quotalen(key, value) };
}

unsafe fn datalen(key: *const Key) -> u16 {
    unsafe { bindings::rust_helper_key_lifecycle_datalen(key) }
}

unsafe fn set_datalen(key: *mut Key, value: u16) {
    unsafe { bindings::rust_helper_key_lifecycle_set_datalen(key, value) };
}

unsafe fn user_nkeys_dec(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_user_nkeys_dec(key) };
}

unsafe fn user_nikeys_inc(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_user_nikeys_inc(key) };
}

unsafe fn user_nikeys_dec(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_user_nikeys_dec(key) };
}

unsafe fn user_put(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_user_put(key) };
}

unsafe fn key_type(key: *const Key) -> *mut KeyType {
    unsafe { bindings::rust_helper_key_lifecycle_key_type(key) }
}

unsafe fn type_view(kind: *const KeyType) -> KeyTypeView {
    let mut view = MaybeUninit::<KeyTypeView>::uninit();
    unsafe {
        bindings::rust_helper_key_lifecycle_type_view(kind, view.as_mut_ptr());
        view.assume_init()
    }
}

unsafe fn is_keyring(key: *const Key) -> bool {
    unsafe { bindings::rust_helper_key_lifecycle_is_keyring(key) }
}

unsafe fn description(key: *const Key) -> *const c_char {
    unsafe { bindings::rust_helper_key_lifecycle_description(key) }
}

unsafe fn serial(key: *const Key) -> KeySerial {
    unsafe { bindings::rust_helper_key_lifecycle_serial(key) }
}

unsafe fn key_index_key(key: *mut Key) -> *mut IndexKey {
    unsafe { bindings::rust_helper_key_lifecycle_key_index_key(key) }
}

unsafe fn preparse(kind: *mut KeyType, prep: *mut Preparse) -> c_int {
    unsafe { bindings::rust_helper_key_lifecycle_preparse(kind, prep) }
}

unsafe fn free_preparse(kind: *mut KeyType, prep: *mut Preparse) {
    unsafe { bindings::rust_helper_key_lifecycle_free_preparse(kind, prep) };
}

unsafe fn instantiate(kind_key: *mut Key, prep: *mut Preparse) -> c_int {
    unsafe { bindings::rust_helper_key_lifecycle_instantiate(kind_key, prep) }
}

unsafe fn update(kind_key: *mut Key, prep: *mut Preparse) -> c_int {
    unsafe { bindings::rust_helper_key_lifecycle_update(kind_key, prep) }
}

unsafe fn revoke_type(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_revoke_type(key) };
}

unsafe fn destroy_type(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_destroy_type(key) };
}

unsafe fn preparse_init(
    prep: *mut Preparse,
    orig_description: *const c_char,
    data: *const c_void,
    data_len: usize,
    quota_len: usize,
) {
    unsafe {
        bindings::rust_helper_key_lifecycle_preparse_init(
            prep,
            orig_description,
            data,
            data_len,
            quota_len,
        );
    }
}

unsafe fn preparse_description(prep: *const Preparse) -> *const c_char {
    unsafe { bindings::rust_helper_key_lifecycle_preparse_description(prep) }
}

unsafe fn preparse_expiry(prep: *const Preparse) -> bindings::time64_t {
    unsafe { bindings::rust_helper_key_lifecycle_preparse_expiry(prep) }
}

unsafe fn preparse_quotalen(prep: *const Preparse) -> usize {
    unsafe { bindings::rust_helper_key_lifecycle_preparse_quotalen(prep) }
}

unsafe fn preparse_payload_ptr(prep: *const Preparse) -> *const bindings::key_payload {
    unsafe { bindings::rust_helper_key_lifecycle_preparse_payload(prep) }
}

unsafe fn set_preparse_stage(
    prep: *mut Preparse,
    key: *const Key,
    data: *const c_void,
    data_len: usize,
) {
    unsafe {
        bindings::rust_helper_key_lifecycle_set_preparse_stage(prep, key, data, data_len);
    };
}

unsafe fn set_create_stage(
    prep: *mut Preparse,
    desc: *const c_char,
    data: *const c_void,
    data_len: usize,
    kind: *const KeyType,
) {
    unsafe {
        bindings::rust_helper_key_lifecycle_set_create_stage(prep, desc, data, data_len, kind);
    };
}

unsafe fn string_len(string: *const c_char) -> usize {
    unsafe { bindings::rust_helper_key_lifecycle_strlen(string) }
}

unsafe fn init_index_key(
    index_key: *mut IndexKey,
    desc: *const c_char,
    kind: *const KeyType,
    desc_len: usize,
) {
    unsafe {
        bindings::rust_helper_key_lifecycle_init_index_key(index_key, desc, kind, desc_len);
    };
}

unsafe fn set_index_key(index_key: *mut IndexKey) {
    unsafe { bindings::rust_helper_key_lifecycle_set_index_key(index_key) };
}

unsafe fn copy_payload(key: *mut Key, prep: *mut Preparse) {
    unsafe { bindings::rust_helper_key_lifecycle_copy_payload(key, prep) };
}

unsafe fn key_is_error(key: *const Key) -> bool {
    unsafe { bindings::rust_helper_key_lifecycle_key_is_error(key) }
}

unsafe fn key_error(key: *const Key) -> c_long {
    unsafe { bindings::rust_helper_key_lifecycle_key_error(key) }
}

unsafe fn key_from_error(error: c_long) -> *mut Key {
    unsafe { bindings::rust_helper_key_lifecycle_key_from_error(error) }
}

unsafe fn derive_key_ref(keyring_ref: KeyRef, key: *const Key) -> KeyRef {
    unsafe { bindings::rust_helper_key_lifecycle_derive_key_ref(keyring_ref, key) }
}

unsafe fn key_ref_key(key_ref: KeyRef) -> *mut Key {
    unsafe { bindings::rust_helper_key_lifecycle_key_ref_key(key_ref) }
}

unsafe fn key_ref_is_error(key_ref: KeyRef) -> bool {
    unsafe { bindings::rust_helper_key_lifecycle_key_ref_is_error(key_ref) }
}

unsafe fn key_ref_from_error(error: c_long) -> KeyRef {
    unsafe { bindings::rust_helper_key_lifecycle_key_ref_from_error(error) }
}

unsafe fn link_lock(keyring: *mut Key, index_key: *const IndexKey) -> c_int {
    unsafe { bindings::rust_helper_key_lifecycle_link_lock(keyring, index_key) }
}

unsafe fn link_begin(
    keyring: *mut Key,
    index_key: *const IndexKey,
    edit: *mut *mut AssocEdit,
) -> c_int {
    unsafe { bindings::rust_helper_key_lifecycle_link_begin(keyring, index_key, edit) }
}

unsafe fn link_commit(keyring: *mut Key, key: *mut Key, edit: *mut *mut AssocEdit) {
    unsafe { bindings::rust_helper_key_lifecycle_link(keyring, key, edit) };
}

unsafe fn link_end(keyring: *mut Key, index_key: *const IndexKey, edit: *mut AssocEdit) {
    unsafe {
        bindings::rust_helper_key_lifecycle_link_end(keyring, index_key, edit);
    };
}

unsafe fn has_restriction(keyring: *const Key) -> bool {
    unsafe { bindings::rust_helper_key_lifecycle_has_restriction(keyring) }
}

unsafe fn restriction_has_check(keyring: *const Key) -> bool {
    unsafe { bindings::rust_helper_key_lifecycle_restriction_has_check(keyring) }
}

unsafe fn check_restriction(
    keyring: *mut Key,
    kind: *const KeyType,
    payload: *const bindings::key_payload,
) -> c_int {
    unsafe { bindings::rust_helper_key_lifecycle_check_restriction(keyring, kind, payload) }
}

unsafe fn find_key_to_update(keyring_ref: KeyRef, index_key: *const IndexKey) -> KeyRef {
    unsafe { bindings::rust_helper_key_lifecycle_find_key_to_update(keyring_ref, index_key) }
}

unsafe fn key_permission(key_ref: KeyRef, need_perm: u32) -> c_int {
    unsafe {
        bindings::rust_helper_key_lifecycle_key_permission(
            key_ref,
            need_perm as bindings::key_need_perm,
        )
    }
}

unsafe fn type_lookup(name: *const c_char) -> *mut KeyType {
    unsafe { bindings::rust_helper_key_lifecycle_type_lookup(name) }
}

unsafe fn type_put(kind: *mut KeyType) {
    unsafe { bindings::rust_helper_key_lifecycle_type_put(kind) };
}

unsafe fn wait_for_construction(key: *mut Key, interruptible: bool) -> c_int {
    unsafe { bindings::rust_helper_key_lifecycle_wait_for_construction(key, interruptible) }
}

unsafe fn security_post(
    keyring: *mut Key,
    key: *mut Key,
    payload: *const c_void,
    plen: usize,
    flags: c_ulong,
    update_key: bool,
) {
    unsafe {
        bindings::rust_helper_key_lifecycle_security_post(
            keyring, key, payload, plen, flags, update_key,
        );
    };
}

unsafe fn alloc_current(
    kind: *mut KeyType,
    desc: *const c_char,
    perm: bindings::key_perm_t,
    flags: c_ulong,
) -> *mut Key {
    unsafe { bindings::rust_helper_key_lifecycle_alloc_current(kind, desc, perm, flags) }
}

unsafe fn notify(key: *mut Key, subtype: c_uint, aux: c_uint) {
    unsafe { bindings::rust_helper_key_lifecycle_notify(key, subtype, aux) };
}

unsafe fn now() -> bindings::time64_t {
    unsafe { bindings::rust_helper_key_lifecycle_now() }
}

unsafe fn set_expiry_field(key: *mut Key, value: bindings::time64_t) {
    unsafe { bindings::rust_helper_key_lifecycle_set_expiry(key, value) };
}

unsafe fn revoked_at(key: *const Key) -> bindings::time64_t {
    unsafe { bindings::rust_helper_key_lifecycle_revoked_at(key) }
}

unsafe fn set_revoked_at(key: *mut Key, value: bindings::time64_t) {
    unsafe { bindings::rust_helper_key_lifecycle_set_revoked_at(key, value) };
}

unsafe fn gc_delay() -> c_uint {
    unsafe { bindings::rust_helper_key_lifecycle_gc_delay() }
}

unsafe fn schedule_gc(at: bindings::time64_t) {
    unsafe { bindings::rust_helper_key_lifecycle_schedule_gc(at) };
}

unsafe fn schedule_gc_links() {
    unsafe { bindings::rust_helper_key_lifecycle_schedule_gc_links() };
}

unsafe fn remove_watchers(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_remove_watchers(key) };
}

unsafe fn security_free(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_security_free(key) };
}

unsafe fn put_tag(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_key_put_tag(key) };
}

unsafe fn free_description(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_free_description(key) };
}

unsafe fn zero_and_free(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_zero_and_free(key) };
}

unsafe fn graveyard_empty(keys: *const ListHead) -> bool {
    unsafe { bindings::rust_helper_key_lifecycle_graveyard_empty(keys) }
}

unsafe fn graveyard_first(keys: *const ListHead) -> *mut Key {
    unsafe { bindings::rust_helper_key_lifecycle_graveyard_first(keys) }
}

unsafe fn graveyard_remove(key: *mut Key) {
    unsafe { bindings::rust_helper_key_lifecycle_graveyard_remove(key) };
}

unsafe fn set_expiry(key: *mut Key, value: bindings::time64_t) {
    unsafe { set_expiry_field(key, value) };
    if value != TIME64_MAX {
        let mut gc_at = value;
        let view = unsafe { type_view(key_type(key)) };
        if view.flags & KEY_TYPE_INSTANT_REAP == 0 {
            gc_at += bindings::time64_t::from(unsafe { gc_delay() });
        }
        unsafe { schedule_gc(gc_at) };
    }
}

unsafe fn mark_instantiated(key: *mut Key, reject_error: c_int) {
    let state = if reject_error < 0 {
        reject_error
    } else {
        KEY_STATE_POSITIVE
    };
    unsafe { state_store_release(key, state) };
}

unsafe fn payload_reserve_inner(key: *mut Key, new_datalen: usize) -> c_int {
    let delta = new_datalen as c_int - c_int::from(unsafe { datalen(key) });
    let mut ret = 0;

    if delta != 0 && unsafe { flag_test(key, KEY_FLAG_IN_QUOTA) } {
        let limit = unsafe { maxbytes(key) } as c_int;
        let flags = unsafe { user_lock(key) };
        let current = unsafe { user_qnbytes(key) };
        let next = current.wrapping_add(delta);
        if delta > 0 && (next > limit || next < current) {
            ret = -EDQUOT;
        } else {
            unsafe { user_set_qnbytes(key, next) };
            let quota = c_int::from(unsafe { quotalen(key) });
            unsafe { set_quotalen(key, (quota + delta) as u16) };
        }
        unsafe { user_unlock(key, flags) };
    }

    if ret == 0 {
        unsafe { set_datalen(key, new_datalen as u16) };
    }
    ret
}

unsafe fn release_reference(key: *mut Key) {
    if key.is_null() {
        return;
    }
    if unsafe { ref_dec_and_test(key) } {
        if unsafe { flag_test(key, KEY_FLAG_IN_QUOTA) } {
            let flags = unsafe { user_lock(key) };
            let count = unsafe { user_qnkeys(key) };
            let bytes = unsafe { user_qnbytes(key) };
            unsafe {
                user_set_qnkeys(key, count - 1);
                user_set_qnbytes(key, bytes - c_int::from(quotalen(key)));
                user_unlock(key, flags);
            }
        }
        unsafe {
            flag_clear_unlock(key, KEY_FLAG_USER_ALIVE);
            schedule_gc(now());
        }
    }
}

unsafe fn invalidate_inner(key: *mut Key) {
    if !unsafe { flag_test(key, KEY_FLAG_INVALIDATED) } {
        unsafe { sem_down_write_nested(key) };
        if !unsafe { flag_test_and_set(key, KEY_FLAG_INVALIDATED) } {
            unsafe {
                notify(key, NOTIFY_INVALIDATED, 0);
                schedule_gc_links();
                sem_up_write(key);
            }
        } else {
            unsafe { sem_up_write(key) };
        }
    }
}

unsafe fn construct_and_link(
    key: *mut Key,
    prep: *mut Preparse,
    keyring: *mut Key,
    authkey: *mut Key,
    edit: *mut *mut AssocEdit,
) -> c_int {
    if gate(Stage::InstantiateLinked) {
        return injected_error();
    }

    let mut awaken = false;
    let mut ret = -EBUSY;

    unsafe { lock_construction() };
    if unsafe { state_read(key) } == KEY_STATE_UNINSTANTIATED {
        ret = unsafe { instantiate(key, prep) };
        if ret == 0 {
            unsafe {
                user_nikeys_inc(key);
                mark_instantiated(key, 0);
                notify(key, NOTIFY_INSTANTIATED, 0);
            }
            if unsafe { flag_test_and_clear(key, KEY_FLAG_USER_CONSTRUCT) } {
                awaken = true;
            }
            if !keyring.is_null() {
                if unsafe { flag_test(keyring, KEY_FLAG_KEEP) } {
                    unsafe { flag_set(key, KEY_FLAG_KEEP) };
                }
                unsafe { link_commit(keyring, key, edit) };
            }
            if !authkey.is_null() {
                unsafe { invalidate_inner(authkey) };
            }
            let when = unsafe { preparse_expiry(prep) };
            if when != TIME64_MAX {
                unsafe { set_expiry(key, when) };
            }
        }
    }
    unsafe { unlock_construction() };

    if awaken {
        unsafe { wake_user_construct(key) };
    }
    ret
}

/// Adjusts quota and publishes the key's record length.
///
/// # Safety
///
/// `key` must point to a live key record.
#[export]
unsafe extern "C" fn key_payload_reserve(key: *mut Key, new_datalen: usize) -> c_int {
    if gate(Stage::PayloadEntry) {
        return injected_error();
    }
    if gate(Stage::PayloadQuota) {
        return injected_error();
    }
    unsafe { payload_reserve_inner(key, new_datalen) }
}

/// Fully instantiates and optionally links a key.
///
/// # Safety
///
/// `key`, optional `keyring` and optional `authkey` must be live key records;
/// `data` must cover `datalen` bytes when that length is nonzero.
#[export]
unsafe extern "C" fn key_instantiate_and_link(
    key: *mut Key,
    data: *const c_void,
    data_len: usize,
    keyring: *mut Key,
    authkey: *mut Key,
) -> c_int {
    if gate(Stage::InstantiateEntry) {
        return injected_error();
    }

    let view = unsafe { type_view(key_type(key)) };
    let mut prep = MaybeUninit::<Preparse>::uninit();
    unsafe {
        preparse_init(
            prep.as_mut_ptr(),
            description(key),
            data,
            data_len,
            view.def_datalen,
        );
    }
    let mut ret = 0;
    let mut link_owned = false;
    let mut edit: *mut AssocEdit = ptr::null_mut();

    if view.has_preparse {
        ret = unsafe { preparse(key_type(key), prep.as_mut_ptr()) };
        if ret >= 0 && gate(Stage::InstantiatePreparse) {
            ret = injected_error();
        }
    }

    if ret >= 0 && !keyring.is_null() {
        let index_key = unsafe { key_index_key(key) };
        ret = unsafe { link_lock(keyring, index_key) };
        if ret == 0 {
            link_owned = true;
            ret = unsafe { link_begin(keyring, index_key, &mut edit) };
            if ret < 0 {
                unsafe { link_end(keyring, index_key, edit) };
                link_owned = false;
            } else if unsafe { restriction_has_check(keyring) } {
                ret = unsafe {
                    check_restriction(keyring, key_type(key), preparse_payload_ptr(prep.as_ptr()))
                };
            }
        }
    }

    if ret >= 0 {
        ret = unsafe { construct_and_link(key, prep.as_mut_ptr(), keyring, authkey, &mut edit) };
    }

    if link_owned {
        unsafe { link_end(keyring, key_index_key(key), edit) };
    }
    if view.has_preparse {
        unsafe { free_preparse(key_type(key), prep.as_mut_ptr()) };
    }
    ret
}

/// Negatively instantiates and optionally links a key.
///
/// # Safety
///
/// `key`, optional `keyring` and optional `authkey` must be live key records.
#[export]
unsafe extern "C" fn key_reject_and_link(
    key: *mut Key,
    timeout: c_uint,
    error: c_uint,
    keyring: *mut Key,
    authkey: *mut Key,
) -> c_int {
    if gate(Stage::RejectEntry) {
        return injected_error();
    }

    let mut awaken = false;
    let mut ret = -EBUSY;
    let mut link_ret = 0;
    let mut link_owned = false;
    let mut edit: *mut AssocEdit = ptr::null_mut();

    if !keyring.is_null() {
        let index_key = unsafe { key_index_key(key) };
        link_ret = unsafe { link_lock(keyring, index_key) };
        if link_ret == 0 {
            link_owned = true;
            if unsafe { has_restriction(keyring) } {
                unsafe { link_end(keyring, index_key, edit) };
                return -EPERM;
            }
            link_ret = unsafe { link_begin(keyring, index_key, &mut edit) };
            if link_ret < 0 {
                unsafe { link_end(keyring, index_key, edit) };
                link_owned = false;
            }
        }
    }

    if gate(Stage::RejectConstruct) {
        ret = injected_error();
    } else {
        unsafe { lock_construction() };
        if unsafe { state_read(key) } == KEY_STATE_UNINSTANTIATED {
            unsafe {
                user_nikeys_inc(key);
                mark_instantiated(key, -(error as c_int));
                notify(key, NOTIFY_INSTANTIATED, error.wrapping_neg());
                set_expiry(key, now() + bindings::time64_t::from(timeout));
            }
            if unsafe { flag_test_and_clear(key, KEY_FLAG_USER_CONSTRUCT) } {
                awaken = true;
            }
            ret = 0;
            if !keyring.is_null() && link_ret == 0 {
                unsafe { link_commit(keyring, key, &mut edit) };
            }
            if !authkey.is_null() {
                unsafe { invalidate_inner(authkey) };
            }
        }
        unsafe { unlock_construction() };
    }

    if link_owned {
        unsafe { link_end(keyring, key_index_key(key), edit) };
    }
    if awaken {
        unsafe { wake_user_construct(key) };
    }

    if ret == 0 {
        link_ret
    } else {
        ret
    }
}

/// Releases one key reference and publishes final-user departure.
///
/// # Safety
///
/// `key` must be null or a live key reference owned by the caller.
#[export]
unsafe extern "C" fn key_put(key: *mut Key) {
    if gate(Stage::PutEntry) {
        return;
    }
    unsafe { release_reference(key) };
}

/// Looks up a key serial and acquires one live reference.
///
/// # Safety
///
/// The key subsystem must be initialized.
#[export]
unsafe extern "C" fn key_lookup(id: KeySerial) -> *mut Key {
    if gate(Stage::LookupEntry) {
        return unsafe { key_from_error(injected_error() as c_long) };
    }

    unsafe { lock_serial() };
    let mut node = unsafe { serial_root() };
    let mut found: *mut Key = ptr::null_mut();

    while !node.is_null() {
        let candidate = unsafe { serial_node_key(node) };
        let candidate_serial = unsafe { serial(candidate) };
        if id < candidate_serial {
            node = unsafe { (*node).rb_left };
        } else if id > candidate_serial {
            node = unsafe { (*node).rb_right };
        } else {
            found = candidate;
            break;
        }
    }

    if gate(Stage::LookupAcquire) {
        unsafe { unlock_serial() };
        return unsafe { key_from_error(injected_error() as c_long) };
    }

    if !found.is_null() && unsafe { ref_inc_not_zero(found) } {
        unsafe { unlock_serial() };
        found
    } else {
        unsafe { unlock_serial() };
        unsafe { key_from_error(-(ENOKEY as c_long)) }
    }
}

/// Sets a timeout and publishes the resulting expiry.
///
/// # Safety
///
/// `key` must point to a live key record.
#[export]
unsafe extern "C" fn key_set_timeout(key: *mut Key, timeout: c_uint) {
    if gate(Stage::SetTimeoutEntry) {
        return;
    }

    let mut when = TIME64_MAX;
    unsafe { sem_down_write(key) };
    if timeout > 0 {
        when = unsafe { now() } + bindings::time64_t::from(timeout);
    }
    unsafe {
        set_expiry(key, when);
        sem_up_write(key);
    }
}

unsafe fn update_existing_ref(key_ref: KeyRef, prep: *mut Preparse) -> KeyRef {
    let key = unsafe { key_ref_key(key_ref) };
    let mut ret = unsafe { key_permission(key_ref, KEY_NEED_WRITE) };
    if ret < 0 {
        unsafe { release_reference(key) };
        return unsafe { key_ref_from_error(ret as c_long) };
    }

    let view = unsafe { type_view(key_type(key)) };
    if !view.has_update {
        unsafe { release_reference(key) };
        return unsafe { key_ref_from_error(EEXIST as c_long) };
    }

    if gate(Stage::UpdateCallback) {
        unsafe { release_reference(key) };
        return unsafe { key_ref_from_error(injected_error() as c_long) };
    }

    unsafe { sem_down_write(key) };
    ret = unsafe { update(key, prep) };
    if ret == 0 {
        unsafe {
            mark_instantiated(key, 0);
            notify(key, NOTIFY_UPDATED, 0);
        }
    }
    unsafe { sem_up_write(key) };

    if ret < 0 {
        unsafe { release_reference(key) };
        unsafe { key_ref_from_error(ret as c_long) }
    } else {
        key_ref
    }
}

unsafe fn create_cleanup(
    keyring: *mut Key,
    index_key: *const IndexKey,
    edit: *mut AssocEdit,
    link_owned: bool,
    prep: *mut Preparse,
    has_preparse: bool,
    kind: *mut KeyType,
) {
    if link_owned {
        unsafe { link_end(keyring, index_key, edit) };
    }
    if has_preparse {
        unsafe { free_preparse(kind, prep) };
    }
    unsafe { type_put(kind) };
}

#[allow(clippy::too_many_arguments)]
unsafe fn create_or_update_inner(
    keyring_ref: KeyRef,
    type_name: *const c_char,
    desc: *const c_char,
    payload: *const c_void,
    plen: usize,
    mut perm: bindings::key_perm_t,
    flags: c_ulong,
    allow_update: bool,
) -> KeyRef {
    let kind = unsafe { type_lookup(type_name) };
    if unsafe { key_is_error(kind.cast::<Key>()) } {
        return unsafe { key_ref_from_error(-(ENODEV as c_long)) };
    }

    let view = unsafe { type_view(kind) };
    if !view.has_instantiate || (desc.is_null() && !view.has_preparse) {
        unsafe { type_put(kind) };
        return unsafe { key_ref_from_error(-(EINVAL as c_long)) };
    }

    let keyring = unsafe { key_ref_key(keyring_ref) };
    if !unsafe { is_keyring(keyring) } {
        unsafe { type_put(kind) };
        return unsafe { key_ref_from_error(-(ENOTDIR as c_long)) };
    }

    let mut prep = MaybeUninit::<Preparse>::uninit();
    unsafe {
        set_create_stage(prep.as_mut_ptr(), desc, payload, plen, kind);
    }

    let mut final_desc = desc;
    if view.has_preparse {
        let ret = unsafe { preparse(kind, prep.as_mut_ptr()) };
        if ret < 0 {
            unsafe { free_preparse(kind, prep.as_mut_ptr()) };
            unsafe { type_put(kind) };
            return unsafe { key_ref_from_error(ret as c_long) };
        }
        if final_desc.is_null() {
            final_desc = unsafe { preparse_description(prep.as_ptr()) };
            if final_desc.is_null() {
                unsafe { free_preparse(kind, prep.as_mut_ptr()) };
                unsafe { type_put(kind) };
                return unsafe { key_ref_from_error(-(EINVAL as c_long)) };
            }
        }
    }

    let desc_len = unsafe { string_len(final_desc) };
    let mut index_storage = MaybeUninit::<IndexKey>::uninit();
    let index_key = index_storage.as_mut_ptr();
    unsafe {
        init_index_key(index_key, final_desc, kind, desc_len);
        set_index_key(index_key);
    }

    if gate(Stage::CreateIndex) {
        unsafe {
            create_cleanup(
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                false,
                prep.as_mut_ptr(),
                view.has_preparse,
                kind,
            );
        }
        return unsafe { key_ref_from_error(injected_error() as c_long) };
    }

    let mut edit: *mut AssocEdit = ptr::null_mut();
    let mut ret = unsafe { link_lock(keyring, index_key) };
    if ret < 0 {
        unsafe {
            create_cleanup(
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                false,
                prep.as_mut_ptr(),
                view.has_preparse,
                kind,
            );
        }
        return unsafe { key_ref_from_error(ret as c_long) };
    }

    ret = unsafe { link_begin(keyring, index_key, &mut edit) };
    if ret < 0 {
        unsafe { link_end(keyring, index_key, edit) };
        unsafe {
            create_cleanup(
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                false,
                prep.as_mut_ptr(),
                view.has_preparse,
                kind,
            );
        }
        return unsafe { key_ref_from_error(ret as c_long) };
    }

    if gate(Stage::CreateLink) {
        unsafe {
            create_cleanup(
                keyring,
                index_key,
                edit,
                true,
                prep.as_mut_ptr(),
                view.has_preparse,
                kind,
            );
        }
        return unsafe { key_ref_from_error(injected_error() as c_long) };
    }

    if flags & KEY_ALLOC_BYPASS_RESTRICTION == 0 && unsafe { restriction_has_check(keyring) } {
        ret = unsafe { check_restriction(keyring, kind, preparse_payload_ptr(prep.as_ptr())) };
        if ret < 0 {
            unsafe {
                create_cleanup(
                    keyring,
                    index_key,
                    edit,
                    true,
                    prep.as_mut_ptr(),
                    view.has_preparse,
                    kind,
                );
            }
            return unsafe { key_ref_from_error(ret as c_long) };
        }
    }

    ret = unsafe { key_permission(keyring_ref, KEY_NEED_WRITE) };
    if ret < 0 {
        unsafe {
            create_cleanup(
                keyring,
                index_key,
                edit,
                true,
                prep.as_mut_ptr(),
                view.has_preparse,
                kind,
            );
        }
        return unsafe { key_ref_from_error(ret as c_long) };
    }

    let mut existing = ptr::null_mut();
    if allow_update {
        if view.has_update {
            existing = unsafe { find_key_to_update(keyring_ref, index_key) };
        }
    } else {
        existing = unsafe { find_key_to_update(keyring_ref, index_key) };
        if !existing.is_null() {
            unsafe {
                release_reference(key_ref_key(existing));
                create_cleanup(
                    keyring,
                    index_key,
                    edit,
                    true,
                    prep.as_mut_ptr(),
                    view.has_preparse,
                    kind,
                );
            }
            return unsafe { key_ref_from_error(-(EEXIST as c_long)) };
        }
    }

    if !existing.is_null() {
        unsafe {
            link_end(keyring, index_key, edit);
        }
        let key = unsafe { key_ref_key(existing) };
        if unsafe { flag_test(key, KEY_FLAG_USER_CONSTRUCT) } {
            ret = unsafe { wait_for_construction(key, true) };
            if ret < 0 {
                unsafe {
                    release_reference(key);
                    create_cleanup(
                        ptr::null_mut(),
                        ptr::null(),
                        ptr::null_mut(),
                        false,
                        prep.as_mut_ptr(),
                        view.has_preparse,
                        kind,
                    );
                }
                return unsafe { key_ref_from_error(ret as c_long) };
            }
        }

        existing = unsafe { update_existing_ref(existing, prep.as_mut_ptr()) };
        if !unsafe { key_ref_is_error(existing) } {
            unsafe {
                security_post(keyring, key, payload, plen, flags, false);
            }
        }
        unsafe {
            create_cleanup(
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                false,
                prep.as_mut_ptr(),
                view.has_preparse,
                kind,
            );
        }
        return existing;
    }

    if perm == KEY_PERM_UNDEF {
        perm = bindings::KEY_POS_VIEW
            | bindings::KEY_POS_SEARCH
            | bindings::KEY_POS_LINK
            | bindings::KEY_POS_SETATTR
            | bindings::KEY_USR_VIEW;
        if view.has_read {
            perm |= bindings::KEY_POS_READ;
        }
        if unsafe { is_keyring(keyring) } || view.has_update {
            perm |= bindings::KEY_POS_WRITE;
        }
    }

    if gate(Stage::CreateAlloc) {
        unsafe {
            create_cleanup(
                keyring,
                index_key,
                edit,
                true,
                prep.as_mut_ptr(),
                view.has_preparse,
                kind,
            );
        }
        return unsafe { key_ref_from_error(injected_error() as c_long) };
    }

    let key = unsafe { alloc_current(kind, final_desc, perm, flags) };
    if unsafe { key_is_error(key) } {
        let error = unsafe { key_error(key) };
        unsafe {
            create_cleanup(
                keyring,
                index_key,
                edit,
                true,
                prep.as_mut_ptr(),
                view.has_preparse,
                kind,
            );
        }
        return unsafe { key_ref_from_error(error) };
    }

    ret =
        unsafe { construct_and_link(key, prep.as_mut_ptr(), keyring, ptr::null_mut(), &mut edit) };
    if ret < 0 {
        unsafe {
            release_reference(key);
            create_cleanup(
                keyring,
                index_key,
                edit,
                true,
                prep.as_mut_ptr(),
                view.has_preparse,
                kind,
            );
        }
        return unsafe { key_ref_from_error(ret as c_long) };
    }

    unsafe {
        security_post(keyring, key, payload, plen, flags, true);
    }
    let result = unsafe { derive_key_ref(keyring_ref, key) };
    unsafe {
        create_cleanup(
            keyring,
            index_key,
            edit,
            true,
            prep.as_mut_ptr(),
            view.has_preparse,
            kind,
        );
    }
    result
}

/// Creates or updates an instantiated key in a keyring.
///
/// # Safety
///
/// `keyring_ref`, `type`, optional `description`, and optional `payload` must
/// follow the C lifecycle entry contract.
#[export]
unsafe extern "C" fn key_create_or_update(
    keyring_ref: KeyRef,
    type_name: *const c_char,
    desc: *const c_char,
    payload: *const c_void,
    plen: usize,
    perm: bindings::key_perm_t,
    flags: c_ulong,
) -> KeyRef {
    if gate(Stage::CreateUpdateEntry) {
        return unsafe { key_ref_from_error(injected_error() as c_long) };
    }
    unsafe {
        create_or_update_inner(
            keyring_ref,
            type_name,
            desc,
            payload,
            plen,
            perm,
            flags,
            true,
        )
    }
}

/// Creates an instantiated key without updating an existing match.
///
/// # Safety
///
/// `keyring_ref`, `type`, optional `description`, and optional `payload` must
/// follow the C lifecycle entry contract.
#[export]
unsafe extern "C" fn key_create(
    keyring_ref: KeyRef,
    type_name: *const c_char,
    desc: *const c_char,
    payload: *const c_void,
    plen: usize,
    perm: bindings::key_perm_t,
    flags: c_ulong,
) -> KeyRef {
    if gate(Stage::CreateEntry) {
        return unsafe { key_ref_from_error(injected_error() as c_long) };
    }
    unsafe {
        create_or_update_inner(
            keyring_ref,
            type_name,
            desc,
            payload,
            plen,
            perm,
            flags,
            false,
        )
    }
}

/// Updates an existing key payload and publishes negative-to-positive state.
///
/// # Safety
///
/// `key_ref` must own a live key reference and `payload` must cover `plen`.
#[export]
unsafe extern "C" fn key_update(key_ref: KeyRef, payload: *const c_void, plen: usize) -> c_int {
    if gate(Stage::UpdateEntry) {
        return injected_error();
    }

    let key = unsafe { key_ref_key(key_ref) };
    let mut ret = unsafe { key_permission(key_ref, KEY_NEED_WRITE) };
    if ret < 0 {
        return ret;
    }

    let view = unsafe { type_view(key_type(key)) };
    if !view.has_update {
        return -EOPNOTSUPP;
    }

    let mut prep = MaybeUninit::<Preparse>::uninit();
    unsafe {
        set_preparse_stage(prep.as_mut_ptr(), key, payload, plen);
    }

    if view.has_preparse {
        ret = unsafe { preparse(key_type(key), prep.as_mut_ptr()) };
        if ret < 0 {
            unsafe { free_preparse(key_type(key), prep.as_mut_ptr()) };
            return ret;
        }
    }

    if gate(Stage::UpdateCallback) {
        if view.has_preparse {
            unsafe { free_preparse(key_type(key), prep.as_mut_ptr()) };
        }
        return injected_error();
    }

    unsafe { sem_down_write(key) };
    ret = unsafe { update(key, prep.as_mut_ptr()) };
    if ret == 0 {
        unsafe {
            mark_instantiated(key, 0);
            notify(key, NOTIFY_UPDATED, 0);
        }
    }
    unsafe { sem_up_write(key) };

    if view.has_preparse {
        unsafe { free_preparse(key_type(key), prep.as_mut_ptr()) };
    }
    ret
}

/// Publishes the first revocation and schedules expiry GC.
///
/// # Safety
///
/// `key` must point to a live key record.
#[export]
unsafe extern "C" fn key_revoke(key: *mut Key) {
    if gate(Stage::RevokeEntry) {
        return;
    }

    unsafe { sem_down_write_nested(key) };
    if !unsafe { flag_test_and_set(key, KEY_FLAG_REVOKED) } {
        unsafe { notify(key, NOTIFY_REVOKED, 0) };
        let view = unsafe { type_view(key_type(key)) };
        if view.has_revoke {
            unsafe { revoke_type(key) };
        }
        let when = unsafe { now() };
        let previous = unsafe { revoked_at(key) };
        if previous == 0 || previous > when {
            unsafe {
                set_revoked_at(key, when);
                schedule_gc(when + bindings::time64_t::from(gc_delay()));
            }
        }
    }
    unsafe { sem_up_write(key) };
}

/// Publishes the first invalidation and schedules immediate link GC.
///
/// # Safety
///
/// `key` must point to a live key record.
#[export]
unsafe extern "C" fn key_invalidate(key: *mut Key) {
    if gate(Stage::InvalidateEntry) {
        return;
    }
    unsafe { invalidate_inner(key) };
}

/// Reserves quota and atomically transfers a preparsed payload into a key.
///
/// # Safety
///
/// `key` and `prep` must be live and the caller must own `prep`'s payload.
#[export]
unsafe extern "C" fn generic_key_instantiate(key: *mut Key, prep: *mut Preparse) -> c_int {
    if gate(Stage::GenericEntry) {
        return injected_error();
    }

    let previous_len = unsafe { datalen(key) } as usize;
    let quota_len = unsafe { preparse_quotalen(prep) };
    let ret = unsafe { payload_reserve_inner(key, quota_len) };
    if ret == 0 {
        if gate(Stage::GenericCommit) {
            unsafe { payload_reserve_inner(key, previous_len) };
            return injected_error();
        }
        unsafe { copy_payload(key, prep) };
    }
    ret
}

/// Performs the final cleanup order for keys already removed from the serial
/// tree.
///
/// # Safety
///
/// Each key on `keys` must have no remaining references and must own a live
/// key user, domain tag, description, payload, and security blob.
#[export]
unsafe extern "C" fn key_gc_unused_keys(keys: *mut ListHead) {
    if gate(Stage::GcEntry) {
        return;
    }

    while !unsafe { graveyard_empty(keys) } {
        let key = unsafe { graveyard_first(keys) };
        let state = unsafe { state_read(key) };
        unsafe { graveyard_remove(key) };

        unsafe { remove_watchers(key) };

        let view = unsafe { type_view(key_type(key)) };
        if state == KEY_STATE_POSITIVE && view.has_destroy {
            unsafe { destroy_type(key) };
        }

        unsafe {
            security_free(key);
            user_nkeys_dec(key);
        }
        if state != KEY_STATE_UNINSTANTIATED {
            unsafe { user_nikeys_dec(key) };
        }
        unsafe {
            user_put(key);
            put_tag(key);
            free_description(key);
            zero_and_free(key);
        }
    }
}

#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; STAGE_COUNT] = [
    Stage::PayloadEntry,
    Stage::PayloadQuota,
    Stage::InstantiateEntry,
    Stage::InstantiatePreparse,
    Stage::InstantiateLinked,
    Stage::RejectEntry,
    Stage::RejectConstruct,
    Stage::PutEntry,
    Stage::LookupEntry,
    Stage::LookupAcquire,
    Stage::SetTimeoutEntry,
    Stage::CreateUpdateEntry,
    Stage::CreateEntry,
    Stage::CreateIndex,
    Stage::CreateLink,
    Stage::CreateAlloc,
    Stage::UpdateEntry,
    Stage::UpdateCallback,
    Stage::RevokeEntry,
    Stage::InvalidateEntry,
    Stage::GenericEntry,
    Stage::GenericCommit,
    Stage::GcEntry,
];

#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
/// Resets all native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_key_lifecycle_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
/// Returns the observation count for one operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_key_lifecycle_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_key_lifecycle_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
/// Requests one failure at an operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_key_lifecycle_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
/// Observes one declared stage without running a production entry.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_key_lifecycle_test_simulate_failure(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return -EINVAL;
    }
    record(STAGE_VALUES[stage as usize]);
    if failure_requested(STAGE_VALUES[stage as usize]) {
        #[cfg(CONFIG_KEY_LIFECYCLE_STATE_KUNIT_TEST)]
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        injected_error()
    } else {
        -EINVAL
    }
}
