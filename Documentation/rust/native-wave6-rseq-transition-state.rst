.. SPDX-License-Identifier: GPL-2.0

Native restartable-sequence transition state
============================================

Scope
-----

This package moves restartable-sequence registration policy into native
Rust. It is the sixth production package in Stage I of Wave 6.

The package adds ``CONFIG_RUST_RSEQ_TRANSITION_STATE`` as a Rust suboption.
The option depends on the native process-memory access package and
``CONFIG_RSEQ``. It defaults to enabled. The complete C implementation
remains available when the option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``rseq_transition_operation()``.
* ``rseq_register()``.
* ``rseq_unregister()``.
* ``rseq_reregister()``.
* ``rseq_length_valid()``.

The rseq syscall wrapper remains a C ABI shell. It enters the Rust
``rseq_transition_operation()`` entry for all register, unregister, and
re-registration requests.

Rust ownership
--------------

Rust owns these production decisions:

* Register, unregister, and re-registration dispatch order.
* Unknown flag and unregister flag validation.
* User-area access admission.
* Original 32-byte and extended ABI length validation.
* Original and allocator alignment validation.
* ABI version selection from extended length and generic IRQ entry support.
* Time-slice extension availability and default-enable selection.
* User-area field initialization order.
* Registration pointer, length, signature, version, and slice publication.
* Exit-to-user update activation.
* Registered-area lookup and mismatch result selection.
* User ID reset before task-state reset.
* Unrecoverable user-access signal selection.
* Registration reset order and failure-result conversion.
* Failure-injection and test-observation state.

Every selected production entry has a Rust function body. No C helper
forwards a selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* The rseq, rseq event, rseq ids, and task layouts.
* User rseq field initialization and reset.
* User-access fault regions.
* Signal delivery for the unrecoverable reset path.
* Generic IRQ entry and time-slice extension compile-time selection.
* The time-slice extension runtime static key.
* Task-state reset under IRQ protection.
* Exit-to-user event raising.
* The rseq syscall ABI wrapper.
* The complete C fallback.

The package uses fifteen narrow C helpers. Each helper exposes one current
task query, user-access operation, registration-field snapshot or
publication, signal operation, layout value, compile-time selection, or
runtime feature query.

State behavior
--------------

An unregister request enters the unregister path before unknown-flag
rejection, matching the original syscall. The unregister path rejects every
flag except ``RSEQ_FLAG_UNREGISTER``. It requires the exact registered user
pointer, length, and signature. A wrong pointer or length returns ``EINVAL``.
A wrong signature returns ``EPERM``.

An ordinary request rejects every flag except
``RSEQ_FLAG_SLICE_EXT_DEFAULT_ON``. If a registration already exists, Rust
checks whether the same pointer, length, and signature were supplied. A
matching request returns ``EBUSY``.

An unregistered area must contain at least 32 bytes. The original 32-byte
form requires 32-byte alignment. Extended forms require
``AT_RSEQ_ALIGN`` alignment and the full feature size.

Rust selects ABI version 2 only when generic IRQ entry support is enabled and
the registration length is greater than 32 bytes. Version 2 advertisements
the time-slice extension only when its runtime static key is enabled.

The user area is initialized before task state is published. Rust clears the
critical-section pointer and writes feature flags and IDs. Extended
registrations clear the time-slice control only when the feature is built.
The task registration pointer, length, and signature become visible before
the slice state and ABI version. Rust raises the exit-to-user update only
after all registration state is published.

Unregister resets user IDs before task state. A user-access fault selects the
original SIGSEGV termination path. Rust then clears the complete task rseq
state under the retained IRQ-protected C reset primitive.

Failure behavior
----------------

The test controls can inject failures at nine stages: syscall dispatch,
unregister flags, user-area access, user initialization, registration
publication, registration lookup, user ID reset, task-state reset, and
completion.

Failures before publication leave the task unregistered and permit a later
successful registration. Failures during unregister lookup or user ID reset
leave the original registration installed. A task-state reset failure occurs
after the real reset and returns ``ENOMEM`` with a clean unregistered state.

The native suite checks every simulated return and the failure count. It also
drives every safe production failure point and verifies successful
registration after recovery.

Focused tests
-------------

``CONFIG_RSEQ_TRANSITION_STATE_KUNIT_TEST`` adds the
``rseq_transition_state`` suite. The behavior cases run with the native Rust
and C implementations.

The suite covers:

* Registration, validation, user-area initialization, and unregistration.
* Re-registration with matching and mismatched arguments.
* Original 32-byte and extended 64-byte registrations.
* Unknown flags, short lengths, null areas, and misalignment.
* ABI version and time-slice feature advertisement.
* Native failure controls and recovery.
* Four concurrent tasks with separate registrations.

Native configurations run four cases. Fallback and C-only configurations run
three behavior cases.

ABI behavior
------------

The five production entries remain unexported. The fifteen helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by
``CONFIG_RUST_RSEQ_TRANSITION_STATE=n``.

The syscall number, argument order, return type, unregister precedence,
error codes, ABI version rules, time-slice flags, and user-area layout remain
unchanged.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* An rseq, rseq event, rseq ids, or task layout changes.
* Register, unregister, or re-registration dispatch order changes.
* ABI length, alignment, or version selection changes.
* Time-slice extension availability or flag rules change.
* User initialization, task publication, or exit-update order changes.
* User ID reset, fault signaling, or task reset order changes.
* A production or test symbol becomes exported.
* A helper starts selecting a version, validating flags, ordering a reset,
  or forwarding a production entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-09.

* Native, Fallback, C-only, KASAN, KCSAN, MGLRU, PREEMPT_RT with lockdep,
  and Production passed ``LLVM=1 W=1`` builds.
* The 14 focused boots passed 52 cases with no failures or skips.
* Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed four cases on SMP1 and
  four cases on SMP4.
* Fallback and C-only passed three behavior cases on SMP1 and three behavior
  cases on SMP4.
* Native, KASAN, and PREEMPT_RT exercised the time-slice extension feature.
  KCSAN and MGLRU exercised extended ABI registration with the feature
  disabled.
* Focused KCSAN runs used ``nohz=off``. No focused run reported a ``BUG``,
  ``WARNING:``, KASAN or KCSAN report, atomic-sleep report, lock dependency
  diagnosis, Oops, or unexpected panic.
* Production SMP1 and SMP4 reached the expected missing-root-filesystem
  panic with KUnit disabled and no initramfs.
* Native ``rust/kernel.o`` defines all five production entries.
  ``kernel/rseq.o`` defines the helpers and syscall wrappers. The rseq
  syscall wrappers directly call the Rust transition operation.
* Fallback and C-only retain the original C path and define no package
  helper. The Fallback Rust image defines no package production entry.
* ``Module.symvers`` contains no package production, helper, test-control, or
  test-suite export. The Production image contains no package test control.
* Rustfmt, Clippy, Rustdoc, clang-format on the new C interfaces,
  ``git diff --check``, and strict checkpatch passed. The Rust Sphinx target
  passed with existing warnings outside this package.
