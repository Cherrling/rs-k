.. SPDX-License-Identifier: GPL-2.0

Wave 7 native filesystem-context state
======================================

Scope
-----

This package moves filesystem-context creation, parameter parsing, common
flag selection, source ownership, monolithic option parsing, duplication,
root handoff, cleanup, reinitialization, and final release into native Rust.
``CONFIG_RUST_FS_CONTEXT_STATE`` depends on ``RUST`` and defaults to enabled.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these 14 production entries:

* ``vfs_parse_fs_param_source()``
* ``vfs_parse_fs_param()``
* ``vfs_parse_fs_qstr()``
* ``vfs_parse_monolithic_sep()``
* ``generic_parse_monolithic()``
* ``fs_context_for_mount()``
* ``fs_context_for_reconfigure()``
* ``fs_context_for_submount()``
* ``fc_drop_locked()``
* ``vfs_dup_fs_context()``
* ``put_fs_context()``
* ``parse_monolithic_mount_data()``
* ``vfs_clean_context()``
* ``finish_clean_context()``

The 15-entry production audit contains these 14 direct Rust definitions.

The retained variadic ``logfc()`` formatting entry remains complete in C.
Nine direct entries keep their ordinary export class:
``vfs_parse_fs_param_source()``, ``vfs_parse_fs_param()``,
``vfs_parse_fs_qstr()``, ``vfs_parse_monolithic_sep()``,
``generic_parse_monolithic()``, ``fs_context_for_mount()``,
``fs_context_for_submount()``, ``vfs_dup_fs_context()``, and
``put_fs_context()``.
The other five direct entries remain unexported.
The retained ``logfc()`` entry keeps its ordinary export in C.
All 22 helpers and eight native test controls remain unexported.

Rust ownership
--------------

Rust owns allocation admission and rollback, purpose selection, reference
acquisition and release, callback and security ordering, common flag and
source decisions, parameter dispatch, qstr conversion, monolithic separator
use, error conversion, cleanup state transitions, reinitialization, and final
storage release.

C retains the shared filesystem-context, parameter, operation, log, namespace,
credential, dentry, and superblock layouts.
C also retains ordinary allocation and reference primitives, mutex
initialization, constant-table lookup, qstr construction and duplication,
variadic logging, callback and security interfaces, and the complete
fallback.
C does not forward any of the 14 selected entries to Rust.

Source and common flag state
----------------------------

``vfs_parse_fs_param_source()`` validates the parameter key, value type, and
single-source rule.
Rust takes the parameter string only after every check passes.
Failure leaves source ownership with the caller.
Rust owns the key comparison, type selection, duplicate rejection, diagnostic
message choice, and ownership transfer.

``vfs_parse_fs_param()`` rejects an unnamed parameter before inspecting other
fields.
Rust then selects a common set or clear flag token through retained constant
tables.
If neither table claims the key, Rust calls the retained security interface,
the filesystem callback, and the source fallback in that order.
An unknown parameter uses the retained context-prefix logging boundary.
Rust owns the short-circuit and fallback order.

``vfs_parse_fs_qstr()`` builds a retained parameter from a flag or copied
qstr string.
Rust owns allocation failure, string ownership, parameter type and size, and
cleanup after delegated parsing.
An owned string that is not transferred by the source fallback is released.

Monolithic parsing
------------------

``vfs_parse_monolithic_sep()`` returns success for null data before LSM
consumption.
Rust otherwise lets retained LSM code consume options, calls the supplied
separator until exhaustion, skips empty options, and rejects an empty key
before an equal sign.
Rust splits each key and value in place, dispatches the string parser, and
stops on the first negative result.
``generic_parse_monolithic()`` supplies the retained comma separator.
``parse_monolithic_mount_data()`` uses the retained filesystem monolithic
callback when present and the generic Rust path otherwise.
Rust owns the callback fallback, loop, empty-option handling, error boundary,
and completion.

Context creation
----------------

