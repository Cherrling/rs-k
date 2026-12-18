.. SPDX-License-Identifier: GPL-2.0

Wave 7 native IRQ domain state
==============================

Scope
-----

This package closes IRQ domain instantiation, simple and legacy creation,
removal, bus-token updates, fwspec lookup, and default-domain selection.
``CONFIG_RUST_IRQ_DOMAIN_STATE`` depends on ``RUST``, ``IRQ_DOMAIN``,
``IRQ_DOMAIN_HIERARCHY``, and ``SPARSE_IRQ``.
It selects direct Rust definitions for the eight production entries.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these eight production entries:

* ``irq_domain_instantiate()``
* ``irq_domain_remove()``
* ``irq_domain_update_bus_token()``
* ``irq_domain_create_simple()``
* ``irq_domain_create_legacy()``
* ``irq_find_matching_fwspec()``
* ``irq_set_default_domain()``
* ``irq_get_default_domain()``

All eight entries preserve their original GPL export class.

Rust ownership
--------------

``rust/kernel/irq_domain_state.rs`` holds the direct implementations with
their original signatures.
Rust owns input validation, allocation rollback, name-resolution order,
firmware-node reference acquisition, field and flag publication, domain-root
locking setup, hierarchy linking, and generic-chip allocation.
It also owns initializer ordering, unpublished-domain cleanup, global
publication order, descriptor-allocation selection, terminal range
association, removal order, bus-token update order, lookup priority,
default-domain policy, and final release selection.
The removal path clears a default domain through the retained storage and
diagnostic operations while the list mutex is held.
No C public entry uses a tail call into Rust.

C retains domain, ops, info, firmware-node, fwspec, generic-chip, and irq
descriptor layouts.
C also retains allocation and free, the global mutex, list storage, radix-tree
storage, callback invocation, name and fwnode reference primitives,
descriptor allocation, association, hierarchy checking, generic-chip
operations, debug output, diagnostics, and complete fallback bodies.

Retained C boundary
-------------------

The C boundary contains 72 helpers in
``include/linux/irq-domain-state-rust.h``.
The helper prefix is ``rust_helper_irq_domain_state_``.
Every helper is enabled only with ``CONFIG_RUST_IRQ_DOMAIN_STATE``.
Each helper provides one layout read or write, retained primitive, lock
transition, callback, allocation operation, diagnostic operation, or list
transition.

Four additional C controls start with
``irq_domain_state_test_active_``.
They are enabled only with ``CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST``.
They remain outside the 72-helper production prefix.
Rust adds seven test observation functions under
``rust_irq_domain_state_test_``.

.. list-table::
   :header-rows: 1

   * - Boundary
     - Owner
     - Reason
     - Test
   * - IRQ-domain, ops, info, firmware-node, and fwspec layouts
     - C embedded domain fields, firmware-node relations, callback tables,
       mapping storage, and input metadata
     - Retained layouts preserve the crate boundary. Rust reads the reviewed
       metadata and owns validation, publication, hierarchy, removal, lookup,
       and default-domain transitions.
     - lifecycle, simple and legacy creation, lookup and default selection,
       failure matrix, rollback, four workers, KASAN Native, KCSAN, and
       PREEMPT_RT lockdep.
   * - Domain allocation, name resolution, reference ownership, and release
     - C node-aware allocation, domain-name selection and formatting,
       firmware-node get and put, initialized marking, name allocation flags,
       and raw frees
     - Retained allocation and reference operations establish storage
       ownership. Rust owns the selection order, every failure branch,
       publication state, rollback, and terminal release.
     - lifecycle failure and retry, simple and legacy creation, bus-token
       update, removal, four workers, and disassembly.
   * - Global mutex, list, debug output, and radix-tree diagnostics
     - C global mutex, list insertion and deletion, debugfs operations,
       radix-tree emptiness warning, diagnostics, and domain-root mutex setup
     - Retained primitives preserve list and debugfs serialization. Rust owns
       every lock order, publish and remove order, diagnostic position, and
       default clearing under the mutex.
     - lifecycle, lookup and default selection, update, entry and progress
       failures, KASAN Native, KCSAN, and PREEMPT_RT lockdep.
   * - Generic chips, initializers, descriptor allocation, and association
     - C generic-chip allocation and removal, initializer and exit callback
       dispatch, IRQ descriptor allocation, hierarchy check, and range
       association
     - Retained operations change retained chip and descriptor state. Rust
       owns when each operation occurs, failure cleanup, terminal association
       policy, callback selection, and final status conversion.
     - initializer rollback, simple and legacy association, entry and
       progress failures, four workers, KASAN Native, KCSAN, and PREEMPT_RT
       lockdep.
   * - Lookup callbacks, fwnode comparison, and default-domain storage
     - C select and match dispatch, fwnode pointer comparison, domain fields,
       default-domain storage, and default-domain diagnostics
     - Retained callbacks and storage preserve callback and pointer ABI. Rust
       owns callback priority, list traversal, token policy, default stores,
       and the final result.
     - lookup and default selection, callback observation, failure matrix,
       rollback, four workers, and object audits.
   * - Direct symbols, configuration, helpers, and KUnit controls
     - Rust entry module, C declarations, unguarded export metadata, complete
       fallback bodies, four C test controls, seven Rust observers, and the
       KUnit object
     - Rust directly defines all eight entries. C retains complete fallback
       and C-only implementations, exactly 72 helpers, and four controls.
       All eight entries preserve GPL exports.
     - eight builds, object and helper audits, export checks, external-module
       probes, disassembly, focused tests, adjacent tests, and KUnit
       isolation.

