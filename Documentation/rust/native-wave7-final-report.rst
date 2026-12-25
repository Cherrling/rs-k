.. SPDX-License-Identifier: GPL-2.0

Native Rust Wave 7 mandatory final report
=========================================

Report
------

The final mandatory Wave 7 report uses the
``rust-migration-gate/v1`` schema.
It audits all mandatory packages and integrated stage gates while it keeps
optional-package counts in the summary.

.. code-block:: shell

   python3 -B scripts/rust_migration_gate.py wave \
     --root . --wave wave7 --mandatory-only

The final JSON report has these results:

* ``status`` is ``pass``.
* ``failures`` is ``[]``.
* ``mandatory_packages`` is 72 and ``mandatory_complete`` is 72.
* ``stage_gates`` is 12 and ``stage_gates_complete`` is 12.
* ``packages_reported`` is 72.
* ``optional_packages`` is 10 and ``optional_complete`` is 0.

``mandatory_only`` is true.
Pending optional packages remain visible in the summary.
They do not enter the package report list or failure list in mandatory mode.

Stage closure
-------------

Each stage contains six complete packages and one passing integrated gate.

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

The report checks source ownership, direct Rust definitions, retained
boundary rows, roadmap status, coverage entries, stage commits, Kconfig
coverage, configuration logs, object roles, helper counts, export classes,
test ownership, and instruction counts.

Each package retains its focused KUnit matrix, failure recovery, four-worker
concurrency, adjacent regression, startup, strict-frame, Clippy, Rustdoc,
Sphinx, formatting, negative-gate, and external-module ABI evidence in its
package document and retained-boundary section.

The final reporter change adds the explicit ``--mandatory-only`` selector and
unit coverage for its command-line option and package selection.
All 23 reporter tests pass.
The final Stage L gate has 48 integrated starts, 488 selected cases, 464
eligible passes, 24 expected SMP1 skips, and no failure.

Completion
----------

All 72 mandatory packages and all twelve integrated stage gates are complete.
Both ``master`` and ``rs`` contain the package, stage, and report commits.
The optional sequence remains available and starts with
``epoll-watch-state``.