``fs_context_for_mount()``, ``fs_context_for_reconfigure()``, and
``fs_context_for_submount()`` share Rust allocation admission.
An entry-stage failure returns ``-ENOMEM`` before allocation or live callback
execution.
A progress-stage failure releases the new object and returns ``-ENOMEM``.
Rust requests a zeroed accounted context and initializes purpose, requested
flags and masks, filesystem ownership, current credentials, current network
namespace, log prefix, and mutex in the original order.

Rust owns purpose-specific ownership.
A mount context takes a user-namespace reference from its credential.
A submount context takes the user namespace from the supplied superblock.
A reconfigure context increments superblock activation, takes the user
namespace, and owns the supplied dentry last.
Rust rejects a reconfiguration before allocation when ``SB_NOUSER`` is set.

Rust calls the retained filesystem initializer after ownership acquisition.
An initializer failure releases every acquired owner through the same final
teardown path and returns the original negative error.
Rust publishes ``need_free`` only after the initializer succeeds.
``fs_context_for_submount()`` then owns the retained security submount call.
A security failure releases the fully initialized context and records rollback.

Duplication, root handoff, and final release
--------------------------------------------

``vfs_dup_fs_context()`` rejects missing duplicate operations before copying.
Rust copies the retained context layout and reinitializes its mutex.
Rust clears call-specific fields before acquiring filesystem, network,
user-namespace, credential, and log references.
The retained filesystem duplicate callback runs before the retained security
call.
Any failure releases the partially copied context and returns its original
error.

``fc_drop_locked()`` requires a live root.
Rust drops the dentry, clears the root, and releases the locked superblock
activation in the original order.
Entry or progress failure returns before the root is released.

``put_fs_context()`` releases a root before the retained free callback, the
security-option owner, network, user, credential, log, filesystem, source, and
context allocations.
Rust owns that final ordering.
The last log owner clears the context log pointer, frees every entry marked for
release, and frees the log allocation.
Rust does not return with a retained context, credential, namespace, dentry,
superblock activation, log, source, or storage owner.

Cleanup and reinitialization
----------------------------

``vfs_clean_context()`` calls the retained free callback when its ownership
contract is active.
Rust then clears ``need_free``, filesystem-private state, superblock-info
state, flags, security options, source, and exclusive state.
Rust publishes reconfigure purpose and awaiting-reinitialization phase only
after all releases and field clears.

``finish_clean_context()`` is a no-op outside the awaiting phase.
Rust calls the retained initializer once for an awaiting context.
Failure publishes the failed phase without enabling the free callback.
Success publishes ``need_free`` and reconfigure-parameters phase.

Retained C helpers and fallback
-------------------------------

The package adds 22 helpers in ``fs/fs_context.c`` under the
``rust_helper_fs_context_`` prefix.
The header ``include/linux/fs-context-state-rust.h`` declares the complete
boundary.

Four helpers retain object, storage, and mutex primitives:

* ``alloc_object()`` and ``dup_object()`` retain zeroed context allocation
  and layout copy.
* ``free_memory()`` retains allocation release.
* ``init_mutex()`` retains mutex initialization.

Twelve helpers retain credential, namespace, dentry, superblock, and log
references:

* ``get_current_cred()``, ``get_cred()``, and ``put_cred()`` retain current
  credential acquisition and reference transitions.
* ``get_current_net()``, ``get_net()``, and ``put_net()`` retain network
  namespace acquisition and reference transitions.
* ``get_user_ns()`` and ``put_user_ns()`` retain user-namespace references.
* ``get_dentry()`` and ``inc_super_active()`` retain dentry and superblock
  activation ownership.
* ``get_log_ref()`` and ``dec_log_ref()`` retain log reference transitions.

Four helpers retain constant-table and qstr primitives:

* ``set_flag_token()`` and ``clear_flag_token()`` return retained common flag
  table values.
* ``dup_qstr()`` and ``value_qstr()`` retain qstr copy and construction.

Two helpers retain variadic logging wrappers:

* ``log_invalid()`` preserves invalid-parameter context diagnostics.
* ``log_unknown()`` preserves unknown-parameter diagnostics.

