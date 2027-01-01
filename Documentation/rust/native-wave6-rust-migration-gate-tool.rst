.. SPDX-License-Identifier: GPL-2.0

Native Rust Wave 6 migration gate tool
======================================

Scope
-----

``scripts/rust_migration_gate.py`` reports evidence for native Rust migration
packages. It checks source ownership, retained boundaries, configuration
coverage, symbol ownership, and roadmap status. The tool reads existing
artifacts. It does not build, boot, or modify the kernel tree.

The tool covers the Wave 6 roadmap and also accepts other wave suffixes. Its
strict mode requires an explicit package record and complete build evidence.

Commands
--------

Report the complete wave without build or symbol records:

.. code-block:: shell

   python3 -B scripts/rust_migration_gate.py wave --root .

Report only the mandatory packages and stage gates:

.. code-block:: shell

   python3 -B scripts/rust_migration_gate.py wave \
     --mandatory-only --root .

The optional package counts remain in the summary. Pending optional packages
do not enter package reports or the wave failure list in this mode.

Report one package:

.. code-block:: shell

   python3 -B scripts/rust_migration_gate.py package perf-event-state --root .

Require complete package evidence:

.. code-block:: shell

   python3 -B scripts/rust_migration_gate.py package perf-event-state \
     --root . --record package-record.json \
     --require-commits --require-builds --require-symbols

Repeat ``--build CLASS=PATH`` and ``--build-log CLASS=PATH`` for the eight
build classes: ``native``, ``fallback``, ``conly``, ``kasan``,
``kasan-native``, ``kcsan``, ``rt``, and ``production``. The aliases
``c-only`` and ``preempt-rt`` normalize to ``conly`` and ``rt``.

The commands accept ``--git``, ``--nm``, and ``--objdump`` to select the host
tools. ``--output FILE`` writes the JSON report to a file. The tool writes no
other file.

Inputs
------

The package report reads these repository files:

* ``Documentation/rust/native-WAVE-roadmap.rst``.
* ``Documentation/rust/native-WAVE-stage-NAME.rst`` for each stage.
* ``Documentation/rust/native-WAVE-PACKAGE.rst`` for the package.
* ``Documentation/rust/native-WAVE-boundary-inventory.rst``.
* ``Documentation/rust/native-port-coverage.rst``.
* ``MAINTAINERS``.

Stage tables can retain a rejected historical package as a reserved position.
The parser keeps that row in ``rejected_packages`` for audit history but
excludes it from the accepted package set, mandatory package count, package
reports, and gate-package comparison. A later accepted replacement keeps the
number of its roadmap row, so an accepted package can retain its recorded
position without making rejected work a completion requirement.

Git history supplies package commits and added Kconfig declarations. A stage
gate document supplies mandatory package commits and order. Build directories
supply ``.config`` files, ELF objects, disassembly input, ``vmlinux.symvers``,
and the KUnit object path. Build logs supply compiler warnings and errors.

The parser accepts both underlined package entries and historical
definition-list entries in the coverage ledger. A coverage entry matches the
exact package document link. A record can also name an older evidence
document. If no explicit link exists, one unique entry that describes the same
direct Rust entries can satisfy the check.

Boundary exit evidence can come from the retained-boundary section, the
package document, or a package ``Review conditions`` section with at least
two reopen conditions. Coverage validation can use a ``Test:`` or
``Validation:`` label or descriptive test prose. Risk evidence can come from
the coverage entry or the package risk and review sections.

Report format
-------------

The report uses schema ``rust-migration-gate/v1``. A wave report contains the
wave summary, stage reports, package reports, and a flat failure list. A
package report contains:

* ``source_ownership`` for commits, changed files, direct definitions, and
  maintained paths.
* ``boundary_inventory`` for complete boundary rows and risk or exit evidence.
* ``configuration_coverage`` for Kconfig values and W=1 logs.
* ``symbol_class`` for source definitions, ELF ownership, helper counts,
  export classes, KUnit symbols, and instruction counts.
* ``stage_status`` for roadmap, coverage, stage gate, and commit evidence.
* ``failures`` for every failed check in those areas.

The process returns ``0`` for a passing report and ``1`` for a valid report
with failed checks. An invalid command line, unreadable input, malformed JSON,
invalid record, or failed required host command returns ``2`` and reports the
error on standard error.

Package records
---------------

A package record uses schema ``rust-migration-gate-record/v1``. The top-level
fields are:

* ``package`` names one roadmap package.
* ``configs`` and ``kunit_config`` name the package RUST option and its KUnit
  option.
* ``rust_sources`` lists Rust source files that must contain direct
  ``#[export]`` definitions.
