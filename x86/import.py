"""BlixFS disk importer/exporter for blix-os.img (LBA 160 = offset 0x14000).

Usage:
  python import.py                    # import all files from user_files/ into blix-os.img
  python import.py file1.blx [f2...]  # import specific host files into blix-os.img
  python import.py --list             # list files currently saved in blix-os.img
  python import.py --export out_dir   # export all files from blix-os.img to out_dir/
"""
from pathlib import Path
import struct
import sys

ROOT = Path(__file__).resolve().parent
IMG = ROOT / "blix-os.img"
USER_DIR = ROOT / "user_files"

DISK_OFFSET = 160 * 512  # LBA 160 = 0x14000
HEADER_FMT = "<8sII"
HEADER_SIZE = 16
MAGIC = b"BLIXFS01"

MAX_FILES = 16
MAX_NAME = 16
MAX_DATA = 512
ENTRY_FMT = f"<BBH{MAX_NAME}s{MAX_DATA}s"  # 532 bytes (matches #[repr(C)] FileEntry)
ENTRY_SIZE = struct.calcsize(ENTRY_FMT)
FS_SIZE = MAX_FILES * ENTRY_SIZE  # 8512 bytes

DEFAULT_FILES = [
    (
        "readme.txt",
        b"Witaj w Blix OS 0.1!\n"
        b"System tekstowy w 64 KB RAM.\n"
        b"Wpisz 'help' po liste komend.\n"
        b"Uzyj 'edit plik', 'save' i 'run plik.blx'.\n",
    ),
    (
        "info.txt",
        b"Arch: x86 MBR -> 32-bit flat PM\n"
        b"RAM: 64 KB (0x0000 - 0xFFFF)\n"
        b"FS: BlixFS 16x512 B (LBA 160)\n"
        b"Kernel: Rust no_std\n",
    ),
    (
        "demo.blx",
        b"# Skrypt demo Blix OS\n"
        b"color cyan\n"
        b"banner BLIX DEMO\n"
        b"beep 523 100\n"
        b"beep 659 100\n"
        b"beep 784 150\n"
        b"time\n"
        b"color gray\n"
        b"echo Gotowe! Mozesz edytowac: edit demo.blx\n",
    ),
]


def fnv1a_32(data: bytes) -> int:
    h = 0x811C9DC5
    for b in data:
        h ^= b
        h = (h * 0x01000193) & 0xFFFFFFFF
    return h


def load_entries(img: bytes) -> list[tuple[bytes, bytes]]:
    raw_hdr = img[DISK_OFFSET : DISK_OFFSET + HEADER_SIZE]
    magic, crc, _ = struct.unpack(HEADER_FMT, raw_hdr)
    if magic != MAGIC:
        return [(n.encode("ascii"), c) for n, c in DEFAULT_FILES]
    fs_raw = img[DISK_OFFSET + HEADER_SIZE : DISK_OFFSET + HEADER_SIZE + FS_SIZE]
    if fnv1a_32(fs_raw) != crc:
        print("[import] Ostrzezenie: bledna suma kontrolna BlixFS, tworze nowa.")
        return [(n.encode("ascii"), c) for n, c in DEFAULT_FILES]
    entries = []
    for i in range(MAX_FILES):
        chunk = fs_raw[i * ENTRY_SIZE : (i + 1) * ENTRY_SIZE]
        used, name_len, size, name_b, data_b = struct.unpack(ENTRY_FMT, chunk)
        if used and 1 <= name_len <= MAX_NAME and size <= MAX_DATA:
            entries.append((name_b[:name_len], data_b[:size]))
    return entries


def save_entries(img_path: Path, entries: list[tuple[bytes, bytes]]) -> None:
    if len(entries) > MAX_FILES:
        sys.exit(f"ERROR: za duzo plikow ({len(entries)} > max {MAX_FILES})")
    buf = bytearray(FS_SIZE)
    for i, (name, data) in enumerate(entries):
        if len(name) == 0 or len(name) > MAX_NAME:
            sys.exit(f"ERROR: nieprawidlowa nazwa {name!r} (max {MAX_NAME} znakow)")
        if len(data) > MAX_DATA:
            sys.exit(f"ERROR: plik {name!r} za duzy ({len(data)} > max {MAX_DATA} B)")
        padded_name = name.ljust(MAX_NAME, b"\x00")
        padded_data = data.ljust(MAX_DATA, b"\x00")
        struct.pack_into(
            ENTRY_FMT, buf, i * ENTRY_SIZE, 1, len(name), len(data), padded_name, padded_data
        )
    crc = fnv1a_32(bytes(buf))
    hdr = struct.pack(HEADER_FMT, MAGIC, crc, 0)
    img = bytearray(img_path.read_bytes())
    block = hdr + bytes(buf)
    img[DISK_OFFSET : DISK_OFFSET + len(block)] = block
    img_path.write_bytes(img)


def clean_filename(p: Path) -> bytes:
    name = p.name.encode("ascii", errors="replace")
    name = bytes(b for b in name if 0x21 <= b <= 0x7E and b not in (ord("/"), ord("\\")))
    return name[:MAX_NAME]


def main() -> None:
    if not IMG.exists():
        sys.exit("ERROR: brak blix-os.img — uruchom najpierw build.bat")
    img = IMG.read_bytes()
    entries = load_entries(img)

    args = sys.argv[1:]
    if args and args[0] == "--list":
        print(f"Pliki zapisane w {IMG.name} (LBA 160): {len(entries)}/{MAX_FILES}")
        for name, data in entries:
            print(f"  {name.decode('ascii', 'replace'):<18} {len(data):>4} B")
        return

    if args and args[0] == "--export":
        out_dir = Path(args[1]) if len(args) > 1 else ROOT / "exported_files"
        out_dir.mkdir(parents=True, exist_ok=True)
        for name, data in entries:
            target = out_dir / name.decode("ascii", "replace")
            target.write_bytes(data)
            print(f"[export] {target} ({len(data)} B)")
        return

    if args:
        files_to_import = [Path(a) for a in args]
    else:
        USER_DIR.mkdir(exist_ok=True)
        files_to_import = sorted(p for p in USER_DIR.iterdir() if p.is_file())
        if not files_to_import:
            print(f"[import] Brak plikow w {USER_DIR.name}/ — nic do wgrania.")
            return

    by_name = {n: d for n, d in entries}
    order = [n for n, _ in entries]
    for fp in files_to_import:
        if not fp.exists():
            print(f"[import] POMINIETO (nie istnieje): {fp}")
            continue
        raw = fp.read_bytes().replace(b"\r\n", b"\n")
        if len(raw) > MAX_DATA:
            print(f"[import] BLAD: {fp.name} ma {len(raw)} B (max {MAX_DATA} B) — pominieto!")
            continue
        bname = clean_filename(fp)
        if not bname:
            continue
        if bname not in by_name:
            if len(order) >= MAX_FILES:
                print(f"[import] BLAD: BlixFS pelny (max {MAX_FILES} plikow) — pominieto {fp.name}")
                continue
            order.append(bname)
        by_name[bname] = raw
        print(f"[import] + {bname.decode('ascii')} ({len(raw)} B)")

    final_entries = [(n, by_name[n]) for n in order]
    save_entries(IMG, final_entries)
    print(f"[import] Zapisano {len(final_entries)}/{MAX_FILES} plikow do {IMG.name} (LBA 160).")


if __name__ == "__main__":
    main()
