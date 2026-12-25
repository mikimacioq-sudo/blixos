/*
 * Blix OS ARM64 (aarch64-unknown-none) — QEMU virt memory map
 *
 * 0x09000000          PL011 UART0 (serial console I/O)
 * 0x40000000          Kernel image load address (RAM base on QEMU virt)
 */

ENTRY(_start)

SECTIONS
{
    . = 0x40000000;
    __kernel_start = .;

    .text : ALIGN(16) {
        KEEP(*(.text.boot))
        *(.text.blix_main)
        *(.text .text.*)
    }

    .rodata : ALIGN(16) {
        *(.rodata .rodata.*)
    }

    .data : ALIGN(16) {
        *(.data .data.*)
    }

    .bss (NOLOAD) : ALIGN(16) {
        __bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        . = ALIGN(16);
        __bss_end = .;
    }

    . = ALIGN(16);
    __stack_bottom = .;
    . = . + 0x4000; /* 16 KB stack */
    __stack_top = .;

    __kernel_end = .;

    /DISCARD/ : {
        *(.eh_frame .eh_frame.*)
        *(.comment)
        *(.note .note.*)
        *(.debug_*)
    }
}
