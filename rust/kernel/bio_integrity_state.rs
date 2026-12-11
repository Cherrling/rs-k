// SPDX-License-Identifier: GPL-2.0-only

//! Native BIO integrity payload and verification state.
//!
//! Rust owns integrity action selection, payload allocation and attachment,
//! iterator mapping, buffer ownership, page publication, iterator progression,
//! cloning, trimming, completion scheduling, and filesystem payloads. C
//! retains the shared layouts, T10 algorithms, page extraction, memory pools,
//! user copying, workqueue delivery, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use core::cmp::min;
use core::ptr;
use macros::export;

#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Bio = bindings::bio;
type BioVec = bindings::bio_vec;
type Bip = bindings::bio_integrity_payload;
type BvecIter = bindings::bvec_iter;
type Integrity = bindings::blk_integrity;
type Iter = bindings::iov_iter;
type Meta = bindings::uio_meta;
type Page = bindings::page;

const BIP_BLOCK_INTEGRITY: u16 = bindings::bip_flags_BIP_BLOCK_INTEGRITY as u16;
const BIP_MAPPED_INTEGRITY: u16 = bindings::bip_flags_BIP_MAPPED_INTEGRITY as u16;
const BIP_IP_CHECKSUM: u16 = bindings::bip_flags_BIP_IP_CHECKSUM as u16;
const BIP_COPY_USER: u16 = bindings::bip_flags_BIP_COPY_USER as u16;
const BIP_CHECK_GUARD: u16 = bindings::bip_flags_BIP_CHECK_GUARD as u16;
const BIP_CHECK_REFTAG: u16 = bindings::bip_flags_BIP_CHECK_REFTAG as u16;
const BIP_CHECK_APPTAG: u16 = bindings::bip_flags_BIP_CHECK_APPTAG as u16;
const BIP_MEMPOOL: u16 = bindings::bip_flags_BIP_MEMPOOL as u16;
const BIP_CHECK_FLAGS: u16 = BIP_CHECK_GUARD | BIP_CHECK_REFTAG | BIP_CHECK_APPTAG;
const BIP_CLONE_FLAGS: u16 =
    BIP_MAPPED_INTEGRITY | BIP_IP_CHECKSUM | BIP_CHECK_GUARD | BIP_CHECK_REFTAG | BIP_CHECK_APPTAG;

const BLK_INTEGRITY_NOVERIFY: u8 = bindings::blk_integrity_flags_BLK_INTEGRITY_NOVERIFY as u8;
const BLK_INTEGRITY_NOGENERATE: u8 = bindings::blk_integrity_flags_BLK_INTEGRITY_NOGENERATE as u8;
const BLK_INTEGRITY_REF_TAG: u8 = bindings::blk_integrity_flags_BLK_INTEGRITY_REF_TAG as u8;
const BLK_INTEGRITY_CSUM_IP: u8 = bindings::blk_integrity_checksum_BLK_INTEGRITY_CSUM_IP;

const BI_ACT_BUFFER: c_uint = bindings::bio_integrity_action_BI_ACT_BUFFER as c_uint;
const BI_ACT_CHECK: c_uint = bindings::bio_integrity_action_BI_ACT_CHECK as c_uint;
const BI_ACT_ZERO: c_uint = bindings::bio_integrity_action_BI_ACT_ZERO as c_uint;
const IO_INTEGRITY_CHK_GUARD: u16 = 1 << 0;
const IO_INTEGRITY_CHK_REFTAG: u16 = 1 << 1;
const IO_INTEGRITY_CHK_APPTAG: u16 = 1 << 2;
const IO_INTEGRITY_VALID_FLAGS: u16 =
    IO_INTEGRITY_CHK_GUARD | IO_INTEGRITY_CHK_REFTAG | IO_INTEGRITY_CHK_APPTAG;

const REQ_INTEGRITY: u32 = 1 << bindings::req_flag_bits___REQ_INTEGRITY;
const REQ_OP_READ: c_uint = bindings::req_op_REQ_OP_READ;
const REQ_OP_WRITE: c_uint = bindings::req_op_REQ_OP_WRITE;
const REQ_OP_ZONE_APPEND: c_uint = bindings::req_op_REQ_OP_ZONE_APPEND;
const SECTOR_SHIFT: c_uint = bindings::SECTOR_SHIFT as c_uint;

const E2BIG: c_int = bindings::E2BIG as c_int;
const EFAULT: c_int = bindings::EFAULT as c_int;
const EINVAL: c_int = bindings::EINVAL as c_int;
const ENOMEM: c_int = bindings::ENOMEM as c_int;
const EOPNOTSUPP: c_int = bindings::EOPNOTSUPP as c_int;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Action = 0,
    Alloc = 1,
    Buffer = 2,
    Default = 3,
    Free = 4,
    Init = 5,
    Add = 6,
    MapUser = 7,
    MapIter = 8,
    Unmap = 9,
    Advance = 10,
    Trim = 11,
    Clone = 12,
    Auto = 13,
    Endio = 14,
    Flush = 15,
    FsAlloc = 16,
    FsFree = 17,
    FsGenerate = 18,
    FsVerify = 19,
}

