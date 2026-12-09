.. SPDX-License-Identifier: GPL-2.0

Native capability transition state
==================================

Scope
-----

This package moves capability set replacement, exec credential construction,
set-user-ID fixup, and process-control capability transitions into native
Rust. It is the third production package in Stage J of Wave 6.

The package adds ``CONFIG_RUST_CAPABILITY_TRANSITION_STATE`` as a Rust
suboption. The option depends on the native unshare and setns package and on
the LSM security core. It defaults to enabled. The complete C implementation
remains available when the option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``cap_capset()``.
* ``cap_bprm_creds_from_file()``.
* ``cap_task_fix_setuid()``.
* ``cap_task_prctl()``.

Rust owns every admission decision and state change in these entries after
the C layout and subsystem helpers return their inputs.

Rust ownership
--------------

Rust owns these production decisions:

* Inheritable-set admission when the current task lacks ``CAP_SETPCAP``.
* Inheritable, permitted, and effective subset checks for capset.
* Ambient masking after capset and the ambient invariant check.
* File-capability combination with the bounding and inheritable sets.
* Privileged-root and set-user-ID root capability combination.
* Exec identity-change detection, ptrace downgrade, and setuid reset.
* Exec ambient cancellation, permitted and effective publication, and the
  secure-exec result.
* Exec securebits cleanup and non-root capability audit admission.
* Set-user-ID and filesystem-user-ID capability fixup.
* Bounding-set read and drop operations.
* Securebits, keep-caps, and ambient-capability prctl state transitions.
* Credential preparation, mutation, commit, and error return selection.
* Failure-injection and test-observation state.

Every selected production entry has a Rust function body. No C helper
forwards a selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Credential, task, executable, capability, identity, securebits, and prctl
  layouts.
* Credential allocation, copy, commit, and abort.
* File capability parsing, VFS capability decoding, id mapping, and on-disk
  validation.
* Namespace capability checks and ptrace capability checks.
* Capability audit, mixed setuid and file capability diagnosis, and
  invariant diagnosis.
* Personality, signal, namespace, and related subsystem callbacks.
* LSM hook registration and the complete C fallback.

The package uses 24 narrow C helpers. Each helper exposes one layout
snapshot or publication, identity or capability conversion, permission
query, credential allocation or commit, file-capability input, or diagnostic
callback.

Capability set replacement
--------------------------

Capset first applies the traditional inheritable restriction when the
current task lacks ``CAP_SETPCAP``. An inheritable set outside the union of
the current inheritable and permitted sets returns ``EPERM``.

The inheritable set must also be a subset of the current inheritable and
bounding sets. The new permitted set cannot add a capability outside the
current permitted set. The new effective set must be a subset of the new
permitted set.

After admission, Rust replaces the effective, permitted, and inheritable
sets. It intersects ambient capabilities with both the new permitted and
new inheritable sets. A broken ambient invariant returns ``EINVAL`` and emits
the retained diagnostic.

Exec credential construction
----------------------------

Exec first rejects a current ambient invariant failure. C decodes the file
capability xattr and returns the file effective bit, revision state, and
permitted and inheritable masks. Rust then computes the proposed permitted
set:

``pP' = (pB & fP) | (pI & fI)``

An effective file-capability request with a file permitted capability
outside the computed permitted set returns ``EPERM``.

Rust applies the privileged-root transition when securebits permit it.
Mixed setuid-root and file-capability use keeps file capabilities and emits
the retained warning. A real or effective root identity combines the old
bounding and inheritable sets. An effective root identity also sets the file
effective transition bit.

A gained permitted set clears dangerous personality flags. An identity
change or capability gain then checks ptrace safety. An unsafe trace,
``NO_NEW_PRIVS``, or missing ``CAP_SETUID`` can reset the effective ids and
intersects permitted capabilities with the old set.

Rust publishes the resulting real, effective, saved, and filesystem user
ids, and the real, effective, saved, and filesystem group ids. File
capabilities or an identity change cancel ambient capabilities. Rust then
adds ambient capabilities to the permitted set and selects effective
capabilities from the file effective state.

Non-root capability growth selects the capability audit callback. Securebits
clear ``SECURE_KEEP_CAPS`` before the final invariant and secure-exec checks.

