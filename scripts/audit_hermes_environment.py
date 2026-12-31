#!/usr/bin/env python3
"""Audit the installed Hermes CI environment with narrow expiring exceptions.

CVE-2026-137940 affects every released Pillow up to 13.0.0. The fix is merged
upstream and scheduled for 13.1.0. The flaw is in ImageMath, which this
repository does not use. Once the exception expires, any advisory fails CI.
"""

from __future__ import annotations

import subprocess
import sys
from datetime import date, datetime, timezone


EXCEPTION_EXPIRES = date(2027, 1, 9)
IGNORED_VULNERABILITIES = ("CVE-2026-137940",)


def audit_command(today: date | None = None) -> list[str]:
    """Return the CI audit command; it ignores nothing once the exception expires."""
    command = [sys.executable, "-m", "pip_audit", "--progress-spinner", "off"]
    audit_date = today or datetime.now(timezone.utc).date()
    if audit_date < EXCEPTION_EXPIRES:
        for vulnerability_id in IGNORED_VULNERABILITIES:
            command.extend(("--ignore-vuln", vulnerability_id))
    return command


def main() -> int:
    command = audit_command()
    if "--ignore-vuln" in command:
        print(
            f"CI-only exceptions until {EXCEPTION_EXPIRES.isoformat()} (release ignores none): "
            + ", ".join(IGNORED_VULNERABILITIES),
            flush=True,
        )
    return subprocess.run(command, check=False).returncode


if __name__ == "__main__":
    raise SystemExit(main())
