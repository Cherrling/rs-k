.. SPDX-License-Identifier: GPL-2.0

Wave 6 sysfs attribute state
============================

Scope
-----

This package moves sysfs attribute admission, callback delivery, mode changes,
active protection, and removal state to Rust.

Rust directly defines these regular attribute entries:

* ``sysfs_add_file_mode_ns()``.
* ``sysfs_create_file_ns()``.
* ``sysfs_create_files()``.
* ``sysfs_add_file_to_group()``.
* ``sysfs_chmod_file()``.
* ``sysfs_break_active_protection()``.
* ``sysfs_unbreak_active_protection()``.
* ``sysfs_remove_file_ns()``.
* ``sysfs_remove_file_self()``.
* ``sysfs_remove_files()``.
* ``sysfs_remove_file_from_group()``.

Rust directly defines these binary attribute entries:

* ``sysfs_add_bin_file_mode_ns()``.
* ``sysfs_create_bin_file()``.
* ``sysfs_remove_bin_file()``.

The first regular add entry and the first binary add entry are internal. The
other 12 entries retain their existing GPL-only exports.

Rust directly defines the regular sequence, preallocated read, write, binary
read, and binary write callbacks.

The complete C implementation remains available when
``CONFIG_RUST_SYSFS_ATTRIBUTE_STATE`` is disabled.

Ownership
---------

Rust owns attribute and binary attribute validation, operation-table
selection, callback selection, ownership transfer, batch rollback, group
parent lookup, mode updates, active protection, self removal, and final
reference release.

Rust owns regular sequence show length limits and buffer commit order. A show
result of a full page or more receives the existing diagnostic and is reduced
to one byte less than a page.

Rust owns preallocated read buffer checks, show length limits, offset copies,
and read truncation. Rust owns write callback selection and return values.

Rust owns binary read and write bounds. Binary read stops at the advertised
size. Binary write rejects a position at or beyond the size. Both paths
clamp the request and return the callback result.

C retains the kobject, kernfs, attribute, binary attribute, operation table,
lock class, sequence file, and callback ABI layouts. C also retains the lock
and RCU assertions, kernfs and kobject primitives, namespace lookup, inode size
access, diagnostics, and complete fallback.

Creation path
-------------

Regular creation rejects a null object or attribute. It requires a registered
sysfs node and a kobject type with sysfs operations. The operation table
depends on the prealloc flag and on the presence of show and store callbacks.

Binary creation selects mmap, read-write, read-only, write-only, or empty
callback operations in that order. The mode is limited to permission bits.
The advertised size is passed to the kernfs node.

Duplicate creation returns the existing error and reports the existing
duplicate-name diagnostic. A failure in a batch removes every entry created
by that batch.

Group creation searches below the kobject sysfs root. A null group selects the
root itself. The lookup reference is released after creation. Removal follows
the same lookup and release order.

Mode and protection
-------------------

Mode changes lookup the named node, preserve non-permission bits, apply the
new permission bits, and release the node reference.

Active protection first acquires a kobject reference. It then acquires the
attribute node and breaks active protection. If the node lookup fails, Rust
releases the temporary kobject reference and returns a null node.

Unbreak restores active protection and releases both the node and kobject
references. Self removal lookup failure reports the existing warning and
returns false.

Retained helpers
----------------

The package adds 39 narrow C helpers.

Each helper performs one layout access, lock assertion, reference operation,
kernfs node operation, operation-table operation, sequence buffer operation,
callback invocation, mode operation, or diagnostic operation.

A helper does not select an admission result, operation table, callback,
rollback order, group parent, mode result, active-protection result, or final
return value.

The 12 existing public entries remain GPL-only. The two internal add entries,
five callbacks, helpers, test controls, and KUnit suite remain unexported
through ``rust_unexported_symbols`` in ``rust/Makefile``.

Focused KUnit
-------------

``CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST`` registers the
``sysfs-attribute-state`` suite.

The suite has 16 cases:

1. Duplicate creation and removal.
2. Batch creation rollback.
3. Successful batch creation and removal.
4. Sequence show.
5. Preallocated read.
6. Store delivery.
7. Binary read and write.
8. Mode change.
9. Group add and remove.
10. Null group add and remove.
11. Active protection through a real show callback.
12. Self removal through a real show callback.
13. Stage failure injection.
14. Regular callback errors.
15. Binary callback errors.
16. Four workers with 64 create-and-remove cycles each.

The tests mount sysfs in the KUnit process and use a real test kobject and
attribute group. This exercises kernfs locking, references, active
protection, callback dispatch, and removal.

Validation
----------

The final matrix uses eight W=1 configurations: Native, Fallback, C-only,
KASAN fallback, KASAN native, KCSAN, PREEMPT_RT with lockdep, and Production.

Native, KASAN native, KCSAN, and PREEMPT_RT ran all 16 focused cases on SMP1
and SMP4.
These eight runs passed 128 cases.

KCSAN also passed two additional SMP1 and SMP4 rounds.
These rounds passed another 64 focused cases with no data-race, lock-order, or
invalid-context report.

The package uses the existing adjacent suites:

* ``kobject``.
* ``driver-lifecycle``.
* ``device-lifecycle``.
* ``bus-lifecycle``.
* ``platform-device-match``.

Every configuration enabled the complete adjacent set and ran it on SMP1 and
SMP4.
The 14 configuration and CPU cells passed all 406 adjacent cases.
The focused and adjacent matrix selected 534 cases and passed all 534.

No run reported a package-related failure, data race, lock-order problem, RCU
stall, invalid context, memory diagnostic, Oops, or unexpected panic.

The native Rust object defines all 14 production entries.
The native C file object defines none of them.
Fallback and C-only file objects retain all 14 C definitions.

Seven native and fallback images contain one strong definition of each
selected entry. Production contains the same single strong definitions.
Production started at SMP1 and SMP4 and reached the expected missing-root
panic.

All eight W=1 builds passed without a section mismatch.

Risks
-----

The admission risk is a null kobject, an unregistered sysfs node, or a missing
operation table that reaches kernfs.

The callback risk is an unbounded count, a wrong buffer, a wrong offset, or a
callback result that is not passed through with the correct sign.

The reference risk is a leaked kobject, group node, or active-protection node.
The rollback risk is a partial batch that remains visible after a later
creation fails.

The export risk is an automatic export of an internal add entry, callback,
helper, or test control.

The exit condition is one native definition for every selected production
entry, a complete C fallback, and a clean focused, adjacent, diagnostic,
symbol, ABI, documentation, and production boot matrix.
