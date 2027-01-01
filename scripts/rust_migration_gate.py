#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0

"""Read-only gate reporter for native Rust kernel migrations."""

from __future__ import annotations

import argparse
import fnmatch
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Any, Dict, Iterable, List, Optional, Sequence, Tuple


SCHEMA = "rust-migration-gate/v1"
RECORD_SCHEMA = "rust-migration-gate-record/v1"

BUILD_CLASSES = (
    "native",
    "fallback",
    "conly",
    "kasan",
    "kasan-native",
    "kcsan",
    "rt",
    "production",
)
KUNIT_BUILDS = frozenset(("native", "kasan-native", "kcsan", "rt"))
C_FALLBACK_BUILDS = frozenset(("fallback", "kasan", "conly"))

BUILD_ALIASES = {
    "c-only": "conly",
    "conly": "conly",
    "preempt-rt": "rt",
}

BOUNDARY_HEADERS = frozenset(("boundary", "owner", "reason", "test"))

LIST_TABLE_RE = re.compile(r"^(?P<indent>\s*)\.\. list-table::\s*$")
LIST_ROW_RE = re.compile(r"^(?P<indent>\s*)\* - (?P<text>.*)$")
LIST_CELL_RE = re.compile(r"^(?P<indent>\s*)- (?P<text>.*)$")
LIST_OPTION_RE = re.compile(
    r"^\s*:(?P<name>[A-Za-z0-9-]+):\s*(?P<value>.*)$"
)
DOC_LINK_RE = re.compile(r":doc:`([^`]+)`")
CODE_SPAN_RE = re.compile(r"``([^`]+)``")
FUNCTION_SPAN_RE = re.compile(
    r"``([A-Za-z_][A-Za-z0-9_]*\(\))``"
)
DIRECT_ENTRY_DECL_RE = re.compile(
    r"\bdirectly defines\b|"
    r"\b(?:defines?|moves?|contains?|declares?)\b.*"
    r"\b(?:direct\s+)?(?:production\s+)?entries?\b|"
    r"\bdirect\s+production\s+entr(?:y|ies)\b",
    re.IGNORECASE,
)
HEX_HASH_RE = re.compile(r"\b[0-9a-f]{7,40}\b")
CONFIG_DECL_RE = re.compile(
    r"^\+\s*(?:menu)?config\s+([A-Z0-9_]+)\s*$", re.MULTILINE
)
CONFIG_VALUE_RE = re.compile(r"^CONFIG_([A-Z0-9_]+)=([ymn])\s*(?:#.*)?$")
CONFIG_UNSET_RE = re.compile(r"^# CONFIG_([A-Z0-9_]+) is not set\s*$")
CONFIG_NAME_RE = re.compile(r"^[A-Z][A-Z0-9_]*$")
SYMBOL_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_.$]*$")
PREFIX_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
PACKAGE_RE = re.compile(r"^[a-z0-9]+(?:-[a-z0-9]+)*$")

RECORD_FIELDS = frozenset(
    (
        "schema",
        "package",
        "configs",
        "kunit_config",
        "rust_sources",
        "maintained_paths",
        "config_expectations",
        "objects",
        "entries",
        "helpers",
        "test_prefixes",
        "kunit_object",
        "evidence_links",
    )
)


class GateError(RuntimeError):
    """An error that prevents a gate record from being formed."""


class CommandRunner:
    """Run read-only host commands from the repository root."""

    def __init__(
        self,
        root: Path,
        git: str = "git",
        nm: str = "nm",
        objdump: str = "objdump",
    ):
        self.root = root
        self.git = git
        self.nm = nm
        self.objdump = objdump

    def run(self, argv: Sequence[str], check: bool = True) -> str:
        try:
            done = subprocess.run(
                list(argv),
                cwd=self.root,
                text=True,
                encoding="utf-8",
                errors="replace",
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                check=False,
            )
        except OSError as error:
            raise GateError(f"{argv[0]}: {error}") from error

        if check and done.returncode:
            detail = done.stderr.strip() or done.stdout.strip()
            raise GateError(
                f"{' '.join(argv)} failed with status {done.returncode}: "
                f"{detail}"
            )
        return done.stdout

    def try_run(self, argv: Sequence[str]) -> Optional[str]:
        try:
            return self.run(argv, check=True)
        except GateError:
            return None


class Recorder:
    """Collect checks and failures for one gate area."""

    def __init__(self, area: str):
        self.area = area
        self.checks: List[Dict[str, Any]] = []
        self.failures: List[Dict[str, str]] = []

    def check(
        self,
        name: str,
        passed: bool,
        detail: str,
        **extra: Any,
    ) -> bool:
        item: Dict[str, Any] = {
            "name": name,
            "status": "pass" if passed else "fail",
            "detail": detail,
        }
        item.update(extra)
        self.checks.append(item)
        if not passed:
            self.failures.append(
                {
                    "area": self.area,
                    "name": name,
                    "detail": detail,
                }
            )
        return passed

    def result(self, **extra: Any) -> Dict[str, Any]:
        result: Dict[str, Any] = {
            "status": "fail" if self.failures else "pass",
            "checks": self.checks,
            "failures": self.failures,
        }
        result.update(extra)
        return result


def normalize_build_class(name: str) -> str:
    normalized = name.strip().lower().replace("_", "-")
    return BUILD_ALIASES.get(normalized, normalized)


def normalize_config_name(name: str) -> str:
    return name.strip().upper().removeprefix("CONFIG_")


def collapse_rst(text: str) -> str:
    text = CODE_SPAN_RE.sub(r"\1", text)
    text = DOC_LINK_RE.sub(r"\1", text)
    return re.sub(r"\s+", " ", text).strip()


def indent_width(line: str) -> int:
    return len(line) - len(line.lstrip())


def is_rst_underline(line: str) -> bool:
    stripped = line.rstrip()
    if len(stripped) < 3 or stripped[0] not in "=-~^\"'`#*+":
        return False
    return len(set(stripped)) == 1


def split_rst_sections(text: str) -> List[Dict[str, Any]]:
    """Split unindented underlined RST headings into sections."""

    lines = text.splitlines()
    headings: List[Tuple[int, str, int]] = []
    for index in range(len(lines) - 1):
        title = lines[index].strip()
        if not title or lines[index][0].isspace():
            continue
        underline = lines[index + 1].rstrip()
        if not is_rst_underline(underline):
            continue
        if len(underline.strip()) < len(title):
            continue
        headings.append((index, title, len(underline.strip())))

    sections: List[Dict[str, Any]] = []
    for position, (start, title, width) in enumerate(headings):
        body_start = start + 2
        end = (
            headings[position + 1][0]
            if position + 1 < len(headings)
            else len(lines)
        )
        sections.append(
            {
                "title": title,
                "level": width,
                "start": start,
                "end": end,
                "lines": lines[start:end],
                "body": "\n".join(lines[body_start:end]),
            }
        )
    return sections


def parse_list_tables(text: str) -> List[Dict[str, Any]]:
    """Parse simple RST list-tables, including multiline cells."""

    lines = text.splitlines()
    tables: List[Dict[str, Any]] = []
    index = 0

    while index < len(lines):
        directive = LIST_TABLE_RE.match(lines[index])
        if not directive:
            index += 1
            continue

        base_indent = len(directive.group("indent"))
        index += 1
        options: Dict[str, str] = {}
        while index < len(lines):
            line = lines[index]
            if not line.strip():
                index += 1
                continue
            option = LIST_OPTION_RE.match(line)
            if option:
                options[option.group("name").lower()] = option.group("value").strip()
                index += 1
                continue
            break

        rows: List[List[str]] = []
        row_indent: Optional[int] = None
        current: Optional[List[str]] = None

        while index < len(lines):
            line = lines[index]
            if not line.strip():
                index += 1
                continue

            indent = indent_width(line)
            row = LIST_ROW_RE.match(line)
            if row and row_indent is None:
                row_indent = len(row.group("indent"))

            if row_indent is None or indent < row_indent:
                break

            if row and indent == row_indent:
                if current is not None:
                    rows.append(current)
                current = [row.group("text").strip()]
                index += 1
                continue

            if current is None or indent <= row_indent:
                break

            cell = LIST_CELL_RE.match(line)
            if cell:
                current.append(cell.group("text").strip())
            else:
                current[-1] = f"{current[-1]} {line.strip()}".strip()
            index += 1

        if current is not None:
            rows.append(current)

        try:
            header_count = int(options.get("header-rows", "0") or "0")
        except ValueError:
            header_count = 0

        headers: List[str] = []
        inferred_headers = False
        if header_count and rows:
            headers = rows[0]
            rows = rows[header_count:]
        elif rows:
            candidate = [
                collapse_rst(cell).strip().lower() for cell in rows[0]
            ]
            if (
                len(candidate) == len(BOUNDARY_HEADERS)
                and frozenset(candidate) == BOUNDARY_HEADERS
            ):
                headers = rows[0]
                rows = rows[1:]
                inferred_headers = True

        tables.append(
            {
                "options": options,
                "headers": headers,
                "raw_headers": headers,
                "rows": rows,
                "base_indent": base_indent,
                "inferred_headers": inferred_headers,
            }
        )

    return tables


def read_text(path: Path) -> str:
    if not path.is_file():
        raise GateError(f"missing file: {path}")
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeError) as error:
        raise GateError(f"cannot read {path}: {error}") from error


