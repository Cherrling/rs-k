.. SPDX-License-Identifier: GPL-2.0

Wave 4 stage E checkpoint
=========================

Scope
-----

Stage E moves VFS namespace mutation and metadata transitions into Rust. It
covers named-object creation, removal, rename, hard links, symbolic links,
mount namespace copy and install, unmount propagation, truncate, and metadata
commit.

The baseline is ``78251788d7f4c820c9851c7785591f2267d7f007``. Each package
defines its production entries in Rust. Each package keeps complete C
fallback and C-only implementations.

The roadmap has 42 mandatory packages, with seven packages in each stage. The
Stage E package list is complete.

Package record
--------------

================  ==============================  ==========================================
Order             Package                         Commit
================  ==============================  ==========================================
E29               ``namei-create``                ``a944818f2764``
E30               ``namei-remove``                ``2a3632c06747``
E31               ``namei-rename``                ``a5d2e11bb934``
E32               ``namei-link-symlink``          ``d6ed774b13f3``
E33               ``mount-namespace``             ``7867c1346a64``
E34               ``unmount-propagation``         ``a30cd1411da3``
E35               ``truncate-metadata``           ``be6b1d68c954``
================  ==============================  ==========================================

Rust now owns these production decisions:

* Creation permission checks, parent locking, lookup, dentry validation,
  mode preparation, security and delegation checks, filesystem dispatch,
  dentry publication, mountpoint checks, notification, and rollback.
* Removal permission checks, parent locking, lookup, dentry validation,
  filesystem dispatch, mount detachment, dentry deletion, notification, and
  rollback.
* Rename lookup, trap and lock-order policy, exchange validation, filesystem
  dispatch, dentry and mount movement, notification, and every release path.
* Hard-link and symbolic-link policy, source locking, target validation,
  filesystem dispatch, dentry publication, and notification.
* Mount namespace copy, mount-count transfer, root and working-directory
  remapping, namespace installation, reference replacement, and failure
  unwind.
* Unmount validation, expiry and propagation decisions, tree teardown order,
  path-reference ownership, and partial-release behavior.
* Truncate attribute construction, privilege removal, inode lock order,
  metadata validation, timestamp normalization, set-id cleanup, idmapping,
  security and delegation order, filesystem dispatch, and notification order.

C retains dentry, inode, mount, namespace, file, idmap, and attribute
layouts. C also retains native locks and reference primitives, path and
lookup helpers, security and delegation callbacks, filesystem callbacks,
notification delivery, mount tree primitives, simple-filesystem behavior,
diagnostics, and complete fallback definitions.

Integrated runtime gate
-----------------------

The five test configurations ran every Stage E suite group at SMP1 and SMP4.
Native, KASAN, and PREEMPT_RT lockdep configurations ran all native behavior
and failure-injection cases. Fallback and C-only configurations ran the
behavior cases available when the Rust decision state compiles out.

============================  ========  ========  ========
Suite                         Native    Fallback  C-only
============================  ========  ========  ========
``namei_create``              6         4         4
``namei_remove``              5         4         4
``namei_rename``              4         3         3
``namei_link_symlink``        8         6         6
``mount_namespace``           7         5         5
``unmount_propagation``       8         6         6
``truncate_metadata``         7         6         6
============================  ========  ========  ========

.. list-table:: Stage E final matrix
   :header-rows: 1

   * - Configuration
     - Features
     - SMP4
     - SMP1
   * - Native
     - Rust entries
     - 45 of 45
     - 45 of 45
   * - C fallback
     - ``CONFIG_RUST=y``, C entries
     - 34 of 34
     - 34 of 34
   * - C-only
     - ``CONFIG_RUST=n``
     - 34 of 34
     - 34 of 34
   * - KASAN
     - Rust entries, generic KASAN
     - 45 of 45
     - 45 of 45
   * - Lockdep
     - Rust entries, RT, ``PROVE_LOCKING``
     - 45 of 45
     - 45 of 45

