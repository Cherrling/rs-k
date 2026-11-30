// SPDX-License-Identifier: GPL-2.0

//! Native writeback dirty-inode selection.
//!
//! Rust owns the expired-inode boundary, oldest-first removal from the dirty
//! and dirty-time queues, superblock grouping, and dispatch queue population.
//! C retains the writeback layouts, list operations, inode and list locks,
//! state bits, timestamp comparison, accounting, tracepoints, and writeback
//! execution.

use crate::bindings;
use core::{ffi::c_int, ptr};
use macros::export;

type BdiWriteback = bindings::bdi_writeback;
type Inode = bindings::inode;
type ListHead = bindings::list_head;
type SuperBlock = bindings::super_block;
type Work = bindings::wb_writeback_work;

#[inline]
fn list_empty(head: *const ListHead) -> bool {
    // SAFETY: The caller supplies a live list head.
    unsafe { bindings::rust_wb_list_empty(head) }
}

#[inline]
fn list_prev(node: *const ListHead) -> *mut ListHead {
    // SAFETY: The caller supplies a live list node.
    unsafe { bindings::rust_wb_list_prev(node) }
}

#[inline]
fn list_move(node: *mut ListHead, head: *mut ListHead) {
    // SAFETY: The caller supplies live, consistently locked list nodes.
    unsafe { bindings::rust_wb_list_move(node, head) };
}

#[inline]
fn list_splice_init(list: *mut ListHead, head: *mut ListHead) {
    // SAFETY: The caller supplies live list heads.
    unsafe { bindings::rust_wb_list_splice_init(list, head) };
}

#[inline]
fn inode_from_io_list(node: *mut ListHead) -> *mut Inode {
    // SAFETY: The caller supplies a node linked through `i_io_list`.
    unsafe { bindings::rust_wb_inode_from_io_list(node) }
}

#[inline]
fn inode_lock(inode: *mut Inode) {
    // SAFETY: The caller supplies a live inode.
    unsafe { bindings::rust_wb_inode_lock(inode) };
}

#[inline]
fn inode_unlock(inode: *mut Inode) {
    // SAFETY: The caller owns the inode lock.
    unsafe { bindings::rust_wb_inode_unlock(inode) };
}

#[inline]
fn inode_set_sync_queued(inode: *mut Inode) {
    // SAFETY: The caller owns the inode lock.
    unsafe { bindings::rust_wb_inode_set_sync_queued(inode) };
}

#[inline]
fn inode_dirtied_after(inode: *mut Inode, dirtied_before: usize) -> bool {
    // SAFETY: The caller supplies a live inode.
    unsafe { bindings::rust_wb_inode_dirtied_after(inode, dirtied_before) }
}

#[inline]
fn inode_sb(inode: *mut Inode) -> *mut SuperBlock {
    // SAFETY: The caller supplies a live inode.
    unsafe { bindings::rust_wb_inode_sb(inode) }
}

#[inline]
fn is_blkdev_sb(sb: *mut SuperBlock) -> bool {
    // SAFETY: The caller supplies a live superblock.
    unsafe { bindings::rust_wb_is_blkdev_sb(sb) }
}

#[inline]
fn io_lists_populated(wb: *mut BdiWriteback) -> bool {
    // SAFETY: The caller supplies a live writeback object.
    unsafe { bindings::rust_wb_io_lists_populated(wb) }
}

#[inline]
fn default_dirty_time_cutoff() -> usize {
    // SAFETY: The helper reads clock and configuration state.
    unsafe { bindings::rust_wb_default_dirty_time_cutoff() }
}

fn trace_queue_io(wb: *mut BdiWriteback, work: *mut Work, dirtied_before: usize, moved: c_int) {
    // SAFETY: The caller supplies live writeback and work objects.
    unsafe { bindings::rust_wb_trace_queue_io(wb, work, dirtied_before, moved) };
}

/// Moves expired inodes from one delaying queue to a dispatch queue.
///
/// # Safety
///
/// The caller must hold the writeback list lock. All list heads and inodes
/// must remain live. The temporary list must be initialized and empty.
unsafe fn move_expired_inodes(
    delaying_queue: *mut ListHead,
    dispatch_queue: *mut ListHead,
    tmp: *mut ListHead,
    dirtied_before: usize,
) -> c_int {
    let mut previous_sb: *mut SuperBlock = ptr::null_mut();
    let mut do_sb_sort = false;
    let mut moved: c_int = 0;

    while !list_empty(delaying_queue) {
        let node = list_prev(delaying_queue);
        let inode = inode_from_io_list(node);

        if inode_dirtied_after(inode, dirtied_before) {
            break;
        }

        inode_lock(inode);
        list_move(node, tmp);
        moved = moved.wrapping_add(1);
        inode_set_sync_queued(inode);
        inode_unlock(inode);

        let sb = inode_sb(inode);
        if is_blkdev_sb(sb) {
            continue;
        }
        if !previous_sb.is_null() && previous_sb != sb {
            do_sb_sort = true;
        }
        previous_sb = sb;
    }

    if !do_sb_sort {
        list_splice_init(tmp, dispatch_queue);
        return moved;
    }

    while !list_empty(tmp) {
        let sb = inode_sb(inode_from_io_list(list_prev(tmp)));
        let mut position = list_prev(tmp);

        while position != tmp {
            let previous = list_prev(position);
            let inode = inode_from_io_list(position);

            if inode_sb(inode) == sb {
                list_move(position, dispatch_queue);
            }
            position = previous;
        }
    }

    moved
}

/// Queues expired dirty inodes for writeback.
///
/// # Safety
///
/// The caller must hold `wb->list_lock`. The writeback object, work object,
/// list heads, and linked inodes must remain live. `tmp` must be initialized
/// and empty.
#[export]
unsafe extern "C" fn rust_wb_queue_io_core(
    wb: *mut BdiWriteback,
    work: *mut Work,
    dirtied_before: usize,
    for_sync: bool,
    tmp: *mut ListHead,
) {
    // SAFETY: The caller supplies a live writeback object.
    let (dirty, io, more_io, dirty_time) = unsafe {
        (
            ptr::addr_of_mut!((*wb).b_dirty),
            ptr::addr_of_mut!((*wb).b_io),
            ptr::addr_of_mut!((*wb).b_more_io),
            ptr::addr_of_mut!((*wb).b_dirty_time),
        )
    };

    list_splice_init(more_io, io);
    // SAFETY: The caller holds the list lock and supplies live, empty temporary
    // list state.
    let mut moved = unsafe { move_expired_inodes(dirty, io, tmp, dirtied_before) };
    let dirty_time_cutoff = if for_sync {
        dirtied_before
    } else {
        default_dirty_time_cutoff()
    };
    // SAFETY: The temporary list is empty again after the first selection.
    moved =
        moved.wrapping_add(unsafe { move_expired_inodes(dirty_time, io, tmp, dirty_time_cutoff) });

    if moved != 0 {
        io_lists_populated(wb);
    }
    trace_queue_io(wb, work, dirtied_before, moved);
}
