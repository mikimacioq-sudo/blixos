# Blix OS ARM64 (`aarch64-unknown-none`)

Wersja **Blix OS 0.1** skompilowana natywnie na architekturę **ARM64 (ARMv8-A)** w **Rust (`no_std`)** dla maszyny `QEMU virt` (z obsługą **PL011 UART0** @ `0x0900_0000`, timera `CNTVCT_EL0` i `PSCI` `reboot`/`poweroff`).

## Zawartość
- `src/boot.rs` — punkt wejścia `_start` (parkowanie dodatkowych rdzeni, stos 16 KB, zerowanie `.bss`), `PSCI` `poweroff`/`reboot`, timer `CNTVCT_EL0` / `CNTFRQ_EL0`
- `src/uart.rs` — sterownik `PL011 UART0` z kolorami ANSI, logo **Blix OS** i przechwytywaniem wyjścia (`>`, `>>`, `|`)
- `src/ramfs.rs` — **BlixFS** (16 plików × 512 B, domyślne `readme.txt`, `info.txt`, `demo.blx`)
- `src/apps.rs` — `sysinfo` (`CurrentEL`, `MIDR_EL1`, częstotliwość timera), `calc`, `base`, `wc`, `grep`, `find`, `hexdump`, `banner`
- `src/games.rs` — `guess`, `ttt`, `hangman`, `rps`, `mathquiz`, `reaction`
- `src/shell.rs` — powłoka `blix-arm> ` ze skryptami `.blx`, `set`/`vars`/`$var`, `repeat`, przekierowaniami `>`/`>>` i potokami `|`

## Budowanie i uruchamianie

```bat
build.bat
run.bat
```

*(Na Windows 11 z problematycznym QEMU 11.2.0 można też uruchomić `target/aarch64-unknown-none/release/blix-os-arm` w **WSL Ubuntu** poleceniem: `qemu-system-aarch64 -machine virt -cpu cortex-a53 -m 16M -nographic -kernel target/aarch64-unknown-none/release/blix-os-arm`.)*
