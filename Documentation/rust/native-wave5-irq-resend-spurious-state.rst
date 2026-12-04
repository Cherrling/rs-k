.. SPDX-License-Identifier: GPL-2.0

Wave 5 IRQ resend and spurious debug state ownership
====================================================

Scope
-----

This package moves IRQ injection admission and spurious diagnostics
configuration into the native Rust resend and spurious state machines.

The package adds ``CONFIG_RUST_IRQ_RESEND_SPURIOUS_STATE`` as a Rust
suboption. The suboption defaults to enabled when IRQ resend, spurious
detection, and generic IRQ injection are available. The original C entry
points remain complete when the suboption is disabled.

Direct entries
--------------

The package moves these production entries:

* ``irq_inject_interrupt()``.
* ``noirqdebug_setup()``.

C callers enter the Rust bodies directly when the suboption is enabled.
C-only and fallback configurations retain the original definitions.

Rust ownership
--------------

``irq_inject_interrupt()`` owns the complete admission and ordering policy:

* Try the irqchip pending-state interface before descriptor injection.
* Return success without descriptor locking when the irqchip accepts the
  request.
* Acquire the descriptor lock and irqchip bus lock only after the hardware
  interface fails.
* Return ``-EINVAL`` when descriptor lookup fails.
* Reject NMI descriptors.
* Reject descriptors that are not activated.
* Call the Rust-owned resend state machine with injection enabled.
* Release the descriptor and bus locks after every successful acquisition.
* Return the resend result or the initial ``-EINVAL`` admission result.

``noirqdebug_setup()`` owns the diagnostics configuration sequence:

* Set the shared ``noirqdebug`` parameter.
* Emit the retained lockup-detection diagnostic.
* Return one to the boot-option parser.

The setup entry ignores the option string. The module parameter retains its
existing name, permissions, description, and runtime behavior.

Retained C boundary
-------------------

C retains these shared layouts and primitives:

* IRQ descriptor and irqchip layouts.
* IRQ-number lookup.
* Descriptor and irqchip bus locks.
* The irqchip pending-state call.
* NMI and activated state access.
* Resend pending, replay, queue, retrigger, and tasklet operations.
* The global ``noirqdebug`` parameter storage.
* Diagnostic formatting.
* The complete C fallback for both entries.

The C helpers do not choose the hardware or software injection order, select
admission policy, unlock a missing acquisition, or decide the noirqdebug
state and diagnostic order.

State behavior
--------------

The irqchip path leaves the descriptor unlocked. A successful call returns
zero. A failed irqchip path proceeds to descriptor lookup and admission.

The resend call runs with interrupts disabled and the descriptor lock held.
The descriptor and bus locks are released before returning. A resend failure
does not leave either lock held.

``noirqdebug_setup()`` is idempotent for the shared boolean state. Each call
still emits the normal diagnostic and returns one, matching the former C
implementation and the ``__setup()`` ABI.

Focused KUnit
-------------

``CONFIG_IRQ_KUNIT_TEST`` adds ``irq_noirqdebug_setup_test`` and extends
``irq_resend_injection_test``.

The noirqdebug test saves the prior parameter value, clears the value, calls
the production setup entry with the same unused-string behavior as the boot
parser, checks the boolean and return value, and restores the prior value.

The injection test first calls the production entry before descriptor
activation. It requires ``-EINVAL`` and no replay state. It then activates the
descriptor and requires a successful software resend, one deferred handler
dispatch, and handler execution with hardware interrupts disabled.

ABI behavior
------------

``irq_inject_interrupt()`` retains its historical GPL-only module export.
Native, KASAN, and lockdep define it in ``rust/kernel.o``. Fallback and
C-only configurations define it in ``kernel/irq/resend.o``. Every linked
configuration has exactly one ``EXPORT_SYMBOL_GPL`` record.

``noirqdebug_setup()`` remains unexported. The Rust export generator skips it
explicitly. No configuration has a module export record for this entry.

A GPL external module imports ``irq_inject_interrupt()`` in all five
configurations. A proprietary external module is rejected by modpost because
the entry is GPL-only.

Validation record
-----------------

The package was validated on 2026-12-05 with x86_64 ``LLVM=1`` builds,
Clang and LLD 21.1.8, Rust 1.97.1, and QEMU 11.1.3. The focused results are:

* Native Rust: 30 of 30 on SMP4 and 29 pass with one expected skip on SMP1.
* C fallback with the state option disabled: 30 of 30 on SMP4 and 29 pass
  with one expected skip on SMP1.
* C-only with ``CONFIG_RUST=n``: 30 of 30 on SMP4 and 29 pass with one
  expected skip on SMP1.
* Generic inline KASAN: 30 of 30 on SMP4 and 29 pass with one expected skip
  on SMP1.
* PREEMPT_RT with lockdep: 30 of 30 on SMP4 and 29 pass with one expected
  skip on SMP1.

The ten primary runs completed 295 passing cases and five expected SMP1
skips. No case failed. Every skip is ``irq_cpuhotplug_test``, which requires
more than one online CPU.

The KASAN and lockdep logs identify their instrumentation and contain no KASAN
report, lockdep complaint, ``BUG``, ``WARNING:``, Oops, RCU stall, or panic.

Diagnostics
-----------

Targeted ``W=1`` builds for the changed IRQ and Rust objects passed in all
five configurations. Changed Rust code passed Clippy, Rustdoc, and targeted
rustfmt. Focused Rust Sphinx generation, changed-line clang-format, strict
checkpatch, and ``git diff --check`` pass.

Strict checkpatch reports no errors or checks. It emits the generic new-file
MAINTAINERS prompt even though both relevant maintainer entries include the
new document.

Risk and reopening conditions
-----------------------------

Changing the hardware-first ordering can duplicate an injected interrupt.
Taking a descriptor lock too early can change locking and interrupt context.
Releasing on a failed acquisition can corrupt lock state. Dropping the NMI or
activation admission checks can enter an unsupported resend path.

Changing the noirqdebug update order can report a diagnostics state different
from the stored module parameter. Changing the GPL export class can break
in-tree or external injection users.

Reopen this boundary if descriptor lookup, irqchip pending-state semantics,
descriptor or bus locking, NMI classification, activation state, resend
admission, noirqdebug storage, diagnostics, or module export classes change.
