// SPDX-License-Identifier: GPL-2.0-only

//! Native DMA mapping route, ownership, and synchronization state.
//!
//! Rust owns DMA-direction admission, mapping route selection, mapping error
//! normalization, scatter-gather entry publication, synchronization
//! admission, and synchronization-policy publication. C retains the
//! `dma_map_ops` and device layouts, architecture and IOMMU primitives,
//! KMSAN, tracepoints, diagnostics, callbacks, and the complete fallback.

#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::ptr_as_ptr)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_void};
#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Device = bindings::device;
type Direction = bindings::dma_data_direction;
type DmaAddr = bindings::dma_addr_t;
type DmaMapOps = bindings::dma_map_ops;
type Page = bindings::page;
type PhysAddr = bindings::phys_addr_t;
type ScatterList = bindings::scatterlist;
type SgTable = bindings::sg_table;
type VmArea = bindings::vm_area_struct;

const DMA_MAPPING_ERROR: DmaAddr = !0;
const DMA_ATTR_MMIO: usize = bindings::DMA_ATTR_MMIO as usize;
const DMA_ATTR_REQUIRE_COHERENT: usize = bindings::DMA_ATTR_REQUIRE_COHERENT as usize;
const DMA_ATTR_CC_SHARED: usize = bindings::DMA_ATTR_CC_SHARED as usize;

#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 20;
#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[repr(u32)]
enum Stage {
    MapPhys = 0,
    MapPage = 1,
    UnmapPhys = 2,
    UnmapPage = 3,
    MapSg = 4,
    MapSgtable = 5,
    UnmapSg = 6,
    MapResource = 7,
    UnmapResource = 8,
    SyncSingleForCpu = 9,
    SyncSingleForDevice = 10,
    SyncSgForCpu = 11,
    SyncSgForDevice = 12,
    NeedSync = 13,
    NeedUnmap = 14,
    GetSgtable = 15,
    CanMmap = 16,
    Mmap = 17,
    SetupNeedSync = 18,
    #[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
    Concurrent = 19,
}

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[inline]
fn inject_failure(_stage: Stage) -> bool {
    #[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
    if FAIL_STAGE
        .compare_exchange(_stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }

    false
}

const fn errno(code: u32) -> c_int {
    -(code as c_int)
}

#[derive(Clone, Copy, Eq, PartialEq)]
#[repr(u32)]
enum Route {
    Direct = 0,
    Iommu = 1,
    Ops = 2,
    Unsupported = 3,
    Rejected = 4,
}

fn select_map_route(
    direct: bool,
    arch_direct: bool,
    iommu: bool,
    has_operation: bool,
    is_mmio: bool,
    is_cc_shared: bool,
) -> Route {
    if direct || (!is_mmio && !is_cc_shared && arch_direct) {
        Route::Direct
    } else if is_cc_shared {
        Route::Rejected
    } else if iommu {
        Route::Iommu
    } else if has_operation {
        Route::Ops
    } else {
        Route::Unsupported
    }
}

fn select_sg_route(direct: bool, arch_direct: bool, iommu: bool, has_operation: bool) -> Route {
    if direct || arch_direct {
        Route::Direct
    } else if iommu {
        Route::Iommu
    } else if has_operation {
        Route::Ops
    } else {
        Route::Unsupported
    }
}

fn select_query_route(direct: bool, iommu: bool, has_operation: bool) -> Route {
    if direct {
        Route::Direct
    } else if iommu {
        Route::Iommu
    } else if has_operation {
        Route::Ops
    } else {
        Route::Unsupported
    }
}

fn require_coherent_allowed(coherent: bool, attrs: usize) -> bool {
    coherent || attrs & DMA_ATTR_REQUIRE_COHERENT == 0
}

unsafe fn dma_ops(dev: *mut Device) -> *const DmaMapOps {
    // SAFETY: The caller supplies one live device.
    unsafe { bindings::rust_helper_dma_get_ops(dev) }
}

unsafe fn use_iommu(dev: *mut Device) -> bool {
    // SAFETY: The caller supplies one live device.
    unsafe { bindings::rust_helper_dma_use_iommu(dev) }
}

