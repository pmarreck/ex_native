from pathlib import Path
import re
import sys


ROW = re.compile(r"^\|[ \t]*([RG]\d{2})(?=[ \t|])", re.MULTILINE)
STATUS = re.compile(r"^\|[ \t]*([RG]\d{2})[ \t]*\|[ \t]*(planned|implemented|verified)[ \t]*\|", re.MULTILINE)


def check_matrix(root):
    declared = ROW.findall((root / "docs/ExNative-SPEC.md").read_text())
    matrix = (root / "docs/compatibility.md").read_text()
    listed = ROW.findall(matrix)
    statuses = dict(STATUS.findall(matrix))
    expected = {f"R{i:02}" for i in range(1, 13)} | {f"G{i:02}" for i in range(12)}
    if (set(declared) != expected or len(declared) != len(expected)
            or set(listed) != expected or len(listed) != len(expected)
            or set(statuses) != expected):
        raise ValueError("version-1 matrix must have one valid status per specification ID")
    return statuses


def incomplete(statuses):
    return sorted(identifier for identifier, status in statuses.items() if status != "verified")


if __name__ == "__main__":
    unverified = incomplete(check_matrix(Path(__file__).resolve().parents[2]))
    if unverified:
        sys.exit("Version 1 is incomplete. Unverified rows: " + ", ".join(unverified))
