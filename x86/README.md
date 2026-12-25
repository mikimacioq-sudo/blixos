![Blix OS Logo](assets/blix-logo.jpg)

# Blix OS 0.1

Lekki, tekstowy system operacyjny napisany w **Rust (`no_std`)** z bootloaderem x86 (16-bit Real Mode MBR → 32-bit flat Protected Mode), zaprojektowany tak, aby **ściśle mieścić się w budżecie 64 KB RAM** (`0x0000`–`0xFFFF`).

## Mapa pamięci (64 KB RAM)

| Zakres | Rozmiar | Przeznaczenie |
|---|---|---|
| `0x0000 – 0x04FF` | 1280 B | Real Mode IVT + BIOS Data Area |
| `0x0500 – 0x07FF` | 768 B | Parametry BIOS `INT 13h` + bufor 512 B (`0x0580`) |
| `0x0800 – 0x2BFF` | 9 KB | **BlixFS** (`ramfs`: 16 plików × 512 B) |
| `0x2C00 – 0x67FF` | 15 KB | Wolna pamięć dolna / stos BIOS `INT 13h` (`0x67F0`) |
| `0x6800 – 0x7BFF` | 5 KB | Stos jądra (rośnie w dół od `0x7BF0`) |
| `0x7C00 – 0x7DFF` | 512 B | Bootloader MBR (sygnatura `0x55AA`) |
| `0x7E00 – 0xFDFF` | 32 KB | Jądro Blix OS (Rust `no_std`, aplikacje, gry, skrypty) |
| `0xFE00 – 0xFFFF` | 512 B | Odstęp ochronny na szczycie 64 KB |
| `0xB8000` | VRAM | Bufor tekstowy VGA 80×25 (osobna pamięć karty graficznej) |

**Zapis na dysku (`blix-os.img`):**
- LBA `0`: MBR (512 B)
- LBA `1..64`: jądro (32 KB)
- LBA `80..96`: trwała partycja **BlixFS** (`"BLIXFS01"` + suma kontrolna FNV-1a 32-bit, 17 sektorów)

## Wgrywanie własnych plików i uruchamianie skryptów

1. Wrzuć swoje pliki tekstowe lub skrypty `.blx` (do 512 B, nazwa do 16 znaków) do folderu **`user_files/`**.
2. Uruchom **`import.bat`** (lub `build.bat`, które automatycznie pakuje `user_files/` i **zachowuje** wcześniejsze pliki zapisane w `blix-os.img`).
3. W Blix OS możesz:
   - zobaczyć pliki: `ls`
   - edytować je: `edit mojplik.blx`
   - uruchomić skrypt: `run hello.blx` albo po prostu wpisać **`hello.blx`**
   - zapisać zmiany trwale na dysk: **`save`** (a na starcie system automatycznie je wczyta!)
   - podejrzeć zawartość obrazu z Windows: `python import.py --list`
   - wyeksportować pliki z obrazu na Windows: `python import.py --export out_dir`

W skryptach `.blx` działają wszystkie komendy powłoki plus komentarze (`# ...`), `sleep <ms>`, `wait` oraz przerwanie `Ctrl+C` / `ESC`.

## Komendy, aplikacje i gry

**Pliki i dysk (`BlixFS`):**
- `ls`, `cat <plik>`, `touch <plik>`, `write <plik> <tekst>`, `append <plik> <tekst>`, `rm <plik>`
- `edit <plik>` — pełnoekranowy edytor tekstu z przewijaniem (`Tab`, `Ctrl+S` zapisz, `Ctrl+Q`/`ESC` wyjdź)
- `cp <źródło> <cel>`, `mv <źródło> <cel>`, `wc <plik>`, `head <plik>`, `grep <tekst> <plik>`, `hexdump <plik>`
- `run <plik>` (lub wpisanie nazwy pliku) — uruchamia skrypt `.blx`
- `save` (`sync`) — zapisuje cały `BlixFS` trwale na dysk (BIOS `INT 13h`, LBA 80)
- `load` (`reload`) — wczytuje `BlixFS` z dysku
- `format` — przywraca domyślne pliki (`readme.txt`, `info.txt`, `demo.blx`)

**Aplikacje i system:**
- `calc <wyrażenie>` — kalkulator całkowity (`+ - * / %`, nawiasy, kontrola przepełnienia)
- `base <42|0x2A|0b1010>` — konwerter systemów liczbowych `DEC / HEX / BIN`
- `clock`, `time` / `date` — zegar sprzętowy CMOS **RTC** (z ochroną przed rolloverem)
- `timer <sek>` — minutnik z alarmem na PC Speaker
- `piano` — interaktywne mini-pianino na PC Speaker (`A..K`, `W E T Y U`, `Q`/`ESC` wyjdź)
- `beep [hz] [ms]` — generator dźwięku na PC Speaker (timing na PIT Channel 0)
- `banner <tekst>` — kolorowa ramka z tekstem
- `color <green|amber|cyan|white|gray>` — motyw kolorystyczny terminala (zachowywany po wyjściu z gier/aplikacji)
- `sysinfo`, `uptime`, `mem`, `ver`, `echo`, `clear` (`Ctrl+L`), `reboot`
- `Tab` = autouzupelnianie komend i nazw plików, `strzałki góra/dół` = historia 4 ostatnich komend

**Gry:**
- `games`, `snake`, `pong`, `guess`, `ttt` (`tictactoe`), `reaction` (test refleksu w ms na PIT Ch.0)

## Budowanie, uruchamianie i USB

```bat
build.bat
import.bat
run.bat
```

Wgrywanie na realny pendrive USB (PowerShell jako Administrator):
```powershell
.\write-usb.ps1
```
Alternatywnie: **Rufus** (tryb **DD / Raw image**) lub `dd` w trybie **Legacy BIOS / CSM** (wyłączony Secure Boot).
