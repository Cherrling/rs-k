#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0

"""Tests for scripts/rust_migration_gate.py."""

from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import os
import stat
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any, Dict, Optional

sys.dont_write_bytecode = True

SCRIPT = Path(__file__).with_name("rust_migration_gate.py")
SPEC = importlib.util.spec_from_file_location(
    "rust_migration_gate", SCRIPT
)
if SPEC is None or SPEC.loader is None:
    raise RuntimeError(f"cannot load {SCRIPT}")
gate = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(gate)


PACKAGE = "example-state"
CONFIG = "RUST_EXAMPLE_STATE"
KUNIT_CONFIG = "EXAMPLE_STATE_KUNIT_TEST"
HELPER_PREFIX = "rust_helper_example_state_"
TEST_PREFIX = "rust_example_state_test_"


def write_executable(path: Path, content: str) -> Path:
    path.write_text(content, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return path


def write_object(path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"\x7fELF")


def write_symvers(
    build: Path, first_export: Optional[str] = "EXPORT_SYMBOL_GPL"
) -> None:
    lines: list[str] = []
    if first_export is not None:
        lines.append(
            f"0x00000000\tfirst_entry\tvmlinux\t{first_export}\t"
        )
    (build / "vmlinux.symvers").write_text(
        "\n".join(lines) + ("\n" if lines else ""), encoding="utf-8"
    )


def write_config(path: Path, values: Dict[str, str]) -> None:
    lines: list[str] = []
    for name, value in sorted(values.items()):
        if value == "n":
            lines.append(f"# CONFIG_{name} is not set")
        else:
            lines.append(f"CONFIG_{name}={value}")
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def make_symbol_environment(
    base: Path,
    *,
    fallback_rust_duplicate: bool = False,
    omit_fallback_first: bool = False,
    cli_documents: bool = False,
) -> Dict[str, Any]:
    root = base / "root"
    docs = root / "Documentation/rust"
    rust = root / "rust/kernel"
    headers = root / "include/linux"
    docs.mkdir(parents=True)
    rust.mkdir(parents=True)
    headers.mkdir(parents=True)

    package_document = docs / f"native-wave6-{PACKAGE}.rst"
    package_document.write_text(
        """Example state
=============

Scope
-----

This fixture owns two example production entries.

Rust directly defines two production entries:

* ``first_entry()``.
* ``second_entry()``.

Retained C boundary
-------------------

C retains the shared layout and complete fallback.

Review conditions
-----------------

Reopen this package if either condition changes:

* The shared layout changes.
* The retained helper boundary changes.
""",
        encoding="utf-8",
    )

    rust_source = rust / "example_state.rs"
    rust_source.write_text(
        """#[export]
unsafe extern "C" fn first_entry() {}

#[export]
unsafe extern "C" fn second_entry() {}
""",
        encoding="utf-8",
    )

    helper_header = headers / "example-state-rust.h"
    helper_header.write_text(
        """void rust_helper_example_state_one(void);
void rust_helper_example_state_two(void);
""",
        encoding="utf-8",
    )

    builds = {
        name: base / "builds" / name for name in gate.BUILD_CLASSES
    }
    for build in builds.values():
        build.mkdir(parents=True)
        write_object(build / "state.o")

    for name in ("native", "fallback", "production"):
        write_object(builds[name] / "kernel.o")
    for name in ("native", "fallback", "conly", "production"):
        write_symvers(builds[name])
    for name in gate.KUNIT_BUILDS:
        write_object(builds[name] / "test_example.o")

    fallback_rust_symbols = ["first_entry"] if fallback_rust_duplicate else []
    fake_nm = write_executable(
        base / "nm",
        f"""#!/usr/bin/env python3
import sys

path = sys.argv[-1].replace("\\\\", "/")
fallback_rust = {fallback_rust_symbols!r}
fallback_c = ["second_entry"] if {omit_fallback_first!r} else [
    "first_entry", "second_entry"
]

if path.endswith("/native/kernel.o"):
    names = [
        "first_entry", "second_entry",
        "rust_example_state_test_reset",
    ]
elif path.endswith("/native/state.o"):
    names = [
        "rust_helper_example_state_one",
        "rust_helper_example_state_two",
    ]
elif path.endswith("/fallback/kernel.o"):
    names = fallback_rust
elif path.endswith("/fallback/state.o"):
    names = fallback_c
elif path.endswith("/conly/state.o"):
    names = ["first_entry", "second_entry"]
elif path.endswith("/production/kernel.o"):
    names = ["first_entry", "second_entry"]
elif path.endswith("/production/state.o"):
    names = [
        "rust_helper_example_state_one",
        "rust_helper_example_state_two",
    ]
else:
    names = []

for index, name in enumerate(names):
    print(f"{{index * 16:016x}} 0000000000000010 T {{name}}")
""",
    )

    fake_objdump = write_executable(
        base / "objdump",
        """#!/usr/bin/env python3
print("0000000000000000 <first_entry>:")
print("   0: nop")
print("   1: ret")
print("0000000000000010 <second_entry>:")
print("   0: nop")
print("   1: nop")
print("   2: ret")
""",
    )

    fake_git = write_executable(
        base / "git",
        """#!/usr/bin/env python3
raise SystemExit(1)
""",
    )

    logs = {name: base / "logs" / f"{name}.log" for name in gate.BUILD_CLASSES}
    for log in logs.values():
        log.parent.mkdir(parents=True, exist_ok=True)
        log.write_text("", encoding="utf-8")

    record: Dict[str, Any] = {
        "schema": gate.RECORD_SCHEMA,
        "package": PACKAGE,
        "configs": [CONFIG],
        "kunit_config": KUNIT_CONFIG,
        "rust_sources": ["rust/kernel/example_state.rs"],
        "maintained_paths": [
            f"Documentation/rust/native-wave6-{PACKAGE}.rst",
            "rust/kernel/example_state.rs",
            "include/linux/example-state-rust.h",
        ],
        "objects": {
            "native": {
                "rust": ["kernel.o"],
                "c": ["state.o"],
            },
            "fallback": {
                "rust": ["kernel.o"],
                "c": ["state.o"],
            },
            "conly": {
                "c": ["state.o"],
            },
            "production": {
                "rust": ["kernel.o"],
                "c": ["state.o"],
            },
        },
        "entries": [
            {"symbol": "first_entry", "export": "gpl"},
            {"symbol": "second_entry", "export": "unexported"},
        ],
        "helpers": {
            "prefix": HELPER_PREFIX,
            "count": 2,
            "header": "include/linux/example-state-rust.h",
        },
        "test_prefixes": [TEST_PREFIX],
        "kunit_object": "test_example.o",
    }

    if cli_documents:
        (docs / "native-wave6-roadmap.rst").write_text(
            f"""Example roadmap
===============

Optional packages
-----------------

The optional packages run in this order:

1. ``{PACKAGE}``.

``{PACKAGE}`` is complete and recorded in
:doc:`native-wave6-{PACKAGE}`.
""",
            encoding="utf-8",
        )
        (docs / "native-wave6-boundary-inventory.rst").write_text(
            f"""Example inventory
=================

Example state
-------------

The package document is :doc:`native-wave6-{PACKAGE}`.

.. list-table::

   * - Boundary
     - Owner
     - Reason
     - Test
   * - Example layout
     - Example
     - Shared storage
     - Native and fallback checks

The layout risk is a changed shared offset. The exit condition is a clean
native, fallback, diagnostic, and symbol matrix.
""",
            encoding="utf-8",
        )
        (docs / "native-port-coverage.rst").write_text(
            f"""Coverage ledger
===============

Example state
-------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-{PACKAGE}`.

Rust directly defines ``first_entry()`` and ``second_entry()``. Rust owns the
state transitions while C retains the layout and fallback.

Test: Native and fallback builds pass focused SMP1 and SMP4 cases.

Risk: A wrong transition can publish stale state.
""",
            encoding="utf-8",
        )
        (root / "MAINTAINERS").write_text(
            f"""EXAMPLE
F: Documentation/rust/native-wave6-{PACKAGE}.rst
F: include/linux/example-state-rust.h
F: rust/kernel/example_state.rs
""",
            encoding="utf-8",
        )

        expectations = gate.standard_config_expectations(
            [CONFIG], KUNIT_CONFIG
        )
        for name, build in builds.items():
            write_config(
                build / ".config",
                expectations[name],
            )

    return {
        "root": root,
        "docs": docs,
        "builds": builds,
        "logs": logs,
        "record": record,
        "nm": fake_nm,
        "objdump": fake_objdump,
        "git": fake_git,
        "package_document": package_document,
        "rust_source": rust_source,
        "helper_header": helper_header,
    }


class TestParsing(unittest.TestCase):
    def test_roadmap_excludes_rejected_slots_without_renumbering(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            docs = root / "Documentation/rust"
            docs.mkdir(parents=True)
            (docs / "native-wave6-roadmap.rst").write_text(
                """Example roadmap
===============

Stage A: example stage
----------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Description
     - Status
   * - ``alpha-state``
     - Alpha work
     - Complete
   * - ``retired-state``
     - Rejected before code changes
     - Rejected
   * - ``gamma-state``
     - Gamma work
     - Pending

Optional packages
-----------------

1. ``beta-state``.

The next optional package is ``beta-state``.
""",
                encoding="utf-8",
            )

            roadmap = gate.parse_roadmap(root, "wave6")
            stage = roadmap["stages"]["A"]
            self.assertEqual(
                [package["name"] for package in stage["packages"]],
                ["alpha-state", "gamma-state"],
            )
            self.assertEqual(
                [package["order"] for package in stage["packages"]],
                ["A1", "A3"],
            )
            self.assertEqual(
                [package["name"] for package in stage["rejected_packages"]],
                ["retired-state"],
            )
            self.assertEqual(
                list(roadmap["mandatory_packages"]),
                ["alpha-state", "gamma-state"],
            )

    def test_roadmap_parses_stages_and_optional_status(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            docs = root / "Documentation/rust"
            docs.mkdir(parents=True)
            (docs / "native-wave6-roadmap.rst").write_text(
                """Example roadmap
===============

Stage A: example stage
----------------------

.. list-table::
   :header-rows: 1

   * - Package
     - Description
     - Status
   * - ``alpha-state``
     - Alpha work
     - Complete

The integrated Stage A gate is recorded in :doc:`native-wave6-stage-a`.

Optional packages
-----------------

1. ``beta-state``.
2. ``gamma-state``.

``beta-state`` is complete and recorded in
:doc:`native-wave6-beta-state`.
The next optional package is ``gamma-state``.
""",
                encoding="utf-8",
            )

            roadmap = gate.parse_roadmap(root, "wave6")
            self.assertEqual(roadmap["errors"], [])
            alpha = roadmap["mandatory_packages"]["alpha-state"]
            self.assertEqual(alpha["stage"], "A")
            self.assertEqual(alpha["order"], "A1")
            self.assertEqual(alpha["status"], "Complete")
            self.assertEqual(
                roadmap["stages"]["A"]["gate_link"],
                "native-wave6-stage-a",
            )
            optional = {
                item["name"]: item
                for item in roadmap["optional_packages"]
            }
            self.assertEqual(optional["beta-state"]["status"], "Complete")
            self.assertEqual(
                optional["beta-state"]["doc_link"],
                "native-wave6-beta-state",
            )
            self.assertEqual(optional["gamma-state"]["status"], "Pending")

    def test_headerless_boundary_table_and_multiline_cells(self):
        text = """.. list-table::

   * - Boundary
     - Owner
     - Reason
     - Test
   * - First
       layout
     - VFS
     - Shared
       storage
     - Native
       checks
"""
        tables = gate.parse_list_tables(text)
        self.assertEqual(len(tables), 1)
        table = tables[0]
        self.assertTrue(table["inferred_headers"])
        self.assertEqual(
            table["headers"],
            ["Boundary", "Owner", "Reason", "Test"],
        )
        self.assertEqual(
            table["rows"],
            [["First layout", "VFS", "Shared storage", "Native checks"]],
        )

        inventory = f"""Inventory
=========

Example
-------

The package document is :doc:`native-wave6-{PACKAGE}`.

{text}
The layout risk is a changed offset.
"""
        parsed = gate.parse_boundary_inventory(
            inventory, "wave6", PACKAGE
        )
        self.assertIsNotNone(parsed)
        self.assertEqual(len(parsed["rows"]), 1)
        self.assertEqual(parsed["row_errors"], [])
        self.assertTrue(parsed["headers_inferred"])
        self.assertTrue(parsed["has_risk"])
        self.assertFalse(parsed["has_exit_condition"])

    def test_review_conditions_supply_exit_evidence(self):
        package_text = """Example
========

Risks
-----

A layout risk is stale state.

Review conditions
-----------------

Reopen this package if either condition changes:

* The layout changes.
* A helper starts selecting policy.

The exit condition is a clean symbol and test matrix.
"""
        evidence = gate.parse_package_review_evidence(package_text)
        self.assertTrue(evidence["has_risk"])
        self.assertTrue(evidence["has_exit_condition"])
        self.assertTrue(evidence["has_review_conditions"])
        self.assertEqual(evidence["review_items"], 2)

    def test_coverage_body_prose_and_legacy_direct_entry_match(self):
        package_text = (
            "Example\n=======\n\nRust directly defines "
            "``first_entry()`` and ``second_entry()``.\n"
        )
        coverage = """Coverage
========

Native example state
--------------------

Status: ``migrated``.

Evidence: :doc:`native-wave6-example-state`.

Rust directly defines ``first_entry()`` and ``second_entry()``.
Native and fallback builds pass six cases on SMP1 and SMP4. An ordering
risk is stale publication.

Legacy example
  Status: ``migrated``.

  Evidence: :doc:`native-legacy-example`.

  Rust directly defines ``first_entry()`` and ``second_entry()``.

  Test: Native and fallback builds pass focused cases.
"""
        legacy_coverage = """Coverage
========

Legacy example
  Status: ``migrated``.

  Evidence: :doc:`native-legacy-example`.

  Rust directly defines ``first_entry()`` and ``second_entry()``.

  Test: Native and fallback builds pass focused cases.
"""
        modern = gate.parse_coverage_entry(
            coverage,
            "wave6",
            PACKAGE,
            package_text=package_text,
        )
        self.assertEqual(modern["heading"], "Native example state")
        self.assertEqual(modern["match"], "exact-document-link")
        self.assertTrue(modern["has_test"])
        self.assertTrue(modern["has_risk"])
        self.assertEqual(
            modern["direct_symbols"],
            ["first_entry", "second_entry"],
        )

        semantic = gate.parse_coverage_entry(
            legacy_coverage,
            "wave6",
            "legacy-package",
            package_text=(
                "Legacy\n======\n\nRust directly defines "
                "``first_entry()`` and ``second_entry()``.\n"
            ),
        )
        self.assertEqual(semantic["heading"], "Legacy example")
        self.assertEqual(semantic["match"], "direct-entry-overlap")
        self.assertTrue(semantic["has_test"])

        aliased = gate.parse_coverage_entry(
            legacy_coverage,
            "wave6",
            "aliased-package",
            evidence_links=["native-legacy-example"],
            package_text=package_text,
        )
        self.assertEqual(aliased["heading"], "Legacy example")
        self.assertEqual(aliased["match"], "evidence-link-alias")

    def test_direct_symbols_skip_internal_state_entries(self):
        text = """Rust directly defines ``public_entry()``.

Rust also directly defines these internal state entries:

* ``rust_internal_entry()``.
"""
        self.assertEqual(
            gate.documented_direct_symbols(text),
            {"public_entry"},
        )


class TestRecords(unittest.TestCase):
    def test_load_records_validates_and_normalizes(self):
        record = {
            "schema": gate.RECORD_SCHEMA,
            "package": PACKAGE,
            "configs": ["config_rust_example_state"],
            "kunit_config": "config_example_state_kunit_test",
            "objects": {
                "C-ONLY": {"c": ["state.o"]},
            },
            "entries": [
                "first_entry",
                {
                    "symbol": "second_entry",
                    "export": "ordinary",
                    "c_only_required": False,
                },
            ],
            "helpers": {
                "prefix": HELPER_PREFIX,
                "count": 2,
            },
            "test_prefixes": [TEST_PREFIX],
            "evidence_links": ["native-legacy-example"],
        }
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "record.json"
            path.write_text(json.dumps(record), encoding="utf-8")
            loaded = gate.load_records([path])[PACKAGE]
            self.assertEqual(loaded["configs"], [CONFIG])
            self.assertEqual(loaded["kunit_config"], KUNIT_CONFIG)
            self.assertEqual(list(loaded["objects"]), ["conly"])
            self.assertEqual(
                loaded["entries"],
                [
                    {"symbol": "first_entry", "export": "unexported"},
                    {
                        "symbol": "second_entry",
                        "export": "ordinary",
                        "c_only_required": False,
                    },
                ],
            )

    def test_load_records_rejects_malformed(self):
        cases = {
            "unknown schema": {
                "schema": "rust-migration-gate-record/v0",
                "package": PACKAGE,
            },
            "unknown field": {
                "schema": gate.RECORD_SCHEMA,
                "package": PACKAGE,
                "unexpected": True,
            },
            "absolute path": {
                "schema": gate.RECORD_SCHEMA,
                "package": PACKAGE,
                "rust_sources": ["/tmp/example.rs"],
            },
            "path traversal": {
                "schema": gate.RECORD_SCHEMA,
                "package": PACKAGE,
                "maintained_paths": ["../outside"],
            },
            "duplicate object role": {
                "schema": gate.RECORD_SCHEMA,
                "package": PACKAGE,
                "objects": {
                    "native": {
                        "rust": ["kernel.o"],
                        "c": ["kernel.o"],
                    },
                },
            },
            "parenthesized symbol": {
                "schema": gate.RECORD_SCHEMA,
                "package": PACKAGE,
                "entries": ["first_entry()"],
            },
            "bad c-only boolean": {
                "schema": gate.RECORD_SCHEMA,
                "package": PACKAGE,
                "entries": [
                    {
                        "symbol": "first_entry",
                        "c_only_required": "no",
                    },
                ],
            },
            "bad helper count": {
                "schema": gate.RECORD_SCHEMA,
                "package": PACKAGE,
                "helpers": {
                    "prefix": HELPER_PREFIX,
                    "count": True,
                },
            },
        }
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            for name, record in cases.items():
                with self.subTest(name=name):
                    path = directory / f"{name.replace(' ', '-')}.json"
                    path.write_text(json.dumps(record), encoding="utf-8")
                    with self.assertRaises(gate.GateError):
                        gate.load_records([path])

            malformed = directory / "malformed.json"
            malformed.write_text("{", encoding="utf-8")
            with self.assertRaisesRegex(gate.GateError, "invalid JSON"):
                gate.load_records([malformed])


class TestConfiguration(unittest.TestCase):
    def test_standard_expectations_and_discovery_union(self):
        expectations = gate.standard_config_expectations(
            [CONFIG], KUNIT_CONFIG
        )
        self.assertEqual(set(expectations), set(gate.BUILD_CLASSES))
        self.assertEqual(expectations["native"]["RUST"], "y")
        self.assertEqual(expectations["native"][CONFIG], "y")
        self.assertEqual(expectations["native"][KUNIT_CONFIG], "y")
        self.assertEqual(expectations["conly"]["RUST"], "n")
        self.assertEqual(expectations["fallback"][CONFIG], "n")
        self.assertEqual(expectations["production"][KUNIT_CONFIG], "n")
        self.assertEqual(expectations["rt"][KUNIT_CONFIG], "y")

        record = {
            "configs": ["RUST_OTHER"],
            "kunit_config": "OTHER_KUNIT_TEST",
        }
        commits = [
            {
                "config_symbols": [
                    CONFIG,
                    KUNIT_CONFIG,
                ]
            }
        ]
        builds, kunit, discovered, errors = gate.infer_configs(
            commits, record
        )
        self.assertEqual(builds, [CONFIG, "RUST_OTHER"])
        self.assertEqual(kunit, KUNIT_CONFIG)
        self.assertEqual(
            discovered,
            sorted([CONFIG, KUNIT_CONFIG]),
        )
        self.assertEqual(len(errors), 2)

    def test_record_cannot_override_required_expectation(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "root"
            root.mkdir()
            builds = {
                name: Path(temp) / "builds" / name
                for name in gate.BUILD_CLASSES
            }
            logs = {
                name: Path(temp) / "logs" / f"{name}.log"
                for name in gate.BUILD_CLASSES
            }
            expectations = gate.standard_config_expectations(
                [CONFIG], KUNIT_CONFIG
            )
            for name, build in builds.items():
                build.mkdir(parents=True)
                write_config(build / ".config", expectations[name])
                logs[name].parent.mkdir(parents=True, exist_ok=True)
                logs[name].write_text("", encoding="utf-8")

            record = {
                "configs": [CONFIG],
                "kunit_config": KUNIT_CONFIG,
                "config_expectations": {
                    "native": {"RUST": "n"},
                },
            }
            report, failures = gate.audit_configuration_coverage(
                PACKAGE,
                [],
                record,
                builds,
                logs,
                True,
            )
            self.assertEqual(report["status"], "fail")
            names = {item["name"] for item in failures}
            self.assertIn("record_config_expectations", names)
            self.assertNotIn("config:native", names)

    def test_record_can_disable_feature_and_kunit_config_for_rt(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "root"
            root.mkdir()
            builds = {
                name: Path(temp) / "builds" / name
                for name in gate.BUILD_CLASSES
            }
            logs = {
                name: Path(temp) / "logs" / f"{name}.log"
                for name in gate.BUILD_CLASSES
            }
            expectations = gate.standard_config_expectations(
                [CONFIG], KUNIT_CONFIG
            )
            expectations["rt"][CONFIG] = "n"
            expectations["rt"][KUNIT_CONFIG] = "n"
            for name, build in builds.items():
                build.mkdir(parents=True)
                write_config(build / ".config", expectations[name])
                logs[name].parent.mkdir(parents=True, exist_ok=True)
                logs[name].write_text("", encoding="utf-8")

            record = {
                "configs": [CONFIG],
                "kunit_config": KUNIT_CONFIG,
                "config_expectations": {
                    "rt": {
                        CONFIG: "n",
                        KUNIT_CONFIG: "n",
                    },
                },
            }
            report, failures = gate.audit_configuration_coverage(
                PACKAGE,
                [],
                record,
                builds,
                logs,
                True,
            )
            self.assertEqual(failures, [])
            self.assertEqual(report["status"], "pass")

    def test_require_builds_requires_configs_and_logs(self):
        with tempfile.TemporaryDirectory() as temp:
            build = Path(temp) / "native"
            build.mkdir()
            write_config(
                build / ".config",
                gate.standard_config_expectations(
                    [CONFIG], KUNIT_CONFIG
                )["native"],
            )
            record = {
                "configs": [CONFIG],
                "kunit_config": KUNIT_CONFIG,
            }
            report, failures = gate.audit_configuration_coverage(
                PACKAGE,
                [],
                record,
                {"native": build},
                {},
                True,
            )
            names = {item["name"] for item in failures}
            self.assertIn("required_builds", names)
            self.assertIn("required_build_logs", names)
            self.assertEqual(report["status"], "fail")

    def test_build_log_counts_ignore_packaging_noise(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "build.log"
            path.write_text(
                "Documentation/.renames.txt: warning: ignored by one "
                "of the .gitignore files\n"
                "kernel/example.c: warning: real warning\n"
                "make: *** [Makefile:1] Error 2\n",
                encoding="utf-8",
            )
            counts = gate.build_log_counts(path)
            self.assertEqual(counts, {"warnings": 1, "errors": 1})


class TestSymbolOwnership(unittest.TestCase):
    def make_audit(
        self,
        temp: str,
        *,
        fallback_rust_duplicate: bool = False,
        omit_fallback_first: bool = False,
    ) -> Dict[str, Any]:
        fixture = make_symbol_environment(
            Path(temp),
            fallback_rust_duplicate=fallback_rust_duplicate,
            omit_fallback_first=omit_fallback_first,
        )
        record = fixture["record"]
        gate.validate_record(Path("record.json"), record)
        runner = gate.CommandRunner(
            fixture["root"],
            git=str(fixture["git"]),
            nm=str(fixture["nm"]),
            objdump=str(fixture["objdump"]),
        )
        report, failures = gate.audit_symbol_class(
            fixture["root"],
            "wave6",
            PACKAGE,
            fixture["builds"],
            record,
            ["rust/kernel/example_state.rs"],
            runner,
            True,
        )
        fixture["audit_report"] = report
        fixture["audit_failures"] = failures
        return fixture

    def test_positive_symbol_ownership(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = self.make_audit(temp)
            self.assertEqual(fixture["audit_failures"], [])
            report = fixture["audit_report"]
            self.assertEqual(report["status"], "pass")
            self.assertEqual(len(report["entries"]), 2)
            self.assertEqual(report["entries"][0]["instructions"], 2)
            self.assertEqual(report["helpers"]["native_c"], 2)
            self.assertEqual(
                report["tests"]["native_present"],
                {TEST_PREFIX: 1},
            )

    def test_record_controls_rt_kunit_object_expectation(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = self.make_audit(temp)
            record = fixture["record"]
            record["config_expectations"] = {
                "rt": {KUNIT_CONFIG: "n"},
            }
            (fixture["builds"]["rt"] / record["kunit_object"]).unlink()
            runner = gate.CommandRunner(
                fixture["root"],
                git=str(fixture["git"]),
                nm=str(fixture["nm"]),
                objdump=str(fixture["objdump"]),
            )
            report, failures = gate.audit_symbol_class(
                fixture["root"],
                "wave6",
                PACKAGE,
                fixture["builds"],
                record,
                ["rust/kernel/example_state.rs"],
                runner,
                True,
            )
            names = {item["name"] for item in failures}
            self.assertNotIn("kunit_object:rt", names)
            self.assertEqual(report["status"], "pass")

    def test_missing_native_kunit_object_still_fails(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = self.make_audit(temp)
            record = fixture["record"]
            (fixture["builds"]["native"] / record["kunit_object"]).unlink()
            runner = gate.CommandRunner(
                fixture["root"],
                git=str(fixture["git"]),
                nm=str(fixture["nm"]),
                objdump=str(fixture["objdump"]),
            )
            _, failures = gate.audit_symbol_class(
                fixture["root"],
                "wave6",
                PACKAGE,
                fixture["builds"],
                record,
                ["rust/kernel/example_state.rs"],
                runner,
                True,
            )
            names = {item["name"] for item in failures}
            self.assertIn("kunit_object:native", names)

    def test_export_class_mismatch_fails(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = self.make_audit(temp)
            record = fixture["record"]
            record["entries"][0]["export"] = "ordinary"
            # Re-run with the mutated declaration and the same objects.
            runner = gate.CommandRunner(
                fixture["root"],
                git=str(fixture["git"]),
                nm=str(fixture["nm"]),
                objdump=str(fixture["objdump"]),
            )
            report, failures = gate.audit_symbol_class(
                fixture["root"],
                "wave6",
                PACKAGE,
                fixture["builds"],
                record,
                ["rust/kernel/example_state.rs"],
                runner,
                True,
            )
            names = {item["name"] for item in failures}
            self.assertIn("export:native:first_entry", names)
            self.assertEqual(report["status"], "fail")

    def test_c_only_optional_entry_must_be_absent(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = self.make_audit(temp)
            record = fixture["record"]
            record["entries"][1]["c_only_required"] = False
            runner = gate.CommandRunner(
                fixture["root"],
                git=str(fixture["git"]),
                nm=str(fixture["nm"]),
                objdump=str(fixture["objdump"]),
            )
            _, failures = gate.audit_symbol_class(
                fixture["root"],
                "wave6",
                PACKAGE,
                fixture["builds"],
                record,
                ["rust/kernel/example_state.rs"],
                runner,
                True,
            )
            names = {item["name"] for item in failures}
            self.assertIn("conly_c_absent:second_entry", names)

    def test_c_only_optional_entry_can_be_owned_by_original_c_layer(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = self.make_audit(temp)
            record = fixture["record"]
            record["entries"][1]["c_only_required"] = False
            nm = fixture["nm"]
            text = nm.read_text(encoding="utf-8")
            old = (
                'elif path.endswith("/conly/state.o"):\n'
                '    names = ["first_entry", "second_entry"]'
            )
            new = (
                'elif path.endswith("/conly/state.o"):\n'
                '    names = ["first_entry"]'
            )
            self.assertIn(old, text)
            nm.write_text(text.replace(old, new), encoding="utf-8")
            runner = gate.CommandRunner(
                fixture["root"],
                git=str(fixture["git"]),
                nm=str(nm),
                objdump=str(fixture["objdump"]),
            )
            report, failures = gate.audit_symbol_class(
                fixture["root"],
                "wave6",
                PACKAGE,
                fixture["builds"],
                record,
                ["rust/kernel/example_state.rs"],
                runner,
                True,
            )
            self.assertEqual(failures, [])
            self.assertEqual(report["status"], "pass")

    def test_helper_count_mismatch_fails(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = make_symbol_environment(Path(temp))
            record = fixture["record"]
            gate.validate_record(Path("record.json"), record)
            record["helpers"]["count"] = 3
            runner = gate.CommandRunner(
                fixture["root"],
                nm=str(fixture["nm"]),
                objdump=str(fixture["objdump"]),
            )
            _, failures = gate.audit_symbol_class(
                fixture["root"],
                "wave6",
                PACKAGE,
                fixture["builds"],
                record,
                [],
                runner,
                True,
            )
            names = {item["name"] for item in failures}
            self.assertIn("helper_count:native", names)
            self.assertIn("helper_header_count", names)

    def test_helper_prefix_must_cover_header(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = make_symbol_environment(Path(temp))
            record = fixture["record"]
            gate.validate_record(Path("record.json"), record)
            header = fixture["helper_header"]
            header.write_text(
                header.read_text(encoding="utf-8")
                + "void rust_helper_unrelated_helper(void);\n",
                encoding="utf-8",
            )
            runner = gate.CommandRunner(
                fixture["root"],
                nm=str(fixture["nm"]),
                objdump=str(fixture["objdump"]),
            )
            _, failures = gate.audit_symbol_class(
                fixture["root"],
                "wave6",
                PACKAGE,
                fixture["builds"],
                record,
                [],
                runner,
                True,
            )
            names = {item["name"] for item in failures}
            self.assertIn("helper_prefix_scope", names)

    def test_fallback_rust_definition_is_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = self.make_audit(
                temp, fallback_rust_duplicate=True
            )
            names = {item["name"] for item in fixture["audit_failures"]}
            self.assertIn(
                "fallback_rust_absent:first_entry",
                names,
            )

    def test_missing_fallback_c_definition_is_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = self.make_audit(
                temp, omit_fallback_first=True
            )
            names = {item["name"] for item in fixture["audit_failures"]}
            self.assertIn("fallback_c:first_entry", names)

    def test_missing_rust_direct_definition_is_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = make_symbol_environment(Path(temp))
            record = fixture["record"]
            gate.validate_record(Path("record.json"), record)
            source = fixture["rust_source"]
            source.write_text(
                source.read_text(encoding="utf-8").replace(
                    "#[export]\nunsafe extern \"C\" fn first_entry",
                    "unsafe extern \"C\" fn first_entry",
                ),
                encoding="utf-8",
            )
            runner = gate.CommandRunner(
                fixture["root"],
                nm=str(fixture["nm"]),
                objdump=str(fixture["objdump"]),
            )
            _, failures = gate.audit_symbol_class(
                fixture["root"],
                "wave6",
                PACKAGE,
                fixture["builds"],
                record,
                ["rust/kernel/example_state.rs"],
                runner,
                True,
            )
            names = {item["name"] for item in failures}
            self.assertIn("rust_source:first_entry", names)

    def test_record_cannot_omit_documented_entry(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = make_symbol_environment(Path(temp))
            record = fixture["record"]
            gate.validate_record(Path("record.json"), record)
            record["entries"] = [record["entries"][0]]
            runner = gate.CommandRunner(
                fixture["root"],
                nm=str(fixture["nm"]),
                objdump=str(fixture["objdump"]),
            )
            _, failures = gate.audit_symbol_class(
                fixture["root"],
                "wave6",
                PACKAGE,
                fixture["builds"],
                record,
                [],
                runner,
                True,
            )
            names = {item["name"] for item in failures}
            self.assertIn("documented_entries", names)

    def test_strict_record_requires_object_roles(self):
        with tempfile.TemporaryDirectory() as temp:
            fixture = make_symbol_environment(Path(temp))
            record = fixture["record"]
            gate.validate_record(Path("record.json"), record)
            record["objects"].pop("fallback")
            runner = gate.CommandRunner(
                fixture["root"],
                nm=str(fixture["nm"]),
                objdump=str(fixture["objdump"]),
            )
            _, failures = gate.audit_symbol_class(
                fixture["root"],
                "wave6",
                PACKAGE,
                fixture["builds"],
                record,
                [],
                runner,
                True,
            )
            names = {item["name"] for item in failures}
            self.assertIn("required_objects:fallback:rust", names)
            self.assertIn("required_objects:fallback:c", names)

    def test_symbol_and_disassembly_parsers(self):
        symbols = gate.parse_nm(
            "0000000000000000 0000000000000010 T first_entry\n"
            "0000000000000020 0000000000000004 t local_entry\n"
        )
        self.assertEqual(
            gate.defined_text_symbols(symbols, "first_entry")[0]["size"],
            16,
        )
        self.assertEqual(
            gate.defined_text_symbols(symbols, "local_entry")[0]["type"],
            "t",
        )
        blocks = gate.parse_objdump_blocks(
            "0000000000000000 <first_entry>:\n"
            "   0: nop\n"
            "   1: ret\n"
            "0000000000000010 <second_entry>:\n"
            "   0: nop\n"
        )
        self.assertEqual(
            blocks,
            {"first_entry": 2, "second_entry": 1},
        )


class TestCommandLine(unittest.TestCase):
    def make_cli_fixture(
        self, temp: str
    ) -> tuple[Path, list[str], Dict[str, Any]]:
        fixture = make_symbol_environment(
            Path(temp), cli_documents=True
        )
        record_path = Path(temp) / "record.json"
        record_path.write_text(
            json.dumps(fixture["record"]), encoding="utf-8"
        )
        args = [
            "package",
            PACKAGE,
            "--root",
            str(fixture["root"]),
            "--record",
            str(record_path),
            "--git",
            str(fixture["git"]),
            "--nm",
            str(fixture["nm"]),
            "--objdump",
            str(fixture["objdump"]),
            "--require-builds",
            "--require-symbols",
        ]
        for name, build in fixture["builds"].items():
            args.extend(("--build", f"{name}={build}"))
        for name, log in fixture["logs"].items():
            args.extend(("--build-log", f"{name}={log}"))
        fixture["record_path"] = record_path
        return fixture["root"], args, fixture

    def run_cli(
        self, args: list[str]
    ) -> tuple[int, str, str]:
        stdout = io.StringIO()
        stderr = io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(
            stderr
        ):
            status = gate.main(args)
        return status, stdout.getvalue(), stderr.getvalue()

    def test_exit_codes(self):
        with tempfile.TemporaryDirectory() as temp:
            _, args, fixture = self.make_cli_fixture(temp)

            status, output, error = self.run_cli(args)
            self.assertEqual(status, 0, error)
            self.assertEqual(error, "")
            report = json.loads(output)
            self.assertEqual(report["status"], "pass")
            self.assertEqual(report["schema"], gate.SCHEMA)

            record = fixture["record"]
            record["entries"][0]["export"] = "ordinary"
            fixture["record_path"].write_text(
                json.dumps(record), encoding="utf-8"
            )
            status, output, error = self.run_cli(args)
            self.assertEqual(status, 1, error)
            self.assertEqual(error, "")
            report = json.loads(output)
            self.assertEqual(report["status"], "fail")
            self.assertIn(
                "export:native:first_entry",
                {item["name"] for item in report["failures"]},
            )

            fixture["record_path"].write_text(
                json.dumps(
                    {
                        "schema": "rust-migration-gate-record/v0",
                        "package": PACKAGE,
                    }
                ),
                encoding="utf-8",
            )
            status, output, error = self.run_cli(args)
            self.assertEqual(status, 2)
            self.assertEqual(output, "")
            self.assertIn("schema must be", error)

    def test_mandatory_only_parser_and_package_selection(self):
        args = gate.build_parser().parse_args(["wave", "--mandatory-only"])
        self.assertTrue(args.mandatory_only)

        roadmap = {
            "mandatory_packages": {
                "mandatory-state": {"name": "mandatory-state"},
            },
            "optional_packages": [
                {"name": "optional-state"},
            ],
        }
        self.assertEqual(
            gate.wave_package_names(roadmap),
            ["mandatory-state", "optional-state"],
        )
        self.assertEqual(
            gate.wave_package_names(roadmap, include_optional=False),
            ["mandatory-state"],
        )


if __name__ == "__main__":
    unittest.main()
