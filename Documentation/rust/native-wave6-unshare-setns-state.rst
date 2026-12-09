.. SPDX-License-Identifier: GPL-2.0

Native unshare and setns state
==============================

Scope
-----

This package moves high-level namespace unshare and setns state into native
Rust. It is the second production package in Stage J of Wave 6.

The package adds ``CONFIG_RUST_UNSHARE_SETNS_STATE`` as a Rust suboption.
The option depends on the native user namespace and namespace proxy
packages and on ``CONFIG_USER_NS``. It defaults to enabled. The complete C
implementation remains available when the option is disabled or Rust is
unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``ksys_unshare()``.
* ``check_setns_flags()``.
* ``prepare_nsset()``.
* ``validate_nsset()``.
* ``commit_nsset()``.
* ``put_nsset()``.
* ``ksys_setns()``.

The C unshare syscall shell calls the Rust entry. The C setns syscall shell
checks the file descriptor and then calls the Rust entry with one live file
reference.

Rust ownership
--------------

Rust owns these production decisions:

* Unshare flag implications, filesystem-state validation, and admission.
* Filesystem and file-table preparation order and failure unwind.
* User namespace credential preparation and namespace proxy preparation.
* Credential ucount conversion before commit.
* Semaphore, shared memory, filesystem, namespace proxy, file-table, and
  credential commit order.
* Perf namespace notification and final resource release.
* Setns flag validation and proc-namespace or pidfd target selection.
* Setns proxy, credential, and optional filesystem copy preparation.
* Target PID lookup, access validation, namespace reference snapshot, and
  reference release.
* Namespace installation order and target namespace error selection.
* Credential, filesystem, IPC, time namespace, namespace proxy, and perf
  namespace commit order.
* Setns cleanup and failure-injection and test-observation state.

Every selected production entry has a Rust function body. No C helper
forwards a selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Process, credential, filesystem, file-table, namespace proxy, namespace,
  PID, mount, user, UTS, IPC, cgroup, network, and time namespace layouts.
* The syscall and fd ABI shells.
* Task, RCU, and namespace locking.
* Namespace proxy construction, copying, publication, and release.
* Namespace copy and install callbacks.
* Capability and ptrace checks.
* Credential, filesystem, file-table, PID namespace, and user namespace
  reference operations.
* Semaphore, shared memory, time namespace, and perf namespace callbacks.
* The complete C fallback.

The package uses 60 narrow C helpers. Each helper exposes one compile-time
flag query, layout snapshot or publication, reference operation, allocation
or free, lock or callback wrapper, or namespace conversion.

State behavior
--------------

Unshare first applies the existing flag dependencies. A user namespace
request also unshares the thread group and filesystem state. A VM request
adds shared signal handlers. A signal-handler request adds a shared thread
group. Empty mount namespace and mount namespace requests add the filesystem
unshare.

Rust checks the filesystem warning condition before flag admission. It then
prepares the filesystem copy, file-table copy, user namespace credential,
and namespace proxy in the original order. A credential with a new user
namespace receives its ucount conversion before any state is committed.

Commit follows the original semaphore and IPC, filesystem, namespace proxy,
file table, and credential order. The namespace proxy transfer occurs before
the file-table publication. Credential transfer is last. Perf namespace
notification follows the complete commit sequence. Rust releases detached
old filesystem and file-table state and any uncommitted resources during
final cleanup.

Setns first classifies the file as a proc namespace file or pidfd. A proc
namespace request takes the namespace type from the file and rejects a
conflicting explicit flag. A pidfd request validates the complete requested
flag set against the namespace types built in this kernel.

Rust creates the temporary namespace proxy before preparing the credential.
A new user namespace uses an uncommitted credential. Other requests borrow
the current credential. A mount-only request borrows the current filesystem
state. A request with mount and other namespace types copies the filesystem
state.

For a pidfd target, Rust snapshots the target namespace proxy under RCU and
the task lock. It acquires PID and user namespace references before leaving
RCU. A missing target task or missing target namespace proxy returns
``ESRCH``. An inaccessible task returns ``EPERM``. A missing active PID
namespace returns ``ESRCH``.

