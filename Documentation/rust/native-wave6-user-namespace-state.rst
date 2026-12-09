.. SPDX-License-Identifier: GPL-2.0

Native user namespace state
===========================

Scope
-----

This package moves user namespace creation, ownership, and delayed release
policy into native Rust. It is the first production package in Stage J of
Wave 6.

The package adds ``CONFIG_RUST_USER_NAMESPACE_STATE`` as a Rust suboption.
The option depends on the native restartable-sequence package and
``CONFIG_USER_NS``. It defaults to enabled. The complete C implementation
remains available when the option is disabled or Rust is unavailable.

Direct entries
--------------

Rust directly defines these production entries:

* ``create_user_ns()``.
* ``unshare_userns()``.
* ``__put_user_ns()``.
* ``user_namespace_release()``.
* ``userns_get()``.
* ``userns_put()``.
* ``userns_install()``.
* ``userns_owner()``.
* ``ns_get_owner()``.

Rust also supplies the delayed work callback and every callback in
``userns_operations``. The C credential preparation, credential commit, and
namespace-tree ABI remain the callers and storage owners.

Rust ownership
--------------

Rust owns these production decisions:

* Creation depth, quota, chroot, mapping, and security admission order.
* User namespace allocation, common initialization, and failure unwind.
* Parent, level, owner, and group publication.
* Work initialization and user namespace rlimit maxima.
* Parent flag inheritance and initial keyring state.
* Sysctl setup, credential namespace conversion, and tree publication order.
* Unshare credential preparation, transfer, and abort behavior.
* Delayed namespace removal, optional resource release, RCU publication, and
  recursive parent collection.
* Proc-namespace get, put, install, owner, and parent-owner selection.
* Failure-injection and test-observation state.

Every selected production entry has a Rust function body. No C helper
forwards a selected entry back to C.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* Random user namespace, credential, ucount, namespace, work, id-map, key,
  capability, and sysctl layouts.
* Credential and user namespace ucount accounting.
* Namespace state mutex, task credential RCU lookup, and namespace RCU free.
* User namespace cache and id-map allocation and release.
* Namespace-tree add, remove, and parent reference operations.
* Security, capability, credential, key, sysctl, and workqueue callbacks.
* The complete C fallback.

The package uses 57 narrow C helpers. Each helper exposes one layout
snapshot or publication, quota operation, policy query, allocation or free,
credential field operation, namespace-tree operation, workqueue operation,
or subsystem callback.

State behavior
--------------

Creation first snapshots the uncommitted credential. The parent depth limit
is 32. A deeper request returns ``ENOSPC``. Rust next acquires one
``UCOUNT_USER_NAMESPACES`` reservation from the parent and creator.

A failed quota acquisition returns ``ENOSPC``. A chrooted creator returns
``EPERM``. An owner or group without a mapping in the parent namespace also
returns ``EPERM``. The security hook runs before allocation and its exact
error is preserved.

After allocation, Rust publishes the creator's ``CAP_SETFCAP`` observation.
It calls common namespace initialization before any namespace identity is
installed. A common initialization error is returned after the correct
cache and quota unwind.

Rust publishes parent, level, owner, group, work callback, ucount limits,
quota set, inherited flags, and keyring state in the original order. Sysctl
setup follows keyring initialization. Credential conversion occurs only
after sysctl setup succeeds. Namespace-tree publication occurs after the
credential owns the namespace. The credential receives the creation
reference only after every initialization step succeeds.

Credential conversion resets securebits, capabilities, request-key
authorization, and the user namespace as one operation. The initial
namespace receives full permitted and effective capabilities and an empty
inheritable and ambient set. The creator observation remains separate from
the converted credential.

Final namespace release runs as delayed work. Rust removes the namespace
from the tree, releases id maps, binary-format state, sysctls, keys, common
state, and the RCU view in order. It then drops the namespace quota. In the
same work pass, Rust releases each parent whose final reference became zero.

Installation first rejects the current namespace. It then requires a single
thread, one filesystem user, and ``CAP_SYS_ADMIN`` in the target namespace.
Rust replaces the credential namespace reference and adjusts credential
ucounts only after all checks pass.

Owner lookup returns the immediate parent callback result. Parent owner
lookup walks the owner chain until it reaches the current user namespace.
A chain that leaves the current hierarchy returns ``EPERM``. A visible
owner is returned with one namespace reference.

Failure behavior
----------------

The test controls can inject failures at 24 creation, release, install, and
owner stages. Runtime creation tests drive every safe stage before publish.
The remaining stages use the native stage simulator.

Failures before allocation leave the credential on its original namespace
and release the quota reservation. Failures after common initialization
free the common state and cache before releasing quota. Sysctl failure also
retires or releases all state acquired by sysctl setup. Every failure keeps
the uncommitted credential on its original namespace.

A failed unshare creation aborts the prepared credential. A successful
creation returns the prepared credential to the caller. Delayed release
tests wait for quota restoration because RCU and system workqueue completion
are asynchronous.

Focused tests
-------------

``CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST`` adds the
``user_namespace_state`` suite. The behavior cases run with the native Rust
and C implementations.

The suite covers:

* Creation admission, identity, limits, flags, sysctls, and credential state.
* Child ucount ownership and delayed recursive release.
* Unshare no-op, credential preparation, and namespace creation.
* Proc-namespace get, put, install, owner, and parent-owner callbacks.
* Native failure controls, stage observation, and quota recovery.
* Four concurrent creator tasks with separate credentials and namespaces.

Native configurations run four cases. Fallback and C-only configurations
run three behavior cases.

ABI behavior
------------

``__put_user_ns()`` remains a normal ``EXPORT_SYMBOL`` entry. The other
eight production entries remain unexported. The 57 helpers, Rust test
controls, and KUnit suite also remain unexported. The complete C
implementation is selected by ``CONFIG_RUST_USER_NAMESPACE_STATE=n``.

The exported namespace put contract, proc-namespace callbacks, creation
return type, depth limit, error codes, credential conversion, and quota
ownership remain unchanged.

Review conditions
-----------------

Reopen the package boundary if any of these conditions changes:

* A user namespace, credential, ucount, id-map, namespace, work, key, or
  sysctl layout changes.
* Creation admission, initialization, credential, or tree publication order
  changes.
* Delayed release order, parent collection, or quota ownership changes.
* Installation checks or credential replacement order changes.
* Owner ancestry traversal or error selection changes.
* The ``__put_user_ns()`` export class changes.
* A production or test symbol becomes newly exported.
* A helper starts selecting admission, ordering publication, collecting a
  parent, or forwarding a production entry to C.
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
* The SMP4 adjacent boot passed the user namespace, credential lifecycle,
  namespace proxy lifecycle, common capability, and mount namespace suites.
* No focused or adjacent run reported a ``BUG``, ``WARNING:``, KASAN or
  KCSAN report, lock dependency diagnosis, Oops, or unexpected panic.
* Production SMP1 and SMP4 completed the vfork probe with
  ``VFORK_PROBE_EXIT=0``.
* Native ``rust/kernel.o`` defines all nine production entries.
  ``kernel/user_namespace.o`` defines the 57 helpers and retains the
  exported namespace put contract.
* Fallback and C-only retain the original C path and define no package
  helper. The Fallback Rust image defines no package production entry.
* ``vmlinux.symvers`` contains only ``__put_user_ns`` as a package export.
  The other production entries, all helpers, and all test controls remain
  unexported.
* Rustfmt, Clippy, Rustdoc, clang-format on the new C interfaces,
  ``git diff --check``, and strict checkpatch passed. The Rust Sphinx target
  passed with existing warnings outside this package.