unsafe fn direct_allowed(dev: *mut Device, mask: u64, ops: *const DmaMapOps) -> bool {
    // SAFETY: The caller supplies one live device.
    if unsafe { use_iommu(dev) } {
        return false;
    }
    if ops.is_null() {
        return true;
    }

    #[cfg(CONFIG_DMA_OPS_BYPASS)]
    {
        // SAFETY: The caller supplies one live device and operations table.
        if unsafe { bindings::rust_helper_dma_ops_bypass(dev) } {
            // SAFETY: The mask and device describe one mapping admission.
            let limited = unsafe { bindings::rust_helper_dma_mask_with_limit(dev, mask) };
            // SAFETY: The caller supplies one live device.
            let required = unsafe { bindings::rust_helper_dma_direct_required_mask(dev) };
            return limited >= required;
        }
    }

    #[cfg(not(CONFIG_DMA_OPS_BYPASS))]
    let _ = mask;

    false
}

unsafe fn map_direct(dev: *mut Device, ops: *const DmaMapOps) -> bool {
    // SAFETY: Mapping admission requires a non-NULL streaming mask.
    let mask = unsafe { bindings::rust_helper_dma_streaming_mask(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    unsafe { direct_allowed(dev, mask, ops) }
}

unsafe fn alloc_direct(dev: *mut Device, ops: *const DmaMapOps) -> bool {
    // SAFETY: The caller supplies one live device.
    let mask = unsafe { bindings::rust_helper_dma_coherent_mask(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    unsafe { direct_allowed(dev, mask, ops) }
}

unsafe fn is_coherent(dev: *mut Device) -> bool {
    // SAFETY: The caller supplies one live device.
    unsafe { bindings::rust_helper_dma_dev_is_coherent(dev) }
}

unsafe fn validate_direction(dir: Direction) {
    // SAFETY: The helper preserves the original invalid-direction BUG.
    unsafe { bindings::rust_helper_dma_validate_direction(dir) };
}

unsafe fn map_phys_route(
    dev: *mut Device,
    phys: PhysAddr,
    size: usize,
    ops: *const DmaMapOps,
    attrs: usize,
) -> Route {
    let is_mmio = attrs & DMA_ATTR_MMIO != 0;
    let is_cc_shared = attrs & DMA_ATTR_CC_SHARED != 0;
    let end = phys.wrapping_add(size as PhysAddr);
    // SAFETY: The caller supplies one live device and operations table.
    let direct = unsafe { map_direct(dev, ops) };
    // SAFETY: The device and physical range describe one mapping.
    let arch_direct = !direct
        && !is_mmio
        && !is_cc_shared
        && unsafe { bindings::rust_helper_dma_arch_map_phys_direct(dev, end) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && !arch_direct && unsafe { use_iommu(dev) };
    // SAFETY: A non-NULL operations table contains stable callback pointers.
    let has_operation =
        !ops.is_null() && unsafe { bindings::rust_helper_dma_ops_has_map_phys(ops) };
    select_map_route(
        direct,
        arch_direct,
        iommu,
        has_operation,
        is_mmio,
        is_cc_shared,
    )
}

unsafe fn unmap_phys_route(
    dev: *mut Device,
    addr: DmaAddr,
    size: usize,
    ops: *const DmaMapOps,
    attrs: usize,
) -> Route {
    let is_mmio = attrs & DMA_ATTR_MMIO != 0;
    let is_cc_shared = attrs & DMA_ATTR_CC_SHARED != 0;
    let end = addr.wrapping_add(size as DmaAddr);
    // SAFETY: The caller supplies one live device and operations table.
    let direct = unsafe { map_direct(dev, ops) };
    // SAFETY: The device and DMA range describe one mapping.
    let arch_direct = !direct
        && !is_mmio
        && !is_cc_shared
        && unsafe { bindings::rust_helper_dma_arch_unmap_phys_direct(dev, end) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && !arch_direct && unsafe { use_iommu(dev) };
    // SAFETY: A non-NULL operations table contains stable callback pointers.
    let has_operation =
        !ops.is_null() && unsafe { bindings::rust_helper_dma_ops_has_unmap_phys(ops) };
    select_map_route(
        direct,
        arch_direct,
        iommu,
        has_operation,
        is_mmio,
        is_cc_shared,
    )
}

#[no_mangle]
unsafe extern "C" fn dma_map_phys(
    dev: *mut Device,
    phys: PhysAddr,
    size: usize,
    dir: Direction,
    attrs: usize,
) -> DmaAddr {
    record(Stage::MapPhys);
    if inject_failure(Stage::MapPhys) {
        return DMA_MAPPING_ERROR;
    }
    // SAFETY: Entry traffic supplies one live device and a valid direction.
    unsafe { validate_direction(dir) };
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device.
    if unsafe { bindings::rust_helper_dma_warn_missing_mask(dev) } {
        return DMA_MAPPING_ERROR;
    }

    let is_mmio = attrs & DMA_ATTR_MMIO != 0;
    // SAFETY: The caller supplies one live device.
    if !require_coherent_allowed(unsafe { is_coherent(dev) }, attrs) {
        return DMA_MAPPING_ERROR;
    }

    // SAFETY: The device, range, and operations table describe one mapping.
    let route = unsafe { map_phys_route(dev, phys, size, ops, attrs) };
    let mut addr = DMA_MAPPING_ERROR;
    match route {
        Route::Direct => {
            // SAFETY: The direct path owns the complete physical range.
            addr =
                unsafe { bindings::rust_helper_dma_direct_map_phys(dev, phys, size, dir, attrs) };
        }
        Route::Iommu => {
            // SAFETY: The IOMMU path owns the complete physical range.
            addr = unsafe { bindings::rust_helper_dma_iommu_map_phys(dev, phys, size, dir, attrs) };
        }
        Route::Ops => {
            // SAFETY: Route selection checked the callback and stable table.
            addr =
                unsafe { bindings::rust_helper_dma_ops_map_phys(ops, dev, phys, size, dir, attrs) };
        }
        Route::Rejected | Route::Unsupported => {}
    }

    if !is_mmio {
        // SAFETY: The mapped range describes the completed DMA operation.
        unsafe { bindings::rust_helper_dma_kmsan_map_phys(phys, size, dir) };
    }
    // SAFETY: The completed route owns the reported mapping state.
    unsafe { bindings::rust_helper_dma_trace_map_phys(dev, phys, addr, size, dir, attrs) };
    // SAFETY: The completed route owns the reported mapping state.
    unsafe { bindings::rust_helper_dma_debug_map_phys(dev, phys, size, dir, addr, attrs) };
    addr
}

#[no_mangle]
unsafe extern "C" fn dma_unmap_phys(
    dev: *mut Device,
    addr: DmaAddr,
    size: usize,
    dir: Direction,
    attrs: usize,
) {
    record(Stage::UnmapPhys);
    if inject_failure(Stage::UnmapPhys) {
        return;
    }
    // SAFETY: Entry traffic supplies one live device and a valid direction.
    unsafe { validate_direction(dir) };
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The device, range, and operations table describe one mapping.
    let route = unsafe { unmap_phys_route(dev, addr, size, ops, attrs) };
    match route {
        Route::Direct => {
            // SAFETY: The direct route owns the complete DMA range.
            unsafe { bindings::rust_helper_dma_direct_unmap_phys(dev, addr, size, dir, attrs) };
        }
        Route::Iommu => {
            // SAFETY: The IOMMU route owns the complete DMA range.
            unsafe {
                bindings::rust_helper_dma_iommu_unmap_phys(dev, addr, size, dir, attrs);
            }
        }
        Route::Ops => {
            // SAFETY: Route selection checked the callback and stable table.
            unsafe {
                bindings::rust_helper_dma_ops_unmap_phys(ops, dev, addr, size, dir, attrs);
            }
        }
        Route::Rejected => return,
        Route::Unsupported => {}
    }
    // SAFETY: The completed route owns the reported mapping state.
    unsafe { bindings::rust_helper_dma_trace_unmap_phys(dev, addr, size, dir, attrs) };
    // SAFETY: The completed route owns the reported mapping state.
    unsafe { bindings::rust_helper_dma_debug_unmap_phys(dev, addr, size, dir, attrs) };
}

#[no_mangle]
unsafe extern "C" fn dma_map_page_attrs(
    dev: *mut Device,
    page: *mut Page,
    offset: usize,
    size: usize,
    dir: Direction,
    attrs: usize,
) -> DmaAddr {
    record(Stage::MapPage);
    if inject_failure(Stage::MapPage) {
        return DMA_MAPPING_ERROR;
    }
    if attrs & DMA_ATTR_MMIO != 0 {
        return DMA_MAPPING_ERROR;
    }
    // SAFETY: The caller supplies one live page.
    if unsafe { bindings::rust_helper_dma_warn_zone_device_page(page) } {
        return DMA_MAPPING_ERROR;
    }
    // SAFETY: The page and offset describe one physical range.
    let phys = unsafe { bindings::rust_helper_dma_page_phys(page, offset) };
    // SAFETY: The physical range and device describe one mapping.
    unsafe { dma_map_phys(dev, phys, size, dir, attrs) }
}

#[no_mangle]
unsafe extern "C" fn dma_unmap_page_attrs(
    dev: *mut Device,
    addr: DmaAddr,
    size: usize,
    dir: Direction,
    attrs: usize,
) {
    record(Stage::UnmapPage);
    if inject_failure(Stage::UnmapPage) || attrs & DMA_ATTR_MMIO != 0 {
        return;
    }
    // SAFETY: The address and device describe one existing DMA mapping.
    unsafe { dma_unmap_phys(dev, addr, size, dir, attrs) }
}

unsafe fn __dma_map_sg_attrs(
    dev: *mut Device,
    sg: *mut ScatterList,
    nents: c_int,
    dir: Direction,
    attrs: usize,
) -> c_int {
    record(Stage::MapSg);
    if inject_failure(Stage::MapSg) {
        return errno(bindings::EIO);
    }
    // SAFETY: Entry traffic supplies one live device and a valid direction.
    unsafe { validate_direction(dir) };
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device.
    if !require_coherent_allowed(unsafe { is_coherent(dev) }, attrs) {
        return errno(bindings::EOPNOTSUPP);
    }
    // SAFETY: The caller supplies one live device.
    if unsafe { bindings::rust_helper_dma_warn_missing_mask(dev) } {
        return 0;
    }

    // SAFETY: The device and scatter list describe one mapping.
    let direct = unsafe { map_direct(dev, ops) };
    // SAFETY: The caller supplies one live device and operations table.
    let arch_direct =
        !direct && unsafe { bindings::rust_helper_dma_arch_map_sg_direct(dev, sg, nents) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && !arch_direct && unsafe { use_iommu(dev) };
    let has_operation = !ops.is_null() && unsafe { bindings::rust_helper_dma_ops_has_map_sg(ops) };
    let route = select_sg_route(direct, arch_direct, iommu, has_operation);
    let ents = match route {
        Route::Direct => {
            // SAFETY: The direct route owns the complete scatter list.
            unsafe { bindings::rust_helper_dma_direct_map_sg(dev, sg, nents, dir, attrs) }
        }
        Route::Iommu => {
            // SAFETY: The IOMMU route owns the complete scatter list.
            unsafe { bindings::rust_helper_dma_iommu_map_sg(dev, sg, nents, dir, attrs) }
        }
        Route::Ops => {
            // SAFETY: Route selection requires a non-NULL operations table.
            unsafe { bindings::rust_helper_dma_ops_map_sg(ops, dev, sg, nents, dir, attrs) }
        }
        Route::Rejected | Route::Unsupported => errno(bindings::EIO),
    };

    if ents > 0 {
        // SAFETY: The successful route initialized every reported entry.
        unsafe { bindings::rust_helper_dma_kmsan_map_sg(sg, nents, dir) };
        // SAFETY: The completed mapping reports its final entry count.
        unsafe {
            bindings::rust_helper_dma_trace_map_sg(dev, sg, nents, ents, dir, attrs);
        }
        // SAFETY: The completed mapping reports its final entry count.
        unsafe {
            bindings::rust_helper_dma_debug_map_sg(dev, sg, nents, ents, dir, attrs);
        }
    } else if unsafe { bindings::rust_helper_dma_warn_bad_sg_error(ents) } {
        // SAFETY: The rejected callback result is reported with its original
        // diagnosis.
        unsafe {
            bindings::rust_helper_dma_trace_map_sg_error(dev, sg, nents, ents, dir, attrs);
        }
        return errno(bindings::EIO);
    }

    ents
}

#[no_mangle]
unsafe extern "C" fn dma_map_sg_attrs(
    dev: *mut Device,
    sg: *mut ScatterList,
    nents: c_int,
    dir: Direction,
    attrs: usize,
) -> u32 {
    // SAFETY: The device and scatter list describe one requested mapping.
    let ret = unsafe { __dma_map_sg_attrs(dev, sg, nents, dir, attrs) };
    if ret < 0 { 0 } else { ret as u32 }
}

#[no_mangle]
unsafe extern "C" fn dma_map_sgtable(
    dev: *mut Device,
    sgt: *mut SgTable,
    dir: Direction,
    attrs: usize,
) -> c_int {
    record(Stage::MapSgtable);
    if inject_failure(Stage::MapSgtable) {
        return errno(bindings::EIO);
    }
    // SAFETY: The caller supplies one initialized scatter-gather table.
    let ret =
        unsafe { __dma_map_sg_attrs(dev, (*sgt).sgl, (*sgt).orig_nents as c_int, dir, attrs) };
    if ret < 0 {
        return ret;
    }
    // SAFETY: The successful route owns publication of the mapped count.
    unsafe { (*sgt).nents = ret as u32 };
    0
}

#[no_mangle]
unsafe extern "C" fn dma_unmap_sg_attrs(
    dev: *mut Device,
    sg: *mut ScatterList,
    nents: c_int,
    dir: Direction,
    attrs: usize,
) {
    record(Stage::UnmapSg);
    if inject_failure(Stage::UnmapSg) {
        return;
    }
    // SAFETY: Entry traffic supplies one live device and a valid direction.
    unsafe { validate_direction(dir) };
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The completed mapping state is reported before unmap.
    unsafe { bindings::rust_helper_dma_trace_unmap_sg(dev, sg, nents, dir, attrs) };
    // SAFETY: The completed mapping state is reported before unmap.
    unsafe { bindings::rust_helper_dma_debug_unmap_sg(dev, sg, nents, dir, attrs) };
    // SAFETY: The caller supplies one live device and operations table.
    let direct = unsafe { map_direct(dev, ops) };
    // SAFETY: The device and scatter list describe one mapping.
    let arch_direct =
        !direct && unsafe { bindings::rust_helper_dma_arch_unmap_sg_direct(dev, sg, nents) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && !arch_direct && unsafe { use_iommu(dev) };
    let has_operation =
        !ops.is_null() && unsafe { bindings::rust_helper_dma_ops_has_unmap_sg(ops) };
    match select_sg_route(direct, arch_direct, iommu, has_operation) {
        Route::Direct => {
            // SAFETY: The direct route owns the complete scatter list.
            unsafe { bindings::rust_helper_dma_direct_unmap_sg(dev, sg, nents, dir, attrs) };
        }
        Route::Iommu => {
            // SAFETY: The IOMMU route owns the complete scatter list.
            unsafe { bindings::rust_helper_dma_iommu_unmap_sg(dev, sg, nents, dir, attrs) };
        }
        Route::Ops => {
            // SAFETY: Route selection checked the callback and stable table.
            unsafe { bindings::rust_helper_dma_ops_unmap_sg(ops, dev, sg, nents, dir, attrs) };
        }
        Route::Rejected | Route::Unsupported => {}
    }
}

#[no_mangle]
unsafe extern "C" fn dma_map_resource(
    dev: *mut Device,
    phys: PhysAddr,
    size: usize,
    dir: Direction,
    attrs: usize,
) -> DmaAddr {
    record(Stage::MapResource);
    if inject_failure(Stage::MapResource) {
        return DMA_MAPPING_ERROR;
    }
    // SAFETY: Resource mappings add the MMIO admission attribute.
    unsafe { dma_map_phys(dev, phys, size, dir, attrs | DMA_ATTR_MMIO) }
}

#[no_mangle]
unsafe extern "C" fn dma_unmap_resource(
    dev: *mut Device,
    addr: DmaAddr,
    size: usize,
    dir: Direction,
    attrs: usize,
) {
    record(Stage::UnmapResource);
    if inject_failure(Stage::UnmapResource) {
        return;
    }
    // SAFETY: Resource mappings add the MMIO admission attribute.
    unsafe { dma_unmap_phys(dev, addr, size, dir, attrs | DMA_ATTR_MMIO) }
}

unsafe fn sync_single_for_cpu(dev: *mut Device, addr: DmaAddr, size: usize, dir: Direction) {
    // SAFETY: Entry traffic supplies one live device and a valid direction.
    unsafe { validate_direction(dir) };
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    let direct = unsafe { map_direct(dev, ops) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && unsafe { use_iommu(dev) };
    if direct {
        // SAFETY: The direct route owns this single-range synchronization.
        unsafe {
            bindings::rust_helper_dma_direct_sync_single_for_cpu(dev, addr, size, dir);
        }
    } else if iommu {
        // SAFETY: The IOMMU route owns this single-range synchronization.
        unsafe {
            bindings::rust_helper_dma_iommu_sync_single_for_cpu(dev, addr, size, dir);
        }
    } else if !ops.is_null()
        && unsafe { bindings::rust_helper_dma_ops_has_sync_single_for_cpu(ops) }
    {
        // SAFETY: The selected stable callback owns this synchronization.
        unsafe {
            bindings::rust_helper_dma_ops_sync_single_for_cpu(ops, dev, addr, size, dir);
        }
    }
    // SAFETY: The completed synchronization is reported after the callback.
    unsafe { bindings::rust_helper_dma_trace_sync_single_for_cpu(dev, addr, size, dir) };
    // SAFETY: The completed synchronization is reported after the callback.
    unsafe { bindings::rust_helper_dma_debug_sync_single_for_cpu(dev, addr, size, dir) };
}

#[no_mangle]
unsafe extern "C" fn __dma_sync_single_for_cpu(
    dev: *mut Device,
    addr: DmaAddr,
    size: usize,
    dir: Direction,
) {
    record(Stage::SyncSingleForCpu);
    if inject_failure(Stage::SyncSingleForCpu) {
        return;
    }
    // SAFETY: The device and DMA range describe one synchronization.
    unsafe { sync_single_for_cpu(dev, addr, size, dir) }
}

#[no_mangle]
unsafe extern "C" fn __dma_sync_single_for_device(
    dev: *mut Device,
    addr: DmaAddr,
    size: usize,
    dir: Direction,
) {
    record(Stage::SyncSingleForDevice);
    if inject_failure(Stage::SyncSingleForDevice) {
        return;
    }
    // SAFETY: Entry traffic supplies one live device and a valid direction.
    unsafe { validate_direction(dir) };
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    let direct = unsafe { map_direct(dev, ops) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && unsafe { use_iommu(dev) };
    if direct {
        // SAFETY: The direct route owns this single-range synchronization.
        unsafe {
            bindings::rust_helper_dma_direct_sync_single_for_device(dev, addr, size, dir);
        }
    } else if iommu {
        // SAFETY: The IOMMU route owns this single-range synchronization.
        unsafe {
            bindings::rust_helper_dma_iommu_sync_single_for_device(dev, addr, size, dir);
        }
    } else if !ops.is_null()
        && unsafe { bindings::rust_helper_dma_ops_has_sync_single_for_device(ops) }
    {
        // SAFETY: The selected stable callback owns this synchronization.
        unsafe {
            bindings::rust_helper_dma_ops_sync_single_for_device(ops, dev, addr, size, dir);
        }
    }
    // SAFETY: The completed synchronization is reported after the callback.
    unsafe { bindings::rust_helper_dma_trace_sync_single_for_device(dev, addr, size, dir) };
    // SAFETY: The completed synchronization is reported after the callback.
    unsafe { bindings::rust_helper_dma_debug_sync_single_for_device(dev, addr, size, dir) };
}

#[no_mangle]
unsafe extern "C" fn __dma_sync_sg_for_cpu(
    dev: *mut Device,
    sg: *mut ScatterList,
    nents: c_int,
    dir: Direction,
) {
    record(Stage::SyncSgForCpu);
    if inject_failure(Stage::SyncSgForCpu) {
        return;
    }
    // SAFETY: Entry traffic supplies one live device and a valid direction.
    unsafe { validate_direction(dir) };
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    let direct = unsafe { map_direct(dev, ops) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && unsafe { use_iommu(dev) };
    if direct {
        // SAFETY: The direct route owns this scatter-list synchronization.
        unsafe {
            bindings::rust_helper_dma_direct_sync_sg_for_cpu(dev, sg, nents, dir);
        }
    } else if iommu {
        // SAFETY: The IOMMU route owns this scatter-list synchronization.
        unsafe {
            bindings::rust_helper_dma_iommu_sync_sg_for_cpu(dev, sg, nents, dir);
        }
    } else if !ops.is_null() && unsafe { bindings::rust_helper_dma_ops_has_sync_sg_for_cpu(ops) } {
        // SAFETY: The selected stable callback owns this synchronization.
        unsafe {
            bindings::rust_helper_dma_ops_sync_sg_for_cpu(ops, dev, sg, nents, dir);
        }
    }
    // SAFETY: The completed synchronization is reported after the callback.
    unsafe { bindings::rust_helper_dma_trace_sync_sg_for_cpu(dev, sg, nents, dir) };
    // SAFETY: The completed synchronization is reported after the callback.
    unsafe { bindings::rust_helper_dma_debug_sync_sg_for_cpu(dev, sg, nents, dir) };
}

#[no_mangle]
unsafe extern "C" fn __dma_sync_sg_for_device(
    dev: *mut Device,
    sg: *mut ScatterList,
    nents: c_int,
    dir: Direction,
) {
    record(Stage::SyncSgForDevice);
    if inject_failure(Stage::SyncSgForDevice) {
        return;
    }
    // SAFETY: Entry traffic supplies one live device and a valid direction.
    unsafe { validate_direction(dir) };
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    let direct = unsafe { map_direct(dev, ops) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && unsafe { use_iommu(dev) };
    if direct {
        // SAFETY: The direct route owns this scatter-list synchronization.
        unsafe {
            bindings::rust_helper_dma_direct_sync_sg_for_device(dev, sg, nents, dir);
        }
    } else if iommu {
        // SAFETY: The IOMMU route owns this scatter-list synchronization.
        unsafe {
            bindings::rust_helper_dma_iommu_sync_sg_for_device(dev, sg, nents, dir);
        }
    } else if !ops.is_null() && unsafe { bindings::rust_helper_dma_ops_has_sync_sg_for_device(ops) }
    {
        // SAFETY: The selected stable callback owns this synchronization.
        unsafe {
            bindings::rust_helper_dma_ops_sync_sg_for_device(ops, dev, sg, nents, dir);
        }
    }
    // SAFETY: The completed synchronization is reported after the callback.
    unsafe { bindings::rust_helper_dma_trace_sync_sg_for_device(dev, sg, nents, dir) };
    // SAFETY: The completed synchronization is reported after the callback.
    unsafe { bindings::rust_helper_dma_debug_sync_sg_for_device(dev, sg, nents, dir) };
}

#[no_mangle]
unsafe extern "C" fn __dma_need_sync(dev: *mut Device, addr: DmaAddr) -> bool {
    record(Stage::NeedSync);
    if inject_failure(Stage::NeedSync) {
        return false;
    }
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    if unsafe { map_direct(dev, ops) } {
        // SAFETY: The direct route has the selected address-level policy.
        unsafe { bindings::rust_helper_dma_direct_need_sync(dev, addr) }
    } else {
        true
    }
}

#[no_mangle]
unsafe extern "C" fn dma_need_unmap(dev: *mut Device) -> bool {
    record(Stage::NeedUnmap);
    if inject_failure(Stage::NeedUnmap) {
        return true;
    }
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    if !unsafe { map_direct(dev, ops) } {
        return true;
    }
    // SAFETY: The caller supplies one live device.
    if !unsafe { bindings::rust_helper_dma_dev_skip_sync(dev) } {
        return true;
    }
    cfg!(CONFIG_DMA_API_DEBUG)
}

#[no_mangle]
unsafe extern "C" fn dma_setup_need_sync(dev: *mut Device) {
    record(Stage::SetupNeedSync);
    if inject_failure(Stage::SetupNeedSync) {
        return;
    }
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    let direct = unsafe { map_direct(dev, ops) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && unsafe { use_iommu(dev) };
    if direct || iommu {
        // SAFETY: The caller supplies one live device.
        let coherent = unsafe { is_coherent(dev) };
        // SAFETY: The device owns one synchronization-policy field.
        unsafe { bindings::rust_helper_dma_assign_skip_sync(dev, coherent) };
        return;
    }

    let has_sync = if ops.is_null() {
        false
    } else {
        // SAFETY: A non-NULL operations table contains stable callback pointers.
        unsafe {
            bindings::rust_helper_dma_ops_has_sync_single_for_cpu(ops)
                || bindings::rust_helper_dma_ops_has_sync_single_for_device(ops)
                || bindings::rust_helper_dma_ops_has_sync_sg_for_cpu(ops)
                || bindings::rust_helper_dma_ops_has_sync_sg_for_device(ops)
        }
    };
    if has_sync {
        // SAFETY: The device owns one synchronization-policy field.
        unsafe { bindings::rust_helper_dma_clear_skip_sync(dev) };
    } else {
        // SAFETY: The device owns one synchronization-policy field.
        unsafe { bindings::rust_helper_dma_set_skip_sync(dev) };
    }
}

#[no_mangle]
unsafe extern "C" fn dma_get_sgtable_attrs(
    dev: *mut Device,
    sgt: *mut SgTable,
    cpu_addr: *mut c_void,
    dma_addr: DmaAddr,
    size: usize,
    attrs: usize,
) -> c_int {
    record(Stage::GetSgtable);
    if inject_failure(Stage::GetSgtable) {
        return errno(bindings::ENXIO);
    }
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    let direct = unsafe { alloc_direct(dev, ops) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && unsafe { use_iommu(dev) };
    let has_operation =
        !ops.is_null() && unsafe { bindings::rust_helper_dma_ops_has_get_sgtable(ops) };
    match select_query_route(direct, iommu, has_operation) {
        Route::Direct => {
            // SAFETY: The allocated coherent range belongs to the direct path.
            unsafe {
                bindings::rust_helper_dma_direct_get_sgtable(
                    dev, sgt, cpu_addr, dma_addr, size, attrs,
                )
            }
        }
        Route::Iommu => {
            // SAFETY: The allocated coherent range belongs to the IOMMU path.
            unsafe {
                bindings::rust_helper_dma_iommu_get_sgtable(
                    dev, sgt, cpu_addr, dma_addr, size, attrs,
                )
            }
        }
        Route::Ops => {
            // SAFETY: Route selection checked the callback and stable table.
            unsafe {
                bindings::rust_helper_dma_ops_get_sgtable(
                    ops, dev, sgt, cpu_addr, dma_addr, size, attrs,
                )
            }
        }
        Route::Rejected | Route::Unsupported => errno(bindings::ENXIO),
    }
}

#[no_mangle]
unsafe extern "C" fn dma_can_mmap(dev: *mut Device) -> bool {
    record(Stage::CanMmap);
    if inject_failure(Stage::CanMmap) {
        return false;
    }
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    let direct = unsafe { alloc_direct(dev, ops) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && unsafe { use_iommu(dev) };
    let has_operation = !ops.is_null() && unsafe { bindings::rust_helper_dma_ops_has_mmap(ops) };
    match select_query_route(direct, iommu, has_operation) {
        // SAFETY: The direct coherent allocation has a direct mmap policy.
        Route::Direct => unsafe { bindings::rust_helper_dma_direct_can_mmap(dev) },
        Route::Iommu | Route::Ops => true,
        Route::Rejected | Route::Unsupported => false,
    }
}

#[no_mangle]
unsafe extern "C" fn dma_mmap_attrs(
    dev: *mut Device,
    vma: *mut VmArea,
    cpu_addr: *mut c_void,
    dma_addr: DmaAddr,
    size: usize,
    attrs: usize,
) -> c_int {
    record(Stage::Mmap);
    if inject_failure(Stage::Mmap) {
        return errno(bindings::ENXIO);
    }
    // SAFETY: The caller supplies one live device.
    let ops = unsafe { dma_ops(dev) };
    // SAFETY: The caller supplies one live device and operations table.
    let direct = unsafe { alloc_direct(dev, ops) };
    // SAFETY: The caller supplies one live device.
    let iommu = !direct && unsafe { use_iommu(dev) };
    let has_operation = !ops.is_null() && unsafe { bindings::rust_helper_dma_ops_has_mmap(ops) };
    match select_query_route(direct, iommu, has_operation) {
        Route::Direct => {
            // SAFETY: The allocated coherent range belongs to the direct path.
            unsafe {
                bindings::rust_helper_dma_direct_mmap(dev, vma, cpu_addr, dma_addr, size, attrs)
            }
        }
        Route::Iommu => {
            // SAFETY: The allocated coherent range belongs to the IOMMU path.
            unsafe {
                bindings::rust_helper_dma_iommu_mmap(dev, vma, cpu_addr, dma_addr, size, attrs)
            }
        }
        Route::Ops => {
            // SAFETY: Route selection checked the callback and stable table.
            unsafe {
                bindings::rust_helper_dma_ops_mmap(ops, dev, vma, cpu_addr, dma_addr, size, attrs)
            }
        }
        Route::Rejected | Route::Unsupported => errno(bindings::ENXIO),
    }
}

#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_dma_mapping_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_dma_mapping_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_dma_mapping_test_fail_next(stage: u32) {
    FAIL_STAGE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_dma_mapping_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_dma_mapping_test_route(
    direct: bool,
    iommu: bool,
    arch_direct: bool,
    has_operation: bool,
) -> u32 {
    record(Stage::Concurrent);
    select_sg_route(direct, arch_direct, iommu, has_operation) as u32
}

#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_dma_mapping_test_require_coherent_allowed(coherent: bool, attrs: usize) -> bool {
    require_coherent_allowed(coherent, attrs)
}

#[cfg(CONFIG_DMA_MAPPING_SYNC_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_dma_mapping_test_observe_concurrent() {
    record(Stage::Concurrent);
}
