.. SPDX-License-Identifier: GPL-2.0

Native keyring link state
=========================

Scope
-----

This package moves the keyring link, unlink, move, and clear control
operations into native Rust. It is the fourth production package in Stage J
of Wave 6.

The package adds ``CONFIG_RUST_KEYRING_LINK_STATE`` as a Rust suboption. The
option depends on keyrings and the native capability transition package. It
defaults to enabled. The complete C implementation remains available when the
option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``keyctl_keyring_clear()``.
* ``keyctl_keyring_link()``.
* ``keyctl_keyring_move()``.
* ``keyctl_keyring_unlink()``.

The 64-bit and compat key control syscall shells call these entries. Rust owns
the operation order, KEEP-state admission, administrative clear fallback,
exclusive move admission, reference unwind, and return selection.

Rust ownership
--------------

Rust owns these production decisions:

* Keyring and key lookup order for each operation.
* The original error retained while an administrative clear override is
  attempted.
* The ``KEY_FLAG_ROOT_CAN_CLEAR`` check after the override lookup.
* The ``KEY_FLAG_KEEP`` rejection for clear.
* The both-keys KEEP rejection for unlink.
* ``KEYCTL_MOVE_EXCL`` flag admission and passing.
* The no-op result when a move names the same source and destination keyring.
* Reference release in reverse lookup order.
* Failure-injection and test-observation state.

Every selected production entry has a Rust function body. No C helper forwards
a selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Key and keyring layouts.
* User key lookup and possession propagation.
* Key permission and LSM checks.
* Key reference acquisition and release.
* Keyring semaphores and link serialization.
* Associative-array edit construction, cycle detection, cancellation, and
  application.
* Per-user key quota reservation and release.
* Key notification publication.
* Capability administration queries.
* Complete C fallback.

The package uses six narrow C helpers. Each helper exposes one lookup,
reference release, retained flag query, or administrative capability query.

Clear
-----

Clear first looks up the target with create and write permission. If that
lookup fails, an administrator retries with the system-administrator override.
The retry does not replace the original error unless the target grants the
special root-clear flag and the clear itself succeeds.

A target with ``KEY_FLAG_KEEP`` returns ``EPERM``. Otherwise Rust calls the
retained keyring clear primitive. C holds the keyring write lock while it
cancels or applies the associative-array clear, posts the clear notification,
and resets the keyring data length.

Link and unlink
---------------

Link looks up the destination keyring with write permission before it looks
up the key with link permission. A failure releases every reference acquired
so far. Rust then calls the retained link primitive, which serializes nested
keyring links, checks restrictions and cycles, reserves quota, replaces a
matching dead leaf, publishes the new link, and posts a notification.

Unlink looks up the destination keyring with write permission and the key with
partial lookup and unlink permission. The operation returns ``EPERM`` only
when both objects have ``KEY_FLAG_KEEP``. The retained unlink primitive checks
the keyring type, takes the write lock, builds an associative-array deletion,
applies it, posts the unlink notification, and releases the link quota.

Move
----

Rust rejects flags outside ``KEYCTL_MOVE_EXCL`` before any lookup. It then
looks up the key, source keyring, and destination keyring in the original
order.

The retained move primitive returns success before locking when source and
destination are the same keyring. Otherwise it takes both keyring locks in
address order, serializes keyring-to-keyring links, reserves the destination
quota, and checks both the destination restriction and cycle state. The
``KEYCTL_MOVE_EXCL`` flag returns ``EEXIST`` when the destination already has
a matching dead leaf. A successful operation removes the source link before
publishing the destination link. Every error cancels both pending edits and
releases both locks.

Failure behavior
----------------

The native test controls observe 24 clear, link, unlink, and move stages. Each
stage can simulate an ``ENOMEM`` failure and record whether the operation
reached it.

Real entry failures release acquired key references in reverse lookup order.
Tests also verify that repeated link replaces an existing entry, repeated
unlink returns ``ENOENT``, exclusive move preserves both rings on conflict,
and KEEP rules leave both the ring and key state unchanged.

Focused tests
-------------

``CONFIG_KEYRING_LINK_STATE_KUNIT_TEST`` adds the
``keyring_link_state`` suite. The behavior cases run with the native Rust and
C implementations.

The suite covers:

* Link insertion, replacement, unlink, and clear.
* Cross-keyring move, same-keyring move, exclusive conflict, and bad flags.
* Clear and unlink KEEP rejection and non-holding cleanup.
* Four concurrent tasks performing independent link, move, and clear
  operations.
* Native failure controls and all 24 simulated stages.

Native configurations run five cases. Fallback and C-only configurations run
four behavior cases.

ABI behavior
------------

All four production entries remain unexported. The six helpers, Rust test
controls, and KUnit suite also remain unexported. Existing ordinary
``EXPORT_SYMBOL`` declarations for ``key_link()``, ``key_unlink()``,
``key_move()``, and ``keyring_clear()`` remain in C with their original class.

The key serial ABI, keyctl command ABI, lookup and permission order, error
precedence, quota behavior, notifications, LSM callbacks, and syscall-visible
return values remain unchanged.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* A key, keyring, associative-array, or keyctl layout changes.
* User lookup, possession propagation, permission, or LSM policy changes.
* KEEP or root-clear admission changes.
* Link, unlink, move, or clear lookup order changes.
* Keyring lock order, cycle detection, quota, or notification order changes.
* ``KEYCTL_MOVE_EXCL`` behavior or error precedence changes.
* A production or test symbol becomes newly exported.
* A helper starts selecting an operation order or forwarding a production
  entry to C.
* A fallback or C-only caller starts to use a native state symbol.

Validation record
-----------------

The package passed the following validation on 2026-12-09.

* Native, Fallback, C-only, KASAN, KCSAN, MGLRU, PREEMPT_RT with lockdep,
  and Production passed ``LLVM=1 W=1`` builds.
* The 16 focused boots passed 66 cases with no failures or skips.
* Native, KASAN, KCSAN, MGLRU, and PREEMPT_RT passed five cases on SMP1 and
  five cases on SMP4.
* Fallback and C-only passed four behavior cases on SMP1 and four behavior
  cases on SMP4.
* The SMP4 adjacent runs passed common capability, credential lifecycle,
  capability transition, user namespace, and unshare and setns suites with
  37 cases.
* No focused or adjacent run reported a ``BUG``, ``WARNING:``, KASAN or
  KCSAN report, lock dependency diagnosis, Oops, or unexpected panic.
* Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.
* Native ``rust/kernel.o`` defines all four production entries.
  ``security/keys/keyctl.o`` defines the six helpers, and the four C
  production bodies are absent.
* Fallback and C-only retain the original C path and define no package
  helper. The Fallback Rust image defines no package production entry.
  Production contains no package test control.
* ``vmlinux.symvers`` contains no package production entry, helper, test
  control, or test suite. The lower-level link, unlink, move, and clear
  primitives retain ordinary ``EXPORT_SYMBOL`` records.
* A proprietary external module linked the four unchanged ordinary exports.
* Reverse disassembly shows that the native entries call the narrow helpers
  and retained lower-level operations rather than a same-name C body.
* Rustfmt, Clippy, Rustdoc, clang-format on the new C interfaces, and
  ``git diff --check`` pass. ``MAINTAINERS`` covers the new files. The Rust
  Sphinx target passes with existing warnings outside this package.
