<p align="center">
  <img src="assets/blix-logo.jpg" alt="Blix OS Logo" width="520" />
</p>

<h1 align="center">Blix OS v0.1</h1>

<p align="center">
  <strong>Ultralekki, tekstowy system operacyjny napisany od zera w Rust (<code>no_std</code>)</strong><br />
  Dwie architektury: <strong>x86 (MBR 16→32-bit PM)</strong> oraz <strong>ARM64 (AArch64 / QEMU virt)</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-no__std-0b1526?style=flat-square&logo=rust&labelColor=c89b1f" alt="Rust no_std" />
  <img src="https://img.shields.io/badge/Arch-x86%20%7C%20ARM64-0b1526?style=flat-square&labelColor=c89b1f" alt="Arch x86 | ARM64" />
  <img src="https://img.shields.io/badge/Kernel%20x86-~59%20KB-13223d?style=flat-square" alt="Kernel x86 ~59 KB" />
  <img src="https://img.shields.io/badge/Kernel%20ARM64-~19%20KB-13223d?style=flat-square" alt="Kernel ARM64 ~19 KB" />
  <img src="https://img.shields.io/badge/Games-15%20wbudowanych-13223d?style=flat-square" alt="15 Games" />
  <img src="https://img.shields.io/badge/License-MIT-0b1526?style=flat-square&labelColor=c89b1f" alt="MIT License" />
</p>

---

## Struktura repozytorium

```text
blixos/
├── x86/          # Pełna wersja x86 (MBR, VGA 80×25, IDT/PIC, SVVIEW, BlixFS, 15 gier, blix-os.img)
├── arm64/        # Natywny port ARM64 (AArch64, PL011 UART0, PSCI, BlixFS, 6 gier, .bin / .elf)
├── website/      # Strona WWW projektu (motyw granat + ochra, pobieranie, symulator terminala)
└── assets/       # Oficjalne logo Blix OS
```

---

## Porównanie wersji

| Cecha | **Blix OS x86** (`x86/`) | **Blix OS ARM64** (`arm64/`) |
|---|---|---|
| Target Rust | `i686-unknown-linux-musl` | `aarch64-unknown-none` |
| Start / Boot | MBR 16-bit Real Mode → 32-bit flat PM | AArch64 `_start` @ `0x40000000` |
| Konsola / I/O | VGA 80×25, PS/2, `COM1` UART, PC Speaker | `PL011 UART0` @ `0x09000000` (ANSI) |
| Przerwania / Timer | `IDT` + `8259 PIC` (`IRQ0`/`IRQ1`) + `PIT Ch.0` | ARM Generic Timer (`CNTVCT_EL0`) |
| Zasilanie | 8042 reset / ACPI shutdown (`poweroff`) | ARM `PSCI` (`HVC #0`) |
| System plików | **BlixFS** (16 × 512 B, trwały zapis `LBA 160`, FNV-1a) | **BlixFS** (16 × 512 B w RAM) |
| Pulpit | **SVVIEW** + `settings` + `blix.cfg` | Terminal ANSI + logo |
| Gry | **15** wbudowanych gier | **6** wbudowanych gier |
| Rozmiar binarny | `59 313 B` (obraz `blix-os.img` 1.44 MB) | `19 652 B` (`.bin`) / `85 632 B` (`.elf`) |

---

## Szybkie uruchomienie

### 1. Blix OS x86 (VirtualBox / USB)
- Gotowy obraz znajduje się w [`x86/blix-os.img`](x86/blix-os.img).
- **VirtualBox**: maszyna *Other / Other/Unknown (32-bit)*, **16 MB RAM**, tryb **BIOS**, kontroler **Floppy** → `x86/blix-os.img` (lub kliknij `x86/run.bat`).
- **Pendrive USB (Legacy BIOS / CSM)**: uruchom `x86/write-usb.ps1` w PowerShell jako Administrator lub nagraj `blix-os.img` w **Rufusie** (tryb **DD / Raw image**).

### 2. Blix OS ARM64 (QEMU `virt`)
Gotowe pliki: [`arm64/blix-os-arm.bin`](arm64/blix-os-arm.bin) oraz [`arm64/blix-os-arm.elf`](arm64/blix-os-arm.elf).

```bash
qemu-system-aarch64 -machine virt -cpu cortex-a53 -m 16M -nographic -kernel arm64/blix-os-arm.elf
```
*(Wyjście z QEMU: `Ctrl+A`, potem `X` — albo komenda `poweroff` w systemie.)*

### 3. Budowanie ze źródeł
Wymagane: stabilny **Rust** (`rustup target add i686-unknown-linux-musl aarch64-unknown-none`) oraz **Python 3**.

```bash
# x86
cd x86 && python build.py

# ARM64
cd arm64 && python build.py
```

---

## Funkcje i komendy

- **Pliki & dysk**: `ls`, `cat`, `more`, `edit`, `touch`, `write`, `append`, `rm`, `cp`, `mv`, `wc`, `head`, `grep`, `find`, `diff`, `hexdump`, `save`, `load`, `format`, `diskread`
- **Skrypty & shell**: `run <plik.blx>`, `autoexec.blx`, `set k=v`, `vars`, `$var`, `repeat <n> <cmd>`, przekierowania `>`, `>>`, potoki `|`, `Tab`, historia (`↑`/`↓`)
- **Aplikacje & system**: `svwiew`, `settings`, `calc`, `base`, `clock`, `time`, `timer`, `piano`, `beep`, `banner`, `color`, `serial`, `peek`/`poke`, `inb`/`outb`, `sysinfo`, `uptime`, `man`, `logo`, `mem`, `ver`, `reboot`, `poweroff`
- **15 gier (x86)**: `snake`, `pong`, `guess`, `ttt`, `reaction`, `breakout`, `flappy`, `maze`, `hangman`, `rps`, `mines`, `dodger`, `mathquiz`, `memory`, `catcher`

---

## Wgrywanie własnych plików (x86)

1. Wrzuć pliki `.txt` lub skrypty `.blx` (do 512 B) do `x86/user_files/`.
2. Uruchom `x86/import.bat` (lub `python x86/import.py`).
3. W Blix OS wpisz nazwę pliku (np. `hello.blx`), żeby go uruchomić, lub `save`, żeby zapisać zmiany na dysk.

---

## Mapa pamięci (x86)

| Zakres | Rozmiar | Przeznaczenie |
|---|---|---|
| `0x0000 – 0x04FF` | 1 280 B | Real Mode IVT + BIOS Data Area |
| `0x0500 – 0x07FF` | 768 B | Scratch + bufor dyskowy BIOS `INT 13h` |
| `0x0800 – 0x2BFF` | 9 KB | **BlixFS** (16 plików × 512 B) |
| `0x6800 – 0x7BFF` | 5 KB | Stos jądra (32-bit PM) |
| `0x7C00 – 0x7DFF` | 512 B | Bootloader MBR (sygnatura `0x55AA`) |
| `0x7E00 – 0x17DFF` | ~59 KB / 64 KB | Jądro Blix OS (`Rust no_std`, 15 gier, SVVIEW) |
| `0xB8000` | 4 000 B | Bufor tekstowy VGA 80×25 (VRAM) |

---

## Licencja

Projekt udostępniony na licencji [MIT](LICENSE).
