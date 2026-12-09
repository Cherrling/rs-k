.. SPDX-License-Identifier: GPL-2.0

Wave 6 stage J checkpoint
=========================

Scope
-----

Stage J moves user namespaces, namespace unshare and setns operations,
capability transitions, keyring links, seccomp filters, and syscall audit
state into native Rust.

The stage contains six mandatory production packages. Each package defines
its selected production entries directly in Rust and retains a complete C
fallback and a C-only configuration.

Package record
--------------

.. list-table::
   :header-rows: 1

   * - Order
     - Package
     - Commit
   * - J1
     - ``user-namespace-state``
     - ``ed30f7de614f``
   * - J2
     - ``unshare-setns-state``
     - ``a4b28b1f3554``
   * - J3
     - ``capability-transition-state``
     - ``a6d87ad89a6a``
   * - J4
     - ``keyring-link-state``
     - ``36d6c3660951``
   * - J5
     - ``seccomp-filter-state``
     - ``1017e7dc8ef0``
   * - J6
     - ``audit-syscall-state``
     - ``55b1826d26aa``

Rust ownership
--------------

Rust owns these production decisions:

* User namespace creation admission, quota and chroot checks, identity
  publication, credential conversion, delayed release, and owner lookup.
* Unshare flag implications, filesystem and file-table preparation,
  credential and namespace-proxy preparation, commit order, and cleanup.
* Setns target classification, flag validation, PID and namespace reference
  lifetime, installation order, credential commit, and failure unwind.
* Capability subset and ambient admission, file-capability transition,
  set-user-ID fixup, ptrace downgrade, securebits, and audit selection.
* Keyring clear, link, move, and unlink admission, KEEP handling, exclusive
  conflict selection, and reference unwind.
* Seccomp operation admission, filter and listener publication, thread
  synchronization, action priority, errno truncation, trace recheck, and skip
  selection.
* Syscall audit context admission, state selection, dummy and audit daemon
  decisions, entry publication, killed-tree handling, filter order, record
  selection, and context reset.

C retains the user namespace, credential, key, namespace proxy, seccomp,
filter, task, signal, audit context, tree, and reusable-state layouts. C also
retains reference and RCU operations, locks, allocation and release, user-copy
primitives, security and capability queries, keyring and associative-array
operations, BPF execution, signal and ptrace delivery, audit records, netlink
delivery, architecture primitives, and every fallback body.

Integrated runtime gate
-----------------------

The unified image used ``kunit.filter_glob=*_state``. The Native image
enabled all six Stage J suites. It also retained the Stage I and CMA
adjacency suites.

The table gives case counts for the six Stage J suites only. Each diagnostic
column describes one configuration at one CPU count.

.. list-table::
   :header-rows: 1

   * - Package
     - Native
     - Fallback
     - C-only
     - Each diagnostic
   * - ``user-namespace-state``
     - 4
     - 4
     - 3
     - 4
   * - ``unshare-setns-state``
     - 5
     - 5
     - 4
     - 5
   * - ``capability-transition-state``
     - 5
     - 4
     - 4
     - 5
   * - ``keyring-link-state``
     - 5
     - 4
     - 4
     - 5
   * - ``seccomp-filter-state``
     - 5
     - 4
     - 4
     - 5
   * - ``audit-syscall-state``
     - 6
     - 5
     - 5
     - 6
   * - Total per boot
     - 30
     - 26
     - 24
     - 30

The diagnostic configurations were KASAN, KCSAN, MGLRU, and PREEMPT_RT
with lockdep. Each configuration ran at SMP1 and SMP4.

.. list-table::
   :header-rows: 1

   * - Configuration
     - SMP1
     - SMP4
   * - Native
     - 30 pass
     - 30 pass
   * - Fallback
     - 26 pass
     - 26 pass
   * - C-only
     - 24 pass
     - 24 pass
   * - KASAN
     - 30 pass
     - 30 pass
   * - KCSAN
     - 30 pass
     - 30 pass
   * - MGLRU
     - 30 pass
     - 30 pass
   * - PREEMPT_RT with lockdep
     - 30 pass
     - 30 pass

The matrix used 14 KUnit boots. It selected 400 Stage J cases, passed all
400, and skipped none.

Fallback and C-only expose fewer native failure-control and state-observation
cases. KASAN, KCSAN, MGLRU, and PREEMPT_RT preserve the full Native case set.

KASAN reported no diagnostic. KCSAN reported no diagnostic and used
``nohz=off``. PREEMPT_RT enabled RCU lockdep checking and the lock dependency
validator. It reported no lock, RCU, atomic-sleep, or interrupt-context
diagnostic.

Adjacent security gate
----------------------

The final Native image ran cross-subsystem security suites at SMP4.

.. list-table::
   :header-rows: 1

   * - Suite
     - Result
   * - ``commoncap``
     - 7 pass
   * - ``cred_lifecycle``
     - 16 pass
   * - ``seccomp_filter_state``
     - 5 pass
   * - Total
     - 28 pass

The adjacent runs reported no failure, KASAN report, KCSAN report, lock
diagnostic, Oops, or unexpected panic.

Focused package gate
--------------------

Each package also ran its own focused matrix before this integrated gate.
As the final Stage J package, syscall audit passed 80 focused cases across
seven configurations with no failures or skips. Native, KASAN, KCSAN, MGLRU,
and PREEMPT_RT passed six cases at SMP1 and SMP4. Fallback and C-only passed
five behavior cases at each CPU count.

Production and ABI gate
-----------------------

Production SMP1 and SMP4 completed the vfork probe with
``VFORK_PROBE_EXIT=0``. Production has ``CONFIG_KUNIT=n`` and contains no
Stage J suite registration or test-control symbol.

.. list-table::
   :header-rows: 1

   * - Package
     - Production entries
     - Helpers
   * - ``user-namespace-state``
     - 9
     - 57
   * - ``unshare-setns-state``
     - 7
     - 60
   * - ``capability-transition-state``
     - 4
     - 24
   * - ``keyring-link-state``
     - 4
     - 6
   * - ``seccomp-filter-state``
     - 4
     - 42
   * - ``audit-syscall-state``
     - 2
     - 20
   * - Total
     - 30
     - 209

Native ``rust/kernel.o`` defines all 30 production entries. The C object that
owns each subsystem defines the declared helpers in Native images. Fallback
and C-only retain the original production control flow and define no package
helper. A Fallback Rust image contains no selected package production entry.

No Stage J production, helper, test-control, or test-suite symbol is
exported. No selected production entry forwards to a same-named C body in a
Native configuration.

The six Rust files pass rustfmt. The new C interfaces and tests pass
clang-format. Clippy, Rustdoc, and the Rust Sphinx subset pass. Strict
checkpatch reports zero errors, warnings, and checks for the package and gate
changes. ``git diff --check`` passes.

Gate decision
-------------

Stage J passes. All six packages are complete.

The six Stage J suites passed all 400 selected cases across the 14-boot
matrix. The SMP4 adjacent security matrix passed all 28 cases. Production
SMP1 and SMP4 passed the vfork probe.

Wave 6 progress is now 24 completed mandatory packages and four completed
stage gates. Stage K may start with ``iov-iter-state``.
