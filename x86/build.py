"""Build Blix OS ELF -> flat binary -> bootable raw disk image (blix-os.img)."""
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
TARGET = "i686-unknown-linux-musl"
ELF = ROOT / "target" / TARGET / "release" / "blix-os"
BIN = ROOT / "target" / "blix-os.bin"
IMG = ROOT / "blix-os.img"

# 1.44 MB floppy-compatible raw image size (works in QEMU, Bochs, and USB/FDD tools)
IMAGE_SIZE = 1_474_560
MAX_BOOT_PLUS_KERNEL = 512 + 64 * 1024  # 64.5 KB (LBA 0..128, below BlixFS at LBA 160)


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
        candidate = bin_dir / f"{name}{suffix}"
        if candidate.exists():
            return candidate
    found = shutil.which(name)
    if found:
        return Path(found)
    sys.exit(f"ERROR: Could not find {name} in {bin_dir} or PATH")


def main() -> None:
    rust_lld = find_rust_tool("rust-lld")
    rust_objcopy = find_rust_tool("rust-objcopy")

    print(f"[build] linker : {rust_lld}")
    print(f"[build] objcopy: {rust_objcopy}")

    env = dict(**__import__("os").environ)
    env["CARGO_TARGET_I686_UNKNOWN_LINUX_MUSL_LINKER"] = str(rust_lld)

    cmd = ["cargo", "build", "--release", "--target", TARGET]
    res = subprocess.run(cmd, cwd=ROOT, env=env)
    if res.returncode != 0:
        sys.exit(res.returncode)

    if not ELF.exists():
        sys.exit(f"ERROR: ELF not found at {ELF}")

    # Convert ELF to flat binary starting at 0x7C00
    res = subprocess.run(
        [str(rust_objcopy), "-O", "binary", str(ELF), str(BIN)],
        cwd=ROOT,
    )
    if res.returncode != 0:
        sys.exit(res.returncode)

    data = BIN.read_bytes()
    if len(data) < 512:
        sys.exit(f"ERROR: flat binary too small ({len(data)} bytes)")

    sig = data[510:512]
    if sig != b"\x55\xaa":
        sys.exit(f"ERROR: invalid MBR boot signature {sig.hex()} (expected 55aa)")

    if len(data) > MAX_BOOT_PLUS_KERNEL:
        sys.exit(
            f"ERROR: boot+kernel ({len(data)} B) exceeds limit ({MAX_BOOT_PLUS_KERNEL} B)"
        )

    kernel_bytes = len(data) - 512
    print(f"[build] MBR boot sector : 512 B (signature 0x55AA OK)")
    print(f"[build] Kernel on disk  : {kernel_bytes} B / {64 * 1024} B budget")

    # Preserve existing saved BlixFS partition (LBA 160, or migrate once from LBA 80)
    disk_offset = 160 * 512
    legacy_offset = 80 * 512
    disk_len = 17 * 512
    saved_fs = None
    if IMG.exists():
        old = IMG.read_bytes()
        if len(old) >= disk_offset + disk_len and old[disk_offset : disk_offset + 8] == b"BLIXFS01":
            saved_fs = old[disk_offset : disk_offset + disk_len]
        elif len(old) >= legacy_offset + disk_len and old[legacy_offset : legacy_offset + 8] == b"BLIXFS01":
            saved_fs = old[legacy_offset : legacy_offset + disk_len]

    # Pad to 1.44 MB raw disk image (ready for QEMU, Bochs, or writing to USB/floppy)
    img = bytearray(IMAGE_SIZE)
    img[: len(data)] = data
    if saved_fs is not None:
        img[disk_offset : disk_offset + disk_len] = saved_fs
        print("[build] Preserved saved BlixFS partition at LBA 160")
    IMG.write_bytes(img)
    print(f"[build] Created {IMG.name} ({len(img)} bytes)")

    # Auto-import any files placed in user_files/
    user_dir = ROOT / "user_files"
    if user_dir.exists() and any(p.is_file() for p in user_dir.iterdir()):
        subprocess.run([sys.executable, str(ROOT / "import.py")], cwd=ROOT, check=False)


if __name__ == "__main__":
    main()
