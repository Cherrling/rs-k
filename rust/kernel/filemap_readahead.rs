// SPDX-License-Identifier: GPL-2.0

//! Native filemap readahead sizing and window policy.
//!
//! Rust owns initial and growing window sizing, sequential access detection,
//! asynchronous window advancement, forced-read chunking, congestion and
//! random-access decisions, and retry selection after failed folio reads.
//! C retains page-cache allocation and insertion, folio order selection,
//! filesystem read callbacks, block plugs, tracepoints, and invalidate locks.

use crate::bindings;
use core::{cmp, ffi::c_uint};
use macros::export;

type Mapping = bindings::address_space;
type Folio = bindings::folio;
type ReadaheadControl = bindings::readahead_control;

#[derive(Clone, Copy)]
struct RaState {
    start: usize,
    size: usize,
    async_size: usize,
    ra_pages: usize,
    order: u16,
    prev_pos: bindings::loff_t,
}

fn get_init_ra_size(size: usize, max: usize) -> usize {
    let Some(mut newsize) = size.max(1).checked_next_power_of_two() else {
        return max;
    };

    if newsize <= max / 32 {
        newsize *= 4;
    } else if newsize <= max / 4 {
        newsize *= 2;
    } else {
        newsize = max;
    }
    newsize
}

fn get_next_ra_size(size: usize, max: usize) -> usize {
    if size < max / 16 {
        size.wrapping_mul(4)
    } else if size <= max / 2 {
        size.wrapping_mul(2)
    } else {
        max
    }
}

fn ractl_max_pages(ra_pages: usize, io_pages: usize, req_size: usize) -> usize {
    let mut max_pages = ra_pages;

    if req_size > max_pages && io_pages > max_pages {
        max_pages = cmp::min(req_size, io_pages);
    }
    max_pages
}

fn round_down(value: usize, align: usize) -> usize {
    value & !align.wrapping_sub(1)
}

/// Returns a snapshot of the readahead state.
///
/// # Safety
///
/// `ractl` must point to a live readahead request with initialized state.
unsafe fn ra_state(ractl: *const ReadaheadControl) -> RaState {
    // SAFETY: Guaranteed by this function's contract.
    let ra = unsafe { &*(*ractl).ra };
    RaState {
        start: ra.start,
        size: ra.size as usize,
        async_size: ra.async_size as usize,
        ra_pages: ra.ra_pages as usize,
        order: ra.order,
        prev_pos: ra.prev_pos,
    }
}

/// Updates the readahead state for the current window.
///
/// # Safety
///
/// `ractl` must point to a live readahead request with initialized state. The
/// caller must have exclusive access to the state for this update.
unsafe fn set_ra_state(
    ractl: *mut ReadaheadControl,
    start: usize,
    size: usize,
    async_size: usize,
    order: u16,
) {
    // SAFETY: Guaranteed by this function's contract.
    let ra = unsafe { &mut *(*ractl).ra };
    ra.start = start;
    ra.size = size as c_uint;
    ra.async_size = async_size as c_uint;
    ra.order = order;
}

/// Returns the current readahead index.
///
/// # Safety
///
/// `ractl` must point to a live readahead request.
unsafe fn ractl_index(ractl: *const ReadaheadControl) -> usize {
    // SAFETY: Guaranteed by this function's contract.
    unsafe { (*ractl)._index }
}

/// Updates the current readahead index.
///
/// # Safety
///
/// `ractl` must point to a live, exclusively accessible readahead request.
unsafe fn set_ractl_index(ractl: *mut ReadaheadControl, index: usize) {
    // SAFETY: Guaranteed by this function's contract.
    unsafe { (*ractl)._index = index };
}

/// Returns the mapping for a live readahead request.
///
/// # Safety
///
/// `ractl` must point to a live readahead request.
unsafe fn ractl_mapping(ractl: *const ReadaheadControl) -> *mut Mapping {
    // SAFETY: Guaranteed by this function's contract.
    unsafe { (*ractl).mapping }
}

/// Returns the file for a live readahead request.
///
/// # Safety
///
/// `ractl` must point to a live readahead request.
unsafe fn ractl_file(ractl: *const ReadaheadControl) -> *const bindings::file {
    // SAFETY: Guaranteed by this function's contract.
    unsafe { (*ractl).file }
}

