.. SPDX-License-Identifier: GPL-2.0

Native writeback work state
===========================

Scope
-----

This package moves writeback work selection, completion, execution order,
running state, background starts, flusher wakeups, and inode-sync error
entries into native Rust. It is the sixth package in Stage L of Wave 6.

The package adds ``CONFIG_RUST_WRITEBACK_IO_STATE`` as a Rust suboption. The
option depends on Rust and the native dirty-inode selector. The complete C
implementation remains available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``finish_writeback_work()``.
* ``get_next_work_item()``.
* ``wb_do_writeback()``.
* ``wb_workfn()``.
* ``wb_start_writeback()``.
* ``wb_start_background_writeback()``.
* ``wb_wait_for_completion()``.
* ``wakeup_flusher_threads_bdi()``.
* ``wakeup_flusher_threads()``.
* ``write_inode_now()``.
* ``sync_inode_metadata()``.

Rust owns FIFO work removal, completion publication, auto-free ordering, the
work running bit, explicit work draining, start-all admission, the start-all
reason, background wakeup, BDI and global writeback wakeup traversal, worker
rescue selection, periodic delayed wakeup, and inode writeback error
propagation.

C retains writeback, inode, superblock, work, completion, and backing-device
layouts. C also retains intrusive lists, work and inode locks, workqueue
primitives, RCU traversal, page and inode writeback execution, dirty
thresholds, inode callbacks, accounting, tracing, and the complete fallback.

The package uses 44 narrow C helpers. Each helper exposes one layout or field
access, list operation, lock operation, state bit, RCU critical section,
workqueue wakeup, trace event, work execution pass, threshold check, or error
conversion. A helper must not choose the work policy order, remove a queued
work item, publish completion, or forward a production entry to C.

Work completion
---------------

Rust removes queued work in FIFO order while holding the IRQ-safe work-list
lock. It traces the work before execution and publishes completion after the C
writeback pass returns.

Completion decrement and wakeup are separate Rust decisions. An auto-freed work
item is released before the completion pointer is dereferenced. The completion
wait entry drops the initial count and waits until every attached work item
finishes.

Worker execution
----------------

The worker traces its BDI name, selects the normal or rescue path, and keeps the
normal path active until the work list is empty.

Rust sets the running bit around explicit and policy-generated writeback. The
pass executes all queued explicit work, then checks start-all, dontcache,
periodic, and background work in the original order.

After a pass, Rust schedules an immediate wakeup for remaining queued work. It
schedules a delayed wakeup only when dirty I/O remains and periodic writeback
is enabled.

Flusher wakeups
---------------

Rust starts all-dirty-page writeback only when dirty I/O exists and the
start-all bit was clear. The entry records the reason and wakes the worker
once.

BDI and global wakeups walk writeback and backing-device lists under RCU. The
global entry flushes the current plug before traversing the global BDI list.

Inode error entries
-------------------

Rust constructs ``writeback_control`` for immediate inode writeback and
metadata-only synchronization. It selects the sync mode, range, and write limit
before calling the retained inode writeback execution path.

The two entries preserve their ordinary export class. The other nine entries
remain unexported.

Focused tests
-------------

``CONFIG_WRITEBACK_IO_STATE_KUNIT_TEST`` adds the ``writeback_io_state``
suite. The common cases run with either the C or Rust implementation.

The suite covers:

* Immediate completion wait.
* Background start on a registered-state test writeback object.
* FIFO work draining, completion counts, and running-bit cleanup.
* Clean inode writeback and metadata synchronization.
* Empty BDI wakeup.
* Four concurrent workers with independent writeback objects.
* Native start-all admission and duplicate-start rejection.
* Native FIFO removal.
* Native completion decrement and final wakeup.
* Native explicit-work draining and policy order.

Native configurations run ten cases. Fallback and C-only configurations run
six behavior cases.

Validation
----------

Native, KASAN, KCSAN, and PREEMPT_RT with lockdep configurations pass ten
cases on SMP1 and SMP4. Fallback and C-only configurations pass six behavior
cases on both CPU counts.

The adjacent dirty-inode selector, folio writeback, page-cache, readahead, and
writeback-work suites pass seven, nine, fourteen, eight, and ten cases on SMP1
and SMP4.

Native ``rust/kernel.o`` defines all 11 entries. Native
``fs/fs-writeback.o`` defines none of them and retains all 44 helpers.
Fallback and C-only configurations retain the complete C implementation.

Production SMP1 and SMP4 load a Proprietary module that imports both ordinary
entries. Modpost rejects all nine unexported entries.

Review conditions
-----------------

Reopen the package if any of these conditions changes:

* A writeback, inode, superblock, work, completion, or backing-device layout
  changes.
* Work-list locking, FIFO removal, completion decrement, auto-free, or wakeup
  order changes.
* The running bit, start-all bit, reason, explicit-to-policy check order, or
  dirty delayed wakeup changes.
* BDI or global RCU traversal, plug flushing, or rescue selection changes.
* The inode sync mode, write limit, range, or error propagation changes.
* A production entry changes export class or module restriction.
* A helper starts selecting work policy or forwarding a production entry to C.
