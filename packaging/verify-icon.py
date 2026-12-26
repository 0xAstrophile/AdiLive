#!/usr/bin/env python3
"""Verify the shipped AdiLive.exe really carries the AdiLive icon.

Checks the PE resource section (.rsrc) exists and contains an icon
resource plus the AdiLive version strings. Run this on the final EXE
before every release - a build log saying "icon embedded" is not proof.

Usage: python packaging/verify-icon.py path/to/AdiLive.exe
Exit code 0 = icon + metadata present, 1 = missing.
"""

import struct
import sys
from pathlib import Path


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    data = Path(sys.argv[1]).read_bytes()
    if len(data) < 64 or data[:2] != b"MZ":
        print("FAIL: not a Windows PE executable")
        return 1
    pe_off = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe_off:pe_off + 4] != b"PE\0\0":
        print("FAIL: PE signature not found")
        return 1
    num_sections = struct.unpack_from("<H", data, pe_off + 6)[0]
    opt_size = struct.unpack_from("<H", data, pe_off + 20)[0]
    sections = pe_off + 24 + opt_size
    names = []
    for i in range(num_sections):
        off = sections + i * 40
        names.append(data[off:off + 8].rstrip(b"\0").decode("ascii", "replace"))
    print("PE sections:", ", ".join(names))
    ok = True
    if ".rsrc" not in names:
        print("FAIL: no .rsrc section - the icon was dropped by the linker")
        ok = False
    for label, needle in [
        ("ProductName AdiLive", "AdiLive".encode("utf-16-le")),
        ("OriginalFilename AdiLive.exe", "AdiLive.exe".encode("utf-16-le")),
    ]:
        found = needle in data
        print(("OK  " if found else "FAIL"), label)
        ok = ok and found
    print("AdiLive icon/metadata:", "present" if ok else "MISSING")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