#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 20] = [
    Stage::Action,
    Stage::Alloc,
    Stage::Buffer,
    Stage::Default,
    Stage::Free,
    Stage::Init,
    Stage::Add,
    Stage::MapUser,
    Stage::MapIter,
    Stage::Unmap,
    Stage::Advance,
    Stage::Trim,
    Stage::Clone,
    Stage::Auto,
    Stage::Endio,
    Stage::Flush,
    Stage::FsAlloc,
    Stage::FsFree,
    Stage::FsGenerate,
    Stage::FsVerify,
];

#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 20;
#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
    if fail_requested(stage) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn injected_error() -> c_int {
    -ENOMEM
}

#[inline]
fn error_ptr(error: c_int) -> *mut Bip {
    // SAFETY: The helper constructs a kernel error pointer.
    unsafe { bindings::rust_helper_bio_integrity_err_ptr(error).cast() }
}

#[inline]
fn is_error(value: *const Bip) -> bool {
    // SAFETY: The helper tests the kernel error-pointer range.
    unsafe { bindings::rust_helper_bio_integrity_is_error(value.cast()) }
}

#[inline]
fn error_value(value: *const Bip) -> c_int {
    // SAFETY: The caller checks the error pointer.
    unsafe { bindings::rust_helper_bio_integrity_ptr_err(value.cast()) }
}

#[inline]
fn profile(bio: *const Bio) -> *mut Integrity {
    // SAFETY: The caller supplies a live BIO with a block device.
    unsafe { bindings::rust_helper_bio_integrity_profile(bio).cast_mut() }
}

#[inline]
fn has_crypt(bio: *const Bio) -> bool {
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_bio_integrity_has_crypt(bio) }
}

#[inline]
fn op(bio: *const Bio) -> c_uint {
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_bio_integrity_op(bio) }
}

#[inline]
fn sectors(bio: *const Bio) -> c_uint {
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_bio_integrity_sectors(bio) }
}

#[inline]
fn payload(bio: *const Bio) -> *mut Bip {
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_bio_integrity_payload(bio) }
}

#[inline]
fn integrity_bytes(bi: *const Integrity, sectors: c_uint) -> c_uint {
    // SAFETY: The caller supplies a live profile.
    unsafe { bindings::rust_helper_bio_integrity_bytes(bi, sectors) }
}

#[inline]
fn integrity_intervals(bi: *const Integrity, sectors: c_uint) -> c_uint {
    // SAFETY: The caller supplies a live profile.
    unsafe { bindings::rust_helper_bio_integrity_intervals(bi, sectors) }
}

#[inline]
fn set_seed(bip: *mut Bip, seed: u64) {
    // SAFETY: The caller owns the payload iterator transition.
    unsafe { (*bip).bip_iter.bi_sector = seed };
}

fn integrity_action(bio: *mut Bio) -> c_uint {
    let bi = profile(bio);
    if bi.is_null() || !payload(bio).is_null() {
        return 0;
    }
    // SAFETY: The helper is called with the live device profile.
    unsafe { __bio_integrity_action(bio) }
}

fn bio_integrity_init_common(bio: *mut Bio, bip: *mut Bip, bvecs: *mut BioVec, nr_vecs: c_uint) {
    // SAFETY: The caller transfers one zero-initialized payload.
    unsafe {
        ptr::write_bytes(bip, 0, 1);
        (*bip).bip_max_vcnt = nr_vecs as u16;
        if nr_vecs != 0 {
            (*bip).bip_vec = bvecs;
        }
        (*bio).bi_integrity = bip;
        (*bio).bi_opf |= REQ_INTEGRITY;
    }
}

/// Returns the integrity action for a BIO without an attached payload.
///
/// # Safety
///
/// The BIO must have a live integrity-capable block device.
#[export]
unsafe extern "C" fn __bio_integrity_action(bio: *mut Bio) -> c_uint {
    record(Stage::Action);
    if stage_failure(Stage::Action) {
        return 0;
    }
    if has_crypt(bio) {
        crate::warn_on!(true);
        return 0;
    }
    let bi = profile(bio);
    // SAFETY: The exported entry requires a live integrity profile.
    let flags = unsafe { (*bi).flags };
    // SAFETY: The exported entry requires a live integrity profile.
    let metadata_size = unsafe { (*bi).metadata_size };
    // SAFETY: The exported entry requires a live integrity profile.
    let tuple_size = unsafe { (*bi).pi_tuple_size };
    let offload = metadata_size == tuple_size;
    match op(bio) {
        REQ_OP_READ => {
            if flags & BLK_INTEGRITY_NOVERIFY != 0 {
                if offload {
                    0
                } else {
                    BI_ACT_BUFFER
                }
            } else {
                BI_ACT_BUFFER | BI_ACT_CHECK
            }
        }
        REQ_OP_WRITE | REQ_OP_ZONE_APPEND => {
            if sectors(bio) == 0 {
                return 0;
            }
            if flags & BLK_INTEGRITY_NOGENERATE != 0 {
                if offload {
                    0
                } else {
                    BI_ACT_BUFFER | BI_ACT_ZERO
                }
            } else if metadata_size > tuple_size {
                BI_ACT_BUFFER | BI_ACT_CHECK | BI_ACT_ZERO
            } else {
                BI_ACT_BUFFER | BI_ACT_CHECK
            }
        }
        _ => 0,
    }
}

