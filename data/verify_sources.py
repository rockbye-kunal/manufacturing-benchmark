"""Check extracted source files before deriving evaluation data."""
import hashlib
from pathlib import Path


def verify():
    root = Path(__file__).resolve().parent
    for row in (root/"SHA256SUMS").read_text().splitlines():
        expected, name = row.split()
        digest = hashlib.sha256()
        with (root.parent/name).open("rb") as f:
            for block in iter(lambda:f.read(1024**2),b""):
                digest.update(block)
        if digest.hexdigest()!=expected:
            raise SystemExit(f"Source changed: {name}. Review before rebuilding.")
        print(f"Verified {name}")


if __name__ == "__main__":
    verify()
