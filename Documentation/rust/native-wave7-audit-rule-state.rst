.. SPDX-License-Identifier: GPL-2.0

Wave 7 native audit rule state
==============================

Scope
-----

This optional package moves the lifecycle of kernel audit filter rules from C
into native Rust. It covers rule construction and validation, duplicate
rejection, ordered publication, removal, LSM refresh, rule duplication, and
deferred RCU release.

``CONFIG_RUST_AUDIT_RULE_STATE`` depends on ``RUST``, ``AUDIT``, and
``AUDITSYSCALL`` and is enabled by default. Disabling it restores complete C
implementations. C-only builds disable Rust and retain the same complete C
implementations.

Rust directly defines these five production entries:

* ``audit_rule_change()`` for kernel audit rule add and delete operations.
* ``audit_del_rule()`` for mutation and executable-mark automatic removal.
* ``audit_dupe_rule()`` for watch, LSM-refresh, and update copies.
* ``audit_free_rule_rcu()`` for final RCU release.
* ``audit_update_lsm_rules()`` for LSM policy reload processing.

The five entries are internal kernel symbols today and remain unexported. C
callers and callbacks resolve the direct Rust definitions when the package is
enabled. No C public wrapper tail-calls Rust and no new export metadata is
added.

Ownership
---------

Rust owns rule-data validation, list and action admission, field and operator
legality, UID and GID conversion admission, string bounds, watch, tree, and
executable exclusivity, duplicate-key rejection, inode inequality
normalization, input construction order, equality and lookup policy, priority
and list ordering, publication order, removal ordering, rule duplication, LSM
replacement or retirement, rule and signal accounting, failure recovery, and
final release order.

C retains the exact layouts of ``struct audit_entry``, ``struct audit_krule``,
``struct audit_field``, ``struct audit_rule_data``, list and RCU nodes,
filter-list roots, inode-hash buckets, watch and tree state, and executable
marks. C also retains allocation and storage release, mutex and RCU
synchronization, UID and GID conversion primitives, string duplication and
unpacking, list-link operations, classification tables, security-audit
callbacks, watch, tree, and fsnotify operations, diagnostics, user-space rule
serialization, netlink presentation, and complete fallback implementations.

The C boundary owns these retained implementations and primitives:

* ``audit_list_rules_send()`` snapshots the rule lists under
  ``audit_filter_mutex``, serializes the user-facing ``audit_rule_data`` ABI,
  and launches the existing netlink reply sender. It is a standalone query and
  presentation entry and remains complete C in every configuration.
* ``audit_register_class()``, ``audit_match_class()``, the syscall and signal
  classification tables, architecture classification, and runtime
  ``audit_filter()`` remain query and classification owners.
* ``audit_unpack_string()`` remains a bounded input-allocation primitive used
  by Rust in its owned validation and construction order.
* Audit logging, LSM diagnostics, mutex and RCU primitives, list operations,
  watch and tree mutation, executable-mark ownership, UID and GID conversion,
  and final allocation release remain narrow primitives invoked from Rust.

No retained helper validates a rule, compares rules, selects a list or
priority, chooses replacement or retirement, selects an LSM field, or chooses
cleanup order.

Call composition
----------------

``audit_rule_change()`` copies or validates whether the payload contains the
complete ``struct audit_rule_data`` header, enters common list, action, and
field-count validation, allocates the entry, unpacks fields and masks, checks
UID and GID values, attaches strings, LSM state, watches, trees, and
executable marks, rejects duplicate rules, and publishes adds. Deletes find
the existing rule, remove list and RCU membership, wait for readers, release
watch, tree, and executable ownership, adjust counts, and schedule final RCU
release. Every failure releases the resources already acquired and unlocks
the filter mutex.

``audit_del_rule()`` implements the shared deletion state machine. It holds
``audit_filter_mutex``, selects the inode hash or ordinary rule list, removes
ordinary and RCU list membership, waits for a grace period, detaches watch,
tree, and executable state, updates rule and legacy signal counts, schedules
``audit_free_rule_rcu()``, and unlocks on every path.

``audit_dupe_rule()`` allocates and copies a rule, copies fields and typed
values, deeply duplicates strings, refreshes LSM state, copies the filter key,
duplicates executable marks, acquires watch references, and transfers or
references tree state. Each acquisition has an unwind path when a later
allocation or callback fails.

