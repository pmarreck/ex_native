from hashlib import sha256
from pathlib import Path
import json
import sys
import tomllib


LICENSE_NAMES = ("LICENSE", "LICENCE", "COPYRIGHT", "COPYING", "NOTICE", "UNLICENSE")


def collect_cargo_notices(output, vendors):
    packages = {}
    for vendor in vendors:
        for manifest in sorted(vendor.glob("*/Cargo.toml")):
            root = manifest.parent
            package = tomllib.loads(manifest.read_text())["package"]
            name = f"{package['name']}-{package['version']}"
            paths = {
                candidate for candidate in root.iterdir()
                if candidate.is_file() and candidate.name.upper().startswith(LICENSE_NAMES)
            }
            if filename := package.get("license-file"):
                declared = root / filename
                declared.resolve().relative_to(root.resolve())
                if not declared.is_file():
                    raise ValueError(f"{name} has a missing license file")
                paths.add(declared)
            if not paths:
                raise ValueError(f"{name} has no bundled license notice")
            files = []
            for path in sorted(paths):
                relative = path.relative_to(root)
                target = output / "cargo" / name / relative
                data = path.read_bytes()
                if not data.strip():
                    raise ValueError(f"{name} has an empty license notice")
                if target.exists():
                    if target.read_bytes() != data:
                        raise ValueError(f"{name} has conflicting license notices")
                else:
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(data)
                files.append(relative.as_posix())
            record = {"license": package.get("license"), "notice_files": files}
            if packages.setdefault(name, record) != record:
                raise ValueError(f"{name} has conflicting license metadata")
    return packages


def main(output, vendors):
    packages = collect_cargo_notices(output, vendors)
    manifest = {
        "scope": "License notices for the Linux AMD64 application profiles",
        "project": {"license": "MIT", "notice_file": "exnative/LICENSE"},
        "cargo_packages": packages,
    }
    (output / "manifest.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
    checksums = []
    for path in sorted(output.rglob("*")):
        if path.is_file():
            data = path.read_bytes()
            if not data.strip():
                raise ValueError(f"empty notice or manifest file {path.relative_to(output)}")
            checksums.append(f"{sha256(data).hexdigest()}  {path.relative_to(output)}\n")
    (output / "SHA256SUMS").write_text("".join(checksums))


if __name__ == "__main__":
    main(Path(sys.argv[1]), [Path(path) for path in sys.argv[2:]])