def parse_roadmap(root: Path, wave: str) -> Dict[str, Any]:
    relative = Path("Documentation/rust") / f"native-{wave}-roadmap.rst"
    text = read_text(root / relative)
    sections = split_rst_sections(text)
    stages: Dict[str, Dict[str, Any]] = {}
    optional_packages: List[Dict[str, Any]] = []
    errors: List[str] = []

    for section in sections:
        match = re.match(r"^Stage ([A-Z]):\s*(.*)$", section["title"])
        if not match:
            continue

        name = match.group(1)
        gate_links = [
            link
            for link in DOC_LINK_RE.findall(section["body"])
            if f"native-{wave}-stage-" in link
        ]
        package_rows: List[Dict[str, Any]] = []

        for table in parse_list_tables(section["body"]):
            headers = [collapse_rst(cell).lower() for cell in table["headers"]]
            package_index = None
            status_index = None
            description_index = None

            if "package" in headers and "status" in headers:
                package_index = headers.index("package")
                status_index = headers.index("status")
                for candidate, header in enumerate(headers):
                    if candidate not in (package_index, status_index):
                        description_index = candidate
                        break
            elif not headers and table["rows"]:
                if all(len(row) >= 3 for row in table["rows"]):
                    first = collapse_rst(table["rows"][0][0])
                    last = collapse_rst(table["rows"][0][-1])
                    if first and first.endswith("-state") and last in (
                        "Complete",
                        "Pending",
                    ):
                        package_index = 0
                        description_index = 1
                        status_index = len(table["rows"][0]) - 1

            if package_index is None or status_index is None:
                continue

            for row in table["rows"]:
                if len(row) <= max(package_index, status_index):
                    errors.append(f"short Stage {name} package row")
                    continue
                package = collapse_rst(row[package_index]).strip("` ")
                status = collapse_rst(row[status_index]).strip("` ")
                description = ""
                if description_index is not None and description_index < len(row):
                    description = collapse_rst(row[description_index])
                package_rows.append(
                    {
                        "name": package,
                        "description": description,
                        "status": status,
                        "order": f"{name}{len(package_rows) + 1}",
                    }
                )

        accepted_packages = [
            package
            for package in package_rows
            if package["status"] != "Rejected"
        ]
        rejected_packages = [
            package
            for package in package_rows
            if package["status"] == "Rejected"
        ]
        stages[name] = {
            "name": name,
            "title": section["title"],
            "gate_link": gate_links[0] if gate_links else None,
            "packages": accepted_packages,
            "rejected_packages": rejected_packages,
            "gate_mentioned": bool(
                re.search(rf"Stage {name} gate", section["body"])
            ),
        }

    optional_section = next(
        (
            section
            for section in sections
            if section["title"].strip().lower() == "optional packages"
        ),
        None,
    )
    if optional_section is None:
        errors.append("roadmap has no Optional packages section")
    else:
        lines = optional_section["lines"]
        listed: List[Tuple[int, str]] = []
        for line in lines:
            item = re.match(r"^\s*(\d+)\.\s+``([^`]+)``\.\s*$", line)
            if item:
                listed.append((int(item.group(1)), item.group(2)))
        listed.sort()

        body = optional_section["body"]
        for order, package in listed:
            mark = f"``{re.escape(package)}``"
            complete = re.search(
                mark + r"\s+(?:is|has)\s+complete", body, re.IGNORECASE
            )
            next_package = re.search(
                rf"The next optional package is {mark}\.", body
            )
            status = (
                "Complete"
                if complete
                else "Pending"
                if next_package
                else "Unknown"
            )
            links = [
                link
                for link in DOC_LINK_RE.findall(body)
                if link == f"native-{wave}-{package}"
            ]
            optional_packages.append(
                {
                    "order": order,
                    "name": package,
                    "status": status,
                    "doc_link": links[0] if links else None,
                }
            )

    mandatory_packages: Dict[str, Dict[str, Any]] = {}
    for stage_name, stage in stages.items():
        for package in stage["packages"]:
            entry = dict(package)
            entry.update(
                {
                    "stage": stage_name,
                    "gate_link": stage["gate_link"],
                }
            )
            mandatory_packages[package["name"]] = entry

    return {
        "path": str(relative),
        "stages": stages,
        "mandatory_packages": mandatory_packages,
        "optional_packages": optional_packages,
        "errors": errors,
    }


def parse_stage_commits(
    root: Path, wave: str, stage_name: str
) -> Dict[str, Any]:
    relative = (
        Path("Documentation/rust")
        / f"native-{wave}-stage-{stage_name.lower()}.rst"
    )
    path = root / relative
    if not path.is_file():
        return {
            "path": str(relative),
            "exists": False,
            "packages": {},
            "errors": [f"missing stage gate document: {relative}"],
        }

    text = read_text(path)
    packages: Dict[str, Dict[str, Any]] = {}
    errors: List[str] = []
    for table in parse_list_tables(text):
        headers = [collapse_rst(cell).lower() for cell in table["headers"]]
        if "package" not in headers or "commit" not in headers:
            continue
        package_index = headers.index("package")
        commit_index = headers.index("commit")
        order_index = headers.index("order") if "order" in headers else None
        for row in table["rows"]:
            if len(row) <= max(package_index, commit_index):
                errors.append(f"short package row in {relative}")
                continue
            package = collapse_rst(row[package_index]).strip("` ")
            commits = HEX_HASH_RE.findall(row[commit_index])
            packages[package] = {
                "order": (
                    collapse_rst(row[order_index])
                    if order_index is not None
                    else "unknown"
                ),
                "commits": commits,
            }
    if not packages:
        errors.append(f"no package commit table in {relative}")

    return {
        "path": str(relative),
        "exists": True,
        "packages": packages,
        "errors": errors,
    }


def parse_package_review_evidence(text: str) -> Dict[str, Any]:
    """Extract review and risk evidence from a package document."""

    sections = split_rst_sections(text)
    has_risk = False
    has_exit_condition = False
    review_sections = 0
    review_items = 0
    has_review_conditions = False

    for section in sections:
        title = section["title"].strip().lower()
        body = section["body"]
        if title in ("risk", "risks") or re.search(
            r"\brisks?\b", body, re.IGNORECASE
        ):
            has_risk = True
        if re.search(r"\bexit condition\b", body, re.IGNORECASE):
            has_exit_condition = True
        if title != "review conditions":
            continue

        items = sum(
            1
            for line in body.splitlines()
            if re.match(r"^\s*[*-]\s+\S", line)
        )
        review_sections += 1
        review_items += items
        if items >= 2 and re.search(r"\breopen\b", body, re.IGNORECASE):
            has_review_conditions = True

    return {
        "has_risk": has_risk,
        "has_exit_condition": has_exit_condition,
        "review_sections": review_sections,
        "review_items": review_items,
        "has_review_conditions": has_review_conditions,
    }


def parse_boundary_inventory(
    text: str, wave: str, package: str
) -> Optional[Dict[str, Any]]:
    target = f":doc:`native-{wave}-{package}`"
    for section in split_rst_sections(text):
        if target not in section["body"] and target not in "\n".join(section["lines"]):
            continue

        for table in parse_list_tables(section["body"]):
            headers = [collapse_rst(cell).lower() for cell in table["headers"]]
            if set(headers) != {"boundary", "owner", "reason", "test"}:
                continue
            if len(headers) != 4:
                continue

            rows: List[Dict[str, str]] = []
            row_errors: List[str] = []
            for row_number, row in enumerate(table["rows"], start=1):
                if len(row) != 4:
                    row_errors.append(
                        f"boundary row {row_number} has {len(row)} cells"
                    )
                    continue
                values = {
                    headers[index]: collapse_rst(row[index])
                    for index in range(4)
                }
                empty = [key for key, value in values.items() if not value]
                if empty:
                    row_errors.append(
                        f"boundary row {row_number} has empty "
                        + ", ".join(empty)
                    )
                rows.append(values)

            body = section["body"]
            return {
                "section": section["title"],
                "doc_link": target,
                "rows": rows,
                "row_errors": row_errors,
                "has_risk": bool(re.search(r"\brisk\b", body, re.IGNORECASE)),
                "has_exit_condition": bool(
                    re.search(r"\bexit condition\b", body, re.IGNORECASE)
                ),
                "headers_inferred": table["inferred_headers"],
            }

    return None


def _coverage_entry_from_block(
    title: str, body: str
) -> Optional[Dict[str, Any]]:
    doc_links = DOC_LINK_RE.findall(body)
    status = re.search(r"Status:\s*``([^`]+)``", body)
    has_evidence = bool(re.search(r"\bEvidence:\s*", body))
    if not doc_links or not has_evidence:
        return None

    collapsed = collapse_rst(body)
    labeled_validation = bool(
        re.search(
            r"^\s*(?:Test|Tests|Validation|Checks):\s*\S",
            body,
            re.MULTILINE | re.IGNORECASE,
        )
    )
    prose_validation = bool(
        len(collapsed.split()) >= 8
        and re.search(
            r"\b(?:test|suite|boot|build|case|matrix|check)s?\b",
            collapsed,
            re.IGNORECASE,
        )
        and re.search(
            r"\b(?:pass|passed|passes|verified|validated|completed|"
            r"succeeded|ran|run)\b",
            collapsed,
            re.IGNORECASE,
        )
    )
    labeled_risk = bool(
        re.search(
            r"^\s*Risks?:\s*\S",
            body,
            re.MULTILINE | re.IGNORECASE,
        )
    )
    prose_risk = bool(
        re.search(r"\brisks?\b", collapsed, re.IGNORECASE)
    )
    has_exit_condition = bool(
        re.search(r"\bexit condition\b", collapsed, re.IGNORECASE)
    )

    return {
        "heading": title,
        "status": status.group(1) if status else None,
        "doc_links": doc_links,
        "has_evidence": has_evidence,
        "has_test": labeled_validation or prose_validation,
        "has_risk": labeled_risk or prose_risk or has_exit_condition,
        "has_exit_condition": has_exit_condition,
        "body": body,
    }


def parse_coverage_entries(text: str) -> List[Dict[str, Any]]:
    """Parse underlined and definition-list coverage-ledger entries."""

    entries: List[Dict[str, Any]] = []
    seen: set[Tuple[str, str]] = set()

    def add_entry(title: str, body: str) -> None:
        if body.count("Status:") > 1:
            return
        entry = _coverage_entry_from_block(title, body)
        if entry is None:
            return
        key = (entry["heading"], entry["body"])
        if key in seen:
            return
        seen.add(key)
        entries.append(entry)

    for section in split_rst_sections(text):
        body_lines = section["body"].splitlines()
        first_definition: Optional[int] = None
        for index, line in enumerate(body_lines):
            if (
                not line.strip()
                or line[0].isspace()
                or (
                    index + 1 < len(body_lines)
                    and is_rst_underline(body_lines[index + 1])
                )
            ):
                continue
            cursor = index + 1
            while (
                cursor < len(body_lines)
                and not body_lines[cursor].strip()
            ):
                cursor += 1
            if (
                cursor >= len(body_lines)
                or not body_lines[cursor][0].isspace()
            ):
                continue
            end = cursor + 1
            while end < len(body_lines):
                if (
                    body_lines[end].strip()
                    and not body_lines[end][0].isspace()
                ):
                    break
                end += 1
            block = "\n".join(body_lines[cursor:end])
            if (
                "Status:" in block
                and "Evidence:" in block
                and DOC_LINK_RE.search(block)
            ):
                first_definition = index
                break
        own_body = (
            "\n".join(body_lines[:first_definition])
            if first_definition is not None
            else section["body"]
        )
        add_entry(section["title"], own_body)

    lines = text.splitlines()
    index = 0
    while index < len(lines):
        line = lines[index]
        if not line.strip() or line[0].isspace():
            index += 1
            continue
        if (
            index + 1 < len(lines)
            and is_rst_underline(lines[index + 1])
        ):
            index += 2
            continue

        title = line.strip()
        cursor = index + 1
        while cursor < len(lines) and not lines[cursor].strip():
            cursor += 1
        if cursor >= len(lines) or not lines[cursor][0].isspace():
            index += 1
            continue

        start = cursor
        cursor += 1
        while cursor < len(lines):
            if not lines[cursor].strip() or lines[cursor][0].isspace():
                cursor += 1
                continue
            break
        add_entry(title, "\n".join(lines[start:cursor]))
        index = cursor

    return entries


def documented_direct_symbols(text: str) -> set[str]:
    """Return documented direct Rust entries without parentheses."""

    lines = text.splitlines()
    symbols: set[str] = set()
    index = 0
    while index < len(lines):
        line = lines[index]
        if not DIRECT_ENTRY_DECL_RE.search(line):
            index += 1
            continue
        if re.search(
            r"\b(?:internal|internal-state|helper|retained|unexported|"
            r"not selected)\b",
            line,
            re.IGNORECASE,
        ):
            index += 1
            continue

        block: List[str] = []
        cursor = index
        while (
            cursor < len(lines)
            and lines[cursor].strip()
            and not re.match(r"^\s*[*-]\s+\S", lines[cursor])
        ):
            block.append(lines[cursor])
            cursor += 1

        next_line = cursor
        while next_line < len(lines) and not lines[next_line].strip():
            next_line += 1
        if next_line < len(lines) and re.match(
            r"^\s*[*-]\s+\S", lines[next_line]
        ):
            cursor = next_line
            while cursor < len(lines):
                candidate = lines[cursor]
                if not candidate.strip():
                    lookahead = cursor + 1
                    while (
                        lookahead < len(lines)
                        and not lines[lookahead].strip()
                    ):
                        lookahead += 1
                    if lookahead < len(lines) and (
                        re.match(r"^\s*[*-]\s+\S", lines[lookahead])
                        or lines[lookahead][0].isspace()
                    ):
                        cursor += 1
                        continue
                    break
                if re.match(r"^\s*[*-]\s+\S", candidate) or (
                    candidate[0].isspace()
                ):
                    block.append(candidate)
                    cursor += 1
                    continue
                break

        symbols.update(
            name[:-2]
            for name in FUNCTION_SPAN_RE.findall("\n".join(block))
        )
        index = max(index + 1, cursor)

    return symbols