/// Allocates and initializes one integrity payload.
///
/// # Safety
///
/// The BIO must remain live while the payload is attached.
#[export]
unsafe extern "C" fn bio_integrity_alloc(
    bio: *mut Bio,
    gfp: bindings::gfp_t,
    nr_vecs: c_uint,
) -> *mut Bip {
    record(Stage::Alloc);
    if stage_failure(Stage::Alloc) {
        return error_ptr(-ENOMEM);
    }
    if has_crypt(bio) {
        crate::warn_on!(true);
        return error_ptr(-EOPNOTSUPP);
    }
    let mut bvecs = ptr::null_mut();
    // SAFETY: The helper allocates the flexible payload and vector array.
    let bip =
        unsafe { bindings::rust_helper_bio_integrity_payload_alloc(gfp, nr_vecs, &mut bvecs) };
    if bip.is_null() {
        return error_ptr(-ENOMEM);
    }
    bio_integrity_init_common(bio, bip, bvecs, nr_vecs);
    bip
}

/// Allocates the default integrity metadata buffer.
///
/// # Safety
///
/// The BIO and its attached payload must remain live.
#[export]
unsafe extern "C" fn bio_integrity_alloc_buf(bio: *mut Bio, gfp: bindings::gfp_t, zero: bool) {
    record(Stage::Buffer);
    if stage_failure(Stage::Buffer) {
        return;
    }
    let bi = profile(bio);
    let bip = payload(bio);
    let len = integrity_bytes(bi, sectors(bio));
    // SAFETY: The payload owns at least one vector slot.
    if unsafe { (*bip).bip_vec.is_null() || (*bip).bip_max_vcnt == 0 } {
        crate::warn_on!(true);
        return;
    }
    let mut page = ptr::null_mut();
    let mut offset = 0;
    // SAFETY: The helper allocates one live metadata buffer.
    let buf = unsafe {
        bindings::rust_helper_bio_integrity_buffer_alloc(len, gfp, zero, &mut page, &mut offset)
    };
    // SAFETY: The helper returns either a page-backed buffer or a pool page.
    unsafe {
        bindings::rust_helper_bio_integrity_bvec_set_page((*bip).bip_vec, page, len, offset);
        if buf.is_null() {
            (*bip).bip_flags |= BIP_MEMPOOL;
        }
        (*bip).bip_vcnt = 1;
        (*bip).bip_iter.bi_size = len;
    }
}

/// Frees the default integrity metadata buffer.
///
/// # Safety
///
/// The payload must own one default-allocated buffer.
#[export]
unsafe extern "C" fn bio_integrity_free_buf(bip: *mut Bip) {
    record(Stage::Free);
    if stage_failure(Stage::Free) || bip.is_null() {
        return;
    }
    // SAFETY: The caller guarantees a live payload.
    if unsafe { (*bip).bip_vec.is_null() } {
        return;
    }
    // SAFETY: The payload has one live buffer vector.
    let bv = unsafe { (*bip).bip_vec };
    // SAFETY: The buffer vector names a live buffer.
    let ptr = unsafe { bindings::rust_helper_bio_integrity_bvec_virt(bv) };
    // SAFETY: The payload owns the buffer page.
    let page = unsafe { (*bv).bv_page };
    // SAFETY: The flag records the allocation owner.
    let pooled = unsafe { (*bip).bip_flags & BIP_MEMPOOL != 0 };
    // SAFETY: The helper releases the selected allocation owner.
    unsafe { bindings::rust_helper_bio_integrity_buffer_free(page, ptr, pooled) };
}

/// Initializes the default integrity seed and check flags.
///
/// # Safety
///
/// The BIO must have an attached payload and a live profile.
#[export]
unsafe extern "C" fn bio_integrity_setup_default(bio: *mut Bio) {
    record(Stage::Default);
    if stage_failure(Stage::Default) {
        return;
    }
    let bi = profile(bio);
    let bip = payload(bio);
    // SAFETY: The caller supplies a live BIO and payload.
    set_seed(bip, unsafe { (*bio).bi_iter.bi_sector });
    // SAFETY: The profile and payload remain live.
    unsafe {
        if (*bi).csum_type != 0 {
            (*bip).bip_flags |= BIP_CHECK_GUARD;
            if (*bi).csum_type == BLK_INTEGRITY_CSUM_IP {
                (*bip).bip_flags |= BIP_IP_CHECKSUM;
            }
        }
        if (*bi).flags & BLK_INTEGRITY_REF_TAG != 0 {
            (*bip).bip_flags |= BIP_CHECK_REFTAG;
        }
    }
}

