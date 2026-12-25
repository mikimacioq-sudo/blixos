use core::arch::{asm, global_asm};

global_asm!(
    r#"
.section .text.boot, "ax"
.global _start
_start:
    // Park secondary CPU cores (run on core 0 only)
    mrs x0, mpidr_el1
    and x0, x0, #3
    cbnz x0, 2f

    // Setup 16-byte aligned stack
    ldr x0, =__stack_top
    mov sp, x0

    // Zero .bss section
    ldr x0, =__bss_start
    ldr x1, =__bss_end
1:
    cmp x0, x1
    b.hs 3f
    str xzr, [x0], #8
    b 1b

3:
    bl blix_main

2:
    wfe
    b 2b
"#
);

#[inline(always)]
pub fn halt() -> ! {
    loop {
        unsafe { asm!("wfe", options(nomem, nostack)) };
    }
}

/// ARM PSCI SYSTEM_OFF (0x8400_0008) via HVC #0 (supported by QEMU virt).
pub fn poweroff() -> ! {
    unsafe {
        asm!(
            "ldr x0, =0x84000008",
            "hvc #0",
            options(nomem, nostack)
        );
    }
    halt()
}

/// ARM PSCI SYSTEM_RESET (0x8400_0009) via HVC #0 (supported by QEMU virt).
pub fn reboot() -> ! {
    unsafe {
        asm!(
            "ldr x0, =0x84000009",
            "hvc #0",
            options(nomem, nostack)
        );
    }
    halt()
}

#[inline(always)]
pub fn cntvct_el0() -> u64 {
    let v: u64;
    unsafe { asm!("mrs {}, cntvct_el0", out(reg) v, options(nomem, nostack)) };
    v
}

#[inline(always)]
pub fn cntfrq_el0() -> u64 {
    let v: u64;
    unsafe { asm!("mrs {}, cntfrq_el0", out(reg) v, options(nomem, nostack)) };
    v
}

#[inline(always)]
pub fn midr_el1() -> u64 {
    let v: u64;
    unsafe { asm!("mrs {}, midr_el1", out(reg) v, options(nomem, nostack)) };
    v
}

#[inline(always)]
pub fn current_el() -> u64 {
    let v: u64;
    unsafe { asm!("mrs {}, CurrentEL", out(reg) v, options(nomem, nostack)) };
    (v >> 2) & 0x3
}

pub fn sleep_ms(ms: u64) {
    let freq = cntfrq_el0();
    if freq == 0 {
        return;
    }
    let ticks = (freq / 1000).saturating_mul(ms);
    let start = cntvct_el0();
    while cntvct_el0().wrapping_sub(start) < ticks {
        unsafe { asm!("nop", options(nomem, nostack)) };
    }
}

pub fn uptime_ms() -> u64 {
    let freq = cntfrq_el0();
    if freq == 0 {
        return 0;
    }
    cntvct_el0() / (freq / 1000).max(1)
}