/// Reads pages from a live readahead request.
///
/// # Safety
///
/// `ractl` must point to a live readahead request with a valid mapping.
unsafe fn do_page_cache_ra(ractl: *mut ReadaheadControl, nr_to_read: usize, lookahead: usize) {
    // SAFETY: Guaranteed by this function's contract.
    unsafe { bindings::rust_ra_do_pages(ractl, nr_to_read, lookahead) };
}

/// Selects and reads folios for a live readahead window.
///
/// # Safety
///
/// `ractl` must point to a live readahead request with initialized state.
unsafe fn page_cache_ra_order(ractl: *mut ReadaheadControl) {
    // SAFETY: Guaranteed by this function's contract.
    unsafe { bindings::rust_ra_order(ractl, (*ractl).ra) };
}

#[inline]
fn is_file_random(ractl: *const ReadaheadControl) -> bool {
    // SAFETY: The caller supplies a live readahead request.
    unsafe { bindings::rust_ra_file_random(ractl) }
}

#[inline]
fn is_congested() -> bool {
    // SAFETY: The helper has no pointer arguments.
    unsafe { bindings::rust_ra_congested() }
}

#[inline]
fn io_pages(mapping: *const Mapping) -> usize {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_ra_io_pages(mapping) }
}

#[inline]
fn is_supported(mapping: *const Mapping) -> bool {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_ra_supported(mapping) }
}

fn trace_sync(ractl: *mut ReadaheadControl, req_count: usize) {
    // SAFETY: The caller supplies a live request, mapping, and state.
    unsafe {
        bindings::rust_ra_trace_sync((*ractl).mapping, (*ractl)._index, (*ractl).ra, req_count)
    };
}

fn trace_async(ractl: *mut ReadaheadControl, req_count: usize) {
    // SAFETY: The caller supplies a live request, mapping, and state.
    unsafe {
        bindings::rust_ra_trace_async((*ractl).mapping, (*ractl)._index, (*ractl).ra, req_count)
    };
}

#[inline]
fn folio_writeback(folio: *const Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_ra_folio_writeback(folio) }
}

#[inline]
fn folio_clear_readahead(folio: *mut Folio) {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_ra_folio_clear(folio) };
}

#[inline]
fn folio_pages(folio: *const Folio) -> usize {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_ra_folio_pages(folio) as usize }
}

#[inline]
fn prev_miss(mapping: *mut Mapping, index: usize, max_pages: usize) -> usize {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_ra_prev_miss(mapping, index, max_pages) }
}

#[inline]
fn next_miss(mapping: *mut Mapping, index: usize, max_pages: usize) -> usize {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_ra_next_miss(mapping, index, max_pages) }
}

fn force_page_cache_ra(ractl: *mut ReadaheadControl, nr_to_read: usize) {
    // SAFETY: The caller supplies a live request, mapping, and state.
    let (state, mapping) = unsafe { (ra_state(ractl), ractl_mapping(ractl)) };

    if !is_supported(mapping) {
        return;
    }

    let max_pages = cmp::max(io_pages(mapping), state.ra_pages);
    let mut left = cmp::min(nr_to_read, max_pages);
    let chunk_pages = (2 * 1024 * 1024) / (1usize << bindings::PAGE_SHIFT);

    while left != 0 {
        let this_chunk = cmp::min(chunk_pages, left);
        // SAFETY: The request remains live for this call.
        unsafe { do_page_cache_ra(ractl, this_chunk, 0) };
        left -= this_chunk;
    }
}

/// Forces a readahead request in bounded chunks.
///
/// # Safety
///
/// `ractl` and its mapping, file, and readahead state must remain live.
#[export]
unsafe extern "C" fn rust_force_page_cache_ra_core(
    ractl: *mut ReadaheadControl,
    nr_to_read: usize,
) {
    force_page_cache_ra(ractl, nr_to_read);
}

