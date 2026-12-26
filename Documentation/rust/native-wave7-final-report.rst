.. SPDX-License-Identifier: GPL-2.0

Native Rust Wave 7 final report
===============================

Completed scopes
----------------

Wave 7 has two separately completed scopes.

The mandatory objective completed before optional work began.  Its final
state is recorded by commit ``b1bd265864ed69af438387c0f4d0d55e127c7b3e``:
72 mandatory packages and 12 integrated stage gates passed from baseline
``a74ed0c6d4a06d9804611413f3fa797ace8011c0``.  The historical mandatory
checkpoint was produced with:

.. code-block:: shell

   python3 -B scripts/rust_migration_gate.py wave \
     --root . --wave wave7 --mandatory-only

That checkpoint returned ``status=pass``, ``failures=[]``,
``mandatory_packages=72``, ``mandatory_complete=72``,
``stage_gates=12``, ``stage_gates_complete=12``,
``packages_reported=72``, ``optional_packages=10``, and
``optional_complete=0``.  It remains historical evidence for the completed
mandatory objective.  It is not used as evidence for the optional sequence.

The optional sequence completed in this follow-up.  All ten packages, in the
fixed order below, passed their direct-entry, build, runtime, ABI, symbol,
disassembly, negative-gate, and documentation checks.  The ninth package is
commit ``6a4be334fab156c82c46b09b0668a5015fb4a71f`` and the final package is
commit ``141a7462469583a28a3a32b2b3f79181527dcb48``.  Both commits, together
with the other eight optional package commits, are contained in ``master``
and ``rs``.

This follow-up does not reopen or rewrite the 72 mandatory packages, the 12
stage gates, their historical hashes, or the mandatory-only reporter
checkpoint.

Full Wave 7 report
------------------

The completion report audits mandatory and optional packages together.  It
uses the ``rust-migration-gate/v1`` schema and is produced without the
historical ``--mandatory-only`` selector:

.. code-block:: shell

   python3 -B scripts/rust_migration_gate.py wave \
     --root . --wave wave7

The full report has these results:

* ``status`` is ``pass``.
* ``failures`` is ``[]``.
* ``mandatory_only`` is false.
* ``mandatory_packages`` is 72 and ``mandatory_complete`` is 72.
* ``stage_gates`` is 12 and ``stage_gates_complete`` is 12.
* ``optional_packages`` is 10 and ``optional_complete`` is 10.
* ``packages_reported`` is 82.
* Every one of the 82 reported packages has status ``pass``.

Optional package commits
------------------------

The optional sequence is recorded in this order:

.. list-table::
   :header-rows: 1

   * - Package
     - Final commit
   * - ``epoll-watch-state``
     - ``f0c50d034b9c2217f58fefbbee44ded1570f711f``
   * - ``usermode-helper-state``
     - ``733bc8c1478c8ef2b4a67eda20b0e8c3fc88fd49``
   * - ``key-lifecycle-state``
     - ``a0b0a0521bab66ec0891e7bc11438c0330c3e91c``
   * - ``bpf-program-ref-state``
     - ``a7c922e6b4a6bf958c6696c350516259710c61f6``
   * - ``bpf-map-lifecycle-state``
     - ``3ca554ca7689f4acfa992fdd30dc87189054fd19``
   * - ``audit-rule-state``
     - ``c0e78280469b421158b95558d889e2ea390c9a5d``
   * - ``netlink-port-state``
     - ``2af1e4f52934084e2b7eda7ea9f0c60b3c8cc325``
   * - ``io-uring-submission-state``
     - ``7a7b9d1d9c087bc2c55fc96794ff6a2de094f197``
   * - ``perf-context-state``
     - ``6a4be334fab156c82c46b09b0668a5015fb4a71f``
   * - ``crypto-transform-state``
     - ``141a7462469583a28a3a32b2b3f79181527dcb48``

Each package is a separate signed-off commit on its own
``rs-core/wave7-PACKAGE`` branch.  Each was atomically pushed with the
package branch, ``master``, and ``rs`` after its validation passed.

Stage closure
-------------

The mandatory objective contains 12 stages.  Each stage contains six complete
packages and one passing integrated gate.

.. list-table::
   :header-rows: 1

   * - Stage
     - Gate record
     - Packages
     - Result
   * - A
     - :doc:`native-wave7-stage-a`
     - 6 complete
     - pass
   * - B
     - :doc:`native-wave7-stage-b`
     - 6 complete
     - pass
   * - C
     - :doc:`native-wave7-stage-c`
     - 6 complete
     - pass
   * - D
     - :doc:`native-wave7-stage-d`
     - 6 complete
     - pass
   * - E
     - :doc:`native-wave7-stage-e`
     - 6 complete
     - pass
   * - F
     - :doc:`native-wave7-stage-f`
     - 6 complete
     - pass
   * - G
     - :doc:`native-wave7-stage-g`
     - 6 complete
     - pass
   * - H
     - :doc:`native-wave7-stage-h`
     - 6 complete
     - pass
   * - I
     - :doc:`native-wave7-stage-i`
     - 6 complete
     - pass
   * - J
     - :doc:`native-wave7-stage-j`
     - 6 complete
     - pass
   * - K
     - :doc:`native-wave7-stage-k`
     - 6 complete
     - pass
   * - L
     - :doc:`native-wave7-stage-l`
     - 6 complete
     - pass

Evidence
--------

The full report checks source ownership, direct Rust definitions, retained
boundary rows, roadmap status, coverage entries, stage commits, Kconfig
coverage, configuration logs, object roles, helper counts, export classes,
test ownership, and instruction counts.

Each package retains its focused KUnit matrix, failure recovery, four-worker
concurrency, adjacent regression, startup, strict-frame, Clippy, Rustdoc,
Sphinx, formatting, negative-gate, and external-module ABI evidence in its
package document and retained-boundary section.  Each optional package also
has a strict package gate record created with ``--require-commits``,
``--require-builds``, and ``--require-symbols``.

The mandatory reporter change added the explicit ``--mandatory-only``
selector and unit coverage for its command-line option and package
selection.  All 23 reporter tests pass.  The historical Stage L gate has 48
integrated starts, 488 selected cases, 464 eligible passes, 24 expected SMP1
skips, and no failure.

Completion
----------

All 72 mandatory packages and all 12 integrated stage gates completed before
the optional sequence.  All ten optional packages then completed without a
new stage gate.  The combined full report contains 82 complete packages and
has no failures.  Both ``master`` and ``rs`` contain the mandatory commits,
the ten optional package commits, and this final report commit.