/// Frees a complete integrity payload.
///
/// # Safety
///
/// The BIO must own the attached payload.
#[export]
unsafe extern "C" fn bio_integrity_free(bio: *mut Bio) {
    record(Stage::Free);
    if stage_failure(Stage::Free) {
        return;
    }
    let bip = payload(bio);
    // SAFETY: The caller transfers the payload owner.
    unsafe {
        bindings::rust_helper_bio_integrity_payload_free(bip);
        (*bio).bi_integrity = ptr::null_mut();
        (*bio).bi_opf &= !REQ_INTEGRITY;
    }
}

/// Initializes and attaches a caller-owned integrity payload.
///
/// # Safety
///
/// The payload and vector storage must remain live while attached.
#[export]
unsafe extern "C" fn bio_integrity_init(
    bio: *mut Bio,
    bip: *mut Bip,
    bvecs: *mut BioVec,
    nr_vecs: c_uint,
) {
    record(Stage::Init);
    if stage_failure(Stage::Init) {
        return;
    }
    bio_integrity_init_common(bio, bip, bvecs, nr_vecs);
}

/// Adds one integrity metadata page.
///
/// # Safety
///
/// The BIO, payload, and page range must remain live.
#[export]
unsafe extern "C" fn bio_integrity_add_page(
    bio: *mut Bio,
    page: *mut Page,
    len: c_uint,
    offset: c_uint,
) -> c_int {
    record(Stage::Add);
    if stage_failure(Stage::Add) {
        return 0;
    }
    let bip = payload(bio);
    // SAFETY: The caller supplies a live attached payload.
    let vcnt = unsafe { (*bip).bip_vcnt };
    // SAFETY: The caller supplies a live attached payload.
    let max_vcnt = unsafe { (*bip).bip_max_vcnt };
    // SAFETY: The payload owns its vector array.
    let vecs = unsafe { (*bip).bip_vec };
    if vcnt > 0 {
        // SAFETY: A non-empty payload has a live final vector.
        let bv = unsafe { vecs.add(usize::from(vcnt - 1)) };
        // SAFETY: The final vector and candidate page are live.
        if !unsafe { bindings::rust_helper_bio_integrity_pages_compatible((*bv).bv_page, page) } {
            return 0;
        }
        // SAFETY: The two pages have compatible mappings.
        if unsafe {
            bindings::rust_helper_bio_integrity_same_pgmap((*bv).bv_page, page)
                && bindings::rust_helper_bio_integrity_merge_page(bio, bv, page, len, offset)
        } {
            // SAFETY: The merge extends the published payload size.
            unsafe { (*bip).bip_iter.bi_size += len };
            return len as c_int;
        }
        // SAFETY: The queue limit is a stable device property.
        let max_segments = unsafe { bindings::rust_helper_bio_integrity_max_segments(bio) };
        if vcnt >= min(max_vcnt, max_segments) {
            return 0;
        }
        // SAFETY: A conflicting gap cannot be merged into this payload.
        if unsafe { bindings::rust_helper_bio_integrity_gap_to_prev(bio, bv, offset) } {
            return 0;
        }
    }
    if vcnt >= max_vcnt {
        return 0;
    }
    // SAFETY: The selected slot is free and the page range is live.
    unsafe {
        bindings::rust_helper_bio_integrity_bvec_set_page(vecs.add(vcnt.into()), page, len, offset);
        (*bip).bip_vcnt += 1;
        (*bip).bip_iter.bi_size += len;
    }
    len as c_int
}

