.. SPDX-License-Identifier: GPL-2.0

Wave 8 native common-clock notifier state
=========================================

Scope
-----

This Stage A package moves common-clock rate-change notifier registration,
unregistration, device-managed lifetime, and internal dispatch from C into
native Rust. Rust owns the complete notifier state machine: one
``struct clk_notifier`` association per clock, its SRCU chain, global-list
membership, notifier-count accounting, failure rollback, device-resource
publication, dispatch stop ordering, and final release.

The provisional composite ``clock-provider-state`` candidate was rejected
after its production-entry audit. Registration, consumer acquisition, prepare
and enable recursion, runtime PM, OF lookup, and clock-tree reparenting share
the private common-clock core and do not form a closed ownership domain. Moving
only public wrappers would leave policy in C helpers; moving complete policy
would require relocating the common-clock core. A2 therefore uses
``clock-notifier-state``, which owns one complete lifecycle without changing
clock rate, parent, enable, runtime-PM, OF-provider, or hardware-callback
policy.

``CONFIG_RUST_CLOCK_NOTIFIER_STATE`` depends on ``RUST`` and ``COMMON_CLK``
and defaults to enabled. Disabling it restores complete C implementations.
C-only builds disable Rust and retain the same complete C implementations.

Direct definitions
------------------

Rust directly defines these four production entries:

* ``clk_notifier_register()`` owns argument validation, reentrant
  prepare-lock ownership, association lookup and reuse, notifier allocation,
  SRCU-head initialization, list publication, chain registration, failed
  publication rollback, success-only counter accounting, and unlock ordering.
* ``clk_notifier_unregister()`` owns argument validation, association lookup,
  SRCU chain removal, success-only counter accounting, empty-head cleanup, list
  removal, final association release, missing-object results, and unlock
  ordering.
* ``devm_clk_notifier_register()`` owns the device-resource record acquisition,
  direct call to the native registration entry, successful public record
  construction and device publication, failed-registration release, and final
  return value.
* ``__clk_notify()`` owns dispatch over the retained notifier list, per-core
  association matching, construction of one stack
  ``struct clk_notifier_data``, SRCU call ordering, last-result preservation,
  and immediate return for ``NOTIFY_STOP_MASK``.

The three public definitions preserve their original GPL-only exports. The
internal dispatch definition is unexported. C contains no public wrapper that
tail-calls Rust. The original C production bodies are excluded by the same
configuration switch, while retained export metadata remains outside it.

Clock registration, consumer acquisition, rate calculation, parent selection,
tree mutation, prepare/enable state, runtime PM, OF providers, hardware
callbacks, debugfs, and the device-resource release callback remain separate
retained C boundaries.

Ownership and ordering
----------------------

The existing reentrant common-clock prepare lock serializes notifier
registration, unregistration, device-resource release, and dispatch with every
top-level clock operation. Rust calls the same retained lock and unlock
helpers; it does not create a second lock or duplicate their owner and
reference-count state.

For one clock, Rust creates exactly one ``struct clk_notifier`` association
while one or more notifier blocks are registered. It allocates and zeroes the
association, records the clock pointer, initializes the SRCU head, links the
association into ``clk_notifier_list``, and registers the block before
publishing successful accounting or freeing the lock.

If chain registration fails for a newly created association, Rust cleans up
its SRCU head, removes the association from the global list, frees it, leaves
``notifier_count`` unchanged, and unlocks. An existing association remains
published when an additional duplicate block is rejected. The C fallback uses
the same rollback rule.

On unregistration, Rust finds the association under the prepare lock and calls
its SRCU chain removal first. A failed removal leaves membership, the
association, and accounting unchanged. After successful removal, Rust
decrements the clock's notifier count. If the head is now empty, it cleans up
the SRCU head, unlinks the association, frees it, and records final release
before unlocking.

Device-managed registration allocates a retained-size devres record pointing
at the retained C release callback, calls the direct Rust registration entry,
and populates and adds the record only after registration succeeds. Failed
registration frees the unpublished record. Device teardown invokes the C
release callback, which directly calls the Rust unregistration entry.

