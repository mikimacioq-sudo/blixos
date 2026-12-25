"""Build Blix OS ARM64 (aarch64-unknown-none) ELF + flat kernel.bin for QEMU virt."""
from pathlib import Path
import os
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
TARGET = "aarch64-unknown-none"
ELF = ROOT / "target" / TARGET / "release" / "blix-os-arm"
BIN = ROOT / "blix-os-arm.bin"


def find_rust_tool(name: str) -> Path:
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    host = subprocess.check_output(["rustc", "-vV"], text=True)
    host_triple = next(
        line.split(":", 1)[1].strip()
        for line in host.splitlines()
        if line.startswith("host:")
    )
    bin_dir = Path(sysroot) / "lib" / "rustlib" / host_triple / "bin"
    for suffix in (".exe", ""):
        c = bin_dir / f"{name}{suffix}"
        if c.exists():
            return c
    found = shutil.which(name)
    if found:
        return Path(found)
    sys.exit(f"ERROR: Could not find {name}")


def main() -> None:
    lld = find_rust_tool("rust-lld")
    objcopy = find_rust_tool("rust-objcopy")
    env = dict(os.environ)
    env["CARGO_TARGET_AARCH64_UNKNOWN_NONE_LINKER"] = str(lld)

    res = subprocess.run(["cargo", "build", "--release", "--target", TARGET], cwd=ROOT, env=env)
    if res.returncode != 0:
        sys.exit(res.returncode)

    res = subprocess.run([str(objcopy), "-O", "binary", str(ELF), str(BIN)], cwd=ROOT)
    if res.returncode != 0:
        sys.exit(res.returncode)

    print(f"[build-arm] ELF : {ELF} ({ELF.stat().st_size} B)")
    print(f"[build-arm] BIN : {BIN} ({BIN.stat().st_size} B)")


if __name__ == "__main__":
    main()
