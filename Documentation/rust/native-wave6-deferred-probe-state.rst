.. SPDX-License-Identifier: GPL-2.0

Wave 6 deferred-probe state
===========================

Scope
-----

This package moves deferred-probe queue membership, pending-to-active
promotion, retry progress, probe blocking, timeout policy, reason publication,
and late initialization to Rust.

Rust directly defines these queue and policy entries:

* ``driver_deferred_probe_add()``.
* ``driver_deferred_probe_del()``.
* ``driver_deferred_probe_trigger()``.
* ``driver_deferred_probe_retrigger()``.
* ``device_block_probing()``.
* ``device_unblock_probing()``.
* ``device_set_deferred_probe_reason()``.
* ``driver_deferred_probe_check_state()``.
* ``deferred_probe_extend_timeout()``.

Rust directly defines these retry and initialization entries:

* ``deferred_probe_work_func()``.
* ``deferred_probe_timeout_work_func()``.
* ``deferred_probe_initcall()``.

``driver_deferred_probe_check_state()`` retains its GPL-only export.
The other eleven entries, helpers, test controls, and KUnit suite remain
unexported.

The complete C implementation remains available when
``CONFIG_RUST_DEFERRED_PROBE_STATE`` is disabled. The option depends on the
native runtime-PM state and therefore on the preceding Stage P packages.

Ownership
---------

Rust owns queue admission. A device enters the pending queue only when it can
match a driver and its deferred-probe node is not already linked.

Rust owns duplicate suppression, removal, reason cleanup, trigger gating,
trigger-count increments, and the pending-to-active promotion order.
Rust also owns the retrigger decision after a probe defers racing with another
successful trigger.

Rust owns the active-list retry loop. The loop removes one active device,
retains a device reference, moves the device to the power-management tail,
retries bus probing, and releases the reference while serialized with the
deferred-probe queue.

Rust owns probe blocking and restoration. Blocking sets the retained
defer-all policy before it waits for active probing to drain. Restoration
clears the policy before it promotes pending devices.

Rust owns dependency results after late initcalls. It selects ``-ENODEV`` when
modules are disabled, ``-ETIMEDOUT`` after a zero timeout phase, and
``-EPROBE_DEFER`` otherwise.

Rust owns timeout extension, timeout expiry, pending-device reporting, and the
late-initcall sequence. Late initialization enables the queue, drains two
retry phases, publishes initcall completion, schedules the timeout, and
completes the firmware-device-link transitions.

C retains the device-private and list layouts, deferred-probe mutex, pending
and active list storage, trigger counter, state flags, timeout storage, work
objects, delayed-work object, device references, power-management movement,
bus probing, firmware-device-link transitions, diagnostics, debugfs output,
boot-parameter parsing, and the complete fallback.

Queue transitions
-----------------

Adding a matching device checks the retained device-private node. An unlinked
node is added to the tail of the pending queue. A second add for the same
device does not create a second queue entry.

Removing a linked device returns its node to the empty state and frees its
stored reason. Removing an unlinked device does not change the queue.

A trigger returns before changing state while deferred probing is disabled.
Otherwise, Rust increments the trigger count and splices the complete pending
list onto the active list under the retained mutex. The retry work item is
queued after the list mutation is visible.

The trigger count records whether a successful probe occurs while another
probe is running. A changed count requests another trigger unless all probes
are blocked.

Retry and timeout
-----------------

The retry worker takes one active device at a time. Queue removal, reason
cleanup, and reference acquisition are one retained active-list primitive.
Rust controls power-management reordering, retry logging, bus probing, and
reference release order.

Timeout extension is conditional. Rust extends the delayed work only while
the retained delayed-work object is pending. The retained timer uses seconds
for extension and the original timeout conversion for initial scheduling.

Timeout expiry completes the driver-registration firmware-link phase, changes
the timeout policy to zero, drains one retry pass, reports every pending
device under the mutex, and completes the probing firmware-link phase.

Reason publication
------------------

Rust formats the driver-prefixed reason and serializes publication with the
retained mutex. Replacing a reason frees the previous value.

Queue removal and active-list acquisition clear the reason before the device
leaves serialized queue ownership. Debugfs presentation remains in C and
iterates the pending list under the same mutex.

Retained helpers
----------------

The package adds 43 narrow C helpers.

Each helper performs one state read or write, lock operation, list operation,
workqueue or timer operation, device-reference operation, bus or
power-management operation, reason allocation or publication, warning,
firmware-device-link operation, or test observation.

A helper does not select queue admission, duplicate suppression, promotion,
trigger retry, blocking order, dependency result, timeout result, retry
progress, or late-initcall order.

Focused KUnit
-------------

``CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST`` registers the
``deferred-probe-state`` suite.

The suite has 13 cases:

1. Dependency-result selection for modules and late initcalls.
2. Trigger and retrigger decisions.
3. Timeout scheduling and extension decisions.
4. Duplicate queue add and removal.
5. Rejection of devices that cannot match a driver.
6. Reason publication and removal-time cleanup.
7. The production dependency-check entry.
8. Failure injection for all 12 production entries.
9. One-shot failure consumption for every stage.
10. Stage coverage and bounds checks.
11. Counter reset.
12. Four workers with repeated concurrent add and remove operations.
13. Four workers with concurrent stage observation.

Validation
----------

The final matrix used eight W=1 configurations: Native, Fallback, C-only,
KASAN fallback, KASAN native, KCSAN, PREEMPT_RT with lockdep, and Production.

Native, KASAN native, KCSAN, and PREEMPT_RT passed all 13 focused cases on
SMP1 and SMP4. These eight runs passed 104 cases.

KCSAN also passed two additional SMP1 and SMP4 rounds. These four runs passed
52 cases with no data-race, lock, RCU, or invalid-context report.

The package uses these adjacent suites:

* ``dmapool``.
* ``device-lifecycle``.
* ``devres_resource_state``.

The seven test configurations passed the three adjacent suites on SMP1 and
SMP4. The 14 configuration and CPU cells passed 220 adjacent cases. The focused
and adjacent matrix passed all 376 selected cases.

All eight W=1 builds passed without a package warning or section mismatch.
Production reached the expected missing-root panic on SMP1 and SMP4.

The native Rust object defines all 12 production entries. The native C file
object defines none of them. Fallback and C-only builds retain the complete C
implementation and the inline retrigger decision. The native disassembly shows
the C driver-attach paths calling the Rust retrigger entry.

The one public dependency-check entry retains its GPL-only export. The eleven
other entries remain unexported.

The public GPL module built with the exported entry. Modpost rejected a
proprietary import of the GPL-only entry and imports of all eleven internal
entries.

Risks
-----

The membership risk is a duplicate queue node or a removed node that keeps a
stale reason. The promotion risk is a pending device that becomes stranded
after a trigger.

The retry risk is an early reference release, a queue lock held across bus
probing, or a retry that loses the active-list reference.

The timeout risk is an extension after expiry, a lost timeout transition, or
pending diagnostics that run without the queue lock.

The initialization risk is a trigger before enable, an initcall published too
early, or a missing firmware-device-link completion.

The exit condition is one native definition for every selected production
entry, a complete C fallback, and a clean focused, adjacent, diagnostic,
symbol, ABI, documentation, and production boot matrix.