Dispatch holds the caller's existing prepare lock. Rust walks only matching
associations, constructs the public payload with the association's clock,
previous rate, and new rate, and calls its SRCU chain. If a callback returns a
value with ``NOTIFY_STOP_MASK``, dispatch returns immediately; otherwise it
continues through remaining associations and preserves the last result.

For state-change operations, PRE_RATE_CHANGE dispatch may reject a rate change;
the clock core then dispatches ABORT_RATE_CHANGE and returns ``-EBUSY``.
Successful rate changes dispatch POST_RATE_CHANGE after updating the cached
rate. These callers retain subtree traversal and prepare-lock order and call
the direct Rust ``__clk_notify()`` entry.

Shared layouts
--------------

Rust uses the generated bindings and the projection header
``include/linux/clock-notifier-state-rust.h``:

* ``struct clk_notifier`` for its clock pointer, SRCU head, and global-list
  node.
* ``struct clk_notifier_data`` for the dispatched clock and old/new rates.
* ``struct notifier_block`` and ``struct srcu_notifier_head`` for the retained
  notifier ABI and SRCU chain layout.
* ``struct clk`` and ``struct device`` as retained opaque owners. Rust receives
  these pointers without reconstructing or owning their C layouts.
* The private ``struct clk_core`` and ``struct clk_notifier_devres`` remain C
  layouts. Narrow helpers compare the core identity, read or update the
  notifier count, allocate the exact devres size, publish its two retained
  fields, and add or free it.

The public notifier and payload layouts cross C clock-core call sites, clock
drivers, external modules, and SRCU callbacks. Rust preserves their exact C
ABI and does not define duplicate representations.

Retained helpers
----------------

The package adds 22 unexported helpers with the
``rust_helper_clock_notifier_`` prefix in ``drivers/clk/clk.c``:

* ``rust_helper_clock_notifier_lock()`` and
  ``rust_helper_clock_notifier_unlock()`` retain the reentrant common-clock
  prepare lock.
* ``rust_helper_clock_notifier_list_first()``,
  ``rust_helper_clock_notifier_list_next()``,
  ``rust_helper_clock_notifier_list_add()``, and
  ``rust_helper_clock_notifier_list_del()`` retain the private global list's
  traversal and membership primitives.
* ``rust_helper_clock_notifier_alloc()`` and
  ``rust_helper_clock_notifier_free()`` retain zeroed allocation and final
  free.
* ``rust_helper_clock_notifier_init_head()``,
  ``rust_helper_clock_notifier_register_chain()``,
  ``rust_helper_clock_notifier_unregister_chain()``,
  ``rust_helper_clock_notifier_call_chain()``,
  ``rust_helper_clock_notifier_head_empty()``, and
  ``rust_helper_clock_notifier_cleanup_head()`` retain SRCU operations.
* ``rust_helper_clock_notifier_core_matches()``,
  ``rust_helper_clock_notifier_count()``,
  ``rust_helper_clock_notifier_count_inc()``, and
  ``rust_helper_clock_notifier_count_dec()`` retain private clock-core layout
  access and identity checks.
* ``rust_helper_clock_notifier_devres_alloc()``,
  ``rust_helper_clock_notifier_devres_set()``,
  ``rust_helper_clock_notifier_devres_add()``, and
  ``rust_helper_clock_notifier_devres_free()`` retain the device-resource
  layout, release callback, allocation, publication, and rollback primitives.

The declarations are in ``include/linux/clock-notifier-state-rust.h``. The C
implementations are included only with the native package and never appear in
Fallback or C-only objects.

Failure injection
-----------------

Rust exposes five one-shot KUnit control symbols:

* ``rust_clock_notifier_test_reset()`` resets stage observations, the consumed
  failure count, and the armed failure token.
* ``rust_clock_notifier_test_count()`` reads a bounds-checked stage count.
* ``rust_clock_notifier_test_failure_count()`` reads the number of consumed
  injections.