* ``maintained_paths`` lists repository paths that must exist and match
  ``MAINTAINERS``. The package document is always checked.
* ``config_expectations`` adds per-class configuration assertions.
* ``objects`` maps build classes to the Rust and C ELF objects to inspect.
* ``entries`` lists production linker symbols and expected export classes.
* ``helpers`` declares the retained C helper prefix, count, and header.
* ``test_prefixes`` lists the Rust KUnit symbol prefixes.
* ``kunit_object`` names the object that is present only in KUnit builds.
* ``evidence_links`` optionally lists older coverage-ledger document names.

Each ``entries`` item is either a linker symbol string or an object with
``symbol`` and ``export`` fields. Symbols do not include ``()``. Export
classes are ``unexported``, ``gpl``, ``ordinary``, or an exact
``vmlinux.symvers`` string. The default is ``unexported``.

Each ``config_expectations`` value is ``y``, ``m``, or ``n``. A record can
assert additional values, such as ``KASAN=y`` or ``PROVE_LOCKING=y``. It
cannot override the required ``RUST``, package, or KUnit values.

All paths are relative. Absolute paths and paths containing ``..`` are
invalid. Unknown fields and duplicate entries are invalid.

A complete strict record for a production package declares:

* ``native`` Rust and C objects.
* ``fallback`` Rust and C objects.
* ``conly`` C objects.
* ``production`` Rust and C objects.
* All documented production entries.
* A helper prefix, count, and header.
* At least one Rust test prefix and a KUnit object.

The record does not replace measurement. Each entry must have a direct Rust
``#[export]`` definition and must match the package document. Native Rust
must define it, Native C must not define it, Fallback and C-only C objects
must define it, and Fallback and Production Rust objects must not define it.
Production Rust must define it and Production C must not. Disassembly must
contain the symbol. Native, Fallback, C-only, and Production
``vmlinux.symvers`` must match the expected export class.

The helper prefix must cover every ``rust_helper_`` declaration in its header.
Header names, Native helper count, and Production helper names must agree.
Fallback and C-only C objects must contain no native helpers. Native Rust
must contain each test prefix and Fallback, C-only, and Production objects
must contain none.

Configuration discovery adds every package ``RUST_*`` and KUnit declaration
found in the package commit. A record must agree with those declarations.
``--require-builds`` requires all eight build directories and all eight W=1
logs. Each supplied log must contain no compiler warning or error.

Limits
------

The tool verifies recorded evidence. Build and boot success remains the
responsibility of the build and KUnit validation workflow. The tool does not
parse C and Rust function signatures, structure layout, lock order, or
runtime behavior.

The caller assigns each build directory its class. A record can assert
diagnostic configuration values for those classes. The tool does not infer
the class from KASAN, KCSAN, or PREEMPT_RT configuration names alone.

The semantic coverage fallback is deliberately strict. It succeeds only when
one ledger entry describes the same direct Rust entries as the package
document. Otherwise the ledger needs the exact document link or a record
evidence alias.

Validation
----------

``scripts/rust_migration_gate_test.py`` exercises roadmap parsing, headerless
and multiline boundary tables, review-condition evidence, modern and legacy
coverage entries, Kconfig discovery, configuration expectations, symbol
ownership, helper scope, fallback absence, export classes, disassembly, and
exit codes ``0``, ``1``, and ``2``. The tests use temporary fake Git, ``nm``,
and ``objdump`` commands.

The whole-wave report covers 70 Wave 6 packages, 60 mandatory packages, ten
stage gates, and ten optional packages. A complete record for
``perf-event-state`` passes strict configuration and symbol checks against the
eight final build directories and W=1 logs. It verifies six direct entries,
75 C helpers, two Rust KUnit symbols, six GPL exports, and all six
disassembly records.

Negative tests cover a mismatched export class, a changed helper count, a
helper outside the declared prefix, a Fallback Rust definition, a missing
Fallback C definition, a missing direct Rust definition, an omitted
documented entry, missing object roles, and malformed records.

This package is a host tool. It has no kernel Kconfig option, kernel object,
ABI export, or boot test. The unit tests, whole-wave report, strict
``perf-event-state`` audit, focused Sphinx build, strict checkpatch, and
``git diff --check`` provide its validation.

Review conditions
-----------------

Reopen this package if any of these conditions changes:

* A report schema or package record field changes.
* The set of build classes or KUnit build classes changes.
* Kconfig discovery or required configuration expectations change.
* Symbol, helper, export, KUnit, or disassembly rules change.
* Coverage-link matching, boundary evidence, or package review evidence
  changes.
* A command exit status or output file behavior changes.