def normalize_doc_links(values: Iterable[str]) -> set[str]:
    links: set[str] = set()
    for value in values:
        extracted = DOC_LINK_RE.findall(value)
        candidates = extracted or [value]
        for candidate in candidates:
            name = candidate.strip().strip("`")
            if name.startswith("Documentation/rust/"):
                name = name[len("Documentation/rust/") :]
            if name.endswith(".rst"):
                name = name[:-4]
            if name:
                links.add(name)
    return links


def parse_coverage_entry(
    text: str,
    wave: str,
    package: str,
    evidence_links: Sequence[str] = (),
    package_text: Optional[str] = None,
    entries: Optional[Sequence[Dict[str, Any]]] = None,
) -> Optional[Dict[str, Any]]:
    target = f":doc:`native-{wave}-{package}`"
    parsed_entries = (
        list(entries) if entries is not None else parse_coverage_entries(text)
    )

    def result(entry: Dict[str, Any], match: str) -> Dict[str, Any]:
        matched = dict(entry)
        matched["match"] = match
        matched["direct_symbols"] = sorted(
            documented_direct_symbols(entry["body"])
        )
        matched.pop("body", None)
        return matched

    for entry in parsed_entries:
        if any(
            target == f":doc:`{link}`" for link in entry["doc_links"]
        ):
            return result(entry, "exact-document-link")

    aliases = normalize_doc_links(evidence_links)
    if aliases:
        for entry in parsed_entries:
            if any(link in aliases for link in entry["doc_links"]):
                return result(entry, "evidence-link-alias")

    expected_direct = (
        documented_direct_symbols(package_text)
        if package_text is not None
        else set()
    )
    if expected_direct:
        candidates = [
            entry
            for entry in parsed_entries
            if documented_direct_symbols(entry["body"]) == expected_direct
        ]
        if len(candidates) == 1:
            return result(candidates[0], "direct-entry-overlap")

    return None


def parse_dot_config(path: Path) -> Dict[str, str]:
    values: Dict[str, str] = {}
    for line in read_text(path).splitlines():
        match = CONFIG_VALUE_RE.match(line)
        if match:
            values[match.group(1)] = match.group(2)
            continue
        unset = CONFIG_UNSET_RE.match(line)
        if unset:
            values[unset.group(1)] = "n"
    return values


def config_value(values: Dict[str, str], name: str) -> str:
    return values.get(normalize_config_name(name), "n")


def standard_config_expectations(
    build_configs: Iterable[str], kunit_config: Optional[str]
) -> Dict[str, Dict[str, str]]:
    builds = [normalize_config_name(name) for name in build_configs]
    expectations: Dict[str, Dict[str, str]] = {}
    for build in BUILD_CLASSES:
        current: Dict[str, str] = {}
        if build == "conly":
            current["RUST"] = "n"
        else:
            current["RUST"] = "y"
        for config in builds:
            current[config] = "n" if build in C_FALLBACK_BUILDS else "y"
        if kunit_config:
            normalized = normalize_config_name(kunit_config)
            current[normalized] = "y" if build in KUNIT_BUILDS else "n"
        expectations[build] = current
    return expectations


def parse_maintainers(path: Path) -> List[str]:
    patterns: List[str] = []
    for line in read_text(path).splitlines():
        if line.startswith("F:"):
            pattern = line[2:].strip()
            if pattern:
                patterns.append(pattern)
    return patterns


def match_maintainer(path: str, patterns: Sequence[str]) -> Optional[str]:
    normalized = path.lstrip("./")
    for pattern in patterns:
        if pattern.endswith("/"):
            if normalized.startswith(pattern) or normalized + "/" == pattern:
                return pattern
        elif fnmatch.fnmatchcase(normalized, pattern):
            return pattern
    return None


def parse_nm(output: str) -> Dict[str, List[Dict[str, Any]]]:
    symbols: Dict[str, List[Dict[str, Any]]] = {}
    for line in output.splitlines():
        fields = line.split()
        if len(fields) == 4:
            address, size_text, kind, name = fields
        elif len(fields) == 3:
            address, kind, name = fields
            size_text = None
        else:
            continue
        if len(kind) != 1 or not kind.isalpha():
            continue
        try:
            size = int(size_text, 16) if size_text is not None else None
        except ValueError:
            continue
        symbols.setdefault(name, []).append(
            {
                "address": address,
                "size": size,
                "type": kind,
            }
        )
    return symbols


def defined_text_symbols(
    symbols: Dict[str, List[Dict[str, Any]]], name: str
) -> List[Dict[str, Any]]:
    return [
        entry
        for entry in symbols.get(name, [])
        if entry["type"] in ("T", "t")
    ]


def defined_prefix_symbols(
    symbols: Dict[str, List[Dict[str, Any]]], prefix: str
) -> List[str]:
    return sorted(
        name
        for name, entries in symbols.items()
        if name.startswith(prefix)
        and any(entry["type"] in ("T", "t") for entry in entries)
    )


def parse_symvers(path: Path) -> Dict[str, str]:
    exports: Dict[str, str] = {}
    for line in read_text(path).splitlines():
        fields = line.split("\t")
        if len(fields) < 4:
            continue
        symbol = fields[1].strip()
        export = fields[3].strip()
        if symbol:
            exports[symbol] = export
    return exports


def export_matches(actual: Optional[str], expected: str) -> bool:
    expected = expected.strip()
    if expected == "unexported":
        return actual is None
    if expected == "gpl":
        return actual is not None and "GPL" in actual
    if expected == "ordinary":
        return actual is not None and "GPL" not in actual
    return actual == expected


def parse_objdump_blocks(output: str) -> Dict[str, int]:
    instructions: Dict[str, int] = {}
    current: Optional[str] = None
    symbol_re = re.compile(r"^[0-9a-fA-F]+\s+<([^>]+)>:\s*$")
    instruction_re = re.compile(r"^\s*[0-9a-fA-F]+:\s+\S")
    for line in output.splitlines():
        symbol = symbol_re.match(line.strip())
        if symbol:
            current = symbol.group(1)
            instructions[current] = 0
            continue
        if current is not None and instruction_re.match(line):
            instructions[current] += 1
    return instructions


def find_exported_rust_functions(path: Path) -> Dict[str, str]:
    lines = path.read_text(encoding="utf-8").splitlines()
    found: Dict[str, str] = {}
    for index, line in enumerate(lines):
        if not line.lstrip().startswith("#[export"):
            continue
        for lookahead in range(index + 1, min(index + 8, len(lines))):
            candidate = lines[lookahead].strip()
            if (
                not candidate
                or candidate.startswith("//")
                or candidate.startswith("#[")
            ):
                continue
            function = re.search(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)", candidate)
            if function:
                found.setdefault(
                    function.group(1), f"{path}:{lookahead + 1}"
                )
            break
    return found


def classify_changed_files(paths: Iterable[str]) -> Dict[str, List[str]]:
    groups: Dict[str, List[str]] = {
        "rust": [],
        "c": [],
        "headers": [],
        "tests": [],
        "config": [],
        "build": [],
        "docs": [],
        "other": [],
    }
    for raw_path in sorted(set(paths)):
        path = raw_path.strip()
        name = Path(path).name
        if path.startswith("Documentation/rust/") or path == "MAINTAINERS":
            groups["docs"].append(path)
        elif path.startswith("lib/tests/"):
            groups["tests"].append(path)
        elif path.endswith(".rs") and path.startswith("rust/"):
            groups["rust"].append(path)
        elif path.endswith(".h"):
            groups["headers"].append(path)
        elif name.startswith("Kconfig"):
            groups["config"].append(path)
        elif path.endswith(".c"):
            groups["c"].append(path)
        elif path in ("rust/Makefile", "rust/exports.c", "rust/kernel/lib.rs"):
            groups["build"].append(path)
        else:
            groups["other"].append(path)
    return groups


def resolve_builds(
    assignments: Sequence[str],
) -> Dict[str, Path]:
    result: Dict[str, Path] = {}
    for assignment in assignments:
        if "=" not in assignment:
            raise GateError(
                f"expected CLASS=PATH assignment, received: {assignment}"
            )
        name, raw_path = assignment.split("=", 1)
        build = normalize_build_class(name)
        if build not in BUILD_CLASSES:
            raise GateError(f"unknown build class: {name}")
        if build in result:
            raise GateError(f"duplicate build class: {build}")
        if not raw_path:
            raise GateError(f"empty build path for {build}")
        result[build] = Path(raw_path).resolve()
    return result


def resolve_logs(assignments: Sequence[str]) -> Dict[str, Path]:
    result: Dict[str, Path] = {}
    for assignment in assignments:
        if "=" not in assignment:
            raise GateError(
                f"expected CLASS=PATH assignment, received: {assignment}"
            )
        name, raw_path = assignment.split("=", 1)
        build = normalize_build_class(name)
        if build not in BUILD_CLASSES:
            raise GateError(f"unknown build-log class: {name}")
        if build in result:
            raise GateError(f"duplicate build-log class: {build}")
        if not raw_path:
            raise GateError(f"empty build-log path for {build}")
        result[build] = Path(raw_path).resolve()
    return result


def _record_failure(path: Path, message: str) -> None:
    raise GateError(f"{path}: {message}")


def _validate_relative_path(
    value: Any, path: Path, field: str
) -> str:
    if not isinstance(value, str) or not value or value != value.strip():
        _record_failure(path, f"{field} must be a non-empty relative path")
    candidate = Path(value)
    if candidate.is_absolute() or candidate == Path("."):
        _record_failure(path, f"{field} must be a relative file or directory")
    if ".." in candidate.parts:
        _record_failure(path, f"{field} must not contain '..': {value}")
    return value


def _validate_string_list(
    value: Any, path: Path, field: str, *, nonempty: bool = False
) -> List[str]:
    if not isinstance(value, list):
        _record_failure(path, f"{field} must be a list")
    if nonempty and not value:
        _record_failure(path, f"{field} must not be empty")
    result: List[str] = []
    for number, item in enumerate(value, start=1):
        if not isinstance(item, str) or not item:
            _record_failure(
                path, f"{field}[{number}] must be a non-empty string"
            )
        result.append(item)
    return result


def _validate_config_name(value: Any, path: Path, field: str) -> str:
    if not isinstance(value, str) or not value:
        _record_failure(path, f"{field} must be a configuration name")
    normalized = normalize_config_name(value)
    if not CONFIG_NAME_RE.match(normalized):
        _record_failure(
            path, f"{field} has an invalid configuration name: {value!r}"
        )
    return normalized