Risk
----

An input-validation defect can accept incompatible direct and linear mapping
limits.
A name or reference defect can return an unresolvable domain, leak a firmware
node, or free a live name.
A publication defect can expose a domain before initializer, parent, or
generic-chip completion.
A rollback defect can leave generic chips, a fwnode reference, a name, or an
allocated domain behind on failure.
A removal defect can call the exit callback after unlinking, clear another
default domain, warn on a live map, or free the domain before observation.
An update defect can change a bus token while losing the old name or debug
directory relationship.
A lookup defect can choose the wrong callback priority, ignore the bus token,
or keep the global list mutex during a later operation.
A test-control defect can observe unrelated domains, retain an injected
failure, or expose production test symbols.

Exit condition
--------------

Remove a row when Rust can own the named layout or primitive without an opaque
projection or unguarded shared access.
This package exits only when Native and Production directly define all eight
entries.
C must retain exactly 72 helpers and four KUnit controls as the complete new
boundary.
All eight entries must preserve their GPL export class.
No public C tail-call adapter may remain for this boundary.
Fallback and C-only must retain complete implementations.
The focused, adjacent, diagnostic, symbol, disassembly, ABI, boot,
documentation, and formatting gates must pass.

Review conditions
-----------------

* Reopen the boundary when Rust can own lock, allocation, list, radix-tree,
  reference, or callback layout without a C projection or coupling.
* Reopen the boundary when the C helper count, helper prefix, callback scope,
  export metadata, or fallback ownership changes.

Ordering and invariants
-----------------------

1. Instantiation validates direct and linear size limits before it allocates
   a domain.
2. A validation failure returns ``-EINVAL`` without changing retained state.
3. Domain allocation failure returns ``-ENOMEM`` without changing retained
   state.
4. Name resolution runs before reference acquisition, and its failure frees
   only the private domain allocation.
5. Firmware-node acquisition and initialized marking establish one
   domain-owned reference before publication.
6. The revmap, ops, host data, bus token, hwirq maximum, revmap size,
   no-map flag, exit callback, device, and flags are set before publication.
7. The root mutex and self-root relation are initialized before hierarchy
   checking.
8. A child domain inherits the parent root after its local root
   initialization.
9. Generic-chip allocation precedes the initializer callback.
10. Initializer failure removes any domain-owned generic chips and releases
    the unpublished domain.
11. An injected progress failure applies the same cleanup and restores the
    retry path.
12. Publication takes the global mutex, adds the debug directory, adds the
    list entry, releases the mutex, and then logs the added domain.
13. Simple creation allocates descriptors only when the configuration
    requests it and the first virq is greater than zero.
14. Legacy creation always associates the requested range.
15. Association uses the retained hwirq width and the terminal count
    ``revmap_size - hwirq_base``.
16. Removal calls the exit callback before it unlinks the domain.
17. Removal takes the global mutex before debug removal, radix-tree
    checking, unlinking, and default-domain clearing.
18. Removal clears the default domain and logs that default change while the
    global mutex is held.
19. Removal releases the mutex before generic-chip teardown and the final
    removal diagnostic.
20. Final release marks the firmware node uninitialized, drops its reference,
    frees only an allocated name, and then frees the domain.
21. Bus-token update returns without mutation when the token is unchanged.
22. Bus-token update stores the new token under the mutex before name
    formatting, and formatting failure leaves the updated token and unlocks.
23. Successful bus-token update removes old debug output, replaces an
    allocated name or marks a static name as allocated, installs the new
    name, adds debug output, and unlocks.
24. Lookup holds the global mutex over the complete list traversal.
25. Lookup prefers ``select`` only for a specific bus token, then uses
    ``match``, then compares a non-NULL fwnode and the bus-token policy.
26. The first nonzero callback or direct match ends traversal, and the mutex
    is released before the result returns.