The variadic ``logfc()`` entry remains a complete C function.
The retained security, filesystem callback, dentry, superblock, and log
interfaces used directly by Rust sit outside the 22 package helpers.
No helper selects allocation, purpose, ownership, callback order, flag,
source, parse loop, rollback, cleanup, or release policy.

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all 14 direct entries.
The 22 package helpers are absent from those C objects.
C-only has no Rust migration object.
The existing ordinary export metadata for the nine direct entries remains in
``fs/fs_context.c`` while Rust supplies the definitions.
All 22 helpers, eight package test controls, and package KUnit symbols remain
unexported.

KUnit, failure, and isolation
-----------------------------

The package adds eight common KUnit cases in
``lib/tests/fs_context_state_kunit.c``.
They run with the native Rust implementation and every complete C
implementation:

* Source rejection, source ownership, common flags, filesystem parsing, and
  qstr parsing.
* Generic and custom-separator monolithic parsing and monolithic callback
  dispatch.
* Mount, reconfigure, and submount construction and superblock activation.
* Context duplication, callback propagation, log references, and ownership
  release.
* Clean-to-reconfigure state transitions, successful reinitialization, and
  initializer failure.
* Locked-root drop, log ring overflow, final log release, and root disposal.
* Initializer, parser, monolithic, and duplicate callback failure recovery.
* Four coordinated workers creating, copying, cleaning, reinitializing, and
  releasing contexts.

The three native-only cases cover:

* Direct observation of all 14 entries through entry, progress, and
  completion stages.
* A complete 14-entry by two-stage failure matrix.
  Each entry or progress injection consumes the injection, records rollback,
  suppresses completion, and returns before live input dereference or side
  effects.
* Retained allocation, reference, callback, source, security, cleanup, and
  release ordering.

Failure injection covers entry and progress only.
The constructor, per-entry, and done test helpers use
``noinline_for_stack``.
This keeps every KASAN-expanded package test frame below the default 2048-byte
limit.

Rust adds eight focused KUnit controls with the prefix
``rust_fs_context_test_``:

* ``reset()``, ``scope()``, ``capture()``, and ``fail_next()`` configure
  isolated observation and injection.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report injected outcomes, stage counts, and operation order.

These controls live outside the 22 production helpers and are absent from
Production, Fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/fs_context_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.
The final Fallback, non-direct KASAN, C-only, and Production build directories
contain no linked or stale package KUnit object.

Focused and adjacent matrix evidence
------------------------------------

Native, KASAN Native, KCSAN, and PREEMPT_RT with lockdep pass the 11-case
suite at SMP1 and SMP4.
The eight starts select 88 cases.
Every selected case passes without a failure, skip, or runtime diagnostic.
KCSAN runs with ``nohz=off``.
Native also passes six consecutive final-source SMP4 stress starts with 66
selected cases.

Temporary Fallback, C-only, and non-direct KASAN configurations pass the eight
common cases at SMP1 and SMP4.
The six starts select 48 cases.
Every case passes without a failure, skip, or runtime diagnostic.
The final Fallback, non-direct KASAN, and C-only configurations restore KUnit
to disabled.

An adjacent Native tree enables the current package and existing VFS, mount,
namespace, path, superblock, dentry, inode, file, eventpoll, and notification
suites.
Twenty-one categorized SMP4 starts cover 21 suites and 182 case instances.
Every selected case passes without a failure, skip, or runtime diagnostic.

Build, object, and export evidence
----------------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
The selected final build logs report no compiler warning or error.
The final-source KUnit build image numbers are Native 75, KASAN Native 54,
KCSAN 55, and PREEMPT_RT 52.
The temporary KUnit images are Fallback 49, C-only 45, and non-direct KASAN
44.
The final-source KUnit-disabled startup image numbers are Native 73,
Fallback 46, C-only 42, KASAN 41, KASAN Native 51, KCSAN 53, PREEMPT_RT 50,
and Production 31.
Every startup check uses ``kunit.enable=0``, reaches one expected
missing-root panic, and reports no other runtime diagnostic.
The final Gate rebuilds use the required per-class KUnit configuration.
The gate build image numbers are Native 75, Fallback 50, C-only 46,
KASAN 45, KASAN Native 54, KCSAN 55, PREEMPT_RT 52, and Production 31.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all 14 direct entries.
Their C ``fs/fs_context.o`` objects define none of the 14 entries and retain
exactly 22 package helpers.
Fallback and non-direct KASAN C objects retain all 14 complete
implementations and define no package helpers.
C-only retains all 14 complete implementations and no package helpers and has
no Rust migration object.
The final object audit covers eight classes and 112 entry instances.

