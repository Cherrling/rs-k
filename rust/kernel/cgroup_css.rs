// SPDX-License-Identifier: GPL-2.0-only

//! Native cgroup subsystem-state reference dispatch.
//!
//! Rust owns `CSS_NO_REF` handling and reference dispatch for all six public
//! CSS reference entries. C retains the CSS layout, the per-CPU reference
//! layout, and the complete inline fallback.

use crate::bindings;
use core::{ffi::c_uint, ptr};
use macros::export;

type Css = bindings::cgroup_subsys_state;
type PercpuRef = bindings::percpu_ref;

/// Tests whether a CSS uses the no-reference sentinel.
///
/// # Safety
///
/// `css` must point to valid CSS storage.
#[inline]
unsafe fn has_no_ref(css: *mut Css) -> bool {
    // SAFETY: The caller guarantees that `css` is valid.
    unsafe { (*css).flags & bindings::CSS_NO_REF != 0 }
}

/// Returns the address of a CSS embedded reference count.
///
/// # Safety
///
/// `css` must point to valid CSS storage.
#[inline]
unsafe fn refcnt(css: *mut Css) -> *mut PercpuRef {
    // SAFETY: The caller guarantees that `css` is valid.
    unsafe { ptr::addr_of_mut!((*css).refcnt) }
}

/// Obtains one CSS reference.
///
/// # Safety
///
/// `css` must point to valid CSS storage and the caller must already hold a
/// reference unless the no-reference sentinel is set.
#[export]
unsafe extern "C" fn css_get(css: *mut Css) {
    // SAFETY: The caller guarantees that `css` is valid.
    if unsafe { has_no_ref(css) } {
        return;
    }
    // SAFETY: The caller guarantees that `css` is valid.
    let ref_ = unsafe { refcnt(css) };
    // SAFETY: The no-reference check selected a live reference count.
    unsafe { bindings::percpu_ref_get(ref_) };
}

/// Obtains many CSS references.
///
/// # Safety
///
/// `css` must point to valid CSS storage and the caller must already hold a
/// reference unless the no-reference sentinel is set.
#[export]
unsafe extern "C" fn css_get_many(css: *mut Css, nr: c_uint) {
    // SAFETY: The caller guarantees that `css` is valid.
    if unsafe { has_no_ref(css) } {
        return;
    }
    // SAFETY: The caller guarantees that `css` is valid.
    let ref_ = unsafe { refcnt(css) };
    // SAFETY: The no-reference check selected a live reference count.
    unsafe { bindings::percpu_ref_get_many(ref_, nr as crate::ffi::c_ulong) };
}

/// Tries to obtain one CSS reference unless the count is zero.
///
/// # Safety
///
/// `css` must point to valid CSS storage.
#[export]
unsafe extern "C" fn css_tryget(css: *mut Css) -> bool {
    // SAFETY: The caller guarantees that `css` is valid.
    if unsafe { has_no_ref(css) } {
        return true;
    }
    // SAFETY: The caller guarantees that `css` is valid.
    let ref_ = unsafe { refcnt(css) };
    // SAFETY: The no-reference check selected a reference count.
    unsafe { bindings::percpu_ref_tryget(ref_) }
}

/// Tries to obtain one CSS reference while the CSS is online.
///
/// # Safety
///
/// `css` must point to valid CSS storage.
#[export]
unsafe extern "C" fn css_tryget_online(css: *mut Css) -> bool {
    // SAFETY: The caller guarantees that `css` is valid.
    if unsafe { has_no_ref(css) } {
        return true;
    }
    // SAFETY: The caller guarantees that `css` is valid.
    let ref_ = unsafe { refcnt(css) };
    // SAFETY: The no-reference check selected a reference count.
    unsafe { bindings::percpu_ref_tryget_live(ref_) }
}

/// Releases one CSS reference.
///
/// # Safety
///
/// `css` must point to valid CSS storage and the caller must hold a matching
/// reference unless the no-reference sentinel is set.
#[export]
unsafe extern "C" fn css_put(css: *mut Css) {
    // SAFETY: The caller guarantees that `css` is valid.
    if unsafe { has_no_ref(css) } {
        return;
    }
    // SAFETY: The caller guarantees that `css` is valid.
    let ref_ = unsafe { refcnt(css) };
    // SAFETY: The caller supplies a matching CSS reference.
    unsafe { bindings::percpu_ref_put(ref_) };
}

/// Releases many CSS references.
///
/// # Safety
///
/// `css` must point to valid CSS storage and the caller must hold matching
/// references unless the no-reference sentinel is set.
#[export]
unsafe extern "C" fn css_put_many(css: *mut Css, nr: c_uint) {
    // SAFETY: The caller guarantees that `css` is valid.
    if unsafe { has_no_ref(css) } {
        return;
    }
    // SAFETY: The caller guarantees that `css` is valid.
    let ref_ = unsafe { refcnt(css) };
    // SAFETY: The caller supplies matching CSS references.
    unsafe { bindings::percpu_ref_put_many(ref_, nr as crate::ffi::c_ulong) };
}
