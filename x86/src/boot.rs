use core::arch::global_asm;

extern "C" {
    /// Execute a real-mode BIOS INT 13h read (ah=0x02) or write (ah=0x03) using a
    /// 32-bit PM -> 16-bit RM -> 32-bit PM thunk. Returns 0 on success, or BIOS AH error code.
    /// `buf` must be a low-memory address (< 0x10000) such as the 512 B bounce buffer at 0x0580.
    pub fn bios_disk_io(ah: u8, lba: u16, count: u8, buf: u16) -> u8;
}

/// Safe wrapper that suspends the 32-bit IDT/PIC around BIOS INT 13h and resumes it afterward.
pub fn disk_io(ah: u8, lba: u16, count: u8, buf: u16) -> u8 {
    crate::idt::suspend_for_bios();
    let rc = unsafe { bios_disk_io(ah, lba, count, buf) };
    crate::idt::resume_after_bios();
    rc
}

// Fixed low-memory scratch shared between bootloader and disk thunk (0x0500..0x0510):
//   0x0500: boot_drive (u8)
//   0x0501: sectors_per_track (u8)
//   0x0502: max_head (u8)
//   0x0504: saved ESP (u32)
//   0x0508: arg ah (u8)
//   0x0509: arg count (u8)
//   0x050A: arg lba (u16)
//   0x050C: arg buf (u16)
//   0x050E: result status (u8)
global_asm!(
    r#"
.section .boot, "ax"
.code16
.global _start
_start:
    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7C00
    cld

    // Save BIOS boot drive number (0x00 = floppy, 0x80 = HDD/USB)
    mov [0x0500], dl

    // Set VGA 80x25 16-color text mode
    mov ax, 0x0003
    int 0x10

    // Print tiny real-mode boot banner
    mov si, offset boot_msg
1:
    lodsb
    test al, al
    jz 2f
    mov ah, 0x0E
    mov bh, 0x00
    mov bl, 0x0A
    int 0x10
    jmp 1b
2:

    // Query extended memory above 1 MB via BIOS INT 15h AH=0x88 -> store total KB at 0x0510
    mov ah, 0x88
    int 0x15
    jnc 8f
    xor ax, ax
8:
    mov [0x0510], ax

    // Query drive geometry (sectors per track, max head)
    mov dl, [0x0500]
    mov ah, 0x08
    xor di, di
    mov es, di
    int 0x13
    jc 3f
    and cl, 0x3F
    test cl, cl
    jz 3f
    mov [0x0501], cl
    mov [0x0502], dh
    jmp 4f
3:
    // Fallback geometry (1.44 MB floppy)
    mov byte ptr [0x0501], 18
    mov byte ptr [0x0502], 1
4:
    xor ax, ax
    mov es, ax

    // Load 128 sectors (64 KB max kernel, below BlixFS at LBA 160) into 0x0000:0x7E00
    // Advances ES by 0x1000 automatically if BX wraps past 0xFFFF.
    mov bx, 0x7E00
    mov word ptr [sectors_left], 128
    mov byte ptr [cur_sector], 2
    mov byte ptr [cur_head], 0
    mov byte ptr [cur_cyl], 0

read_loop:
    cmp word ptr [sectors_left], 0
    je load_done

    mov di, 3
retry_read:
    mov ax, 0x0201
    mov ch, [cur_cyl]
    mov cl, [cur_sector]
    mov dh, [cur_head]
    mov dl, [0x0500]
    int 0x13
    jnc read_ok

    push ax
    xor ax, ax
    mov dl, [0x0500]
    int 0x13
    pop ax
    dec di
    jnz retry_read
    jmp disk_err

read_ok:
    add bx, 512
    jnc 9f
    mov ax, es
    add ax, 0x1000
    mov es, ax
9:
    dec word ptr [sectors_left]

    // Advance CHS
    mov al, [cur_sector]
    inc al
    cmp al, [0x0501]
    jbe 5f
    mov al, 1
    mov ah, [cur_head]
    inc ah
    cmp ah, [0x0502]
    jbe 6f
    xor ah, ah
    inc byte ptr [cur_cyl]
6:
    mov [cur_head], ah
5:
    mov [cur_sector], al
    jmp read_loop

disk_err:
    mov si, offset err_msg
7:
    lodsb
    test al, al
    jz halt16
    mov ah, 0x0E
    mov bh, 0x00
    mov bl, 0x0C
    int 0x10
    jmp 7b
halt16:
    cli
    hlt
    jmp halt16

load_done:
    // Enter 32-bit flat Protected Mode (all RAM stays strictly inside 0..64 KB)
    cli
    lgdt [gdt_descriptor]
    mov eax, cr0
    or eax, 1
    mov cr0, eax
    ljmp 0x08, offset pm_entry

cur_sector:        .byte 2
cur_head:          .byte 0
cur_cyl:           .byte 0
sectors_left:      .word 128
boot_msg:          .asciz "Blix OS 0.1 [64KB] booting...\r\n"
err_msg:           .asciz "DISK READ ERROR\r\n"

.align 8
gdt_start:
    .quad 0x0000000000000000 // 0x00: Null
    .quad 0x00CF9A000000FFFF // 0x08: 32-bit Code (base=0, limit=4GB, rx)
    .quad 0x00CF92000000FFFF // 0x10: 32-bit Data (base=0, limit=4GB, rw)
    .quad 0x00009A000000FFFF // 0x18: 16-bit Code (base=0, limit=64KB, rx)
    .quad 0x000092000000FFFF // 0x20: 16-bit Data (base=0, limit=64KB, rw)
gdt_end:

.global gdt_descriptor
gdt_descriptor:
    .word gdt_end - gdt_start - 1
    .long gdt_start

.code32
pm_entry:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax
    mov esp, 0x7BF0
    cld

    // Zero .bss section
    mov edi, offset __bss_start
    mov ecx, offset __bss_end
    sub ecx, edi
    xor eax, eax
    rep stosb

    // Zero .ramfs pool (0x0800 .. 0x2C00)
    mov edi, offset __ramfs_start
    mov ecx, offset __ramfs_end
    sub ecx, edi
    xor eax, eax
    rep stosb

    call blix_main

pm_halt:
    cli
    hlt
    jmp pm_halt

// ---------------------------------------------------------------------------
// 32-bit PM -> 16-bit Real Mode -> BIOS INT 13h -> 32-bit PM thunk (in .text < 64KB)
// extern "C" fn bios_disk_io(ah: u8, lba: u16, count: u8, buf: u16) -> u8;
// ---------------------------------------------------------------------------
.section .text.bios_disk_io, "ax"
.code32
.global bios_disk_io
bios_disk_io:
    mov al, [esp + 4]        // ah (0x02 read / 0x03 write)
    mov [0x0508], al
    mov ax, [esp + 8]        // lba (u16)
    mov [0x050A], ax
    mov al, [esp + 12]       // count (u8)
    mov [0x0509], al
    mov ax, [esp + 16]       // buf (u16)
    mov [0x050C], ax

    pushfd
    pushad
    cli
    mov [0x0504], esp

    // Drop to 16-bit Protected Mode to load real-mode-compatible segment limits
    ljmp 0x18, offset pm16_thunk

.code16
pm16_thunk:
    mov ax, 0x20
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax

    mov eax, cr0
    and eax, 0xFFFFFFFE
    mov cr0, eax
    ljmp 0x00, offset rm16_thunk

rm16_thunk:
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax
    mov sp, 0x67F0
    cld
    sti                      // Allow BIOS timer/FDC IRQs during INT 13h

    // Convert LBA (0x050A) -> CHS using spt (0x0501) and max_head (0x0502)
    mov ax, [0x050A]
    xor dx, dx
    xor bx, bx
    mov bl, [0x0501]
    div bx                   // AX = lba / spt, DX = lba % spt
    inc dl
    mov cl, dl               // sector (1-based)

    xor dx, dx
    mov bl, [0x0502]
    inc bl                   // heads = max_head + 1
    div bx                   // AX = cyl, DX = head
    mov ch, al               // cyl low 8 bits
    mov dh, dl               // head
    shl ah, 6
    or cl, ah                // cyl high 2 bits -> CL[7:6]

    // Save CHS in BP/SI across retries
    mov si, cx
    mov bp, dx

    mov di, 3
thunk_retry:
    mov ah, [0x0508]         // 0x02 read / 0x03 write
    mov al, [0x0509]         // sector count
    mov cx, si               // C/S
    mov dx, bp               // H
    mov dl, [0x0500]         // boot_drive
    mov bx, [0x050C]         // buffer offset (ES=0)
    int 0x13
    jnc thunk_ok

    // Reset disk controller and retry (preserve original INT 13h error in AH)
    push ax
    xor ax, ax
    mov dl, [0x0500]
    int 0x13
    pop ax
    dec di
    jnz thunk_retry
    mov byte ptr [0x050E], ah
    jmp thunk_return_pm

thunk_ok:
    mov byte ptr [0x050E], 0

thunk_return_pm:
    cli
    lgdt [gdt_descriptor]
    mov eax, cr0
    or eax, 1
    mov cr0, eax
    ljmp 0x08, offset pm32_return

.code32
pm32_return:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov fs, ax
    mov gs, ax
    mov ss, ax
    mov esp, [0x0504]
    popad
    popfd
    xor eax, eax
    mov al, [0x050E]
    ret
"#
);