def validate_record(path: Path, record: Dict[str, Any]) -> None:
    unknown = sorted(set(record) - RECORD_FIELDS)
    if unknown:
        _record_failure(path, "unknown record field(s): " + ", ".join(unknown))

    if record.get("schema") != RECORD_SCHEMA:
        _record_failure(
            path,
            f"schema must be {RECORD_SCHEMA!r}, got {record.get('schema')!r}",
        )
    package = record.get("package")
    if not isinstance(package, str) or not PACKAGE_RE.match(package):
        _record_failure(path, "package must be a lowercase package name")

    if "configs" in record:
        configs = _validate_string_list(record["configs"], path, "configs")
        normalized = [
            _validate_config_name(name, path, "configs")
            for name in configs
        ]
        if len(normalized) != len(set(normalized)):
            _record_failure(path, "configs contains duplicate entries")
        record["configs"] = normalized

    if "kunit_config" in record and record["kunit_config"] is not None:
        record["kunit_config"] = _validate_config_name(
            record["kunit_config"], path, "kunit_config"
        )

    for field in ("rust_sources", "maintained_paths"):
        if field not in record:
            continue
        values = _validate_string_list(record[field], path, field)
        normalized_paths = [
            _validate_relative_path(value, path, field)
            for value in values
        ]
        if len(normalized_paths) != len(set(normalized_paths)):
            _record_failure(path, f"{field} contains duplicate entries")
        record[field] = normalized_paths

    if "config_expectations" in record:
        values = record["config_expectations"]
        if not isinstance(values, dict):
            _record_failure(path, "config_expectations must be an object")
        expected: Dict[str, Dict[str, str]] = {}
        for raw_build, entries in values.items():
            if not isinstance(raw_build, str):
                _record_failure(
                    path, "config_expectations build names must be strings"
                )
            build = normalize_build_class(raw_build)
            if build not in BUILD_CLASSES:
                _record_failure(
                    path,
                    f"config_expectations has unknown build class: {raw_build}",
                )
            if build in expected:
                _record_failure(
                    path,
                    f"config_expectations has duplicate build class: {build}",
                )
            if not isinstance(entries, dict):
                _record_failure(
                    path,
                    f"config_expectations.{raw_build} must be an object",
                )
            current: Dict[str, str] = {}
            for raw_config, raw_value in entries.items():
                config = _validate_config_name(
                    raw_config, path, f"config_expectations.{raw_build}"
                )
                if raw_value not in ("y", "m", "n"):
                    _record_failure(
                        path,
                        f"config_expectations.{raw_build}.{raw_config} "
                        "must be y, m, or n",
                    )
                if config in current:
                    _record_failure(
                        path,
                        f"config_expectations.{raw_build} has duplicate "
                        f"configuration {config}",
                    )
                current[config] = raw_value
            expected[build] = current
        record["config_expectations"] = expected

    if "objects" in record:
        values = record["objects"]
        if not isinstance(values, dict):
            _record_failure(path, "objects must be an object")
        objects: Dict[str, Dict[str, List[str]]] = {}
        for raw_build, groups in values.items():
            if not isinstance(raw_build, str):
                _record_failure(path, "objects build names must be strings")
            build = normalize_build_class(raw_build)
            if build not in BUILD_CLASSES:
                _record_failure(
                    path, f"objects has unknown build class: {raw_build}"
                )
            if build in objects:
                _record_failure(
                    path, f"objects has duplicate build class: {build}"
                )
            if not isinstance(groups, dict):
                _record_failure(path, f"objects.{raw_build} must be an object")
            unknown_roles = sorted(set(groups) - {"rust", "c"})
            if unknown_roles:
                _record_failure(
                    path,
                    f"objects.{raw_build} has unknown role(s): "
                    + ", ".join(unknown_roles),
                )
            current_groups: Dict[str, List[str]] = {}
            seen_objects: set[str] = set()
            for role in ("rust", "c"):
                if role not in groups:
                    continue
                group = _validate_string_list(
                    groups[role], path, f"objects.{raw_build}.{role}"
                )
                normalized_group = [
                    _validate_relative_path(
                        value, path, f"objects.{raw_build}.{role}"
                    )
                    for value in group
                ]
                if len(normalized_group) != len(set(normalized_group)):
                    _record_failure(
                        path,
                        f"objects.{raw_build}.{role} contains duplicate entries",
                    )
                overlap = seen_objects & set(normalized_group)
                if overlap:
                    _record_failure(
                        path,
                        f"objects.{raw_build} lists an object under two roles: "
                        + ", ".join(sorted(overlap)),
                    )
                seen_objects.update(normalized_group)
                current_groups[role] = normalized_group
            objects[build] = current_groups
        record["objects"] = objects

    if "entries" in record:
        raw_entries = record["entries"]
        if not isinstance(raw_entries, list):
            _record_failure(path, "entries must be a list")
        entries: List[Dict[str, str]] = []
        seen_entries: set[str] = set()
        for number, raw_entry in enumerate(raw_entries, start=1):
            if isinstance(raw_entry, str):
                raw_symbol = raw_entry
                export = "unexported"
                c_only_required = True
            elif isinstance(raw_entry, dict):
                unknown_entry = sorted(
                    set(raw_entry)
                    - {"symbol", "export", "c_only_required"}
                )
                if unknown_entry:
                    _record_failure(
                        path,
                        f"entries[{number}] has unknown field(s): "
                        + ", ".join(unknown_entry),
                    )
                raw_symbol = raw_entry.get("symbol")
                export = raw_entry.get("export", "unexported")
                c_only_required = raw_entry.get(
                    "c_only_required", True
                )
            else:
                _record_failure(
                    path,
                    f"entries[{number}] must be a symbol or an object",
                )

            if not isinstance(raw_symbol, str) or not SYMBOL_RE.match(
                raw_symbol
            ):
                _record_failure(
                    path,
                    f"entries[{number}].symbol must be a linker symbol name",
                )
            if not isinstance(export, str) or not export:
                _record_failure(
                    path, f"entries[{number}].export must be a string"
                )
            if not isinstance(c_only_required, bool):
                _record_failure(
                    path,
                    f"entries[{number}].c_only_required must be a boolean",
                )
            if raw_symbol in seen_entries:
                _record_failure(path, f"duplicate entry symbol {raw_symbol}")
            seen_entries.add(raw_symbol)
            entry = {"symbol": raw_symbol, "export": export}
            if not c_only_required:
                entry["c_only_required"] = False
            entries.append(entry)
        record["entries"] = entries

    if "helpers" in record:
        helpers = record["helpers"]
        if not isinstance(helpers, dict):
            _record_failure(path, "helpers must be an object")
        unknown_helpers = sorted(
            set(helpers) - {"prefix", "count", "header"}
        )
        if unknown_helpers:
            _record_failure(
                path,
                "helpers has unknown field(s): " + ", ".join(unknown_helpers),
            )
        prefix = helpers.get("prefix")
        if not isinstance(prefix, str) or not PREFIX_RE.match(prefix):
            _record_failure(path, "helpers.prefix must be a symbol prefix")
        count = helpers.get("count")
        if isinstance(count, bool) or not isinstance(count, int) or count < 0:
            _record_failure(
                path, "helpers.count must be a non-negative integer"
            )
        if "header" in helpers:
            _validate_relative_path(
                helpers["header"], path, "helpers.header"
            )

    if "test_prefixes" in record:
        prefixes = _validate_string_list(
            record["test_prefixes"], path, "test_prefixes"
        )
        for prefix in prefixes:
            if not PREFIX_RE.match(prefix):
                _record_failure(
                    path, f"invalid test prefix: {prefix!r}"
                )
        if len(prefixes) != len(set(prefixes)):
            _record_failure(path, "test_prefixes contains duplicate entries")
        record["test_prefixes"] = prefixes

    if "kunit_object" in record:
        record["kunit_object"] = _validate_relative_path(
            record["kunit_object"], path, "kunit_object"
        )

    if "evidence_links" in record:
        record["evidence_links"] = _validate_string_list(
            record["evidence_links"], path, "evidence_links"
        )


def load_records(paths: Sequence[Path]) -> Dict[str, Dict[str, Any]]:
    records: Dict[str, Dict[str, Any]] = {}
    for path in paths:
        try:
            record = json.loads(read_text(path))
        except json.JSONDecodeError as error:
            raise GateError(f"{path}: invalid JSON: {error}") from error
        if not isinstance(record, dict):
            raise GateError(f"{path}: record must be a JSON object")
        validate_record(path, record)
        package = record["package"]
        if package in records:
            raise GateError(f"{path}: duplicate record for {package}")
        records[package] = record
    return records


def git_available(runner: CommandRunner) -> bool:
    output = runner.try_run([runner.git, "rev-parse", "--is-inside-work-tree"])
    return output is not None and output.strip() == "true"


def resolve_commit(
    runner: CommandRunner, commit: str
) -> Optional[Dict[str, Any]]:
    resolved = runner.try_run(
        [runner.git, "rev-parse", "--verify", f"{commit}^{{commit}}"]
    )
    if resolved is None:
        return None
    full_hash = resolved.strip().splitlines()[0]
    subject = runner.run([runner.git, "show", "-s", "--format=%s", full_hash])
    changed = runner.run(
        [
            runner.git,
            "diff-tree",
            "--no-commit-id",
            "--name-only",
            "-r",
            full_hash,
        ]
    ).splitlines()
    changed_files = [path.strip() for path in changed if path.strip()]

    config_symbols: List[str] = []
    config_files = [
        path
        for path in changed_files
        if Path(path).name.startswith("Kconfig")
    ]
    if config_files:
        diff = runner.run(
            [
                runner.git,
                "show",
                "--format=",
                "--unified=0",
                full_hash,
                "--",
                *config_files,
            ]
        )
        config_symbols = sorted(set(CONFIG_DECL_RE.findall(diff)))

    return {
        "hash": full_hash,
        "subject": subject.strip(),
        "changed_files": changed_files,
        "config_symbols": config_symbols,
    }


def collect_package_commits(
    runner: CommandRunner,
    wave: str,
    package: str,
    roadmap_entry: Optional[Dict[str, Any]],
    stage_data: Optional[Dict[str, Any]],
    overrides: Sequence[str],
) -> Tuple[List[Dict[str, Any]], List[str]]:
    candidates: List[str] = []
    candidates.extend(overrides)
    if stage_data:
        stage_package = stage_data.get("packages", {}).get(package)
        if stage_package:
            candidates.extend(stage_package.get("commits", []))

    if not candidates and git_available(runner):
        doc = f"Documentation/rust/native-{wave}-{package}.rst"
        output = runner.try_run(
            [runner.git, "log", "--format=%H", "--", doc]
        )
        if output:
            candidates.extend(
                line.strip() for line in output.splitlines() if line.strip()
            )

    unique_candidates = sorted(set(candidates))
    resolved: List[Dict[str, Any]] = []
    errors: List[str] = []
    for candidate in unique_candidates:
        commit = resolve_commit(runner, candidate)
        if commit is None:
            errors.append(f"unresolved package commit: {candidate}")
        else:
            resolved.append(commit)
    return resolved, errors


