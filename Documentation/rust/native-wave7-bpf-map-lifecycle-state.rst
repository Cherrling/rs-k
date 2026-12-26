.. SPDX-License-Identifier: GPL-2.0

Wave 7 native BPF map lifecycle state
=====================================

Scope
-----

This optional package moves BPF map reference arithmetic, conditional and fd
admission, IDR iteration, user-reference release, final-put deferral, RCU and
work callbacks, and final map cleanup into native Rust.

``CONFIG_RUST_BPF_MAP_LIFECYCLE_STATE`` depends on ``RUST`` and
``BPF_SYSCALL`` and is enabled by default. Disabling it restores complete C
implementations. C-only builds disable Rust and retain those implementations.

Rust directly defines these thirteen production entries:

* The four GPL-only exports ``bpf_map_put()``, ``bpf_map_inc()``,
  ``bpf_map_inc_with_uref()``, and ``bpf_map_inc_not_zero()``.
* The ordinary namespace-restricted export ``bpf_map_get()``, retaining the
  existing ``EXPORT_SYMBOL_NS(bpf_map_get, "BPF_INTERNAL")`` metadata while
  Rust directly defines its symbol.
* The eight unexported entries ``bpf_map_put_with_uref()``,
  ``bpf_map_release()``, ``bpf_map_free_deferred()``,
  ``bpf_map_free_rcu_gp()``, ``bpf_map_free()``,
  ``bpf_map_get_with_uref()``, ``__bpf_map_inc_not_zero()``, and
  ``bpf_map_get_curr_or_next()``.

The four lifecycle GPL-only exports and the namespace-restricted ordinary
entry keep their exact classes. The eight internal entries remain unexported.
The thirteen selected entries have no additional retained selected C export.

Ownership
---------

Rust owns map and user reference arithmetic, zero-to-one admission, fd
emptiness and file-operation validation, temporary fd-handle release, IDR
iteration and dead-entry retry, user-reference callback selection, final map
and user decrement order, ID retirement, sleepable-reference observation,
grace-period mode selection, work initialization and deferral, RCU,
tasks-trace-RCU and direct-work scheduling, security and accounting teardown
order, map-specific release callback order, final metadata release, and final
allocation cleanup order.

C retains the exact layouts of ``struct bpf_map``, ``struct bpf_map_ops``,
``struct file``, ``struct inode``, ``struct work_struct``,
``struct rcu_head``, ``struct fd``, and the fd wrapper. C also retains map and
callback allocation, serial ID allocation and removal, fd publication, the
``bpf_map_fops`` file-operations ABI, capability and syscall validation,
map-type selection, security, memcg, owner, BTF, exclusion-hash, LSM, and
map-specific resource storage.

C retains map-specific ``map_release``, ``map_release_uref``, and ``map_free``
callbacks. Rust owns when each callback is selected and the surrounding
ordering. Atomics, spinlocks, RCU, tasks-trace-RCU, workqueue, fd/file, IDR,
memory migration, allocator, diagnostics, export metadata, and complete
fallback implementations also remain in C.

Call composition
----------------

``bpf_map_inc()`` adds one map reference, and
``bpf_map_inc_with_uref()`` adds one map and one user reference.

``bpf_map_inc_not_zero()`` asserts the RCU read-side contract and enters
``__bpf_map_inc_not_zero()``. That entry performs atomic zero-to-one map
admission and optionally adds a user reference. A dead map returns
``-ENOENT`` without changing either count.

``bpf_map_get()`` and ``bpf_map_get_with_uref()`` acquire a stable fd handle,
reject an empty fd or a non-``bpf_map_fops`` file, extract map ownership, add
the requested map and user references, and release the temporary fd handle on
every path. Invalid handles return ``-EBADF`` and invalid map files return
``-EINVAL``.

``bpf_map_get_curr_or_next()`` holds ``map_idr_lock`` while iterating the map
IDR. A failed conditional acquisition advances the cursor and retries; a live
candidate returns one acquired map reference, and exhaustion returns null
after unlocking.

``bpf_map_put()`` consumes a non-final reference and returns immediately. The
final decrement removes and publishes retirement of the map ID, observes the
sleepable reference count, and selects tasks-trace-RCU when
``free_after_mult_rcu_gp`` is set, ordinary RCU when ``free_after_rcu_gp`` is
set, or direct work scheduling otherwise. Both RCU callbacks enter deferred
work release.