``audit_free_rule_rcu()`` releases the watch reference, every LSM field's
string and opaque rule, the field array, the filter key, and the entry
allocation in that order.

``audit_update_lsm_rules()`` holds ``audit_filter_mutex`` and walks every
ordinary rule list. For each rule whose LSM state is known, it duplicates the
rule, removes the old executable mark, moves watch and tree membership,
replaces ordinary and RCU list membership, and schedules the replaced entry
for RCU release. If replacement fails, it removes watches, trees, and marks,
unlinks the rule from both lists, and retires it without listing it.

The Rust ``AddFind`` path also releases the temporary tree it acquired when
duplicate lookup rejects an add. LSM update failure calls the retained watch
and tree removal primitives instead of unlinking list nodes directly. These
rollback paths preserve the retained owners' state and reference counts.

Retained helpers
----------------

The package adds exactly 63 unexported helpers with the
``rust_helper_audit_rule_`` prefix in ``kernel/auditfilter.c``. Their shared
header is ``include/linux/audit-rule-state-rust.h``.

The helpers expose entry and field allocation, final storage release,
per-field LSM release and initialization, UID and GID conversion, string
duplication, unpacking, and comparison, watch, tree, and executable-mark
operations, mutex and RCU synchronization, list and RCU list primitives,
entry, rule, and RCU container conversion, inode-hash roots, class-mask
intersection, rule and signal counters, diagnostics, and test-only controls.

All five direct build classes retain the 63 helpers in
``kernel/auditfilter.o``. Fallback, non-direct KASAN, and C-only retain none.
The helpers remain unexported.

The complete C fallback receives the pending input value explicitly in
``audit_field_valid()``. This keeps validation of fields such as
``AUDIT_LOGINUID_SET`` independent of whether the field union has already
been written and preserves the same rejection behavior as the direct Rust
implementation.

Failure behavior
----------------

Rust exposes 22 failure gates across the five direct production entries and
the internal construction, publication, duplication, update, and release
state machines:

1. ``RuleChangeEntry``.
2. ``DelEntry``.
3. ``DupeEntry``.
4. ``FreeRcuEntry``.
5. ``UpdateEntry``.
6. ``BuildCommon``.
7. ``BuildFields``.
8. ``BuildSecurity``.
9. ``BuildWatch``.
10. ``BuildTree``.
11. ``BuildExec``.
12. ``BuildFinalize``.
13. ``AddFind``.
14. ``AddWatch``.
15. ``AddTree``.
16. ``DeleteFind``.
17. ``DupeInit``.
18. ``DupeLsm``.
19. ``DupeKey``.
20. ``DupeExe``.
21. ``UpdateDupe``.
22. ``FreeStorage``.

The Rust-only rollback case injects every gate. It checks that the injected
error is returned, that the gate was reached, and that no partial entry is
published to ordinary or inode lists. Watch, tree, and executable rules are
removed through their retained owners. Failed LSM replacement retires the old
rule, and every stage is followed by a successful add/delete or LSM update
that proves recovery. The final RCU callback drains before list emptiness and
counts are checked.

KUnit isolation
---------------

``CONFIG_AUDIT_RULE_STATE_KUNIT_TEST`` registers the ``audit_rule_state``
suite. Its exact focused selector is:

.. code-block:: text

   kunit.filter_glob=audit_rule_state

The eight cases are:

1. Rule-data, list, action, field, operator, value, inode, watch, tree, and
   executable validation.
2. Add deduplication, priority and list order, legacy signal counting, and
   count restoration.
3. Delete ownership for watch, tree, and executable rules and RCU release.
4. Rule duplication for LSM and executable state.
5. Successful LSM replacement and failed-update retirement.
6. Four workers concurrently adding and deleting isolated rules.
7. Direct-entry observation and RCU double-free containment.
8. All 22 injected failures and bounded rollback recovery.

The six common behavior cases also run with the complete C implementation.
The Rust-only direct-entry and rollback cases exist only when the Rust package
is enabled. The focused object is ``lib/tests/audit_rule_state_kunit.o``.

The KUnit-only C harness creates an isolated directory under the root
filesystem, builds real watch, tree, and executable rules, isolates list
observations, forces LSM-known and LSM-error results, and drains RCU with
``rcu_barrier()``. The C bridge uses the ``audit_rule_state_test_`` prefix.
Five Rust controls use the ``rust_audit_rule_state_test_`` prefix. All bridge
and control symbols are unexported and exist only in KUnit-enabled
configurations.

