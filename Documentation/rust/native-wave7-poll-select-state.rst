.. SPDX-License-Identifier: GPL-2.0

Wave 7 native poll and select state
===================================

Scope
-----

This package moves poll wait-table state, poll readiness, timeout handling,
select bitmap traversal, poll chunk scheduling, restart policy, and native
and compat call policy into Rust.
``CONFIG_RUST_POLL_SELECT_STATE`` depends on ``RUST`` and defaults to enabled.
Disabling the option restores the complete C implementations.
C-only builds disable every Rust migration option.

Rust directly defines these five production entries:

* ``select_estimate_accuracy()``
* ``poll_initwait()``
* ``poll_freewait()``
* ``poll_select_set_timeout()``
* ``core_sys_select()``

The five-entry production audit contains these five direct Rust definitions.
``poll_initwait()`` and ``poll_freewait()`` keep their ordinary exports.
The other three direct entries remain unexported.

Eleven private Rust bridges define the state reached by the retained C syscall
wrappers:

* ``rust_poll_select_do_select()``
* ``rust_poll_select_do_poll()``
* ``rust_poll_select_do_sys_poll()``
* ``rust_poll_select_do_restart_poll()``
* ``rust_poll_select_kern_select()``
* ``rust_poll_select_pselect()``
* ``rust_poll_select_poll()``
* ``rust_poll_select_ppoll()``
* ``rust_poll_select_compat_select()``
* ``rust_poll_select_compat_pselect()``
* ``rust_poll_select_compat_ppoll()``

All private bridges, all 60 helpers, and all eight native test controls remain
unexported.

Rust ownership
--------------

Rust owns wait-table initialization, capacity growth, registration and wake
order, removal order, page-chain release, timeout admission, select bitmap
selection, descriptor admission, readiness counting, busy-poll decisions,
sleep and restart decisions, poll chunk order, output cleanup, and native or
compat policy.

C retains shared poll, bitmap, file-descriptor, waitqueue, time, task,
signal, restart, and poll-list layouts.
C also retains syscall macros and argument decoding, descriptor lookup,
waitqueue operations, allocation and release primitives, user access,
time and signal primitives, callback ABI, and complete fallback code.
C does not forward any of the five selected entries to Rust.

Accuracy and timeout state
--------------------------

``select_estimate_accuracy()`` compares the task timer slack with an accuracy
estimate from the remaining timeout.
Rust owns timer-slack admission, the active task choice, the nice-controlled
divisor, the 100-millisecond cap, and the choice between the two results.
The C boundary supplies the current task, nice value, timer slack, clock,
calendar differences, and calendar conversion.

``poll_select_set_timeout()`` rejects an invalid relative timeout.
Rust owns validation admission, the zero-timeout fast path, the current-time
read for a nonzero timeout, and the relative-to-absolute deadline transition.
The retained primitive validates and adds calendar values.
Rust returns ``-EINVAL`` before publication when validation fails.

Wait-table state
----------------

``poll_initwait()`` initializes the retained wait table to the native Rust
poll callback.
Rust sets an unlimited initial key, binds the polling task, clears storage,
trigger, error, and inline counters, and then publishes the callback.
Rust initializes every live field in the original order.

``poll_freewait()`` releases all inline and allocated registrations.
Rust owns inline capacity checks, page admission, page-chain order,
allocation rollback, and final storage release.
The C boundary allocates and frees a page, retains a file, removes a
waitqueue entry, and releases a file.

Rust reserves inline entries first.
It allocates a page only when the current page is null or full.
Rust links each new page before it publishes the entry pointer.
An allocation failure records ``-ENOMEM`` and returns no entry.

The Rust poll callback owns key publication, task filtering, wake order, and
entry completion.
Rust publishes the filter key before registration.
The wake callback compares the filter key, publishes the triggered barrier,
and then calls the retained default wake primitive.
A mismatched key returns without a trigger publication or wake.

``poll_schedule_timeout()`` retains current-state, trigger, schedule, reset,
and barrier publication in Rust.
Rust sets the requested sleep state before it reads the trigger.
Rust schedules only when the trigger remains clear.
Rust restores ``TASK_RUNNING`` and clears the trigger after the schedule call.