``bpf_map_put_with_uref()`` consumes the user reference first, invokes
``map_release_uref()`` when the final user reference is reached, and then
consumes the map reference through ``bpf_map_put()``.

``bpf_map_release()`` is the ``bpf_map_fops.release`` callback. It invokes
``map_release()`` before the user and map reference consumption and returns
zero. This order ensures that file-specific release sees the live map before
final unreference can schedule teardown.

``bpf_map_free_rcu_gp()`` completes an RCU or tasks-trace-RCU callback and
queues ``bpf_map_free_deferred()`` on ``system_dfl_wq``.
``bpf_map_free_deferred()`` releases security, memcg, and owner state before
entering ``bpf_map_free()``. ``bpf_map_free()`` releases the exclusion hash,
disables migration around ``map_free()``, releases the BTF record, and drops
the BTF reference. Map creation failure paths also enter this immediate final
cleanup entry.

Retained helpers
----------------

The package adds exactly 44 unexported helpers with the
``rust_helper_bpf_map_lifecycle_`` prefix in ``kernel/bpf/syscall.c``. The
shared header is ``include/linux/bpf-map-lifecycle-rust.h``.

The helpers expose fd/file handles, error pointers, IDR locking, iteration,
and retained ID removal, map and user atomics, sleepable-count observation,
work and RCU container projection, final-put flags, callback predicates and
invocation, RCU read-lock assertion, work and RCU scheduling, security,
memcg, owner, exclusion-hash, migration-disable, map-free, BTF-record, and
BTF-release primitives, plus test-only stage and failure controls.

No helper chooses reference increments or decrements, zero-to-one admission,
fd admission, iterator retry, final-put mode, callback order, work ordering,
or map cleanup order. All five direct build classes retain the 44 helpers in
``kernel/bpf/syscall.o``. Fallback, non-direct KASAN, and C-only retain none.
The helpers remain unexported.

Failure behavior
----------------

Rust exposes thirteen production-entry failure gates, one for each direct
entry. Each gate returns before consuming caller state or changing retained
map and reference state. Four additional rollback gates cover fd-handle
acquisition, a failed map increment after an accepted fd, a failed user
reference after an accepted fd, and failed IDR-lock acquisition.

The focused Rust-only cases exercise all thirteen entry gates, the separately
simulated final-free gate, and all four rollback gates. Recovery checks confirm
that fd handles and IDR locks are released, reference counts remain unchanged,
and subsequent fd and IDR operations succeed. Final work and RCU draining also
completes after failures.

KUnit isolation
---------------

``CONFIG_BPF_MAP_LIFECYCLE_STATE_KUNIT_TEST`` registers the
``bpf_map_lifecycle_state`` suite. Its exact focused selector is:

.. code-block:: text

   kunit.filter_glob=bpf_map_lifecycle_state

The eight cases are:

1. Map and user reference arithmetic and conditional acquisition.
2. fd validation, temporary-handle release, and map/user acquisition.
3. IDR lookup, dead-entry retry, and final removal.
4. Normal, ordinary-RCU, and tasks-trace-RCU final put.
5. File-release, user-reference, and final-free callback order.
6. Four workers performing conditional acquisition and reference cycling.
7. All thirteen entry gates and the final-free observation gate.
8. fd and IDR rollback recovery.

The six common behavior cases also run with the complete C implementation.
The Rust-only failure and rollback cases exist only when the Rust package is
enabled. The focused object is
``lib/tests/bpf_map_lifecycle_state_kunit.o``.

The KUnit-only C harness uses the real ``bpf_map_fops`` through
``anon_inode_getfd()``, observes retained reference counts, publishes and
removes isolated IDR entries, and waits for work, ordinary-RCU, and
tasks-trace-RCU callbacks through a completion rather than flushing the
system-wide workqueue. One retained C test bridge,
``bpf_map_lifecycle_state_test_publish_id()``, connects the harness to
``bpf_map_alloc_id()``; it remains unexported. Five Rust controls use the
``rust_bpf_map_lifecycle_test_`` prefix. They exist only in Rust direct builds
with the focused test option and remain unexported.

The four-worker case runs at SMP4. SMP1 skips exactly that case.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all
thirteen entries. Their C objects define no package helper or Rust control.
C-only has no Rust migration object. Fallback and non-direct KASAN Rust objects
define no package entry, helper, or Rust test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable the
six common behavior cases. They retain complete C bodies, disable the package
Rust definition, and use the same KUnit-only harness. The KUnit publish bridge
exists only in KUnit-enabled configurations and remains unexported.