Installation inspects user, mount, UTS, IPC, PID, cgroup, network, and time
namespaces in the original order. The first error stops later installation.
Every snapshot reference remains live until installation validation
finishes.

Commit is the point of no return. Rust commits a new credential first. It
then updates the filesystem root and working directory, exits the old IPC
semaphore state, commits time namespace offsets, and switches the namespace
proxy. Perf namespace notification follows the switch. Cleanup releases any
remaining borrowed or detached state.

Failure behavior
----------------

The test controls can inject failures at 29 setns and unshare stages.
Runtime setns tests drive every safe stage through real proc-namespace
entry. Runtime unshare tests drive entry, flag, filesystem, file-table, and
namespace proxy failure. Native stage simulation covers commit and cleanup
stages that must not be interrupted after partial publication.

A filesystem preparation failure releases no prepared resource. A
file-table failure releases the filesystem copy. A user namespace or
namespace proxy failure releases every earlier resource. A ucount failure
also releases the prepared namespace proxy. Every credential, namespace
proxy, and file-table object retains one owner on every error path.

A failed setns preparation releases the namespace proxy, credential, and
optional filesystem copy. A failed target lookup releases every acquired
target reference. A failed namespace installation leaves the current task
namespace proxy and credential unchanged. Rust performs normal cleanup on
both successful and failed validation.

Focused tests
-------------

``CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST`` adds the
``unshare_setns_state`` suite. The behavior cases run with the native Rust
and C implementations.

The suite covers:

* Setns flag rejection and unshare no-op behavior.
* A real mount namespace unshare and proxy replacement.
* A real UTS namespace file setns between two tasks.
* Four concurrent setns workers against one target namespace.
* Native failure controls, stage observation, and all 29 simulated stages.

Native configurations run five cases. Fallback and C-only configurations
run four behavior cases.

ABI behavior
------------

All seven production entries remain unexported. The 60 helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by
``CONFIG_RUST_UNSHARE_SETNS_STATE=n``.

The unshare and setns syscall numbers, argument widths, fd handling, return
types, error codes, namespace reference contracts, and namespace proxy
publication contract remain unchanged.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* A process, credential, filesystem, file-table, namespace proxy, or
  namespace layout changes.
* Unshare flag dependencies, preparation order, commit order, or unwind
  order changes.
* Setns file classification, supported namespace flags, target snapshot, or
  access checks change.
* Namespace installation order or snapshot reference lifetime changes.
* The point of no return, proxy publication, or perf notification changes.
* A production or test symbol becomes newly exported.
* A helper starts selecting admission, ordering preparation or commit,
  choosing a target, or forwarding a production entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-09.

* Native, Fallback, C-only, KASAN, KCSAN, MGLRU, PREEMPT_RT with lockdep,
  and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 66 cases with no failures or skips.
* Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed five cases on SMP1 and
  five cases on SMP4.
* Fallback and C-only passed four behavior cases on SMP1 and four behavior
  cases on SMP4.
* The SMP4 adjacent runs passed the unshare and setns, user namespace,
  namespace proxy lifecycle, mount namespace, and credential lifecycle
  suites.
* No focused or adjacent run reported a ``BUG``, ``WARNING:``, KASAN or
  KCSAN report, lock dependency diagnosis, Oops, or unexpected panic.
* Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.
* Native ``rust/kernel.o`` defines all seven production entries. Native
  configurations retain the 60 helpers in ``kernel/fork.o`` and
  ``kernel/nsproxy.o``. The setns syscall shell directly relocates to the
  Rust entry.
* Fallback and C-only retain the original C path and define no package
  helper. The Fallback Rust image defines no package production entry.
* ``vmlinux.symvers`` contains no package production entry, helper, test
  control, or test suite.
* Rustfmt, Clippy, Rustdoc, clang-format on the new C interfaces, and
  ``git diff --check`` passed. Strict checkpatch passed after ignoring its
  generic new-file prompt. ``MAINTAINERS`` covers the new files. The Rust
  Sphinx target passed with existing warnings outside this package.