Set-user-ID fixup
-----------------

The set-user-ID fixup handles real, effective, and saved uid changes unless
``SECURE_NO_SETUID_FIXUP`` is set. A transition away from all root identities
clears permitted and effective capabilities unless ``SECURE_KEEP_CAPS`` is
set. It always clears ambient capabilities. Effective capability is cleared
when the old effective uid is root and the new effective uid is not root.
The permitted set becomes effective on the transition to root.

The filesystem uid fixup drops the filesystem capability mask on transition
away from root and raises permitted filesystem capabilities on transition to
root.

Process-control transitions
---------------------------

The process-control entry owns bounding-set read and drop, securebits,
keep-caps, and ambient-capability operations.

A bounding-set drop requires ``CAP_SETPCAP`` and a valid capability. Securebit
changes enforce locked bits, unsupported bits, and the unprivileged bits
available without ``CAP_SETPCAP``. Keep-caps changes reject values outside
zero and one and locked transitions.

Ambient clear-all rejects nonzero remaining arguments. Ambient raise and
lower require a valid capability. Raise also requires the capability in both
permitted and inheritable sets and requires
``SECURE_NO_CAP_AMBIENT_RAISE`` to be clear.

Every mutating operation prepares a private credential and commits it only
after all admission checks pass. Read operations and unknown options do not
allocate a credential.

Failure behavior
----------------

The native test controls observe 31 capset, exec, setuid, and prctl stages.
Each stage can simulate an ``ENOMEM`` failure and record whether the entry
reached it.

Behavior tests use private uncommitted credentials and abort them after the
test. They do not leave task capability state changed. Four workers run 128
independent transitions each in the concurrency case.

Focused tests
-------------

``CONFIG_CAPABILITY_TRANSITION_STATE_KUNIT_TEST`` adds the
``capability_transition_state`` suite. The behavior cases run with the native
Rust and C implementations.

The suite covers:

* Capset admission, subset rejection, ambient masking, and successful
  replacement.
* Set-user-ID and filesystem-user-ID capability fixup.
* Bounding-set, securebits, keep-caps, and ambient prctl reads and rejection.
* Four concurrent tasks performing independent credential transitions.
* Native failure controls and all 31 simulated stages.

Native configurations run five cases. Fallback and C-only configurations
run four behavior cases.

ABI behavior
------------

All four production entries remain unexported. The 24 helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by
``CONFIG_RUST_CAPABILITY_TRANSITION_STATE=n``.

The LSM hook signatures, capability set layout, identity layout, securebits
layout, error precedence, audit semantics, and syscall-visible prctl return
values remain unchanged.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* A credential, task, executable, capability, identity, securebits, or prctl
  layout changes.
* Capset admission, ambient masking, or publication order changes.
* File-capability combination, privileged-root handling, identity downgrade,
  ambient cancellation, or secure-exec selection changes.
* Set-user-ID or filesystem-user-ID fixup policy changes.
* Bounding-set, securebits, keep-caps, or ambient admission changes.
* Credential prepare, commit, or abort ownership changes.
* A production or test symbol becomes newly exported.
* A helper starts selecting admission, ordering a transition, or forwarding
  a production entry to C.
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
* The SMP4 adjacent runs passed the common capability, credential lifecycle,
  exec loader, kernel clone, restartable-sequence, user namespace, and
  unshare and setns suites.
* No focused or adjacent run reported a ``BUG``, ``WARNING:``, KASAN or
  KCSAN report, lock dependency diagnosis, Oops, or unexpected panic.
* Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.
* Native ``rust/kernel.o`` defines all four production entries.
  ``security/commoncap.o`` defines the 24 helpers.
* Fallback and C-only retain the original C path and define no package
  helper. The Fallback Rust image defines no package production entry.
* ``vmlinux.symvers`` contains no package production entry, helper, test
  control, or test suite.
* Rustfmt, Clippy, Rustdoc, clang-format on the new C interfaces, and
  ``git diff --check`` pass. Strict checkpatch passes after ignoring its
  generic new-file prompt. ``MAINTAINERS`` covers the new files. The Rust
  Sphinx target passes with existing warnings outside this package.