* ``rust_clock_notifier_test_fail_next()`` arms one of four native failure
  stages.
* ``rust_clock_notifier_test_notifier_count()`` reads the retained per-clock
  counter for lifecycle assertions.

Injected failure gates cover association allocation, registration-chain call,
unregistration-chain call, and device-resource allocation. Each injection is
consumed once, returns the documented error, leaves the observable list,
counter, and devres state at the last successful boundary, and permits an
immediate successful recovery operation.

KUnit isolation
---------------

The focused suite is ``clock-notifier-state``. The eight cases are:

1. Association reuse, duplicate rejection, missing unregistration, counter
   conservation, and final cleanup.
2. PRE, POST, and ABORT dispatch, payload values, callback ordering, and
   immediate stop-mask propagation.
3. Null clock, block, device-resource, and missing-object error results.
4. Final removal prevents later callbacks and a successful re-registration
   creates a fresh association.
5. Device-managed registration and release through the retained callback ABI.
6. Four-worker SMP4 concurrent registration, rate-change dispatch,
   unregistration, and final counter restoration.
7. Direct-entry stage coverage for all four production entries.
8. All four injected failures, rollback, and immediate recovery.

The first six behavior cases also run with the complete C implementation. The
direct-entry and failure cases exist only when the Rust package is enabled. The
five test controls exist only in KUnit-enabled configurations. The four-worker
case performs 64 rounds per worker and skips only when fewer than four CPUs are
online.

The exact all-failure selector is:

.. code-block:: text

   kunit.filter_glob=clock-notifier-state.clock_notifier_test_case_failure_rollback

The exact adjacent selector is:

.. code-block:: text

   kunit.filter_glob=clk*

It runs the existing ``clk-test``, clock-tree, range, orphan, mux, fixed-rate,
gate, fractional-divider, and divider suites enabled by the frozen
``CONFIG_CLK_KUNIT_TEST``, ``CONFIG_CLK_FIXED_RATE_KUNIT_TEST``,
``CONFIG_CLK_GATE_KUNIT_TEST``, ``CONFIG_CLK_FD_KUNIT_TEST``, and
``CONFIG_CLK_DIVIDER_KUNIT_TEST`` options without enabling this package.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all four
production entries. Fallback C objects define no package helper, Rust control,
or Rust test bridge. C-only has no package Rust migration object. Fallback,
non-direct KASAN, and C-only Rust objects define no package production entry,
helper, or test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable the
six common behavior cases while keeping the production definition absent.
Their focused objects and common behavior test cases provide independent C-path
validation. The C fallback keeps ``__clk_notify()`` as a static
``noinline`` entry so all four complete bodies remain independently observable
in the object and disassembly audits.

Export and external-module ABI
------------------------------

The three public production entries retain their exact GPL-only classes and
prototypes:

* ``clk_notifier_register()``.
* ``clk_notifier_unregister()``.
* ``devm_clk_notifier_register()``.

``__clk_notify()``, all 22 helpers, and five Rust controls remain unexported in
every build class. No formal ``vmlinux.symvers`` advertises a private symbol.
Existing clock-provider, consumer, OF-provider, rate, parent, prepare/enable,
and devres exports retain their exact signatures and GPL or ordinary classes.

External GPL modules resolve all three migrated public entries and
representative retained clock exports. Proprietary modules cannot relax the
original GPL-only restriction. Missing-chain, helper, control, and internal
entry probes reject both GPL and proprietary licenses.

Risk
----

A prepare-lock defect can deadlock or violate the common-clock reentrant lock
ownership. A publication defect can expose an association before its SRCU head
is initialized, leak a failed chain registration, decrement the counter without
removing a chain entry, or free an association while a caller still observes
it.

A dispatch defect can pass a stale or wrong-clock payload, invoke the wrong
SRCU head, preserve a value when it must stop, or return after a non-stopping
notifier instead of preserving the final result. A devres defect can publish a
record before registration, release a live record, or leave a callback after
device teardown.

