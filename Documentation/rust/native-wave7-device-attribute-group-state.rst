.. SPDX-License-Identifier: GPL-2.0

Wave 7 native device attribute-group state
==========================================

Scope
-----

This package moves attribute-group creation, visibility, update, merge,
rollback, and removal into native Rust. It also moves the device attribute
publication order and managed attribute-group release.

``CONFIG_RUST_DEVICE_ATTRIBUTE_GROUP_STATE`` depends on ``SYSFS=y`` and is
enabled by default. Disabling this option restores complete C implementations.
C-only builds disable the Rust migration.

Rust directly defines these 19 production entries:

* ``sysfs_remove_group_files()``
* ``sysfs_first_visible()``
* ``sysfs_create_group_files()``
* ``sysfs_internal_create_group()``
* ``sysfs_internal_create_groups()``
* ``sysfs_create_group()``
* ``sysfs_create_groups()``
* ``sysfs_update_groups()``
* ``sysfs_update_group()``
* ``sysfs_remove_group()``
* ``sysfs_remove_groups()``
* ``sysfs_merge_group()``
* ``sysfs_unmerge_group()``
* ``device_add_groups()``
* ``device_remove_groups()``
* ``device_add_attrs()``
* ``device_remove_attrs()``
* ``devm_device_add_group()``
* ``devm_attr_group_remove()``

Eleven public entries retain their GPL-only exports. The five internal sysfs
entries, three internal device entries, and the devres callback remain
unexported.

The inline ``device_add_group()`` and ``device_remove_group()`` header
wrappers remain an ABI projection. They build a two-element list and call the
native ``device_add_groups()`` or ``device_remove_groups()`` entry. They do
not hold state or change rollback.

Ownership
---------

Rust owns attribute and binary attribute visibility selection, group directory
visibility, permission masking, ordered file creation, update removal before
re-addition, named directory publication and update, missing-node recovery,
batch group rollback, regular merge rollback, reverse final removal, and
kernfs reference release.

Rust owns device class, type, and device group order; online, supplier-wait,
removable, and physical-location admission order; reverse partial rollback;
special attribute removal order; physical-location release order; and managed
group allocation, publication, failure cleanup, and final removal.

C retains shared attribute, group, bin-attribute, kobject, kernfs, device,
devres, and callback layouts. C also retains ownership lookup, sysfs and kernfs
file primitives, allocation and reference operations, duplicate and permission
diagnostics, ACPI physical-location acquisition, and complete fallback bodies.

The adjacent owner-change entries in ``fs/sysfs/group.c`` retain their C
transactions. They change credentials on existing nodes and do not decide
creation or removal admission. The inline link helpers remain in the link
package boundary.

Call composition
----------------

``sysfs_create_group()`` enters ``sysfs_internal_create_group()``. Rust
validates that the kobject has a registered sysfs node. It skips a group that
has no regular or binary attributes. It obtains ownership, selects directory
visibility for a named group with ``sysfs_first_visible()``, and creates the
directory in creation mode.

For an update, Rust first finds the named directory. A missing directory
changes the operation to creation. An invisible existing named group removes
the whole group. Otherwise Rust holds the directory reference while it creates
the files.

``sysfs_create_group_files()`` visits regular attributes first and binary
attributes second. It preserves callback index order. In update mode, it
removes each old name before visibility selection. A callback mode of zero
omits the file. ``SYSFS_GROUP_INVISIBLE`` also omits the file. Rust masks the
mode to preallocation and permission bits before the retained add primitives.
If one add fails, Rust calls ``sysfs_remove_group_files()`` before it releases
the directory reference.

``sysfs_internal_create_groups()`` walks a null-terminated group list in
source order. If a group fails, Rust removes each preceding group in reverse
order. ``sysfs_update_groups()`` uses the same transaction with update mode.

``sysfs_remove_group()`` locates a named group directory or borrows the root
directory for an unnamed group. It removes regular attributes first, then
binary attributes, removes the named directory, and releases the reference.
``sysfs_remove_groups()`` removes groups in source order.

``sysfs_merge_group()`` locates an existing named directory and adds regular
attributes in source order. If an add fails, Rust removes every attempted
name through the failed entry and then releases the directory reference.
``sysfs_unmerge_group()`` removes those regular attributes without removing
the directory.

``device_add_groups()`` and ``device_remove_groups()`` forward the device
kobject and list to the selected sysfs group entries. ``device_add_attrs()``
adds class groups, type groups, device groups, the online file, the
waiting-supplier file, the removable file, and the physical-location group in
that order. Each failure removes only the preceding state.

``device_remove_attrs()`` removes the physical-location group and frees its
data first. It then removes removable, waiting-supplier, and online files in
the reverse publication order. Device, type, and class groups follow in
reverse order.

``devm_device_add_group()`` allocates managed-resource storage, creates the
group, frees storage after creation failure, stores the group pointer, and
adds the resource. ``devm_attr_group_remove()`` reads the stored pointer, logs
the removal, and removes the group during resource release.

This package integrates with the native device lifecycle. The device lifecycle
calls ``device_add_attrs()`` and ``device_remove_attrs()`` directly. A failed
attribute addition now enters the attribute rollback stage. That stage calls
``device_remove_attrs()`` to remove partial files and release physical-location
data.

Retained helpers
----------------

The package adds 51 unexported helpers with the
``rust_helper_device_attr_group_`` prefix. The package header declares all 51
helpers.

Twenty-nine helpers are local to ``fs/sysfs/group.o``. They expose group,
attribute, binary-attribute, callback selection, operation, ownership,
sysfs-file, kernfs-removal, error, permission, duplicate, and debug primitives.

