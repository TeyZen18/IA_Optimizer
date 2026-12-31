#!/usr/bin/env python3
"""Empaqueta el modulo con rutas '/' y permisos Unix correctos.

Magisk/APatch/KernelSU ejecutan customize.sh y bin/iaopt directamente; si el
zip los guarda con modo 0666 (típico al empaquetar desde Windows) el flasheo
falla con "no se encontro" o "permission denied". Este script reescribe el
zip con 0755 para scripts/binario y 0644 para el resto, y fuerza LF en
module.prop/scripts.
"""
import os
import stat
import sys
import zipfile

EXECUTABLES = {
    "bin/iaopt",
    "action.sh",
    "customize.sh",
    "post-fs-data.sh",
    "service.sh",
    "uninstall.sh",
}
TEXT_LF = {"module.prop", "NOTICE.md", "action.sh", "customize.sh", "post-fs-data.sh", "service.sh", "uninstall.sh"}


def main() -> int:
    if len(sys.argv) != 3:
        print("uso: package_module.py <stage> <salida.zip>", file=sys.stderr)
        return 2
    stage, out = sys.argv[1], sys.argv[2]
    if not os.path.isdir(stage):
        print(f"stage no existe: {stage}", file=sys.stderr)
        return 2

    entries = []
    for root, dirs, files in os.walk(stage):
        dirs.sort()
        files.sort()
        for d in dirs:
            full = os.path.join(root, d)
            rel = os.path.relpath(full, stage).replace(os.sep, "/")
            entries.append((rel + "/", stat.S_IFDIR | 0o755, b"", None))
        for f in files:
            full = os.path.join(root, f)
            rel = os.path.relpath(full, stage).replace(os.sep, "/")
            with open(full, "rb") as fh:
                data = fh.read()
            if rel in TEXT_LF:
                data = data.replace(b"\r\n", b"\n")
            mode = 0o755 if rel in EXECUTABLES else 0o644
            entries.append((rel, stat.S_IFREG | mode, data, os.path.getmtime(full)))

    with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED) as z:
        for rel, mode, data, mtime in entries:
            info = zipfile.ZipInfo(rel)
            if mtime is None:
                info.date_time = (2026, 12, 31, 0, 0, 0)
            else:
                import time

                tm = time.localtime(mtime)[:6]
                info.date_time = (tm[0], tm[1], tm[2], tm[3], tm[4], tm[5])
            info.create_system = 3  # Unix
            info.external_attr = mode << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, data)

    print(f"zip: {out} ({os.path.getsize(out)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())