/// Chooses the next synchronous readahead window.
///
/// # Safety
///
/// `ractl` and its mapping, file, and readahead state must remain live. The
/// mapping must be valid for page-cache lookup and readahead.
#[export]
unsafe extern "C" fn rust_page_cache_sync_ra_core(
    ractl: *mut ReadaheadControl,
    mut req_count: usize,
) {
    // SAFETY: The caller supplies a live request, mapping, and state.
    let (mapping, state, index) =
        unsafe { (ractl_mapping(ractl), ra_state(ractl), ractl_index(ractl)) };
    let mut forced = is_file_random(ractl);

    trace_sync(ractl, req_count);

    if state.ra_pages == 0 || is_congested() {
        // SAFETY: The caller supplies a live request with a valid file field.
        if unsafe { ractl_file(ractl) }.is_null() {
            return;
        }
        req_count = 1;
        forced = true;
    }

    if forced {
        force_page_cache_ra(ractl, req_count);
        return;
    }

    let max_pages = ractl_max_pages(state.ra_pages, io_pages(mapping), req_count);
    let prev_index = ((state.prev_pos as u64) >> bindings::PAGE_SHIFT) as usize;

    if index == 0 || req_count > max_pages || index.wrapping_sub(prev_index) <= 1 {
        let size = get_init_ra_size(req_count, max_pages) as c_uint;
        let async_size = if size as usize > req_count {
            (size as usize - req_count) as c_uint
        } else {
            size >> 1
        };

        // SAFETY: The request remains live and Rust owns these state fields.
        unsafe { set_ra_state(ractl, index, size as usize, async_size as usize, 0) };
    } else {
        let miss = prev_miss(mapping, index - 1, max_pages);
        let mut contig_count = index.wrapping_sub(miss).wrapping_sub(1);

        if contig_count <= req_count {
            // SAFETY: The request is live.
            unsafe { do_page_cache_ra(ractl, req_count, 0) };
            return;
        }
        if miss == usize::MAX {
            contig_count = contig_count.wrapping_mul(2);
        }
        let size = cmp::min(contig_count.wrapping_add(req_count), max_pages);
        // SAFETY: The request remains live and Rust owns these state fields.
        unsafe { set_ra_state(ractl, index, size, 1, 0) };
    }

    // SAFETY: The request and state are live.
    unsafe {
        set_ractl_index(ractl, index);
        page_cache_ra_order(ractl);
    };
}

/// Advances an asynchronous readahead window.
///
/// # Safety
///
/// `ractl`, `folio`, and their mapping and readahead state must remain live.
#[export]
unsafe extern "C" fn rust_page_cache_async_ra_core(
    ractl: *mut ReadaheadControl,
    folio: *mut Folio,
    req_count: usize,
) {
    // SAFETY: The caller supplies a live request, mapping, and state.
    let (mapping, state, index) =
        unsafe { (ractl_mapping(ractl), ra_state(ractl), ractl_index(ractl)) };
    if state.ra_pages == 0 || folio_writeback(folio) {
        return;
    }

    trace_async(ractl, req_count);
    folio_clear_readahead(folio);

    if is_congested() {
        return;
    }

    let max_pages = ractl_max_pages(state.ra_pages, io_pages(mapping), req_count);
    if max_pages == 0 {
        return;
    }
    let nr_pages = folio_pages(folio);
    let expected = round_down(
        state
            .start
            .wrapping_add(state.size)
            .wrapping_sub(state.async_size),
        nr_pages,
    );
    let start;
    let mut size: c_uint;

    if index == expected {
        start = state.start.wrapping_add(state.size);
        size = cmp::max(state.size, get_next_ra_size(state.size, max_pages)) as c_uint;
    } else {
        start = next_miss(mapping, index.wrapping_add(1), max_pages);
        if start == 0 || start.wrapping_sub(index) > max_pages {
            return;
        }
        size = (start.wrapping_sub(index) as c_uint).wrapping_add(req_count as c_uint);
        size = get_next_ra_size(size as usize, max_pages) as c_uint;
    }

    let order = state.order.wrapping_add(2);
    let order_limit = cmp::min(max_pages.trailing_zeros() as u16, (usize::BITS - 1) as u16);
    let align = 1usize.wrapping_shl(cmp::min(order, order_limit).into());
    let end = start.wrapping_add(size as usize);
    let aligned_end = round_down(end, align);

    if aligned_end > start {
        size = size.wrapping_sub(end.wrapping_sub(aligned_end) as c_uint);
    }

    // SAFETY: The request remains live and Rust owns these state fields.
    unsafe {
        set_ra_state(ractl, start, size as usize, size as usize, order);
        set_ractl_index(ractl, start);
        page_cache_ra_order(ractl);
    }
}