The four-worker case performs 16 independent add/delete rounds per worker at
SMP4. SMP1 skips exactly that case.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all five
entries. Their C objects define no package helper or Rust control. C-only has
no Rust migration object. Fallback and non-direct KASAN Rust objects define no
package entry, helper, or Rust test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable the
six common behavior cases. They retain complete C bodies, keep the package
Rust definition absent, and use the same KUnit-only harness.

Adjacent suites use these exact selectors:

.. code-block:: text

   kunit.filter_glob=rcu_callback_lifecycle
   kunit.filter_glob=refcount
   kunit.filter_glob=audit_syscall_state
   kunit.filter_glob=key_lifecycle_state

They cover RCU callback ordering, atomic reference transitions, the neighboring
audit syscall state machine, and list and watch lifecycle ordering.

Export and external-module ABI
------------------------------

All five selected entries are unexported. ``audit_list_rules_send()`` and the
other retained query, classification, and filter entries also remain
unexported. There is no GPL-only, ordinary, or namespace export contract in
this package.

All 63 helpers, five Rust controls, 17 KUnit-only C bridges, and the five
direct entries are absent from every formal ``vmlinux.symvers``. External
module probes cover Native, Fallback, and Production and confirm that both
GPL and proprietary modules are rejected for every selected entry, helper,
Rust control, and KUnit bridge.

Risk
----

A construction defect can accept an invalid list, action, field, operator, or
value, duplicate a key, or leak a temporary string, LSM rule, watch, tree, or
executable mark. A lookup or publication defect can select the wrong inode
hash, list order, priority, prepend behavior, or rule identity. A delete or
update defect can unlink a rule too early, race an RCU reader, retain a mutex,
move watch or tree membership incorrectly, miscount legacy signal classes, or
release owned state before readers and callbacks finish.

A boundary or isolation defect can expose a private symbol, retain a C
tail-call adapter, move owned policy into C, omit a fallback body, or leave the
direct Rust and C validation paths inconsistent.

Exit condition: Remove a boundary row only when Rust can own its layout
projection, primitive, or policy without changing ordering or lifetime
ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all five entries; their C objects
retain exactly 63 helpers; Fallback, non-direct KASAN, and C-only retain all
five complete implementations; and the build, focused, fallback, adjacent,
failure, startup, strict-frame, disassembly, external-module, lint,
documentation, and package gates pass.

Validation
----------

Eight formal and four auxiliary final ``LLVM=1 W=1`` builds pass without
compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep
pass eight cases at SMP4 and seven cases plus one expected skip at SMP1.
Auxiliary Fallback-test, C-only-test, and KASAN-test pass six cases at SMP4
and five cases plus one expected skip at SMP1. The 14 focused runs select 100
cases, pass 93, and skip the seven expected SMP1 concurrency cases.

The four adjacent suites pass 28 cases on SMP4. All 16 formal startup checks
reach only the expected missing-root panic. KASAN, KASAN Native, and
KASAN-test pass strict 2048-byte stack-frame builds for eight objects, and
every rebuilt object matches its default-frame object byte for byte.

The object audit confirms 40 production-entry instances with 6209
instructions, 315 helper instances with 4004 instructions, 20 isolated Rust
control instances with 286 instructions, 68 KUnit bridge instances with 1354
instructions, and four focused KUnit object instances with 41947
instructions. Every formal ``vmlinux.symvers`` contains no selected entry,
helper, Rust control, or KUnit bridge export.

Twenty-four external-module probes across Native, Fallback, and Production
reject both GPL and proprietary licenses for the five entries, 63 helpers,
five Rust controls, and 17 KUnit bridges.

The helper and adapter audit confirms 63 declarations, 63 C definitions, and
63 Rust uses with no outside prefix, no exported helper, five direct Rust
entries, zero public C tail-call adapters, five C fallback bodies, and the
expected ``+608/-13`` C change (595 net lines). Scoped Rustfmt, Native and
Production Clippy, full Rustdoc, focused Sphinx, changed-hunk clang-format,
strict checkpatch, ``git diff --check``, commit-email checkpatch, and seven
negative package gates pass.
