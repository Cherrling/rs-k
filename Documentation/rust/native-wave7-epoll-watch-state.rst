.. SPDX-License-Identifier: GPL-2.0

Wave 7 native epoll watch state
===============================

Scope
-----

This optional package moves eventpoll watch transactions, watched-file close
cleanup, two-pass eventpoll teardown, and final eventpoll release policy into
native Rust.

``CONFIG_RUST_EPOLL_WATCH_STATE`` depends on ``RUST`` and ``EPOLL`` and is
enabled by default. Disabling it restores complete C implementations. C-only
builds disable Rust and retain those implementations.

Rust directly defines these ten production entries:

* ``do_epoll_ctl()``
* ``do_epoll_ctl_file()``
* ``eventpoll_release_file()``
* ``ep_insert()``
* ``ep_modify()``
* ``ep_remove()``
* ``ep_drain_pollwaits()``
* ``ep_drain_tree()``
* ``ep_clear_and_put()``
* ``ep_free()``

All ten entries remain unexported. The retained epoll syscall, file-release,
poll-registration, and io_uring callbacks remain C ABI boundaries.

This package preserves the six direct entries and ownership established by
the native eventpoll ready-list package in
``rust/kernel/eventpoll_ready_list.rs``.

Ownership
---------

Rust owns descriptor acquisition order, duplicate and missing watch lookup,
ADD, DEL, and MOD selection, exclusive-watch validation, eventmask error and
hangup expansion, quota allocation and rollback, wait-hook installation,
initial readiness publication, interest replacement, wakeup-source lifetime,
single-watch removal, watched-file close loops, callback quiescence before
tree removal, final eventpoll reference decisions, and final release order.

Rust also holds each acquired file reference until the complete transaction
returns, releases the target before the eventpoll file, and transfers final
eventpoll ownership only to the release path that observes the last
reference.

C retains shared eventpoll, epitem, wait-entry, queue-anchor, control-context,
and poll-queue layouts. C also retains descriptor, file, poll, and waitqueue
ABI operations, nested eventpoll topology locking and path walks, RB-tree and
list primitives, mutex, spinlock, sequence, reference, and RCU primitives,
slab allocation and quota accounting, wakeup-source and PM operations,
diagnostics, and complete fallback bodies.

Call composition
----------------

``do_epoll_ctl()`` acquires the eventpoll and target file pins. It returns
``-EBADF`` without proceeding when either descriptor is absent, constructs the
epoll key, calls ``do_epoll_ctl_file()``, and releases both pins in original
order.

``do_epoll_ctl_file()`` validates pollability, filters the wakeup-source bit,
rejects self-watch and non-eventpoll destination files, validates exclusive
operations, acquires the retained topology transaction, looks up the existing
watch, and selects ADD, DEL, MOD, or the exact error result. It releases the
topology lock after every branch.

``ep_insert()`` charges and allocates the watch, optionally locks a nested
eventpoll target, attaches the reverse file link, publishes the RB-tree node,
acquires the item's eventpoll reference, performs the retained reverse-path
check, creates a requested wakeup source, installs poll hooks, polls the
target, and publishes initial readiness under the retained ready-list lock.
Every failure after attachment removes the fully introduced state.

``ep_modify()`` replaces interest, synchronizes wakeup-source presence, issues
the retained memory barrier, polls the target with a plain poll table, and
publishes matching readiness without duplicating an already linked item.

``ep_remove()`` unregisters wait hooks before pinning and detaching the watched
file, removes the reverse link and tree state, consumes the item's eventpoll
reference, and releases the file pin. A failed file pin leaves removal to the
final-close path.

``eventpoll_release_file()`` loops until no reverse file link remains. Each
iteration drops the file lock around the eventpoll mutex, unregisters poll
hooks, detaches the item, removes tree state, unlocks, and frees the
eventpoll when the removed item owns its last reference.

``ep_drain_pollwaits()`` visits every tree item and unregisters its poll hook
before any item is freed. ``ep_drain_tree()`` then removes every item while
preserving the per-item reschedule point.

``ep_clear_and_put()`` wakes waiters on the closing eventpoll, acquires the
eventpoll mutex, performs callback quiescence and tree removal in that order,
unlocks, consumes the file-owned reference, and frees the allocation when that
reference was final.

``ep_free()`` resumes NAPI IRQs, destroys the mutex, releases user-watch
accounting, unregisters the aggregate wakeup source, and performs the final
RCU-delayed free in that order.

Retained helpers
----------------

The package adds exactly 61 unexported helpers with the
``rust_helper_epoll_watch_`` prefix in ``fs/eventpoll.c``. The shared header is
``include/linux/eventpoll-watch-rust.h``.

The helpers expose descriptor and file pins, pollability and eventpoll
predicates, wakeup and error masks, nested-topology locking and path checks,
item allocation and attachment, RB-tree and reverse-list primitives,
eventpoll reference operations, wakeup-source and readiness publication,
poll-hook installation, callback removal, file pinning, per-item removal,
tree traversal, scheduling points, and final release primitives.

The helpers do not choose ADD, DEL, MOD, duplicate or missing results, insert
rollback points, readiness publication, watched-file cleanup, eventpoll close
order, final-reference responsibility, or fallback selection.

All five Rust direct classes retain the 61 helpers in their C objects.
Fallback, non-direct KASAN, and C-only retain none.

Failure behavior
----------------

Rust exposes ten failure gates, one for each production entry. Each gate stops
the entry before its owned action:

* ``do_epoll_ctl()`` stops before descriptor acquisition.
* ``do_epoll_ctl_file()`` stops before file and event validation.
* ``eventpoll_release_file()`` stops before the close loop.
* ``ep_insert()`` and ``ep_modify()`` stop before mutation.
* ``ep_remove()`` stops before callback removal.
* Both drain entries stop before traversal.
* ``ep_clear_and_put()`` stops before close wakeup and locking.
* ``ep_free()`` stops before every final-release operation.

