.. SPDX-License-Identifier: GPL-2.0

Wave 4 stage A checkpoint
=========================

Scope
-----

Stage A moves the process-runtime control path into Rust. It starts with task
construction and ends with the irreversible exec transition. The stage covers
task publication, exit ordering, cgroup release, ptrace stop and continue,
signal delivery, and exec commit.

The baseline is ``78251788d7f4c820c9851c7785591f2267d7f007``. Each package
adds one native production entry and keeps a complete C implementation for the
fallback and C-only configurations.

Package record
--------------

================  ============================  ==========================================
Order             Package                       Commit
================  ============================  ==========================================
A1                ``task-fork-control``         ``ebf6902728b0``
A2                ``task-fork-publication``     ``30e4931bab33``
A3                ``task-exit-orchestration``   ``c27bc8fb685f``
A4                ``cgroup-exit-sequence``      ``e4e9fc996616``
A5                ``ptrace-stop-continue``      ``65b764e9a88b``
A6                ``signal-delivery-loop``      ``7e89bade87a7``
A7                ``execve-transition``         ``b059f6ee9447``
================  ============================  ==========================================

Rust now owns these production decisions:

* Task construction, copy-policy selection, rollback order, and fork
  publication.
* Scheduler activation and task-state publication.
* Exit notification, signal, cgroup, and terminal task handoff order.
* Ptrace stop, attach, continue, and wakeup transitions.
* Pending-signal selection and native delivery order.
* Exec point-of-no-return, credential handoff, mm publication, security
  commit, dumpability, and interpreter-fd ownership.

C retains shared layouts, architecture entry and return sequences, scheduler
and lock primitives, RCU and waitqueue operations, signal queues, PID and
cgroup data structures, cred and namespace primitives, address-space
publication primitives, security callbacks, and file-release operations.

Integrated runtime gate
-----------------------

The final native all-suite image ran all 31 top-level KUnit suites at SMP4 and
SMP1. All Stage A suites passed in both configurations:

====================  ===========  ===========  ===========
Suite                 SMP4 result  SMP1 result  Total cases
====================  ===========  ===========  ===========
fork-control          6 of 6       6 of 6       6
fork-publication      4 of 4       3 of 4       4
exit-orchestration    2 of 2       2 of 2       2
cgroup-exit           3 of 3       3 of 3       3
ptrace                4 of 4       4 of 4       4
signal-delivery       8 of 8       8 of 8       8
exec-transition       8 of 8       8 of 8       8
====================  ===========  ===========  ===========

The SMP1 fork-publication skip is the expected CPU-count guard. SMP4 passed
all 31 top-level suites. SMP1 had only the existing
``tcp_v4_receive_entry`` listener and request-retransmit ordering failures.
The isolated TCP suite passed 8 of 8, so those failures do not block Stage A.

Diagnostic matrix
-----------------

The Stage A exec package ran the complete final matrix after its last code
change:

================  ==============================  =======  =======
Configuration     Features                        SMP4     SMP1
================  ==============================  =======  =======
Native            PREEMPT_RT, Rust entry          8 of 8   8 of 8
C fallback        Rust enabled, C entry           3 of 3   3 of 3
C-only            ``CONFIG_RUST=n``               3 of 3   3 of 3
KASAN             Rust entry, generic KASAN       8 of 8   8 of 8
Lockdep           PREEMPT_RT, PROVE_LOCKING       8 of 8   8 of 8
================  ==============================  =======  =======

The production image disables the exec KUnit test. Its ``W=1`` build has no
warnings, and its boot reaches only the expected missing-root-filesystem
panic. Production Rust defines ``begin_new_exec``. Native ``fs/exec.o`` keeps
the primitive helpers and an undefined production reference. Fallback and
C-only ``fs/exec.o`` define the C entry. Helper and test symbols remain
unexported.

Static gate
-----------

The final staged A7 tree passed strict checkpatch, focused Rustfmt,
changed-hunk clang-format, Rustdoc, focused Sphinx, ``git diff --check``, and
the production ``W=1`` build. The only Sphinx warning is the existing unknown
``../process/kernel-docs`` reference.

Cross-package invariants
------------------------

The integrated matrix checks these Stage A contracts:

* A task becomes visible only after its PID, scheduler, cgroup, namespace, and
  tracing relationships are coherent.
* Exit removes runnable state before terminal publication and releases cgroup,
  signal, ptrace, and mm state in their established order.
* Ptrace stop and continue preserve signal ownership and task-state ordering.
* Signal delivery commits pending state before task wakeup and user delivery.
* Exec sets point-of-no-return before destructive task changes and releases
  exec locks according to the last committed stage.
* Fallback and C-only builds retain complete historical behavior.

Gate decision
-------------

Stage A passes. All seven packages are complete, the integrated SMP4 and SMP1
runtime suites pass their Stage A cases, and no Stage A package remains
pending in the roadmap.

Stage B may start with ``fair-enqueue-state``. Stage B must preserve the task
state and wakeup contracts recorded here.