The C objects retain ``logfc()`` in every class.

The final KUnit isolation audit finds the exact eight Rust controls and one
``lib/tests/fs_context_state_kunit.o`` object only in Native, KASAN Native,
KCSAN, and PREEMPT_RT.
Production, Fallback, non-direct KASAN, and C-only contain neither the
controls nor the linked object.

KASAN full-image links use a documented 4096-byte compatibility threshold
because the existing unrelated ``vfs_coredump()`` frame exceeds the normal
2048-byte limit.
The package test frames use no package-specific compiler exemption.
KASAN and KASAN Native separately rebuild the package Rust, C, and KUnit
objects under the normal 2048-byte limit.
Every rebuilt object matches its saved final-image object byte for byte.

The final ``vmlinux.symvers`` and ``Module.symvers`` sets retain ordinary
exports for the nine selected entries whose existing class is ordinary.

The complete C formatting entry ``logfc()`` also keeps its ordinary export.
The five unexported entries, 22 production helpers, and eight test controls
receive no export.
Five external-module probes run against final Production.
The GPL and proprietary probes resolve all 10 ordinary symbols and build.
The unexported-entry probe is rejected for all five non-exported symbols.
The helper probe references all 22 helpers.
Modpost reports 10 unresolved symbols and suppresses 12 more before rejecting
the module.
The control probe is rejected for all eight native controls.

Final disassembly contains one non-empty body for each direct entry in every
configuration class.
The Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production classes contain 1092, 574, 596, 1458, 1761, 1092, 1092, and 594
instructions across their 14 direct entries.
All 112 entry instances contain at least one instruction.

Static validation evidence
--------------------------

Rustfmt passes the final Rust source.
Direct clang-format checks pass on the new C header and KUnit source.
Changed-hunk clang-format reports no changes.
Native and complete Production Clippy pass without lint diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.
``git diff --check`` passes on the complete patch.
Strict full-patch and commit checkpatch report no errors, warnings, or checks.

Risk: A source or flag defect can accept a malformed source, transfer ownership
before validation, select the wrong common flag, reverse security and
filesystem callback order, or log the wrong context.
A parsing defect can skip an option, split inside the wrong key, pass a stale
string, accept an empty key, or leak a qstr allocation.
An allocation defect can expose a partially initialized context, omit a
namespace or credential owner, apply the wrong purpose policy, or return the
wrong error after callback failure.
A duplication defect can copy cleared state, duplicate a reference too early,
reverse callback and security order, or release shared storage during rollback.
A cleanup defect can clear a live callback owner, retain stale private state,
reuse a failed phase, or publish readiness before reinitialization succeeds.
A teardown defect can release a root, callback, security option, namespace,
credential, log, filesystem, source, or storage owner twice or in the wrong
order.
A helper or fallback defect can hide an entry body, duplicate ownership, leak
an export, or move a Rust-owned decision into C.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, retained helper, helper prefix, retained ``logfc()``
  entry, or export class changes.
* Filesystem-context, parameter, operation, log, namespace, credential,
  dentry, or superblock layouts change.
* Allocation, purpose, reference, security, callback, flag, source, qstr,
  monolithic parsing, duplication, root handoff, cleanup, reinitialization,
  or final-release policy changes.
* A retained allocation, reference, mutex, constant-table, qstr, logging,
  security, filesystem, dentry, superblock, or fallback boundary changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object,
  disassembly, static, or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, allocation,
reference, lock, security, callback, logging, or fallback body without an
opaque projection or unguarded shared access.
This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all 14 entries and preserve the nine ordinary and
five unexported direct classes.

All five native classes retain the complete C ``logfc()`` entry, exactly 22
helpers, and complete Fallback, non-direct KASAN, and C-only implementations.
They pass the symbol, disassembly, ABI, focused, adjacent, documentation,
lint, and startup gates.