Six additional rollback gates cover item allocation, reverse-file
attachment, reverse-path checks, wakeup-source creation, poll-hook
registration, and initial readiness publication. The focused failure cases
verify that failed insertion returns the exact error, leaves no tree item or
file link, restores the user-watch quota, restores nested blocking, and keeps
eventpoll reference ownership balanced.

The failure-entry case invokes all ten entry gates. The rollback case forces
all six insertion stages and verifies the retained state after each failure.

KUnit isolation
---------------

``CONFIG_EPOLL_WATCH_STATE_KUNIT_TEST`` registers the ``epoll-watch-state``
suite. Its exact focused selector is:

.. code-block:: text

   kunit.filter_glob=epoll-watch-state

The eight original cases run with Rust:

1. ADD, MOD, DEL, duplicate and missing lookup, and user-watch quota.
2. Triggered, initial, and modified readiness publication.
3. Invalid request, nested topology, and reverse-path rollback.
4. Watched-file final close with multiple eventpoll owners.
5. Eventpoll close, two-pass callback and tree drain, and final release.
6. Four workers with 64 coordinated update iterations each.
7. All ten production-entry failure gates.
8. All six insertion rollback gates and their exact restored state.

The six behavior cases above also run with the complete C implementation.
The focused object is ``lib/tests/epoll_watch_state_kunit.o``. Four Rust
controls use the ``rust_epoll_watch_state_test_`` prefix. They exist only in
Rust direct builds with the focused test option.

One unexported KUnit-only C bridge, ``epoll_watch_state_test_bridge()``,
creates eventpoll files and reports watch count, event masks, quota, reverse
links, ready count, and pollwait presence. It exists only with the focused
test option.

The slow concurrency case runs at SMP4. SMP1 skips exactly that case.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all ten
entries. Their C objects define no package helper. C-only has no Rust
migration object. Fallback and non-direct KASAN Rust objects define no package
entry, helper, Rust test control, or KUnit bridge.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable
the six common behavior cases. They retain complete C bodies, disable the
package Rust definition, and use the same KUnit-only bridge.

Adjacent suites use these exact selectors:

.. code-block:: text

   kunit.filter_glob=eventpoll_ready_list
   kunit.filter_glob=poll_select_state
   kunit.filter_glob=file_lifecycle
   kunit.filter_glob=fd_file_rcu_state
   kunit.filter_glob=io-uring-request-state

Export and external-module ABI
------------------------------

All ten production entries remain unexported. Every package helper, Rust
control, and the KUnit-only bridge also remains unexported. None appears in a
formal ``vmlinux.symvers``.

External-module probes cover Native, Fallback, and Production. GPL and
proprietary modules both fail because none of the selected entries is an
export. The same probes reject access to all 61 helpers, four controls, and
the KUnit bridge.

Risk
----

A transaction defect can accept a duplicate ADD, miss a valid MOD or DEL,
ignore an invalid eventmask, bypass exclusive-watch policy, or release a file
pin in the wrong order. An insertion defect can publish before attachment,
retain quota or a reverse link after failure, leave a nested lock held, lose
an eventpoll reference, register poll hooks before final publication checks,
or publish readiness twice.

A removal defect can free an item before callback quiescence, race final-file
close, erase the wrong tree node, consume the last eventpoll reference on the
wrong owner, or retain a closing file pin. A close defect can invert the two
drain passes, lose a reverse link, skip a wakeup-source release, or free the
eventpoll before RCU readers finish.

An isolation or boundary defect can export a private symbol, remove a helper
from the declared prefix, leave a Rust definition enabled during Fallback,
omit a complete C body, leak a control into Production, or move transaction
policy into a helper.

Exit condition: Remove a boundary row only when Rust can own its layout
projection, primitive, or policy without changing ordering or lifetime
ownership. This package exits only when Native, KASAN Native, KCSAN,
PREEMPT_RT, and Production directly define all ten entries, their C objects
retain exactly 61 helpers, Fallback and C-only retain all ten complete C
bodies, all package symbols remain unexported, and the build, focused,
fallback, adjacent, failure, startup, frame, disassembly, external-module,
lint, documentation, and package gates pass.

Validation
----------

Eight final ``LLVM=1 W=1`` builds pass without compiler diagnostics. The four
Rust KUnit classes pass eight cases at SMP4 and seven cases plus one expected
skip at SMP1. Auxiliary Fallback-test, C-only-test, and KASAN-test pass six
cases at SMP4 and five cases plus one expected skip at SMP1. The 14 focused
runs select 100 cases, pass 93, and skip the seven expected SMP1 concurrency
cases.

Five adjacent suites pass 36 cases on Native SMP4. All 16 formal startup
checks reach only the expected missing-root panic. KASAN, KASAN Native, and
KASAN-test pass strict 2048-byte stack-frame builds, and all rebuilt objects
match their default-frame objects byte for byte.

The formal object audit confirms 80 production-entry instances with 9736
instructions, 305 helper instances with 6695 instructions, 16 isolated Rust
control instances with 173 instructions, and four KUnit-only C bridge
instances with 752 instructions. Every formal ``vmlinux.symvers`` contains no
package symbol.

Twenty-four external-module probes across Native, Fallback, and Production
reject GPL and proprietary access to all ten entries, 61 helpers, four
controls, and the bridge.

Scoped Rustfmt, Native and Production Clippy, full Rustdoc, focused Sphinx,
changed-hunk clang-format, strict checkpatch, ``git diff --check``,
commit-email checkpatch, and seven negative package gates pass.