def infer_configs(
    commits: Sequence[Dict[str, Any]],
    record: Optional[Dict[str, Any]],
) -> Tuple[List[str], Optional[str], List[str], List[str]]:
    discovered: List[str] = []
    for commit in commits:
        discovered.extend(commit.get("config_symbols", []))
    discovered = sorted(set(discovered))

    kunit_discovered = [
        symbol for symbol in discovered if symbol.endswith("_KUNIT_TEST")
    ]
    build_discovered = [
        symbol
        for symbol in discovered
        if symbol.startswith("RUST_") and not symbol.endswith("_KUNIT_TEST")
    ]

    errors: List[str] = []
    if record:
        record_builds = [
            normalize_config_name(name)
            for name in record.get("configs", [])
        ]
        build_configs = sorted(set(build_discovered + record_builds))
        if "configs" in record and build_discovered:
            if set(record_builds) != set(build_discovered):
                errors.append(
                    "record configs do not match Kconfig declarations: "
                    f"recorded {sorted(set(record_builds))}, "
                    f"discovered {sorted(set(build_discovered))}"
                )

        record_kunit = record.get("kunit_config")
        if record_kunit is not None:
            record_kunit = normalize_config_name(record_kunit)
        if len(kunit_discovered) > 1:
            errors.append(
                "multiple KUnit configurations discovered: "
                + ", ".join(kunit_discovered)
            )
        if record_kunit and kunit_discovered:
            if record_kunit != kunit_discovered[0]:
                errors.append(
                    "record KUnit configuration does not match Kconfig "
                    f"declaration: recorded {record_kunit}, "
                    f"discovered {kunit_discovered[0]}"
                )
        kunit = kunit_discovered[0] if kunit_discovered else (
            record_kunit if "kunit_config" in record else None
        )
        return (
            build_configs,
            kunit,
            discovered,
            errors,
        )

    kunit = kunit_discovered[0] if kunit_discovered else None
    return build_discovered, kunit, discovered, errors


def audit_source_ownership(
    root: Path,
    wave: str,
    package: str,
    runner: CommandRunner,
    roadmap_entry: Optional[Dict[str, Any]],
    stage_data: Optional[Dict[str, Any]],
    record: Optional[Dict[str, Any]],
    commit_overrides: Sequence[str],
    require_commits: bool,
) -> Tuple[Dict[str, Any], List[Dict[str, Any]]]:
    report = Recorder("source_ownership")
    doc_path = f"Documentation/rust/native-{wave}-{package}.rst"
    doc_file = root / doc_path

    report.check(
        "package_document",
        doc_file.is_file(),
        f"{doc_path} exists",
    )
    if doc_file.is_file():
        text = read_text(doc_file)
        sections = [section["title"] for section in split_rst_sections(text)]
        report.check(
            "package_scope",
            "Scope" in sections,
            "package document has a Scope section",
            sections=sections,
        )

    commits: List[Dict[str, Any]] = []
    commit_errors: List[str] = []
    if git_available(runner):
        commits, commit_errors = collect_package_commits(
            runner,
            wave,
            package,
            roadmap_entry,
            stage_data,
            commit_overrides,
        )
        report.check(
            "package_commits",
            bool(commits),
            (
                f"{len(commits)} package commit(s) resolved"
                if commits
                else "no package commit resolved"
            ),
            commits=[commit["hash"] for commit in commits],
        )
        for error in commit_errors:
            report.check("commit_resolution", False, error)
    elif require_commits:
        report.check(
            "git_repository",
            False,
            "Git history is required for source ownership",
        )

    changed_files: List[str] = []
    for commit in commits:
        changed_files.extend(commit["changed_files"])
    file_groups = classify_changed_files(changed_files)

    rust_exported: Dict[str, str] = {}
    for relative in file_groups["rust"]:
        rust_path = root / relative
        if rust_path.is_file():
            rust_exported.update(find_exported_rust_functions(rust_path))

    record_sources = []
    if record:
        record_sources = list(record.get("rust_sources", []))
        for relative in record_sources:
            rust_path = root / relative
            report.check(
                f"rust_source:{relative}",
                rust_path.is_file(),
                f"{relative} exists",
            )
            if rust_path.is_file():
                rust_exported.update(find_exported_rust_functions(rust_path))

    patterns = parse_maintainers(root / "MAINTAINERS")
    maintained_paths = [doc_path]
    if record:
        maintained_paths.extend(record.get("maintained_paths", []))
    maintained_paths = sorted(set(maintained_paths))

    matches: Dict[str, Optional[str]] = {}
    for path in maintained_paths:
        candidate = root / path
        report.check(
            f"maintained_path:{path}",
            candidate.is_file() or candidate.is_dir(),
            f"{path} exists",
        )
        matches[path] = match_maintainer(path, patterns)
        report.check(
            f"maintainer:{path}",
            matches[path] is not None,
            (
                f"{path} matched by {matches[path]}"
                if matches[path]
                else f"{path} is not matched by MAINTAINERS"
            ),
        )

    payload = report.result(
        package_document=doc_path,
        commits=[
            {
                "hash": commit["hash"],
                "subject": commit["subject"],
                "config_symbols": commit["config_symbols"],
            }
            for commit in commits
        ],
        files=file_groups,
        direct_rust_definitions=dict(sorted(rust_exported.items())),
        maintained_paths=matches,
    )
    return payload, report.failures


def audit_boundary_inventory(
    root: Path, wave: str, package: str
) -> Tuple[Dict[str, Any], List[Dict[str, Any]]]:
    report = Recorder("boundary_inventory")
    inventory_path = f"Documentation/rust/native-{wave}-boundary-inventory.rst"
    inventory_file = root / inventory_path
    report.check(
        "boundary_inventory_document",
        inventory_file.is_file(),
        f"{inventory_path} exists",
    )
    if not inventory_file.is_file():
        return report.result(section=None, rows=[]), report.failures

    parsed = parse_boundary_inventory(read_text(inventory_file), wave, package)
    package_doc = root / "Documentation/rust" / f"native-{wave}-{package}.rst"
    package_evidence = (
        parse_package_review_evidence(read_text(package_doc))
        if package_doc.is_file()
        else {
            "has_risk": False,
            "has_exit_condition": False,
            "review_sections": 0,
            "review_items": 0,
            "has_review_conditions": False,
        }
    )
    report.check(
        "boundary_section",
        parsed is not None,
        (
            f"found section {parsed['section']!r}"
            if parsed
            else "no retained-boundary table links the package document"
        ),
    )
    if parsed is None:
        return report.result(section=None, rows=[]), report.failures

    report.check(
        "boundary_rows",
        bool(parsed["rows"]) and not parsed["row_errors"],
        (
            f"{len(parsed['rows'])} complete Boundary/Owner/Reason/Test rows"
            if parsed["rows"] and not parsed["row_errors"]
            else "; ".join(parsed["row_errors"])
            or "retained-boundary table has no rows"
        ),
    )
    report.check(
        "boundary_risk",
        parsed["has_risk"],
        "section records retained-boundary risk",
    )
    exit_sources: List[str] = []
    if parsed["has_exit_condition"]:
        exit_sources.append("retained-boundary section")
    if package_evidence["has_exit_condition"]:
        exit_sources.append("package document")
    if package_evidence["has_review_conditions"]:
        exit_sources.append("package review conditions")
    report.check(
        "boundary_exit_condition",
        bool(exit_sources),
        (
            "exit evidence is recorded in "
            + ", ".join(exit_sources)
            if exit_sources
            else "no exit or package review condition is recorded"
        ),
        sources=exit_sources,
    )

    return (
        report.result(
            section=parsed["section"],
            rows=parsed["rows"],
            headers_inferred=parsed["headers_inferred"],
            package_review_evidence=package_evidence,
        ),
        report.failures,
    )


def build_log_counts(path: Path) -> Dict[str, int]:
    warnings = 0
    errors = 0
    ignored = (
        "Documentation/.renames.txt: warning: ignored by one of the "
        ".gitignore files"
    )
    for line in read_text(path).splitlines():
        if ignored in line:
            continue
        lower = line.lower()
        if "error:" in lower or re.search(r"\bError [0-9]+\b", line):
            errors += 1
        if "warning:" in lower:
            warnings += 1
    return {"warnings": warnings, "errors": errors}


def audit_configuration_coverage(
    package: str,
    commits: Sequence[Dict[str, Any]],
    record: Optional[Dict[str, Any]],
    build_paths: Dict[str, Path],
    log_paths: Dict[str, Path],
    require_builds: bool,
) -> Tuple[Dict[str, Any], List[Dict[str, Any]]]:
    report = Recorder("configuration_coverage")
    build_configs, kunit_config, discovered, config_errors = infer_configs(
        commits, record
    )

    for error in config_errors:
        report.check("record_configuration", False, error)

    if package == "rust-migration-gate-tool":
        return (
            report.result(
                applicable=False,
                build_configs=build_configs,
                kunit_config=kunit_config,
                discovered_configs=discovered,
            ),
            report.failures,
        )

    report.check(
        "build_configurations",
        bool(build_configs) or not require_builds,
        (
            f"discovered or recorded {len(build_configs)} RUST config(s)"
            if build_configs
            else "no RUST build configuration discovered"
        ),
    )
    if require_builds:
        missing_builds = [
            build for build in BUILD_CLASSES if build not in build_paths
        ]
        report.check(
            "required_builds",
            not missing_builds,
            (
                "all eight configuration classes supplied"
                if not missing_builds
                else "missing configuration classes: "
                + ", ".join(missing_builds)
            ),
        )
        missing_logs = [
            build for build in BUILD_CLASSES if build not in log_paths
        ]
        report.check(
            "required_build_logs",
            not missing_logs,
            (
                "all eight W=1 build logs supplied"
                if not missing_logs
                else "missing build-log classes: " + ", ".join(missing_logs)
            ),
        )

    expectations = standard_config_expectations(build_configs, kunit_config)
    if record:
        overridable = set(build_configs)
        if kunit_config:
            overridable.add(kunit_config)
        incompatible: List[str] = []
        for build, values in record.get("config_expectations", {}).items():
            current = expectations.setdefault(build, {})
            for name, value in values.items():
                if (
                    name in current
                    and current[name] != value
                    and name not in overridable
                ):
                    incompatible.append(
                        f"{build}: CONFIG_{name}={value} conflicts with "
                        f"required {current[name]}"
                    )
                    continue
                current[name] = value
        report.check(
            "record_config_expectations",
            not incompatible,
            (
                "recorded expectations preserve required configuration values"
                if not incompatible
                else "; ".join(incompatible)
            ),
        )

    build_reports: Dict[str, Dict[str, Any]] = {}
    for build, build_path in sorted(build_paths.items()):
        config_path = build_path / ".config"
        if not config_path.is_file():
            report.check(
                f"config:{build}",
                False,
                f"{config_path} does not exist",
            )
            continue
        values = parse_dot_config(config_path)
        expected = expectations.get(build, {})
        if not expected:
            expected = standard_config_expectations(
                build_configs, kunit_config
            ).get(build, {})
        checked: Dict[str, Dict[str, str]] = {}
        mismatches: List[str] = []
        for raw_name, expected_value in sorted(expected.items()):
            name = normalize_config_name(raw_name)
            actual = config_value(values, name)
            checked[f"CONFIG_{name}"] = {
                "expected": expected_value,
                "actual": actual,
            }
            if actual != expected_value:
                mismatches.append(
                    f"CONFIG_{name}={actual}, expected {expected_value}"
                )
        report.check(
            f"config:{build}",
            not mismatches,
            (
                f"{len(checked)} configuration values match"
                if not mismatches
                else "; ".join(mismatches)
            ),
            expected=checked,
        )
        build_reports[build] = {
            "path": str(build_path),
            "expected": checked,
        }

    log_reports: Dict[str, Dict[str, Any]] = {}
    for build, log_path in sorted(log_paths.items()):
        if not log_path.is_file():
            report.check(
                f"build_log:{build}",
                False,
                f"{log_path} does not exist",
            )
            continue
        counts = build_log_counts(log_path)
        report.check(
            f"build_log:{build}",
            counts["warnings"] == 0 and counts["errors"] == 0,
            (
                "build log has no compiler warning or error"
                if counts["warnings"] == 0 and counts["errors"] == 0
                else (
                    f"{counts['warnings']} warning(s) and "
                    f"{counts['errors']} error(s)"
                )
            ),
            **counts,
        )
        log_reports[build] = {"path": str(log_path), **counts}

    return (
        report.result(
            applicable=bool(build_configs or build_paths),
            build_configs=build_configs,
            kunit_config=kunit_config,
            discovered_configs=discovered,
            builds=build_reports,
            build_logs=log_reports,
        ),
        report.failures,
    )


