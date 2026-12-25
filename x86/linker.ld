/*
 * Blix OS — 64 KB RAM Memory Map (0x0000 - 0xFFFF)
 *
 * 0x0000 - 0x03FF  (1 KB)   Real Mode IVT
 * 0x0400 - 0x04FF  (256 B)  BIOS Data Area
 * 0x0500 - 0x07FF  (768 B)  BIOS disk thunk scratch + 512 B bounce buffer (0x0580)
 * 0x0800 - 0x2BFF  (9 KB)   BlixFS RAM filesystem (.ramfs, zero-init)
 * 0x2C00 - 0x67FF  (15 KB)  Free low RAM / Real-mode INT 13h stack (grows down from 0x67F0)
 * 0x6800 - 0x7BFF  (5 KB)   Kernel Stack (grows down from 0x7BF0)
 * 0x7C00 - 0x7DFF  (512 B)  MBR Boot Sector (.boot + 0x55AA signature)
 * 0x7E00 - 0x119FF (39 KB)  Blix OS Kernel (.text, .rodata, .data, .bss)
 *   - .text.bios_disk_io is pinned at the front (< 0x10000) for real-mode INT 13h
 *   - SVVIEW mode lifts the 64 KB RAM cap (flat 32-bit PM up to full system RAM)
 *
 * Video RAM (outside system 64 KB):
 * 0xB8000 - 0xB8FA0         VGA 80x25 Text Mode Buffer
 */

ENTRY(_start)

SECTIONS
{
    /* RAM filesystem pool strictly in unused low RAM 0x0800 .. 0x2C00 (9 KB max) */
    . = 0x0800;
    .ramfs (NOLOAD) : ALIGN(4) {
        __ramfs_start = .;
        *(.ramfs .ramfs.*)
        . = ALIGN(4);
        __ramfs_end = .;
    }
    ASSERT(__ramfs_end <= 0x2C00, "BlixFS ramfs exceeded 9 KB budget (0x0800..0x2C00)!")

    /* Boot sector at 0x7C00 */
    . = 0x7C00;
    .boot : {
        KEEP(*(.boot))
    }

    /* MBR boot signature MUST be at 0x7DFE (offset 510) */
    . = 0x7DFE;
    .boot_sig : {
        SHORT(0xAA55)
    }

    /* Kernel begins immediately at 0x7E00 (sector 2) */
    . = 0x7E00;
    __kernel_start = .;

    .text : ALIGN(4) {
        *(.text.blix_main)
        KEEP(*(.text.bios_disk_io))
        *(.text .text.*)
    }

    .rodata : ALIGN(4) {
        *(.rodata .rodata.*)
    }

    .data : ALIGN(4) {
        *(.data .data.*)
    }

    /* End of bytes loaded from disk */
    __kernel_load_end = .;

    .bss (NOLOAD) : ALIGN(4) {
        __bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        . = ALIGN(4);
        __bss_end = .;
    }

    __kernel_end = .;

    /* Strictly enforce on-disk kernel fits inside 128 sectors (64 KB: LBA 1..128) */
    ASSERT(__kernel_load_end <= 0x17E00, "Blix OS on-disk kernel exceeded 128 sectors (64 KB, LBA 1..128)!")
    /* Allow extended SVVIEW kernel safely in conventional RAM */
    ASSERT(__kernel_end <= 0x20000, "Blix OS kernel exceeded 0x20000 boundary!")

    /* Kernel stack safely below MBR (0x6800..0x7BF0), separate from RM stack (0x67F0) */
    __stack_bottom = 0x6800;
    __stack_top = 0x7BF0;

    /DISCARD/ : {
        *(.eh_frame .eh_frame.*)
        *(.comment)
        *(.note .note.*)
        *(.debug_*)
    }
}
