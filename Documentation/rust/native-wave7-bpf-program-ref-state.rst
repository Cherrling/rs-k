.. SPDX-License-Identifier: GPL-2.0

Wave 7 native BPF program reference state
==========================================

Scope
-----

This optional package moves BPF program reference arithmetic, fd and type
admission, stable ID lookup, final-reference accounting, deferred work and RCU
release, exported program free, and final allocation cleanup into native Rust.

``CONFIG_RUST_BPF_PROG_REF_STATE`` depends on ``RUST`` and ``BPF_SYSCALL`` and
is enabled by default. Disabling it restores complete C implementations.
C-only builds disable Rust and retain those implementations.

Rust directly defines these nineteen production entries:

* The seven GPL-only-exported entries ``bpf_prog_add()``, ``bpf_prog_sub()``,
  ``bpf_prog_inc()``, ``bpf_prog_inc_not_zero()``,
  ``bpf_prog_get_type_dev()``, ``bpf_prog_put()``, and ``bpf_prog_free()``.
* The unexported lookup, release, callback, and final-release entries
  ``bpf_prog_get()``, ``bpf_prog_get_ok()``,
  ``bpf_prog_get_curr_or_next()``, ``bpf_prog_by_id()``,
  ``bpf_prog_release()``, ``__bpf_prog_put()``,
  ``__bpf_prog_put_noref()``, ``__bpf_prog_put_rcu()``,
  ``__bpf_prog_put_rcu_tasks()``, ``bpf_prog_put_deferred()``,
  ``bpf_prog_free_deferred()``, and ``__bpf_prog_free()``.

The seven GPL-only exports keep their exact class. The twelve internal entries
remain unexported. The retained C ordinary export ``bpf_prog_get_type_path()``
and GPL-only exports ``bpf_prog_alloc()`` and ``bpf_prog_select_runtime()``
keep their original owners.

Ownership
---------

Rust owns reference addition, subtraction, conditional zero-to-one
acquisition, fd validation and type/offload admission, stable ID lookup and
iterator retry, final-reference accounting, hardirq and IRQ-disabled deferral,
unload diagnostic and ID-retirement order, metadata release order, RCU
grace-period mode selection, exported program-free scheduling, destination
program and token release, final auxiliary and JIT cleanup order, and final
allocation release.

C retains the exact layouts of ``struct bpf_prog``, ``struct bpf_prog_aux``,
``struct file``, ``struct inode``, ``struct work_struct``,
``struct rcu_head``, and the fd wrapper. C also retains program allocation and
reallocation, IDR allocation and removal, fd publication, the
``bpf_prog_fops`` file-operations ABI, runtime selection and architecture JIT
primitives.

C retains map, BTF, module, security, perf-event, struct-ops, device-binding,
program-stream, callchain, trampoline, and JIT teardown operations. Atomic,
spinlock, IRQ, fd/file, mutex-destruction, allocator, per-CPU allocation, RCU,
tasks-RCU, tasks-trace-RCU, workqueue, memory-barrier, diagnostic, export, and
complete fallback boundaries also remain in C.

Call composition
----------------

``bpf_prog_add()`` and ``bpf_prog_inc()`` add a caller-owned bulk or single
reference. ``bpf_prog_sub()`` subtracts only while another owned reference is
guaranteed live and warns if the arithmetic reaches zero.
``bpf_prog_inc_not_zero()`` acquires through an atomic zero-to-one check and
returns an error pointer instead of returning a dead program.

``bpf_prog_get_ok()`` accepts every live program when no attachment type is
requested. With a type it requires an exact match and rejects an offloaded
program unless the caller explicitly admits a driver attachment.

``bpf_prog_get()`` and ``bpf_prog_get_type_dev()`` acquire a stable fd handle,
reject an empty fd, reject a non-program file, apply type and offload
admission, acquire one program reference, and release the fd handle on every
outcome. Invalid handles map to ``-EBADF`` and invalid program files or
admission results map to ``-EINVAL``.

``bpf_prog_get_curr_or_next()`` holds ``prog_idr_lock`` while iterating the
program IDR. A failed conditional reference acquisition advances the cursor
and retries; a live hit returns the acquired reference, and exhaustion returns
null after unlocking. ``bpf_prog_by_id()`` rejects an ID of zero, looks up one
stable ID under the same lock, and acquires a conditional reference or returns
``-ENOENT`` before unlocking.

``bpf_prog_put()`` enters ``__bpf_prog_put()``. A non-final decrement returns
immediately. The final decrement initializes and queues the put work item when
the caller is in hardirq context or has IRQs disabled, and runs the same
deferred callback directly in process context.

