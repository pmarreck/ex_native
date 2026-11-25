from pathlib import Path
import json
import re
import sys
import tomllib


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


def check_source_license(root, notices):
    source = (root / "LICENSE").read_bytes()
    package = tomllib.loads((root / "crates/exnative-cli/Cargo.toml").read_text())["package"]
    metadata = json.loads((notices / "manifest.json").read_text())
    entry = {"license": "MIT", "notice_file": "exnative/LICENSE"}
    if not source.startswith(b"MIT License\n") or package.get("license") != entry["license"]:
        raise ValueError("ExNative's source license and Cargo metadata must identify MIT")
    if metadata.get("project") != entry or (notices / entry["notice_file"]).read_bytes() != source:
        raise ValueError("The application notices must contain the ExNative source license")


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[2]
    check_source_license(root, Path(sys.argv[1]))
    unverified = incomplete(check_matrix(root))
    if unverified:
        sys.exit("Version 1 is incomplete. Unverified rows: " + ", ".join(unverified))