/// Copies or adopts an extracted user iterator as an integrity payload.
///
/// # Safety
///
/// The BIO is live and `bvecs` owns `nr_vecs` extracted page ranges.
unsafe fn copy_user(bio: *mut Bio, bvecs: *mut BioVec, nr_vecs: c_uint, len: c_uint) -> c_int {
    // SAFETY: The helper allocates one temporary metadata buffer.
    let buf = unsafe { bindings::rust_helper_bio_integrity_kmalloc(len) };
    if buf.is_null() {
        // SAFETY: The failed copy still owns all extracted pages.
        unsafe { bindings::rust_helper_bio_integrity_unpin_bvec(bvecs, nr_vecs) };
        return -ENOMEM;
    }
    let write = op(bio) != REQ_OP_READ;
    let mut released = false;
    if write {
        // SAFETY: The extracted vector owns the source iterator bytes.
        if !unsafe { bindings::rust_helper_bio_integrity_copy_from_iov(bvecs, nr_vecs, len, buf) } {
            // SAFETY: The failed copy owns the extracted pages and temporary buffer.
            unsafe {
                bindings::rust_helper_bio_integrity_unpin_bvec(bvecs, nr_vecs);
                bindings::rust_helper_bio_integrity_kfree(buf);
            }
            return -EFAULT;
        }
        // SAFETY: The copy transfers all extracted bytes into the BIO payload.
        let bip = unsafe { bio_integrity_alloc(bio, bindings::GFP_KERNEL, 1) };
        if is_error(bip) {
            // SAFETY: The failed copy still owns all extracted pages.
            unsafe {
                bindings::rust_helper_bio_integrity_unpin_bvec(bvecs, nr_vecs);
                bindings::rust_helper_bio_integrity_kfree(buf);
            }
            return error_value(bip);
        }
        // SAFETY: The bounce payload no longer references the extracted pages.
        unsafe {
            bindings::rust_helper_bio_integrity_unpin_bvec(bvecs, nr_vecs);
        }
        released = true;
    } else {
        // SAFETY: READ completion must not expose uninitialized bounce memory.
        unsafe { ptr::write_bytes(buf, 0, len as usize) };
        // SAFETY: The payload stores the original vector ownership after its bounce slot.
        let bip = unsafe { bio_integrity_alloc(bio, bindings::GFP_KERNEL, nr_vecs + 1) };
        if is_error(bip) {
            // SAFETY: The failed copy owns the extracted pages and temporary buffer.
            unsafe {
                bindings::rust_helper_bio_integrity_unpin_bvec(bvecs, nr_vecs);
                bindings::rust_helper_bio_integrity_kfree(buf);
            }
            return error_value(bip);
        }
        // SAFETY: The allocated payload has one bounce slot and all original slots.
        unsafe {
            ptr::copy_nonoverlapping(bvecs, (*bip).bip_vec.add(1), nr_vecs as usize);
        }
    }

    let bip = payload(bio);
    // SAFETY: The temporary buffer is a live direct mapping.
    let page = unsafe { bindings::rust_helper_bio_integrity_virt_page(buf) };
    let offset = buf as usize & (bindings::PAGE_SIZE - 1);
    // SAFETY: The payload owns one free bounce slot.
    let ret = unsafe { bio_integrity_add_page(bio, page, len, offset as c_uint) };
    if ret != len as c_int {
        // SAFETY: The failed payload owns only the bounce buffer at this point.
        unsafe {
            bio_integrity_free(bio);
            if !released {
                bindings::rust_helper_bio_integrity_unpin_bvec(bvecs, nr_vecs);
            }
            bindings::rust_helper_bio_integrity_kfree(buf);
        }
        return -ENOMEM;
    }
    // SAFETY: The payload now owns a kernel bounce buffer.
    unsafe { (*bip).bip_flags |= BIP_COPY_USER };
    0
}

/// Maps an iterator into a newly attached integrity payload.
///
/// # Safety
///
/// The BIO and iterator must remain live for the mapped payload lifetime.
#[export]
unsafe extern "C" fn bio_integrity_map_user(bio: *mut Bio, iter: *mut Iter) -> c_int {
    record(Stage::MapUser);
    if stage_failure(Stage::MapUser) {
        return injected_error();
    }
    if !payload(bio).is_null() {
        return -EINVAL;
    }
    // SAFETY: The caller supplies a live iterator.
    let bytes = unsafe { bindings::rust_helper_bio_integrity_iov_count(iter) };
    // SAFETY: The device queue is live for the BIO lifetime.
    let max_hw_sectors = unsafe { bindings::rust_helper_bio_integrity_max_hw_sectors(bio) };
    if bytes >> SECTOR_SHIFT > max_hw_sectors as usize {
        return -E2BIG;
    }

    let mut bvecs = ptr::null_mut();
    let mut nr_bvecs = 0;
    let mut copy = false;
    let mut is_p2p = false;
    // SAFETY: The helper extracts and pins or adopts the iterator pages.
    let ret = unsafe {
        bindings::rust_helper_bio_integrity_extract_iov(
            bio,
            iter,
            &mut bvecs,
            &mut nr_bvecs,
            &mut copy,
            &mut is_p2p,
        )
    };
    if ret != 0 {
        return ret;
    }
    if is_p2p {
        // SAFETY: P2P payloads cannot be merged.
        unsafe { bindings::rust_helper_bio_integrity_set_nomerge(bio) };
    }
    if copy {
        // SAFETY: The extracted vector is live and owned by this operation.
        let ret = unsafe { copy_user(bio, bvecs, nr_bvecs, bytes as c_uint) };
        if ret != 0 {
            // SAFETY: The helper frees only the vector storage.
            unsafe { bindings::rust_helper_bio_integrity_kfree(bvecs.cast()) };
            return ret;
        }
    } else {
        // SAFETY: The extracted vector owns `nr_bvecs` live page ranges.
        let bip = unsafe { bio_integrity_alloc(bio, bindings::GFP_KERNEL, nr_bvecs) };
        if is_error(bip) {
            // SAFETY: The failed payload still leaves the extracted pages owned here.
            unsafe { bindings::rust_helper_bio_integrity_unpin_bvec(bvecs, nr_bvecs) };
            // SAFETY: The helper frees only the vector storage.
            unsafe { bindings::rust_helper_bio_integrity_kfree(bvecs.cast()) };
            return error_value(bip);
        }
        // SAFETY: The payload owns `nr_bvecs` destination slots.
        unsafe {
            ptr::copy_nonoverlapping(bvecs, (*bip).bip_vec, nr_bvecs as usize);
            (*bip).bip_iter.bi_size = bytes as c_uint;
            (*bip).bip_vcnt = nr_bvecs as u16;
        }
    }
    // SAFETY: The helper frees only the vector storage.
    unsafe { bindings::rust_helper_bio_integrity_kfree(bvecs.cast()) };
    0
}