Select bitmap state
-------------------

``core_sys_select()`` owns bitmap admission, allocation rollback, input copy
order, omitted-set clearing, result initialization, output order, and final
storage release.
Rust snapshots the current open-file limit under the retained RCU boundary.
Rust uses stack storage when six result sets fit and retained allocation
otherwise.
Rust returns ``-ENOMEM`` before further input work when allocation fails.

Rust rejects a negative count before allocation.
It copies the input, output, and exceptional sets in that order.
An omitted input set is cleared in the same Rust-owned layout.
An input failure stops later input work and returns without output work.

The Rust select loop owns open-bitmap validation, word traversal, key
selection, readiness classification, result publication, and completion.
Rust rejects any selected bit that is not open in the current file table.
Rust derives the active highest descriptor and selects only its bitmap bits.
Readiness increments the total for each ready input, output, or exceptional
bit.
Rust stops later wait registration after the first ready result.

Rust owns the readiness loop, retry, reschedule, eager reschedule, busy-poll,
signal, error, and timeout decisions.
The C boundary looks up one descriptor poll function and checks process state.
Rust repeats readiness work until a result, timeout, signal, error, or
completed busy-poll window stops it.
Rust releases the wait table on every exit from the readiness loop.

The syscall result returns result sets only after a nonnegative select result.
Rust owns the output copy order and turns output failure into ``-EFAULT``.
Output copy uses the retained nonfaulting copy helper inside its access
window.
Storage release follows output work on every path after allocation.

Poll chunk and readiness state
------------------------------

``do_sys_poll()`` owns the open-file limit check, stack and page chunk sizes,
chain construction, chunk fill order, input failure rollback, readiness call,
output order, and final release.
Rust returns ``-EINVAL`` before descriptor-copy work when the count exceeds the
current limit.
Rust handles an empty input as a successful zero-count poll.

Rust allocates each overflow chunk only after it copies the previous chunk.
Rust links the new chunk before it fills that chunk.
An input failure releases every allocated overflow chunk and returns without
readiness or output work.
An output failure returns ``-EFAULT`` after Rust releases every overflow
chunk.

The Rust poll loop owns descriptor filtering, result masking, readiness
counting, wait-callback removal, signal and error selection, busy polling,
sleep, wake, and timeout completion.
Rust ignores a negative descriptor in one poll entry.
Rust adds ``EPOLLERR`` and ``EPOLLHUP`` to the entry filter and masks the poll
result before publication.
The C boundary looks up and invokes the poll operation for one descriptor.

Rust walks the chunk chain in input order.
It writes ``revents`` as each poked result completes.
The first ready entry removes later wait registration and stops busy polling.
Rust returns the ready-entry count, the recorded wait error, or the signal
restart result.

The retained user-access helper copies every ``revents`` field from the Rust
chunk chain inside one explicit user-write access window.
Rust still owns the chunk order, entry count, end condition, and final error
choice.

Native and compat syscall policy
--------------------------------

C retains the syscall macros and argument decoding.
Rust owns timeout conversion, zero-timeout admission, signal-mask installation,
select or poll dispatch, signal-mask restoration, remaining-time output, and
sticky-timeout policy.

The native and compat select bridges share Rust select readiness.
The native and compat pselect bridges own their calendar type choice and
compat signal-mask policy.
The native and compat ppoll bridges own their time type, signal-mask policy,
and poll submission.
C retains the compat argpack read and pointer conversion.
The Rust decision starts only after C supplies decoded pointer and size values.

The poll bridge converts a nonnegative millisecond timeout to an absolute
deadline.
A signal restart result stores the native descriptor pointer, descriptor
count, deadline presence, and deadline value in the retained restart block.
Rust installs the restart callback and returns the retained restart result.
The restart bridge restores the saved poll arguments before it runs the Rust
readiness loop again.

The retained finish path restores the saved signal mask first.
Rust then applies sticky-timeout policy.
For a nonzero deadline, Rust computes the nonnegative remaining time and
returns it through the retained native or compat conversion helper.
The finish path stops deadline processing after a user-copy failure.

Retained helpers and fallback
-----------------------------

The package adds 60 helpers in ``fs/select.c`` under the
``rust_helper_poll_select_`` prefix.
The header ``include/linux/poll-select-state-rust.h`` declares the complete
boundary.