Twenty-two helpers are local to ``drivers/base/core.o``. They expose class,
type, device, special-attribute, physical-location, devres, allocation,
storage, registration, and diagnostic primitives.

The helpers do not choose visibility, admission, callback order, attribute
order, update mode, rollback order, group removal order, device publication
order, resource ownership, or final return values.

All eight formal build classes enable the attributes required to compile all
51 helpers. The sysfs group path also compiles the selected sysfs file add and
remove primitives.

Failure behavior
----------------

Native Rust exposes 19 failure gates. Eleven returning entries stop with
``-ENOMEM`` before their owned change:

* File creation, group creation, group-list creation, create shortcut,
  create-list shortcut, update-list, update-group, merge, device add-list,
  managed add, and device add-attributes.
* Remove-file, remove-group, remove-list, unmerge, device remove-list,
  managed remove, and device remove-attributes stops skip their removal.
* The first-visibility stop skips the directory callback and returns zero,
  which keeps a normal directory visible.

The focused failure case exercises all 19 gates. It verifies that each stopped
operation can retry, that a stopped removal retains the selected state, that a
stopped visibility callback does not run twice, and that failure does not
publish partial files or directories.

KUnit isolation
---------------

``CONFIG_DEVICE_ATTRIBUTE_GROUP_STATE_KUNIT_TEST`` registers the
``device-attribute-group-state`` suite.

The eight common cases run with Rust or C:

1. Named and unnamed creation, duplicate rejection, and removal.
2. Regular and binary visibility, const visibility, size callbacks, and update.
3. Batch rollback and regular merge and unmerge.
4. Device group order and special attribute lifecycle.
5. Device group rollback after a removable-file duplicate.
6. Managed group creation and resource-driven removal.
7. Empty, null, missing-update, and missing-merge conditions.
8. Four workers with 64 create-and-remove cycles each.

Two native-only cases cover all 19 failure gates and exact entry traces for
named create, named remove, batch create, and device add.

The KUnit object is
``lib/tests/test_device_attribute_group_state.o``. The eight Rust controls use
the ``rust_device_attribute_group_state_test_`` prefix. They exist only in
native builds with the focused test option.

One unexported KUnit-only C bridge calls ``devres_release_all()``. It exists
only with the focused test option.

The tests mount sysfs, use real kobjects and kernfs nodes, and scope trace and
failure injection to the test object address. The SMP4 case starts four
coordinated workers. The SMP1 case skips that case.

Fallback and isolation
----------------------

Fallback, non-direct KASAN, and C-only retain complete C bodies for all 19
entries. Their C objects contain no package helper.
C-only has no Rust migration object. Fallback and non-direct KASAN Rust
objects define no package production entry, helper, or Rust test control.

Auxiliary Fallback-test, C-only-test, and KASAN-test configurations enable the
eight common behavior cases. They retain complete C bodies, enable no package
Rust definition, and use the same KUnit-only devres bridge.

All 11 public entries remain GPL-only. All eight internal entries, 51 helpers,
eight controls, and one KUnit bridge remain unexported. No helper, control, or
bridge enters a formal ``vmlinux.symvers``.

Risk
----

A visibility defect can expose an attribute after a zero callback, create a
hidden named directory, remove a visible group during update, or change a
permission mask. An order defect can send the wrong callback index, create
binary files before regular files, or re-add a file before update removal.

A rollback defect can leave a partial batch, retain a merged file after
failure, remove a preceding group in source order, or keep a named directory
after file failure. A reference defect can leak or over-release a kernfs node.

A device defect can publish type groups before class groups, create special
files after a failed group, remove a file that was never added, skip rollback
of a preceding group, or leak physical-location data. A devres defect can add a
resource before group creation succeeds, lose its group pointer, skip final
removal, or remove a group twice.

A boundary defect can export an internal entry, drop a GPL class, expose a
helper or control, break the inline module wrapper, or leave C fallback
incomplete.

Exit condition: Rust directly defines all 19 production entries and owns
visibility, creation, update, merge, rollback, device order, managed-resource
ownership, and removal. C retains only the named layouts and primitives, with
complete Fallback, non-direct KASAN, and C-only implementations. Native, KASAN
Native, KCSAN, PREEMPT_RT, and Production must pass symbol, focused, fallback,
adjacent, strict-frame, startup, disassembly, lint, documentation,
external-module, and package gates.

Validation
----------

Eight final ``LLVM=1 W=1`` builds and three auxiliary test builds pass without
compiler diagnostics. Native, KASAN Native, KCSAN, and PREEMPT_RT pass ten
cases at SMP4 and nine cases with one expected skip at SMP1. Auxiliary
Fallback, C-only, and KASAN test trees pass eight cases at SMP4 and seven
cases with one expected skip at SMP1. The 14 focused runs select 128 cases,
pass 121, and skip the seven expected SMP1 concurrency cases.

All 16 startup checks reach only the expected missing-root panic. Adjacent
driver-core, sysfs, PM runtime, devres, QoS, and device uevent suites pass 80
cases. Strict 2048-byte stack-frame checks pass and restored objects match
their baselines byte for byte. The object audit confirms 209 production-entry
instances with 17085 instructions, 255 helper instances with 2019
instructions, 32 isolated control instances with 286 instructions, and seven
KUnit-only C bridge instances with 22 instructions.

Every formal ``vmlinux.symvers`` preserves the eleven GPL-only exports and
contains none of the eight internal entries, 51 helpers, eight controls, or
one bridge. Thirty external-module probes allow GPL modules to resolve the 11
public entries, reject proprietary use of those entries, and reject both GPL
and proprietary modules for every internal entry, helper, control, and
bridge. Clippy, Rustdoc, focused Sphinx, strict checkpatch,
``git diff --check``, commit-email checkpatch, and seven negative package
gates pass.