``bpf_prog_put_deferred()`` reports the perf unload and audit observation,
removes the program ID, and enters ``__bpf_prog_put_noref()``. That entry
removes kallsyms state, releases BTF, module, jited and ordinary line-info,
kfunc table, context arguments, and attachment BTF ownership before selecting
the final grace-period mode. A linked trampoline selects tasks-RCU when it is
available, a sleepable program selects tasks-trace-RCU, and other programs
select ordinary RCU.

``__bpf_prog_put_rcu_tasks()`` completes trampoline-safe tasks-RCU handoff by
selecting tasks-trace-RCU for a sleepable program and ordinary RCU otherwise.
``__bpf_prog_put_rcu()`` releases function info, auxiliary function info, the
owning user, and security state in order, then enters the direct exported
``bpf_prog_free()`` entry.

``bpf_prog_free()`` consumes a destination-program reference when present,
releases token ownership, initializes the final free work item, and queues it.
``bpf_prog_free_deferred()`` releases the kfunc-BTF table and program stream,
the cgroup attachment type when valid, used maps and BTF, struct-ops
association, device binding, callchain buffers, and destination trampoline
ownership. It then releases every real subprogram's poke table and JIT state,
either frees the function array and enters the retained unlock/free primitive,
or frees the root JIT image.

``bpf_prog_release()`` consumes the file-owned reference and returns zero.
``__bpf_prog_free()`` destroys retained auxiliary mutexes, frees the poke
table and auxiliary allocation when present, then releases per-CPU statistics,
activity state, and the final program allocation.

Retained helpers
----------------

The package adds exactly 75 unexported helpers with the
``rust_helper_bpf_prog_`` prefix in ``kernel/bpf/syscall.c`` and
``kernel/bpf/core.c``. The shared header is
``include/linux/bpf-prog-ref-state-rust.h``.

The helpers expose fd/file handles, error pointers, IDR locking, lookup, and
iteration, reference atomics, program and auxiliary field projection, work
and RCU container projection, context and offload predicates, work and RCU
scheduling, unload and ID retirement, and the retained metadata, map, BTF,
module, security, stream, cgroup, struct-ops, device, callchain, trampoline,
JIT, auxiliary, per-CPU, and allocation release primitives.

No helper chooses zero-to-one admission, fd or attachment policy, iterator
retry, final decrement, hardirq deferral, RCU grace-period mode, callback
order, destination and token release order, final cleanup order, or fallback
selection.

All five direct build classes retain the 75 helpers in their C objects.
Fallback, non-direct KASAN, and C-only retain none. The helpers remain
unexported.

Failure behavior
----------------

Rust exposes nineteen production-entry failure gates, one for each direct
entry. Each gate returns before consuming caller state or changing retained
program and reference state. Four additional rollback gates cover fd-handle
release, a failed reference acquisition after an accepted fd, an IDR-lock
addition rollback, and a lookup-lock rollback.

The focused failure gates exercise all nineteen entries, the separately
simulated core-free gate, and all four rollback gates. Recovery checks verify
that fd handles and IDR locks are released, reference counts are unchanged,
and a subsequent fd or ID lookup succeeds at the original count. Final
put/free draining also completes after failure injection.

KUnit isolation
---------------

``CONFIG_BPF_PROG_REF_STATE_KUNIT_TEST`` registers the
``bpf_prog_ref_state`` suite. Its exact focused selector is:

.. code-block:: text

   kunit.filter_glob=bpf_prog_ref_state

The eight cases are:

1. Reference arithmetic and conditional acquisition.
2. fd, file, type, and offload admission.
3. IDR lookup, iteration, dead-entry retry, and final removal.
4. Normal and IRQ-disabled final put.
5. Program-free, child, sleepable, and trampoline release order.
6. Four workers performing conditional acquisition and reference cycling.
7. All nineteen entry gates and the core-free observation gate.
8. fd and IDR rollback recovery.

The six common behavior cases also run with the complete C implementation.
The Rust-only failure and rollback cases exist only when the Rust package is
enabled. The focused object is
``lib/tests/bpf_prog_ref_state_kunit.o``.

The KUnit-only C harness uses the real ``bpf_prog_fops`` through
``anon_inode_getfd()``, observes retained reference counts, publishes and
removes isolated IDR entries, and drains work, RCU, tasks-RCU, and tasks-trace
callbacks. One retained C test bridge,
``bpf_prog_ref_state_test_publish_id()``, connects the harness to
``bpf_prog_alloc_id()``; it remains unexported.