/// Maps metadata from a user I/O descriptor.
///
/// # Safety
///
/// The BIO and metadata descriptor must remain live.
#[export]
unsafe extern "C" fn bio_integrity_map_iter(bio: *mut Bio, meta: *mut Meta) -> c_int {
    record(Stage::MapIter);
    if stage_failure(Stage::MapIter) {
        return injected_error();
    }
    let bi = profile(bio);
    if bi.is_null() {
        return -EINVAL;
    }
    let len = integrity_bytes(bi, sectors(bio));
    let mut it = Iter::default();
    // SAFETY: The metadata supplies one live iterator.
    unsafe { bindings::rust_helper_bio_integrity_meta_iter_copy(meta, &mut it) };
    // SAFETY: The local iterator is live.
    if unsafe { bindings::rust_helper_bio_integrity_iov_count(&it) } < len as usize {
        return -EINVAL;
    }
    // SAFETY: The caller supplies a live metadata descriptor.
    if unsafe { (*meta).flags != 0 && (*meta).flags & !IO_INTEGRITY_VALID_FLAGS != 0 } {
        return -EINVAL;
    }
    // SAFETY: The local iterator owns only count truncation.
    unsafe { bindings::rust_helper_bio_integrity_iov_set_count(&mut it, len as usize) };
    // SAFETY: The copied iterator describes the integrity byte range.
    let ret = unsafe { bio_integrity_map_user(bio, &mut it) };
    if ret != 0 {
        return ret;
    }
    let bip = payload(bio);
    // SAFETY: The BIO and metadata remain live after mapping.
    unsafe {
        if (*meta).flags & IO_INTEGRITY_CHK_GUARD != 0 {
            (*bip).bip_flags |= BIP_CHECK_GUARD;
        }
        if (*meta).flags & IO_INTEGRITY_CHK_APPTAG != 0 {
            (*bip).bip_flags |= BIP_CHECK_APPTAG;
        }
        if (*meta).flags & IO_INTEGRITY_CHK_REFTAG != 0 {
            (*bip).bip_flags |= BIP_CHECK_REFTAG;
        }
        (*bip).app_tag = (*meta).app_tag;
        (*bip).bip_iter.bi_sector = (*meta).seed;
        bindings::iov_iter_advance(&mut (*meta).iter, len as usize);
        (*meta).seed += u64::from(integrity_intervals(bi, sectors(bio)));
    }
    0
}

/// Unmaps user-owned integrity metadata.
///
/// # Safety
///
/// The BIO must contain the payload represented by its mapping flags.
#[export]
unsafe extern "C" fn bio_integrity_unmap_user(bio: *mut Bio) {
    record(Stage::Unmap);
    if stage_failure(Stage::Unmap) {
        return;
    }
    let bip = payload(bio);
    // SAFETY: The attached payload remains live.
    let flags = unsafe { (*bip).bip_flags };
    if flags & BIP_COPY_USER != 0 {
        if op(bio) == REQ_OP_READ {
            // SAFETY: READ completion copies the bounce payload to the user pages.
            unsafe { bindings::rust_helper_bio_integrity_uncopy_user(bip) };
        }
        // SAFETY: Copy mode stores the bounce buffer in vector zero.
        let bounce = unsafe { (*bip).bip_vec };
        // SAFETY: The bounce vector owns a kernel allocation.
        let ptr = unsafe { bindings::rust_helper_bio_integrity_bvec_virt(bounce) };
        // SAFETY: The helper releases the bounce allocation.
        unsafe { bindings::rust_helper_bio_integrity_kfree(ptr) };
        return;
    }
    // SAFETY: Direct mode stores the complete pinned vector array in the payload.
    unsafe {
        bindings::rust_helper_bio_integrity_unpin_bvec((*bip).bip_vec, (*bip).bip_max_vcnt.into())
    };
}