A layout defect can corrupt the private clock-core counter or device-resource
record. A boundary defect can expose a helper or control, relax a GPL-only
export, retain a public C tail-call adapter, or make direct Rust and complete C
fallback behavior diverge.

Review conditions
-----------------

* Reopen this boundary only if the shared SRCU notifier layout or callback ABI,
  the common-clock prepare lock, the private notifier counter, the device
  resource release order, or the clock-core dispatch call order changes.
* Reopen a retained row only when Rust can own its named layout, primitive,
  lock, callback, or accessor without changing its C ABI, concurrency, or
  lifetime semantics.

Exit condition: Remove a retained row only when its named contract can move to
Rust without changing the C ABI, lock order, SRCU guarantees, or final-release
ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT with lockdep, and Production directly define all four production
entries; their C objects retain exactly 22 helpers; Fallback, non-direct KASAN,
and C-only retain all four complete implementations; and the eight formal and
four auxiliary builds, focused and failure matrices, adjacent regression,
startup, object, disassembly, strict-frame, external-module, lint,
documentation, and package gates pass.

Validation
----------

Eight formal ``LLVM=1 W=1`` builds (Native, Fallback, C-only, KASAN, KASAN
Native, KCSAN, PREEMPT_RT with lockdep, and Production) and four auxiliary
test builds pass without compiler diagnostics. Production also runs
``modules_prepare`` without diagnostics to generate ``scripts/module.lds``
before external-module probing.

The 14 focused runs select 100 cases, pass 93, and skip seven expected SMP1
concurrency cases. Native, KASAN Native, KCSAN, and PREEMPT_RT pass eight cases
at SMP4 and seven with one expected skip at SMP1. Auxiliary Fallback, C-only,
and KASAN-test configurations pass six cases at SMP4 and five with one expected
skip at SMP1. Eight failure-only runs across the four direct KUnit classes at
SMP1 and SMP4 each pass the complete four-injection rollback case.

The two adjacent ``clk*`` runs select 28 top-level suites and 130 leaf cases;
80 cases pass and 50 take known configuration skips (46 for the disabled OF
overlay dependency and four pre-existing core-fix markers), with zero failures
or unexpected skips.

All 16 formal startup checks reach only the expected missing-root panic and
produce no KUnit trace or unexpected diagnostic.

Strict 2048-byte frame checks and byte-identical restoration pass in KASAN,
KASAN Native, and KASAN-test, covering eight restored objects.

The object audit confirms 32 production-entry instances with 2321
instructions, 110 helper instances with 1016 instructions, 20 isolated control
instances with 181 instructions, and four KUnit test object instances totaling
20598 instructions. Native, KASAN Native, KCSAN, and PREEMPT_RT define no
selected C entries and 22 C helpers; Fallback, C-only, and KASAN define all
four entries in C and no package helpers.

The helper and adapter audit confirms 22 declared, defined, and referenced
helpers, no unreferenced or out-of-prefix helper, no public C tail-call adapter,
no helper in Fallback or C-only objects, and complete four-entry definitions in
both disabled C configurations. The C side adds 952 lines and deletes seven,
for a net increase of 945 lines across the helper header, clock C changes, and
focused KUnit source.

Every formal ``vmlinux.symvers`` preserves the three GPL-only exports without a
namespace and contains none of the internal entry, 22 helpers, or five
controls. Thirty external-module probes across Native, Fallback, and Production
allow GPL modules to resolve all three migrated entries and seven
representative retained exports (six GPL-only and one ordinary), reject
proprietary use of the GPL-only symbols, and reject both GPL and proprietary
modules for every private entry, helper, and control.

Clippy in Native and Production passes with byte-identical object restoration.
Scoped Rustfmt, Rustdoc, focused Sphinx, changed-hunk clang-format,
``git diff --check``, and seven negative package gates pass. Focused Sphinx
reports only the repository's existing ``kernel-docs`` reference warning.
Strict checkpatch with ``FILE_PATH_CHANGES`` ignored reports zero errors and
zero warnings, retaining seven informational ``OPEN_ENDED_LINE`` checks;
without that documented exception it adds only the covered new-file warning.