27. Default-domain selection logs before it stores the pointer.
28. Default-domain retrieval returns the retained pointer unless an injected
    failure selects the rollback result.
29. Test observation applies only to domains and firmware nodes with the
    KUnit-owned name prefix.
30. Injected failures clear themselves before returning and never leave a
    pending failure armed.

Testing
-------

``CONFIG_IRQ_DOMAIN_STATE_KUNIT_TEST`` depends on ``KUNIT``.
It registers the ``irq-domain-state`` suite.
The eight injected-failure subcases use ``noinline_for_stack`` so KASAN keeps
each helper frame within the 2048-byte limit.
The Native configuration contains seven cases:

1. Parent and child instantiation, initializer rollback, hierarchy-link
   verification, flags, removal, exit callback, and final retry.
2. Simple creation, legacy descriptor association, mapping lookup, mapping
   disposal, and removal.
3. Lookup priority, bus-token updates, default selection and clearing,
   select and match callback counting, and removal.
4. Four worker threads with four instantiation, simple creation, legacy
   creation, update, lookup, removal, and retry iterations each.
5. Entry-stage injection and successful retry for all eight native entries.
6. Progress-stage injection, rollback, restoration, and successful retry
   for all eight native entries.
7. Complete observation of all eight native entries in one lifecycle.

The focused matrix selects this suite on Native, KASAN Native, KCSAN, and
PREEMPT_RT with lockdep at SMP1 and SMP4.
The eight starts select 56 cases.
All 56 pass with no failure, skip, or diagnostic report.

Temporary KUnit configurations for Fallback and C-only run the four common
cases at SMP1 and SMP4.
The four starts select 16 cases.
All 16 pass.
The common cases verify lifecycle and rollback, simple and legacy
association, lookup and default policy, and four-worker concurrency through
the complete C paths.
The final Fallback and C-only images disable KUnit again.

The adjacent Native configuration selects sixteen built suites at SMP4.
The suites cover completion, waitqueues, software wait, bit wait, RCU wait,
per-CPU references, worker-pool lifecycle, work-item lifecycle, RCU callback
lifecycle, D1 RCU grace-period state, D2 SRCU grace-period state, D3 Tasks
RCU state, D4 per-CPU rwsem state, D5 stop-machine state, D6 rescuer state,
and E1 IRQ domain state.
The sixteen starts select 117 cases.
All 117 pass with no failure, skip, or diagnostic report.

Production, Fallback, C-only, and KASAN starts at SMP1 and SMP4 reach only
the expected missing-root-filesystem panic.
KUnit stays disabled in all eight final starts.
The eight starts contain only the normal panic trace and no unexpected
``BUG``, warning, Oops, KASAN report, KCSAN report, or lock dependency
complaint.

Static and ABI gate
-------------------

Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT with
lockdep, and Production pass ``LLVM=1 W=1`` builds.
KUnit builds are Native, KASAN Native, KCSAN, and PREEMPT_RT.
Production, Fallback, C-only, and KASAN keep KUnit disabled.
The final build class images are Native ``#184``, Fallback
``#94``, C-only ``#88``, KASAN ``#78``,
KASAN Native ``#90``, KCSAN ``#89``, PREEMPT_RT ``#89``, and Production
``#92``.

The object audit reports all eight production entries only in Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production Rust objects.
Their C objects retain exactly 72 helpers and zero production-entry
definitions.
The C objects reference the Rust entries and do not define them.
Fallback, KASAN, and C-only C objects retain all eight C production
definitions, zero package helpers, and no Rust production entry.
C-only has no Rust object and retains all eight C entries.

All eight images preserve the original GPL export class.
All eight entries appear in ``vmlinux.symvers`` as ``EXPORT_SYMBOL_GPL``,
and the unguarded C metadata retains the matching export directives.
Rust generates no automatic module export for an entry, helper, or KUnit
observer.

KUnit builds expose seven Rust test symbols under
``rust_irq_domain_state_test_`` plus four C test controls.
Production, Fallback, C-only, and KASAN expose none.
The ``lib/tests/irq_domain_state_kunit.o`` object is present only in Native,
KASAN Native, KCSAN, and PREEMPT_RT.

An external module references all eight production entries and compiles
against Native, Fallback, and Production.
Modpost resolves all eight GPL symbols on all three builds, and the final
module objects contain all eight undefined references.
The temporary probe sources and objects are removed after the evidence logs
are written.

Validation, formatting, and documentation gates pass for the changed files.
The strict checkpatch result is 0 errors, 0 warnings, and 0 checks.
``git diff --check`` passes.
The new Rust source passes ``rustfmt --check``.
The full Native Clippy and Rustdoc runs pass.
Focused Sphinx validates the new package and stage pages.