Sixteen helpers retain task, time, signal, and schedule primitives:

* ``current_task()``, ``current_nice()``, and ``timer_slack()`` retain task
  identity, nice value, and timer slack.
* ``sticky_timeouts()`` and ``ktime_get_ts()`` retain timeout policy and clock
  reads.
* ``timespec_valid()``, ``timespec_sub()``, ``timespec_add_safe()``, and
  ``timespec_to_ktime()`` retain calendar validation and arithmetic.
* ``signal_pending()``, ``cond_resched()``, and ``need_resched()`` retain
  signal and scheduling observations.
* ``set_current_state()``, ``reset_current_state()``, and
  ``schedule_hrtimeout()`` retain wait-state and schedule primitives.
* ``restore_sigmask()`` retains saved-mask restoration.

Ten helpers retain wait registration and ownership:

* ``store_triggered()`` and ``mark_triggered()`` retain trigger writes and the
  ordering barrier.
* ``init_wait()``, ``default_wake()``, ``add_wait()``, and ``remove_wait()``
  retain waitqueue callback and membership operations.
* ``get_file()`` and ``put_file()`` retain file references.
* ``alloc_page()`` and ``free_page()`` retain page storage.

Ten helpers retain descriptor, busy-poll, mask, and RCU primitives:

* ``rcu_read_lock()`` and ``rcu_read_unlock()`` retain the open-file snapshot
  boundary.
* ``max_fds()`` and ``open_fds_at()`` retain the open descriptor bound and
  bitmap pointer.
* ``poll_fd()`` retains one descriptor poll operation.
* ``net_busy_loop_on()``, ``busy_loop_time()``, and
  ``busy_loop_timeout()`` retain busy-poll admission, clock, and deadline.
* ``mangle()`` and ``demangle()`` retain native and epoll mask conversion.

Seventeen helpers retain user conversion, bitmap allocation, and signal-mask
primitives:

* ``copy_from_user()`` and ``copy_to_user_no_fault()`` retain native user
  copies.
* ``alloc_bits()``, ``free_bits()``, and ``alloc_compat_bits()`` retain bitmap
  storage.
* ``compat_get_fd_set()`` and ``compat_put_fd_set()`` retain compat bitmap
  conversion.
* ``get_timeval()``, ``get_old_timeval()``, ``get_timespec()``, and
  ``get_old_timespec()`` retain native and compat timeout input.
* ``put_timeval()``, ``put_old_timeval()``, ``put_timespec()``, and
  ``put_old_timespec()`` retain native and compat remaining-time output.
* ``set_user_sigmask()`` and ``set_compat_sigmask()`` retain native and compat
  saved-mask installation.

Seven helpers retain poll chunks and restart storage:

* ``nofile_rlimit()`` retains the descriptor limit.
* ``alloc_poll_list()`` and ``free_poll_list()`` retain overflow chunks.
* ``copy_pollfds()`` and ``put_pollfds()`` retain user poll-entry transfers.
* ``restart_block()`` and ``set_restart_fn()`` retain restart storage and
  callback publication.

No helper selects allocation admission, wait capacity, registration order,
removal order, select traversal, readiness counting, busy-poll policy, sleep
decision, timeout policy, restart policy, chunk order, output order, or final
release policy.

Fallback, non-direct KASAN, and C-only retain complete C implementations of
all five direct entries and the retained syscall paths.
The 60 package helpers and 11 Rust bridges are absent from those C objects.
C-only has no Rust migration object.
The two ordinary export declarations for ``poll_initwait()`` and
``poll_freewait()`` remain in ``fs/select.c``.
All 60 helpers, 11 bridges, eight native test controls, and package KUnit
symbols remain unexported.

KUnit, failure, and isolation
-----------------------------

The package adds eight common KUnit cases in
``lib/tests/poll_select_state_kunit.c``.
They run with the native Rust implementation and every complete C
implementation:

* Inline and multi-page wait-table allocation, reference ownership, wake, and
  release.
* Timeout normalization, validity, remaining-time behavior, and accuracy.
* Select bitmaps, descriptor admission, negative count, readiness, and signal
  behavior.