Five Rust controls use the ``rust_bpf_prog_ref_state_test_`` prefix. They
exist only in Rust direct builds with the focused test option and remain
unexported.

The four-worker case runs at SMP4. SMP1 skips exactly that case.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all
nineteen entries. Their C objects define no package helper, Rust control, or
Rust migration symbol. C-only has no Rust migration object. Fallback and
non-direct KASAN Rust objects define no package entry, helper, or Rust test
control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable the
six common behavior cases. They retain complete C bodies, disable the package
Rust definition, and use the same KUnit-only harness.

Adjacent suites use these exact selectors:

.. code-block:: text

   kunit.filter_glob=rcu_callback_lifecycle
   kunit.filter_glob=fd_file_rcu_state
   kunit.filter_glob=rcu-tasks-state
   kunit.filter_glob=refcount

They cover RCU callback ordering and grace periods, fd/file RCU lifetime,
tasks-RCU mode selection, and atomic reference state.

Export and external-module ABI
------------------------------

Seven lifecycle entries remain GPL-only exports, and twelve lifecycle entries
remain unexported. The retained ``bpf_prog_get_type_path()`` entry remains an
ordinary export. The retained ``bpf_prog_alloc()`` and
``bpf_prog_select_runtime()`` entries remain GPL-only exports.

All 75 helpers, five Rust controls, the KUnit-only C bridge, and the twelve
internal lifecycle entries remain unexported and do not appear in a formal
``vmlinux.symvers``.

External-module probes cover Native, Fallback, and Production. GPL modules
resolve the seven GPL-only lifecycle entries and all three retained exports.
Proprietary modules resolve only the retained ordinary entry and are rejected
for every GPL-only entry. Both license classes are rejected for every internal
entry, helper, control, and KUnit bridge.

Risk
----

A reference or admission defect can race zero-to-one acquisition, subtract a
live or final count, return a dead program, keep or drop the wrong amount,
accept a non-program fd, bypass type or offload policy, leak an fd handle, or
return an error as a live pointer.

A lookup defect can retain the IDR lock, fail to advance past a dead entry,
return after unlock without a reference, or remove an ID before final
unreference. A final-put defect can lose hardirq deferral, choose the wrong
grace-period mode, release BTF, module, line-info, or security data before its
protected readers finish, or bypass unload observation and ID retirement.

A free defect can release a destination program, token, trampoline, callchain,
map, BTF, stream, device binding, cgroup type, struct-ops association,
subprogram JIT state, or auxiliary storage in the wrong order. A boundary or
isolation defect can change an export class, expose a private symbol, retain a
C tail-call adapter, move owned policy into C, or leave Fallback incomplete.

Exit condition: Remove a boundary row only when Rust can own its layout
projection, primitive, or policy without changing ordering or lifetime
ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all nineteen entries, their C
objects retain exactly 75 helpers, the seven GPL-only exports and three
retained exports preserve their classes, Fallback, non-direct KASAN, and
C-only retain all nineteen complete C implementations, every internal symbol
remains unexported, and the build, focused, fallback, adjacent, failure,
startup, frame, disassembly, external-module, lint, documentation, and
package gates pass.

Validation
----------

Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics. Native,
KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass eight cases at SMP4 and
seven cases plus one expected skip at SMP1. Auxiliary Fallback-test,
C-only-test, and KASAN-test pass six cases at SMP4 and five cases plus one
expected skip at SMP1. The 14 focused runs select 100 cases, pass 93, and skip
the seven expected SMP1 concurrency cases.

Four adjacent suites pass 25 cases on Native SMP4. All 16 formal startup
checks reach only the expected missing-root panic. KASAN, KASAN Native, and
KASAN-test pass strict 2048-byte stack-frame builds for eleven objects, and
every rebuilt object matches its default-frame object byte for byte.

The object audit confirms 152 production-entry instances with 5960
instructions, 375 helper instances with 3567 instructions, 20 isolated Rust
control instances with 290 instructions, and four focused KUnit object
instances with 25701 instructions. Every formal ``vmlinux.symvers`` preserves
the seven GPL-only lifecycle exports, twelve unexported internal entries, one
retained ordinary export, two retained GPL-only exports, and no helper,
control, or KUnit bridge export.

Thirty-six external-module probes across Native, Fallback, and Production
confirm that GPL modules resolve the seven lifecycle and two retained
GPL-only entries, proprietary modules resolve only the retained ordinary
entry, and both license classes are rejected for the twelve internal entries,
75 helpers, five controls, and KUnit bridge.

Scoped Rustfmt, Native and Production Clippy, full Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, ``git diff --check``,
commit-email checkpatch, and seven negative package gates pass.