/// Advances the integrity iterator with completed data bytes.
///
/// # Safety
///
/// The BIO must contain an attached payload.
#[export]
unsafe extern "C" fn bio_integrity_advance(bio: *mut Bio, bytes_done: c_uint) {
    record(Stage::Advance);
    if stage_failure(Stage::Advance) {
        return;
    }
    let bip = payload(bio);
    let bi = profile(bio);
    let bytes = integrity_bytes(bi, bytes_done >> SECTOR_SHIFT);
    let intervals = integrity_intervals(bi, bytes_done >> SECTOR_SHIFT);
    // SAFETY: The payload owns its iterator transition.
    unsafe {
        (*bip).bip_iter.bi_sector += u64::from(intervals);
        bindings::rust_helper_bio_integrity_bvec_advance(bip, bytes);
    }
}

/// Trims the integrity iterator to the BIO data size.
///
/// # Safety
///
/// The BIO must contain an attached payload.
#[export]
unsafe extern "C" fn bio_integrity_trim(bio: *mut Bio) {
    record(Stage::Trim);
    if stage_failure(Stage::Trim) {
        return;
    }
    let bip = payload(bio);
    let bi = profile(bio);
    // SAFETY: The payload owns its iterator size.
    unsafe { (*bip).bip_iter.bi_size = integrity_bytes(bi, sectors(bio)) };
}

/// Clones the shared integrity payload state.
///
/// # Safety
///
/// The destination and source BIOs must remain live.
#[export]
unsafe extern "C" fn bio_integrity_clone(
    bio: *mut Bio,
    bio_src: *mut Bio,
    gfp: bindings::gfp_t,
) -> c_int {
    record(Stage::Clone);
    if stage_failure(Stage::Clone) {
        return injected_error();
    }
    let src = payload(bio_src);
    if src.is_null() {
        crate::warn_on!(true);
        return -EINVAL;
    }
    // SAFETY: The source payload remains live for the clone setup.
    let bip = unsafe { bio_integrity_alloc(bio, gfp, 0) };
    if is_error(bip) {
        return error_value(bip);
    }
    // SAFETY: The destination payload owns only shared vector and iterator state.
    unsafe {
        (*bip).bip_vec = (*src).bip_vec;
        (*bip).bip_iter = (*src).bip_iter;
        (*bip).bip_flags = (*src).bip_flags & BIP_CLONE_FLAGS;
        (*bip).app_tag = (*src).app_tag;
    }
    0
}

/// Prepares a block-layer-owned integrity payload.
///
/// # Safety
///
/// The BIO must remain live through completion.
#[export]
unsafe extern "C" fn bio_integrity_prep(bio: *mut Bio, action: c_uint) {
    record(Stage::Auto);
    if stage_failure(Stage::Auto) {
        return;
    }
    let mut bip = ptr::null_mut();
    let mut bvecs = ptr::null_mut();
    // SAFETY: The helper allocates one block-owned payload state.
    let state = unsafe { bindings::rust_helper_bio_integrity_auto_alloc(&mut bip, &mut bvecs) };
    // SAFETY: The helper supplies one payload and one vector slot.
    unsafe {
        bio_integrity_init(bio, bip, bvecs, 1);
        bindings::rust_helper_bio_integrity_auto_set_bio(state, bio);
        (*bip).bip_flags |= BIP_BLOCK_INTEGRITY;
        bio_integrity_alloc_buf(
            bio,
            bindings::rust_helper_bio_integrity_gfp_noio(),
            action & BI_ACT_ZERO != 0,
        );
        if action & BI_ACT_CHECK != 0 {
            bio_integrity_setup_default(bio);
        }
        if op(bio) == REQ_OP_WRITE && (*bip).bip_flags & BIP_CHECK_FLAGS != 0 {
            bindings::bio_integrity_generate(bio);
        } else {
            let iter = (*bio).bi_iter;
            bindings::rust_helper_bio_integrity_auto_save_iter(state, &iter);
        }
    }
}

/// Defers read verification or finishes an integrity BIO.
///
/// # Safety
///
/// The BIO must contain a block-owned payload.
#[export]
unsafe extern "C" fn __bio_integrity_endio(bio: *mut Bio) -> bool {
    record(Stage::Endio);
    if stage_failure(Stage::Endio) {
        return true;
    }
    let bip = payload(bio);
    // SAFETY: The completed BIO remains live through completion handling.
    let succeeded = unsafe { (*bio).bi_status == 0 };
    // SAFETY: The attached payload remains live through completion.
    let needs_verify = unsafe { (*bip).bip_flags & BIP_CHECK_FLAGS != 0 };
    if op(bio) == REQ_OP_READ && succeeded && needs_verify {
        // SAFETY: The helper delivers verification to the retained workqueue.
        unsafe { bindings::rust_helper_bio_integrity_auto_queue(bip) };
        return false;
    }
    // SAFETY: The helper releases the block-owned payload state.
    unsafe { bindings::rust_helper_bio_integrity_auto_finish(bip) };
    true
}