def make_symbol_loader(
    runner: CommandRunner,
    object_path: Path,
    cache: Dict[Path, Dict[str, List[Dict[str, Any]]]],
) -> Dict[str, List[Dict[str, Any]]]:
    resolved = object_path.resolve()
    if resolved not in cache:
        output = runner.run(
            [runner.nm, "-S", "--defined-only", str(resolved)]
        )
        cache[resolved] = parse_nm(output)
    return cache[resolved]


def resolve_object_sets(
    build_paths: Dict[str, Path],
    record: Dict[str, Any],
    report: Recorder,
) -> Dict[str, Dict[str, List[Path]]]:
    result: Dict[str, Dict[str, List[Path]]] = {}
    for build, groups in record.get("objects", {}).items():
        normalized = normalize_build_class(build)
        build_path = build_paths.get(normalized)
        if build_path is None:
            report.check(
                f"symbol_objects:{normalized}",
                False,
                f"build path for {normalized} was not supplied",
            )
            continue

        current: Dict[str, List[Path]] = {"rust": [], "c": []}
        for role in ("rust", "c"):
            for relative in groups.get(role, []):
                object_path = build_path / relative
                report.check(
                    f"object:{normalized}:{role}:{relative}",
                    object_path.is_file(),
                    f"{object_path} exists",
                )
                if object_path.is_file():
                    current[role].append(object_path)
        result[normalized] = current
    return result


def audit_symbol_class(
    root: Path,
    wave: str,
    package: str,
    build_paths: Dict[str, Path],
    record: Optional[Dict[str, Any]],
    rust_sources: Sequence[str],
    runner: CommandRunner,
    require_symbols: bool,
) -> Tuple[Dict[str, Any], List[Dict[str, Any]]]:
    report = Recorder("symbol_class")

    if package == "rust-migration-gate-tool":
        return (
            report.result(applicable=False, entries=[]),
            report.failures,
        )

    if record is None:
        report.check(
            "symbol_record",
            not require_symbols,
            (
                "no symbol record supplied"
                if not require_symbols
                else "a symbol record is required"
            ),
        )
        return (
            report.result(applicable=False, entries=[]),
            report.failures,
        )

    if record.get("package") != package:
        report.check(
            "record_package",
            False,
            (
                f"record package {record.get('package')!r} "
                f"does not match {package!r}"
            ),
        )
        return report.result(entries=[]), report.failures

    package_doc = root / "Documentation/rust" / f"native-{wave}-{package}.rst"
    package_text = read_text(package_doc) if package_doc.is_file() else None
    documented = (
        documented_direct_symbols(package_text)
        if package_text is not None
        else set()
    )
    declared_entries = {
        entry["symbol"]
        for entry in record.get("entries", [])
    }
    if documented:
        report.check(
            "documented_entries",
            declared_entries == documented,
            (
                f"record declares all {len(documented)} documented "
                "production entries"
                if declared_entries == documented
                else (
                    "record entries differ from the package document: "
                    f"missing {sorted(documented - declared_entries)}, "
                    f"extra {sorted(declared_entries - documented)}"
                )
            ),
        )
    elif require_symbols:
        report.check(
            "documented_entries",
            False,
            "package document does not declare machine-readable direct entries",
        )

    object_sets = resolve_object_sets(build_paths, record, report)
    if require_symbols:
        report.check(
            "entry_record",
            bool(record.get("entries")),
            "symbol record declares production entries",
        )
        for build, roles in (
            ("native", ("rust", "c")),
            ("fallback", ("rust", "c")),
            ("conly", ("c",)),
            ("production", ("rust", "c")),
        ):
            report.check(
                f"required_build:{build}",
                build in build_paths,
                (
                    f"{build} build path is supplied"
                    if build in build_paths
                    else f"{build} build path is missing"
                ),
            )
            objects = object_sets.get(build, {})
            for role in roles:
                report.check(
                    f"required_objects:{build}:{role}",
                    bool(objects.get(role)),
                    (
                        f"{build} {role} objects are declared and present"
                        if objects.get(role)
                        else f"{build} {role} objects are missing"
                    ),
                )
        report.check(
            "helper_record",
            isinstance(record.get("helpers"), dict),
            "symbol record declares the retained helper boundary",
        )
        report.check(
            "helper_header_record",
            bool(
                isinstance(record.get("helpers"), dict)
                and record["helpers"].get("header")
            ),
            "helper record declares its header",
        )
        report.check(
            "test_prefix_record",
            bool(record.get("test_prefixes")),
            "symbol record declares Rust KUnit test prefixes",
        )
        report.check(
            "kunit_object_record",
            bool(record.get("kunit_object")),
            "symbol record declares the KUnit object",
        )
    symbol_cache: Dict[Path, Dict[str, List[Dict[str, Any]]]] = {}
    disassembly_cache: Dict[Path, Dict[str, int]] = {}

    source_paths: List[Path] = []
    for relative in list(record.get("rust_sources", [])) + list(rust_sources):
        candidate = root / relative
        if candidate.is_file() and candidate not in source_paths:
            source_paths.append(candidate)

    exported_rust: Dict[str, str] = {}
    for source_path in source_paths:
        exported_rust.update(find_exported_rust_functions(source_path))

    symvers_cache: Dict[str, Dict[str, str]] = {}

    def symvers_for(build: str) -> Optional[Dict[str, str]]:
        if build not in symvers_cache:
            build_path = build_paths.get(build)
            if build_path is None:
                return None
            path = build_path / "vmlinux.symvers"
            if not path.is_file():
                report.check(
                    f"symvers:{build}",
                    False,
                    f"{path} does not exist",
                )
                symvers_cache[build] = {}
            else:
                symvers_cache[build] = parse_symvers(path)
        return symvers_cache[build]

    entry_reports: List[Dict[str, Any]] = []
    for raw_entry in record.get("entries", []):
        entry = (
            {"symbol": raw_entry, "export": "unexported"}
            if isinstance(raw_entry, str)
            else dict(raw_entry)
        )
        symbol = entry["symbol"]
        expected_export = str(entry.get("export", "unexported"))
        c_only_required = bool(entry.get("c_only_required", True))
        entry_ok = True

        direct_location = exported_rust.get(symbol)
        report.check(
            f"rust_source:{symbol}",
            direct_location is not None,
            (
                f"{symbol} uses a Rust export definition at {direct_location}"
                if direct_location
                else f"{symbol} has no direct #[export] Rust definition"
            ),
        )
        if not direct_location:
            entry_ok = False

        native = object_sets.get("native")
        if native is not None:
            rust_defs: List[Dict[str, Any]] = []
            for object_path in native["rust"]:
                symbols = make_symbol_loader(
                    runner, object_path, symbol_cache
                )
                rust_defs.extend(defined_text_symbols(symbols, symbol))

            native_c_defs: List[Dict[str, Any]] = []
            for object_path in native["c"]:
                symbols = make_symbol_loader(
                    runner, object_path, symbol_cache
                )
                native_c_defs.extend(defined_text_symbols(symbols, symbol))

            global_text = [item for item in rust_defs if item["type"] == "T"]
            report.check(
                f"native_rust:{symbol}",
                bool(global_text),
                (
                    f"{symbol} is a global text definition in native Rust"
                    if global_text
                    else f"{symbol} is missing from native Rust objects"
                ),
                definitions=global_text,
            )
            report.check(
                f"native_c:{symbol}",
                not native_c_defs,
                (
                    f"{symbol} is absent from native C objects"
                    if not native_c_defs
                    else f"{symbol} is still defined by native C objects"
                ),
            )
            entry_ok = entry_ok and bool(global_text) and not native_c_defs

        for build in ("fallback", "conly"):
            objects = object_sets.get(build)
            if objects is None:
                continue
            c_defs: List[Dict[str, Any]] = []
            for object_path in objects["c"]:
                symbols = make_symbol_loader(
                    runner, object_path, symbol_cache
                )
                c_defs.extend(defined_text_symbols(symbols, symbol))
            rust_defs = []
            for object_path in objects["rust"]:
                symbols = make_symbol_loader(
                    runner, object_path, symbol_cache
                )
                rust_defs.extend(defined_text_symbols(symbols, symbol))
            if build == "conly" and not c_only_required:
                report.check(
                    f"{build}_c_absent:{symbol}",
                    not c_defs,
                    (
                        f"{symbol} is absent from C-only objects because "
                        "the original public C layer owns the transition"
                        if not c_defs
                        else f"{symbol} unexpectedly remains in {build} "
                        "C objects"
                    ),
                )
                c_ok = not c_defs
            else:
                report.check(
                    f"{build}_c:{symbol}",
                    bool(c_defs),
                    (
                        f"{symbol} is defined in {build} C objects"
                        if c_defs
                        else f"{symbol} is missing from {build} C objects"
                    ),
                )
                c_ok = bool(c_defs)
            report.check(
                f"{build}_rust_absent:{symbol}",
                not rust_defs,
                (
                    f"{symbol} is absent from {build} Rust objects"
                    if not rust_defs
                    else f"{symbol} is still defined by {build} Rust objects"
                ),
            )
            entry_ok = entry_ok and c_ok and not rust_defs

        production = object_sets.get("production")
        if production is not None:
            prod_rust: List[Dict[str, Any]] = []
            for object_path in production["rust"]:
                symbols = make_symbol_loader(
                    runner, object_path, symbol_cache
                )
                prod_rust.extend(defined_text_symbols(symbols, symbol))
            prod_c: List[Dict[str, Any]] = []
            for object_path in production["c"]:
                symbols = make_symbol_loader(
                    runner, object_path, symbol_cache
                )
                prod_c.extend(defined_text_symbols(symbols, symbol))
            report.check(
                f"production_rust:{symbol}",
                bool(prod_rust),
                (
                    f"{symbol} is defined by production Rust"
                    if prod_rust
                    else f"{symbol} is missing from production Rust"
                ),
            )
            report.check(
                f"production_c_absent:{symbol}",
                not prod_c,
                (
                    f"{symbol} is absent from production C objects"
                    if not prod_c
                    else f"{symbol} is still defined by production C objects"
                ),
            )
            entry_ok = entry_ok and bool(prod_rust) and not prod_c

        export_results: Dict[str, Dict[str, Any]] = {}
        for build in ("native", "fallback", "conly", "production"):
            if build not in object_sets and build not in build_paths:
                continue
            exports = symvers_for(build)
            if exports is None:
                continue
            actual = exports.get(symbol)
            matched = export_matches(actual, expected_export)
            report.check(
                f"export:{build}:{symbol}",
                matched,
                (
                    f"{symbol} export class is {actual or 'unexported'}"
                ),
                expected=expected_export,
                actual=actual,
            )
            export_results[build] = {
                "expected": expected_export,
                "actual": actual,
                "ok": matched,
            }
            entry_ok = entry_ok and matched

        instructions = 0
        native = object_sets.get("native")
        if native is not None:
            for object_path in native["rust"]:
                resolved = object_path.resolve()
                if resolved not in disassembly_cache:
                    output = runner.run(
                        [
                            runner.objdump,
                            "-d",
                            "--no-show-raw-insn",
                            str(resolved),
                        ]
                    )
                    disassembly_cache[resolved] = parse_objdump_blocks(output)
                candidate = disassembly_cache[resolved].get(symbol, 0)
                if candidate:
                    instructions = candidate
                    break
            report.check(
                f"disassembly:{symbol}",
                instructions > 0,
                f"{symbol} has {instructions} disassembled instruction(s)",
            )
            entry_ok = entry_ok and instructions > 0

        entry_reports.append(
            {
                "symbol": symbol,
                "export": expected_export,
                "c_only_required": c_only_required,
                "rust_source": direct_location,
                "exports": export_results,
                "instructions": instructions,
                "status": "pass" if entry_ok else "fail",
            }
        )

    helper_report: Dict[str, Any] = {}
    helpers = record.get("helpers")
    native_objects = object_sets.get("native", {}).get("c", [])
    if helpers and not native_objects:
        report.check(
            "helper_objects",
            False,
            "helper record requires native C objects",
        )
    if helpers and native_objects:
        prefix = helpers["prefix"]
        expected_count = int(helpers["count"])
        header = helpers.get("header")
        declared: List[str] = []
        if header:
            header_path = root / header
            report.check(
                "helper_header",
                header_path.is_file(),
                f"{header} exists",
            )
            if header_path.is_file():
                header_text = read_text(header_path)
                declared = sorted(
                    set(
                        re.findall(
                            re.escape(prefix) + r"[A-Za-z0-9_]+",
                            header_text,
                        )
                    )
                )
                all_header_helpers = set(
                    re.findall(r"\brust_helper_[A-Za-z0-9_]+\b", header_text)
                )
                outside_prefix = sorted(
                    all_header_helpers - set(declared)
                )
                report.check(
                    "helper_prefix_scope",
                    not outside_prefix,
                    (
                        "helper prefix covers every rust_helper_ declaration"
                        if not outside_prefix
                        else "helper prefix excludes declared helpers: "
                        + ", ".join(outside_prefix)
                    ),
                )
                report.check(
                    "helper_header_count",
                    len(declared) == expected_count,
                    (
                        f"{len(declared)} helper declarations, "
                        f"expected {expected_count}"
                    ),
                )

        native_defined: List[str] = []
        for object_path in native_objects:
            symbols = make_symbol_loader(runner, object_path, symbol_cache)
            native_defined.extend(defined_prefix_symbols(symbols, prefix))
        native_defined = sorted(set(native_defined))
        report.check(
            "helper_count:native",
            len(native_defined) == expected_count,
            (
                f"{len(native_defined)} native C helpers, "
                f"expected {expected_count}"
            ),
        )
        if declared:
            report.check(
                "helper_names",
                sorted(declared) == native_defined,
                "helper header and native C objects define the same symbols",
            )

        production_objects = object_sets.get("production", {}).get("c", [])
        if production_objects:
            prod_defined: List[str] = []
            for object_path in production_objects:
                symbols = make_symbol_loader(runner, object_path, symbol_cache)
                prod_defined.extend(defined_prefix_symbols(symbols, prefix))
            prod_defined = sorted(set(prod_defined))
            report.check(
                "helper_count:production",
                prod_defined == native_defined,
                "production C helpers match native C helpers",
            )

        for build in ("fallback", "conly"):
            objects = object_sets.get(build, {}).get("c", [])
            if not objects:
                continue
            disabled_defined: List[str] = []
            for object_path in objects:
                symbols = make_symbol_loader(runner, object_path, symbol_cache)
                disabled_defined.extend(
                    defined_prefix_symbols(symbols, prefix)
                )
            report.check(
                f"helper_absent:{build}",
                not disabled_defined,
                (
                    f"{build} C objects define no native helpers"
                    if not disabled_defined
                    else f"{build} C objects define {len(disabled_defined)} "
                    "native helpers"
                ),
            )

        helper_report = {
            "prefix": prefix,
            "expected": expected_count,
            "declared": len(declared) if header else None,
            "native_c": len(native_defined),
        }

    test_prefixes = list(record.get("test_prefixes", []))
    test_report: Dict[str, Any] = {}
    if test_prefixes:
        native_rust_objects = object_sets.get("native", {}).get("rust", [])
        present: Dict[str, int] = {}
        for prefix in test_prefixes:
            names: List[str] = []
            for object_path in native_rust_objects:
                symbols = make_symbol_loader(runner, object_path, symbol_cache)
                names.extend(defined_prefix_symbols(symbols, prefix))
            present[prefix] = len(set(names))
            report.check(
                f"test_prefix_present:{prefix}",
                present[prefix] > 0,
                f"{present[prefix]} KUnit Rust symbol(s) use {prefix}",
            )

        for build in ("fallback", "conly", "production"):
            objects = object_sets.get(build)
            if objects is None:
                continue
            found: List[str] = []
            for role in ("rust", "c"):
                for object_path in objects[role]:
                    symbols = make_symbol_loader(
                        runner, object_path, symbol_cache
                    )
                    for prefix in test_prefixes:
                        found.extend(defined_prefix_symbols(symbols, prefix))
            report.check(
                f"test_symbols_absent:{build}",
                not found,
                (
                    f"{build} objects expose no KUnit test symbols"
                    if not found
                    else f"{build} objects expose test symbols: "
                    + ", ".join(sorted(set(found)))
                ),
            )
        test_report = {"prefixes": test_prefixes, "native_present": present}

    kunit_object = record.get("kunit_object")
    if kunit_object:
        kunit_config = record.get("kunit_config")
        for build, build_path in sorted(build_paths.items()):
            if build not in BUILD_CLASSES:
                continue
            object_path = build_path / kunit_object
            expected = build in KUNIT_BUILDS
            recorded = (
                record.get("config_expectations", {})
                .get(build, {})
                .get(kunit_config)
                if kunit_config
                else None
            )
            if recorded in ("y", "n"):
                expected = recorded == "y"
            matches = object_path.is_file() == expected
            report.check(
                f"kunit_object:{build}",
                matches,
                (
                    f"{kunit_object} presence matches {build}"
                    if matches
                    else (
                        f"{kunit_object} is missing from {build}"
                        if expected
                        else f"{kunit_object} unexpectedly exists in {build}"
                    )
                ),
            )

    return (
        report.result(
            applicable=True,
            entries=entry_reports,
            helpers=helper_report,
            tests=test_report,
        ),
        report.failures,
    )