* Native poll readiness, timeout, and asynchronous pipe wake.
* Poll-entry chunks, empty input, output failure, and the open-file limit.
* Restart state, callback publication, and return result.
* Native and compat select and pselect policy.
* Four coordinated select and poll workers.

The three native-only cases cover:

* Direct observation of all five entries through entry, progress, and
  completion stages.
* A complete five-entry by two-stage failure matrix.
  Each injected failure consumes the injection, records rollback, suppresses
  completion, and returns before live input use or side effects.
* Retained allocation, wait registration, readiness, removal, wake, timeout,
  output, and release order.

Failure injection covers entry and progress only.
The constructor, per-entry, and completion helpers use
``noinline_for_stack``.
This keeps each KASAN-expanded package test frame below the 2048-byte limit.

Rust adds eight focused KUnit controls with the prefix
``rust_poll_select_test_``:

* ``reset()``, ``scope()``, ``capture()``, and ``fail_next()`` configure
  isolated observation and injection.
* ``failure_count()``, ``count()``, ``trace_count()``, and ``trace_at()``
  report injected outcomes, stage counts, and operation order.

These controls live outside the 60 production helpers and are absent from
Production, Fallback, non-direct KASAN, and C-only.
The KUnit object is ``lib/tests/poll_select_state_kunit.o``.
It exists only in Native, KASAN Native, KCSAN, and PREEMPT_RT.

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
Every selected case passes without a failure, skip, or runtime diagnostic.
The final Fallback, non-direct KASAN, and C-only configurations restore KUnit
to disabled.

An adjacent Native tree enables the current package and the selected VFS,
signal, descriptor, file, eventpoll, pipe, socket, namespace, and path suites.
The final adjacent image number is 23.
Twenty-four categorized SMP4 starts cover 24 suites and 202 case instances.
The selected suite names are ``signal_wake_select``, ``signal_wake_state``,
``complete_signal``, ``eventpoll_ready_list``, ``pipe_buffer_state``,
``fs_context_state``, ``fdtable_lifecycle``, ``file_lifecycle``,
``fd_file_rcu_state``, ``splice_pipe_state``, ``vfs_io``,
``socket_lifecycle``, ``socket_transport_owner_state``,
``socket_sendmsg_recvmsg``, ``socket_option_state``, ``socket_bind_connect``,
``fsnotify_event_state``, ``fsnotify_group_state``, ``dentry_lifecycle``,
``superblock_sync_state``, ``mount_namespace``, ``path_lookup``,
``open_entry``, and ``pidfd_operation_state``.
Every selected case passes without a failure, skip, or runtime diagnostic.

A separate trial of the existing ``socket_listen_accept`` suite reproduces
``-EAGAIN`` through the already migrated TCP-v4 receive path.
That path does not use a poll-select entry or package helper.
The suite remains outside this package's selected adjacent matrix.
The preserved diagnostic logs show no poll-select regression.

Build, object, and export evidence
----------------------------------

The final Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT,
and Production builds use ``LLVM=1 W=1``.
The selected final build logs report no compiler warning or error.
The final-source KUnit build image numbers are Native 5, KASAN Native 4,
KCSAN 4, and PREEMPT_RT 4.
The temporary KUnit images are Fallback 8, C-only 8, and non-direct KASAN 7.
The final-source KUnit-disabled startup image numbers are Native 5,
Fallback 9, C-only 9, KASAN 8, KASAN Native 4, KCSAN 4, PREEMPT_RT 4, and
Production 2.
All 16 final startup checks use ``kunit.enable=0`` at SMP1 and SMP4.
Every check reaches one expected missing-root panic and reports no other
runtime diagnostic.

The final KASAN full-image links use a documented 4096-byte compatibility
threshold for unrelated existing frames.
The package KUnit test frames use no package-specific compiler exemption.
KASAN and KASAN Native separately rebuild the package Rust, C, and present
KUnit objects under the normal 2048-byte limit.
Every rebuilt object matches its saved final-image object byte for byte.