The ten test boots reported 406 cases. All 406 passed, and none failed or
skipped. The KASAN runs produced no KASAN report. The PREEMPT_RT lockdep runs
produced no dependency warning.

The matrix includes four-worker concurrency cases for creation, removal,
rename, link and symbolic-link mutation, mount namespace copy, unmount
cycles, and truncate. It also exercises every package failure-injection stage.

Production gate
---------------

Each package production configuration disables its focused KUnit tests. The
Native, Fallback, and C-only production images start at SMP1 and SMP4 with
``kunit.enable=0``. Every boot reaches the expected missing-root-filesystem
panic.

Symbol and ABI audit
--------------------

Native ``rust/kernel.o`` defines each Stage E production entry once. Native
``fs/namei.o``, ``fs/namespace.o``, ``fs/open.o``, and ``fs/attr.o`` contain
undefined references, primitive helpers, or export metadata but no duplicate
production definitions. Fallback and C-only objects retain the complete C
definitions.

The five creation entries, five removal entries, three rename-preparation
entries, three rename-commit entries, hard-link and symbolic-link entries,
``path_umount()``, ``umount_tree()``, and ``do_truncate()`` remain unexported.
The existing name and namespace exports retain their ordinary classes.
``notify_change()`` retains its ordinary export. ``copy_mnt_ns()`` and
``mntns_install()`` remain unexported.

No ``rust_helper_*`` Stage E helper and no Rust Stage E test entry is
exported. Call-site and object inspection shows direct Rust definitions. No C
wrapper, C tail-call adapter, or skipped VFS mutation path is present.

Cross-package invariants
------------------------

The integrated matrix checks these Stage E contracts:

* A created or linked dentry becomes visible only after parent ownership,
  inode state, dentry state, filesystem completion, and mountpoint checks are
  valid.
* A rejected creation, removal, rename, link, or symbolic-link operation
  releases its parent locks, child locks, references, and name state in the
  established order.
* Rename child-lock selection preserves directory and non-directory lock
  classes. A filesystem failure suppresses dentry movement, mount detachment,
  and notification.
* Mount namespace copy publishes the copied tree and mount count only after
  root and working-directory remapping succeeds. Installation replaces the
  namespace, root, and working directory as one ownership transition.
* Unmount propagation resolves each shared tree before teardown. Busy,
  locked, expired-root, and lazy-detach decisions preserve path ownership.
* A truncate request obtains the inode write lock before metadata commit and
  releases it on every path. Metadata notification and post-setattr hooks run
  only after a successful filesystem callback.
* Set-id cleanup, timestamp normalization, mapping checks, security,
  delegation, filesystem callbacks, and notification retain their original
  order.
* Complete C fallback and C-only builds retain the historical behavior.

Static gate
-----------

Targeted Rustfmt, changed-hunk clang-format, Native and Production Clippy,
Rustdoc, targeted ``W=1`` builds, Rust page-level Sphinx validation, and
``git diff --check`` pass. Strict checkpatch on E35 reports zero errors and
one retained ``AVOID_BUG`` warning for the metadata invariant helper. The
gate-document commit reports one ``FILE_PATH_CHANGES`` notice for its new
page. The existing ``Documentation/rust/native-wave4-stage-*.rst`` MAINTAINERS
entry covers that page, so the notice is a split-patch false positive. Full
image ``W=1`` validation is not used because unrelated, pre-existing KUnit
sources fail that mode.

Gate decision
-------------

Stage E passes. All seven packages are complete. All Stage E suites pass at
SMP1 and SMP4 for Native, fallback, C-only, KASAN, and PREEMPT_RT lockdep
configurations. No Stage E package remains pending in the roadmap.

Stage F may start with ``socket-bind-connect``. Stage F must preserve the
dentry, inode, mount, namespace, path-reference, metadata, lock-order, and
notification contracts recorded here.