/// Waits for all deferred integrity verification work.
///
/// # Safety
///
/// The caller must provide the workqueue teardown context.
#[export]
unsafe extern "C" fn blk_flush_integrity() {
    record(Stage::Flush);
    if stage_failure(Stage::Flush) {
        return;
    }
    // SAFETY: The helper drains the retained integrity workqueue.
    unsafe { bindings::rust_helper_bio_integrity_flush() };
}

/// Allocates a filesystem integrity payload when required.
///
/// # Safety
///
/// The BIO must remain live through the payload lifetime.
#[export]
unsafe extern "C" fn fs_bio_integrity_alloc(bio: *mut Bio) -> c_uint {
    record(Stage::FsAlloc);
    if stage_failure(Stage::FsAlloc) {
        return 0;
    }
    let action = integrity_action(bio);
    if action == 0 {
        return 0;
    }
    let mut bip = ptr::null_mut();
    let mut bvecs = ptr::null_mut();
    // SAFETY: The helper allocates one filesystem-owned payload state.
    let _state = unsafe { bindings::rust_helper_fs_bio_integrity_alloc(&mut bip, &mut bvecs) };
    // SAFETY: The helper supplies one payload and one vector slot.
    unsafe {
        bio_integrity_init(bio, bip, bvecs, 1);
        (*bip).bip_flags |= BIP_BLOCK_INTEGRITY;
        bio_integrity_alloc_buf(
            bio,
            bindings::rust_helper_bio_integrity_gfp_nofs(),
            action & BI_ACT_ZERO != 0,
        );
        if action & BI_ACT_CHECK != 0 {
            bio_integrity_setup_default(bio);
        }
    }
    action
}

/// Frees a filesystem integrity payload.
///
/// # Safety
///
/// The BIO must own one filesystem payload.
#[export]
unsafe extern "C" fn fs_bio_integrity_free(bio: *mut Bio) {
    record(Stage::FsFree);
    if stage_failure(Stage::FsFree) {
        return;
    }
    let bip = payload(bio);
    // SAFETY: The caller transfers the payload and state owner.
    unsafe {
        bio_integrity_free_buf(bip);
        bindings::rust_helper_fs_bio_integrity_free(bip);
        (*bio).bi_integrity = ptr::null_mut();
        (*bio).bi_opf &= !REQ_INTEGRITY;
    }
}

/// Generates filesystem integrity metadata when required.
///
/// # Safety
///
/// The BIO must remain live through generation.
#[export]
unsafe extern "C" fn fs_bio_integrity_generate(bio: *mut Bio) {
    record(Stage::FsGenerate);
    if stage_failure(Stage::FsGenerate) {
        return;
    }
    // SAFETY: The direct entry owns filesystem payload preparation.
    let prepared = unsafe { fs_bio_integrity_alloc(bio) != 0 };
    // SAFETY: A successful preparation attaches one live payload.
    let needs_generate = prepared && unsafe { (*payload(bio)).bip_flags & BIP_CHECK_FLAGS != 0 };
    if needs_generate {
        // SAFETY: The retained T10 primitive computes the checksums.
        unsafe { bindings::bio_integrity_generate(bio) };
    }
}

/// Returns the filesystem integrity verification result.
///
/// # Safety
///
/// The BIO and attached payload must remain live.
#[export]
unsafe extern "C" fn fs_bio_integrity_verify(bio: *mut Bio, sector: u64, size: c_uint) -> c_int {
    record(Stage::FsVerify);
    if stage_failure(Stage::FsVerify) {
        return injected_error();
    }
    let bi = profile(bio);
    let bip = payload(bio);
    if bip.is_null() {
        return 0;
    }
    // SAFETY: The caller guarantees a live payload.
    if unsafe { (*bip).bip_flags & BIP_CHECK_FLAGS == 0 } {
        return 0;
    }
    let mut data_iter = BvecIter {
        bi_sector: sector,
        bi_size: size,
        ..BvecIter::default()
    };
    // SAFETY: The caller owns the completion-side iterator reset.
    unsafe {
        (*bip).bip_iter = BvecIter::default();
        (*bip).bip_iter.bi_sector = sector;
        (*bip).bip_iter.bi_size = integrity_bytes(bi, size >> SECTOR_SHIFT);
    }
    // SAFETY: The retained T10 primitive verifies the live payload.
    let status = unsafe { bindings::bio_integrity_verify(bio, &mut data_iter) };
    // SAFETY: The retained conversion has no additional preconditions.
    unsafe { bindings::blk_status_to_errno(status) }
}

#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
/// Resets all native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_integrity_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
/// Returns the observation count for one state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_integrity_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_integrity_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
/// Requests one failure at a state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_integrity_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BIO_INTEGRITY_STATE_KUNIT_TEST)]
/// Simulates one state-machine-stage failure.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_bio_integrity_test_simulate_failure(stage: u32) -> c_int {
    let Some(stage) = STAGE_VALUES.get(stage as usize).copied() else {
        return -EINVAL;
    };
    record(stage);
    if fail_requested(stage) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        injected_error()
    } else {
        -EINVAL
    }
}