Adjacent suites use these exact selectors:

.. code-block:: text

   kunit.filter_glob=rcu_callback_lifecycle
   kunit.filter_glob=fd_file_rcu_state
   kunit.filter_glob=refcount
   kunit.filter_glob=bpf_prog_ref_state

They cover RCU callback ordering and grace periods, fd/file RCU lifetime,
atomic reference transitions, and the neighboring BPF program reference state.

Export and external-module ABI
------------------------------

Four lifecycle entries remain GPL-only exports: ``bpf_map_put()``,
``bpf_map_inc()``, ``bpf_map_inc_with_uref()``, and
``bpf_map_inc_not_zero()``. ``bpf_map_get()`` remains an ordinary export with
its ``BPF_INTERNAL`` namespace metadata. Eight lifecycle entries remain
unexported. The retained map IDR and fd publication symbols remain
unexported.

All 44 helpers, five Rust controls, the KUnit-only C bridge, and the eight
internal entries remain unexported and do not appear in a formal
``vmlinux.symvers``. The selected entries have no additional retained C
export.

External-module probes cover Native, Fallback, and Production. GPL modules
resolve the four GPL-only lifecycle entries. Both GPL and proprietary modules
resolve ``bpf_map_get()`` only when they declare
``MODULE_IMPORT_NS("BPF_INTERNAL")``; both license classes are rejected when
the namespace is not imported. Both license classes are rejected for every
internal entry, helper, Rust control, and KUnit bridge.

Risk
----

A reference defect can race zero-to-one admission, drop the wrong count, return
a dead map, or leak an fd handle. A callback or ordering defect can invoke file
release or user release at the wrong time, remove an ID before final
unreference, choose the wrong grace-period mode, or release security, memcg,
owner, exclusion-hash, map-specific, BTF-record, BTF, or allocation state
before protected readers or callbacks finish.

A boundary or isolation defect can change an export class, omit the
``BPF_INTERNAL`` namespace restriction, expose a private symbol, retain a C
tail-call adapter, move owned policy into C, or leave Fallback incomplete.

Exit condition: Remove a boundary row only when Rust can own its layout
projection, primitive, or policy without changing ordering or lifetime
ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all thirteen entries; their C
objects retain exactly 44 helpers; the four GPL-only and one namespace-ordered
ordinary exports preserve their classes; the eight internal entries remain
unexported; Fallback, non-direct KASAN, and C-only retain all thirteen complete
implementations; and the build, focused, fallback, adjacent, failure, startup,
strict-frame, disassembly, external-module, lint, documentation, and package
gates pass.

Validation
----------

Eight formal and four auxiliary final ``LLVM=1 W=1`` builds pass without
compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep
pass eight cases at SMP4 and seven cases plus one expected skip at SMP1.
Auxiliary Fallback-test, C-only-test, and KASAN-test pass six cases at SMP4
and five cases plus one expected skip at SMP1. The 14 focused runs select 100
cases, pass 93, and skip the seven expected SMP1 concurrency cases.

The four adjacent suites pass 28 cases on Native-adjacent SMP4. All 16 formal
startup checks reach only the expected missing-root panic. KASAN, KASAN Native,
and KASAN-test pass strict 2048-byte stack-frame builds for eight objects, and
every rebuilt object matches its default-frame object byte for byte.

The object audit confirms 104 production-entry instances with 3122
instructions, 220 helper instances with 2124 instructions, 20 isolated Rust
control instances with 266 instructions, and four focused KUnit object
instances with 17554 instructions. Every formal ``vmlinux.symvers`` preserves
the four GPL-only lifecycle exports, the namespace-restricted ordinary
``bpf_map_get()`` export, the eight unexported internal entries, and no helper,
control, or KUnit bridge export.

Thirty-six external-module probes across Native, Fallback, and Production
confirm the GPL-only and namespace-restricted export contracts and reject both
license classes for the eight internal entries, 44 helpers, five controls, and
the KUnit bridge.

The helper and adapter audit confirms 44 declarations, 44 C definitions, and
44 Rust uses with no outside prefix, no exported helper, thirteen direct Rust
entries, zero public C tail-call adapters, thirteen C fallback bodies, and the
expected ``+278/-0`` C change. Scoped Rustfmt, Native and Production Clippy,
full Rustdoc, focused Sphinx, changed-hunk clang-format, strict checkpatch,
``git diff --check``, commit-email checkpatch, and seven negative package gates
pass.