Native, KASAN Native, KCSAN, PREEMPT_RT, and Production Rust objects define
all five direct entries.
Their C ``fs/select.o`` objects define none of the five entries and retain
exactly 60 package helpers.
Fallback and non-direct KASAN C objects retain all five complete
implementations and define no package helpers.
C-only retains all five complete implementations and no package helpers and
has no Rust migration object.
The final object audit covers eight classes and 40 entry instances with no
failure.

The final KUnit isolation audit finds the exact eight Rust controls and one
``lib/tests/poll_select_state_kunit.o`` object only in Native, KASAN Native,
KCSAN, and PREEMPT_RT.
Production, Fallback, non-direct KASAN, and C-only contain neither the
controls nor the linked object.

Each final ``vmlinux.symvers`` retains ordinary exports for ``poll_initwait()``
and ``poll_freewait()``.
The Production ``Module.symvers`` generated by the final module build retains
the same two ordinary exports.
The three remaining entries, 11 Rust bridges, 60 production helpers, and eight
test controls receive no export.
Five external-module probes run against final Production.
The GPL and proprietary probes resolve both ordinary symbols and build.
The unexported-entry probe is rejected for all three non-exported entries.
The helper probe references all 60 helpers.
Modpost reports 10 unresolved symbols and suppresses 50 more before rejecting
the module.
The control probe is rejected for all eight native controls.

Final disassembly contains one non-empty body for each direct entry in every
configuration class.
The Native, Fallback, C-only, KASAN, KASAN Native, KCSAN, PREEMPT_RT, and
Production classes contain 229, 403, 409, 755, 350, 229, 229, and 127
instructions across their five direct entries.
All 40 entry instances contain at least one instruction.

Static validation evidence
--------------------------

Rustfmt passes the final Rust source.
Direct clang-format checks pass on the new C header and KUnit source.
Changed-hunk clang-format reports no required changes.
Native and complete Production Clippy pass without lint diagnostics.
Complete Rustdoc passes.
Focused Sphinx completes without a warning from the new or changed Rust
documentation.
``git diff --check`` passes on the complete patch.
Strict full-patch and commit checkpatch report no errors, warnings, or checks.

Risk
----

An accuracy or timeout defect can select the wrong slack, skip validation,
publish a relative time as an absolute time, saturate the wrong boundary, or
return an incorrect remaining time.

A wait-table defect can overwrite an inline entry, allocate without a full
page, lose a page-chain link, register after readiness, remove in the wrong
order, or leak a file or page reference.

A select defect can accept a closed descriptor, scan outside the active bound,
clear the wrong input set, count one ready bit twice, omit a result write, or
free bitmap storage before output completes.

A poll defect can allocate a chunk without linking it, stop after a partial
copy, write output before all copies succeed, count the wrong entry, or return
before chunk release.

A wake or restart defect can lose a trigger barrier, wake after a key
mismatch, store stale restart arguments, omit deadline presence, or install
the wrong restart result.

A helper or fallback defect can hide an entry body, duplicate ownership, leak
an export, expose a bridge, or move a Rust-owned decision into C.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A production entry, private bridge, helper, helper prefix, KUnit control, or
  export class changes.
* Poll wait, bitmap, descriptor, file, waitqueue, task, signal, time, restart,
  or poll-list layouts change.
* Accuracy, validation, deadline, wait capacity, registration, wake, removal,
  select traversal, readiness, busy-poll, sleep, timeout, restart, chunk,
  output, or release policy changes.
* A retained task, time, signal, schedule, waitqueue, file, page, descriptor,
  RCU, user-access, bitmap, signal-mask, poll-list, or restart boundary
  changes.
* Native, fallback, KUnit, adjacent, diagnostic, startup, ABI, object,
  disassembly, static, or gate evidence changes.

Exit condition
--------------

Exit condition: Remove a row when Rust can own the named layout, allocation,
reference, waitqueue, descriptor, signal, time, restart, user access, output,
or fallback body without an opaque projection or unguarded shared access.

This package exits only when Native, KASAN Native, KCSAN, PREEMPT_RT, and
Production directly define all five entries, preserve the two ordinary and
three unexported direct classes, and keep all 11 bridges unexported.

All five native classes retain exactly 60 helpers in C and complete Fallback,
non-direct KASAN, and C-only implementations.
They pass the symbol, disassembly, ABI, focused, adjacent, documentation,
lint, and startup gates.