def audit_stage_status(
    root: Path,
    wave: str,
    package: str,
    roadmap_entry: Optional[Dict[str, Any]],
    stage_records: Dict[str, Dict[str, Any]],
    record: Optional[Dict[str, Any]] = None,
    commits: Sequence[Dict[str, Any]] = (),
    coverage_entries: Optional[Sequence[Dict[str, Any]]] = None,
) -> Tuple[Dict[str, Any], List[Dict[str, Any]]]:
    report = Recorder("stage_status")
    coverage_path = "Documentation/rust/native-port-coverage.rst"
    coverage_file = root / coverage_path
    package_doc = (
        root / "Documentation/rust" / f"native-{wave}-{package}.rst"
    )
    package_text = (
        read_text(package_doc) if package_doc.is_file() else None
    )
    package_evidence = (
        parse_package_review_evidence(package_text)
        if package_text is not None
        else {
            "has_risk": False,
            "has_exit_condition": False,
            "review_sections": 0,
            "review_items": 0,
            "has_review_conditions": False,
        }
    )

    report.check(
        "coverage_ledger",
        coverage_file.is_file(),
        f"{coverage_path} exists",
    )
    coverage_entry = (
        parse_coverage_entry(
            read_text(coverage_file),
            wave,
            package,
            evidence_links=record.get("evidence_links", []) if record else (),
            package_text=package_text,
            entries=coverage_entries,
        )
        if coverage_file.is_file()
        else None
    )
    report.check(
        "coverage_entry",
        coverage_entry is not None,
        (
            f"coverage entry {coverage_entry['heading']!r} found"
            if coverage_entry
            else "no coverage-ledger entry links the package document"
        ),
    )
    if coverage_entry:
        expected_status = (
            "complete"
            if package == "rust-migration-gate-tool"
            else "migrated"
        )
        status = coverage_entry["status"]
        report.check(
            "coverage_status",
            status == expected_status,
            (
                f"coverage status is {status}"
                if status == expected_status
                else f"coverage status is {status or 'missing'}, "
                f"expected {expected_status}"
            ),
        )
        report.check(
            "coverage_test",
            coverage_entry["has_test"],
            "coverage entry records validation",
        )
        risk_sources: List[str] = []
        if coverage_entry["has_risk"]:
            risk_sources.append("coverage entry")
        if package_evidence["has_risk"]:
            risk_sources.append("package risks")
        if package_evidence["has_review_conditions"]:
            risk_sources.append("package review conditions")
        report.check(
            "coverage_risk",
            bool(risk_sources),
            (
                "risk evidence is recorded in " + ", ".join(risk_sources)
                if risk_sources
                else "coverage ledger and package document record no risk"
            ),
            sources=risk_sources,
        )

    stage_info: Dict[str, Any] = {}
    if roadmap_entry is None:
        report.check(
            "roadmap_entry",
            False,
            "package is absent from the roadmap",
        )
    else:
        kind = "mandatory" if "stage" in roadmap_entry else "optional"
        status = roadmap_entry.get("status")
        report.check(
            "roadmap_status",
            status == "Complete",
            f"roadmap status is {status}",
        )
        stage_info = {
            "kind": kind,
            "status": status,
        }
        if kind == "mandatory":
            stage_name = roadmap_entry["stage"]
            gate = stage_records.get(stage_name, {})
            gate_package = gate.get("packages", {}).get(package)
            report.check(
                "stage_gate_document",
                bool(gate.get("exists")),
                (
                    f"stage gate document {gate.get('path')} exists"
                    if gate.get("exists")
                    else f"stage gate document {gate.get('path')} is missing"
                ),
            )
            report.check(
                "stage_gate_package",
                gate_package is not None,
                (
                    f"Stage {stage_name} records package order "
                    f"{gate_package.get('order') if gate_package else 'missing'}"
                ),
            )
            if gate_package:
                report.check(
                    "stage_gate_order",
                    gate_package.get("order") == roadmap_entry["order"],
                    (
                        f"Stage {stage_name} package order matches "
                        f"{roadmap_entry['order']}"
                        if gate_package.get("order")
                        == roadmap_entry["order"]
                        else f"Stage {stage_name} order is "
                        f"{gate_package.get('order')}, expected "
                        f"{roadmap_entry['order']}"
                    ),
                )
                gate_commits = gate_package.get("commits", [])
                known_commits = [item["hash"] for item in commits]
                matched_commits = [
                    commit
                    for commit in gate_commits
                    if any(full.startswith(commit) for full in known_commits)
                ]
                report.check(
                    "stage_gate_commits",
                    bool(gate_commits)
                    and len(matched_commits) == len(gate_commits),
                    (
                        "stage gate commit(s) match resolved package commits"
                        if gate_commits
                        and len(matched_commits) == len(gate_commits)
                        else "stage gate commit(s) do not match resolved "
                        f"package commits: {gate_commits}"
                    ),
                    gate_commits=gate_commits,
                    resolved_commits=known_commits,
                )
            stage_info.update(
                {
                    "stage": stage_name,
                    "order": roadmap_entry["order"],
                    "gate_document": gate.get("path"),
                    "commits": gate_package.get("commits", [])
                    if gate_package
                    else [],
                }
            )
        else:
            stage_info["order"] = roadmap_entry.get("order")

    return (
        report.result(
            roadmap=stage_info,
            coverage=coverage_entry,
        ),
        report.failures,
    )


def audit_package(
    root: Path,
    wave: str,
    package: str,
    roadmap: Dict[str, Any],
    stage_records: Dict[str, Dict[str, Any]],
    runner: CommandRunner,
    record: Optional[Dict[str, Any]],
    build_paths: Dict[str, Path],
    log_paths: Dict[str, Path],
    commit_overrides: Sequence[str] = (),
    require_commits: bool = False,
    require_builds: bool = False,
    require_symbols: bool = False,
    coverage_entries: Optional[Sequence[Dict[str, Any]]] = None,
) -> Dict[str, Any]:
    mandatory = roadmap["mandatory_packages"].get(package)
    optional = next(
        (
            entry
            for entry in roadmap["optional_packages"]
            if entry["name"] == package
        ),
        None,
    )
    roadmap_entry = mandatory if mandatory is not None else optional
    stage_name = mandatory.get("stage") if mandatory else None
    stage_data = stage_records.get(stage_name) if stage_name else None

    source_ownership, source_failures = audit_source_ownership(
        root,
        wave,
        package,
        runner,
        roadmap_entry,
        stage_data,
        record,
        commit_overrides,
        require_commits,
    )
    boundary_inventory, boundary_failures = audit_boundary_inventory(
        root, wave, package
    )

    commits = source_ownership["commits"]
    configuration_coverage, configuration_failures = (
        audit_configuration_coverage(
            package,
            commits,
            record,
            build_paths,
            log_paths,
            require_builds,
        )
    )
    rust_sources = source_ownership["files"]["rust"]
    symbol_class, symbol_failures = audit_symbol_class(
        root,
        wave,
        package,
        build_paths,
        record,
        rust_sources,
        runner,
        require_symbols,
    )
    stage_status, stage_failures = audit_stage_status(
        root,
        wave,
        package,
        roadmap_entry,
        stage_records,
        record=record,
        commits=commits,
        coverage_entries=coverage_entries,
    )

    failures = (
        source_failures
        + boundary_failures
        + configuration_failures
        + symbol_failures
        + stage_failures
    )
    return {
        "schema": SCHEMA,
        "wave": wave,
        "package": package,
        "status": "fail" if failures else "pass",
        "source_ownership": source_ownership,
        "boundary_inventory": boundary_inventory,
        "configuration_coverage": configuration_coverage,
        "symbol_class": symbol_class,
        "stage_status": stage_status,
        "failures": failures,
    }


def wave_package_names(
    roadmap: Dict[str, Any], include_optional: bool = True
) -> List[str]:
    ordered_packages = list(roadmap["mandatory_packages"])
    if include_optional:
        ordered_packages.extend(
            item["name"] for item in roadmap["optional_packages"]
        )
    return ordered_packages


def build_wave_report(
    root: Path,
    wave: str,
    runner: CommandRunner,
    records: Dict[str, Dict[str, Any]],
    build_paths: Dict[str, Path],
    log_paths: Dict[str, Path],
    require_commits: bool,
    require_builds: bool,
    require_symbols: bool,
    include_optional: bool = True,
) -> Dict[str, Any]:
    roadmap = parse_roadmap(root, wave)
    stage_records = {
        stage: parse_stage_commits(root, wave, stage)
        for stage in roadmap["stages"]
    }
    coverage_path = root / "Documentation/rust/native-port-coverage.rst"
    coverage_entries = (
        parse_coverage_entries(read_text(coverage_path))
        if coverage_path.is_file()
        else None
    )
    failures: List[Dict[str, str]] = []

    for error in roadmap["errors"]:
        failures.append(
            {"area": "wave", "name": "roadmap", "detail": error}
        )
    if not roadmap["stages"]:
        failures.append(
            {
                "area": "wave",
                "name": "roadmap",
                "detail": "roadmap has no stage tables",
            }
        )

    stage_reports: List[Dict[str, Any]] = []
    for name, stage in roadmap["stages"].items():
        gate = stage_records[name]
        stage_failures: List[str] = []
        if len(stage["packages"]) != 6:
            stage_failures.append(
                f"Stage {name} has {len(stage['packages'])} packages, expected 6"
            )
        if not gate["exists"]:
            stage_failures.append(f"missing gate document {gate['path']}")
        elif set(gate["packages"]) != {
            package["name"] for package in stage["packages"]
        }:
            stage_failures.append(
                f"Stage {name} gate package set does not match roadmap"
            )
        for error in gate["errors"]:
            stage_failures.append(error)
        for item in stage_failures:
            failures.append(
                {
                    "area": "stage_status",
                    "name": f"stage:{name}",
                    "detail": item,
                }
            )
        stage_reports.append(
            {
                "stage": name,
                "title": stage["title"],
                "gate_document": gate["path"],
                "gate_exists": gate["exists"],
                "packages": stage["packages"],
                "status": "fail" if stage_failures else "pass",
                "failures": stage_failures,
            }
        )

    package_reports: List[Dict[str, Any]] = []
    package_names = wave_package_names(
        roadmap, include_optional=include_optional
    )
    for package in package_names:
        package_reports.append(
            audit_package(
                root,
                wave,
                package,
                roadmap,
                stage_records,
                runner,
                records.get(package),
                build_paths,
                log_paths,
                require_commits=require_commits,
                require_builds=require_builds,
                require_symbols=require_symbols,
                coverage_entries=coverage_entries,
            )
        )

    mandatory_complete = sum(
        1
        for item in roadmap["stages"].values()
        for package in item["packages"]
        if package["status"] == "Complete"
    )
    optional_complete = sum(
        1
        for item in roadmap["optional_packages"]
        if item["status"] == "Complete"
    )
    gate_complete = sum(
        1
        for item in stage_reports
        if item["gate_exists"] and item["status"] == "pass"
    )

    report = {
        "schema": SCHEMA,
        "wave": wave,
        "status": "pass",
        "mandatory_only": not include_optional,
        "summary": {
            "mandatory_packages": len(roadmap["mandatory_packages"]),
            "mandatory_complete": mandatory_complete,
            "stage_gates": len(stage_reports),
            "stage_gates_complete": gate_complete,
            "optional_packages": len(roadmap["optional_packages"]),
            "optional_complete": optional_complete,
            "packages_reported": len(package_reports),
        },
        "stages": stage_reports,
        "packages": package_reports,
        "failures": failures,
    }

    all_failures = list(failures)
    for package_report in package_reports:
        all_failures.extend(package_report["failures"])
    report["failures"] = all_failures
    report["status"] = "fail" if all_failures else "pass"
    return report


def add_common_arguments(parser: argparse.ArgumentParser) -> None:
    parser.add_argument(
        "--root",
        default=".",
        type=Path,
        help="kernel repository root (default: current directory)",
    )
    parser.add_argument(
        "--wave",
        default="wave6",
        help="roadmap suffix, such as wave6 (default: wave6)",
    )
    parser.add_argument(
        "--build",
        action="append",
        default=[],
        metavar="CLASS=PATH",
        help="configuration class and output directory",
    )
    parser.add_argument(
        "--build-log",
        action="append",
        default=[],
        metavar="CLASS=PATH",
        help="configuration class and W=1 build log",
    )
    parser.add_argument(
        "--record",
        action="append",
        default=[],
        type=Path,
        metavar="FILE",
        help="package ownership and symbol record",
    )
    parser.add_argument(
        "--commit",
        action="append",
        default=[],
        help="override or add a package commit",
    )
    parser.add_argument(
        "--git",
        default="git",
        help="Git executable (default: git)",
    )
    parser.add_argument(
        "--nm",
        default="nm",
        help="nm executable (default: nm)",
    )
    parser.add_argument(
        "--objdump",
        default="objdump",
        help="objdump executable (default: objdump)",
    )
    parser.add_argument(
        "--require-commits",
        action="store_true",
        help="fail unless Git commits are resolved",
    )
    parser.add_argument(
        "--require-builds",
        action="store_true",
        help=(
            "fail unless all eight build directories and W=1 logs are supplied"
        ),
    )
    parser.add_argument(
        "--require-symbols",
        action="store_true",
        help="require a complete symbol record and object evidence",
    )
    parser.add_argument(
        "--output",
        type=Path,
        help="write JSON to this file instead of stdout",
    )


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Report native Rust migration gate status"
    )
    subparsers = parser.add_subparsers(dest="command", required=True)

    wave_parser = subparsers.add_parser(
        "wave", help="audit every package and stage gate in a wave"
    )
    add_common_arguments(wave_parser)
    wave_parser.add_argument(
        "--mandatory-only",
        action="store_true",
        help="audit mandatory packages and stage gates only",
    )

    package_parser = subparsers.add_parser(
        "package", help="audit one package"
    )
    package_parser.add_argument("package", help="package name")
    add_common_arguments(package_parser)
    return parser


def write_report(report: Dict[str, Any], output: Optional[Path]) -> None:
    encoded = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if output is None:
        sys.stdout.write(encoded)
    else:
        try:
            output.write_text(encoded, encoding="utf-8")
        except OSError as error:
            raise GateError(f"cannot write {output}: {error}") from error


def run_command(args: argparse.Namespace) -> int:
    root = args.root.resolve()
    if not root.is_dir():
        raise GateError(f"repository root does not exist: {root}")

    build_paths = resolve_builds(args.build)
    log_paths = resolve_logs(args.build_log)
    records = load_records(args.record)
    runner = CommandRunner(root, args.git, args.nm, args.objdump)

    if args.command == "wave":
        report = build_wave_report(
            root,
            args.wave,
            runner,
            records,
            build_paths,
            log_paths,
            args.require_commits,
            args.require_builds,
            args.require_symbols,
            include_optional=not args.mandatory_only,
        )
    else:
        roadmap = parse_roadmap(root, args.wave)
        stage_records = {
            stage: parse_stage_commits(root, args.wave, stage)
            for stage in roadmap["stages"]
        }
        record = records.get(args.package)
        if records and record is None:
            raise GateError(
                "record package does not match " + args.package
            )
        report = audit_package(
            root,
            args.wave,
            args.package,
            roadmap,
            stage_records,
            runner,
            record,
            build_paths,
            log_paths,
            args.commit,
            args.require_commits,
            args.require_builds,
            args.require_symbols,
        )
    write_report(report, args.output)
    return 0 if report["status"] == "pass" else 1


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return run_command(args)
    except GateError as error:
        print(f"rust-migration-gate: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
