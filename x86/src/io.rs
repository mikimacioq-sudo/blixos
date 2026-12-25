use core::arch::asm;

#[inline(always)]
pub unsafe fn inb(port: u16) -> u8 {
    let val: u8;
    asm!(
        "in al, dx",
        out("al") val,
        in("dx") port,
        options(nomem, nostack, preserves_flags)
    );
    val
}

#[inline(always)]
pub unsafe fn outb(port: u16, val: u8) {
    asm!(
        "out dx, al",
        in("dx") port,
        in("al") val,
        options(nomem, nostack, preserves_flags)
    );
}

#[inline(always)]
pub unsafe fn outw(port: u16, val: u16) {
    asm!(
        "out dx, ax",
        in("dx") port,
        in("ax") val,
        options(nomem, nostack, preserves_flags)
    );
}

/// Read extended RAM size (KB above 1 MB) detected by bootloader via BIOS INT 15h AH=0x88.
pub fn detected_ram_kb() -> u32 {
    let ext = unsafe { core::ptr::read_volatile(0x0510 as *const u16) } as u32;
    1024 + ext
}

/// Power off the machine (QEMU/Bochs/VirtualBox ACPI shutdown ports), then halt safely.
pub fn poweroff() -> ! {
    unsafe {
        outw(0x604, 0x2000);   // QEMU (new)
        outw(0xB004, 0x2000);  // Bochs / older QEMU
        outw(0x4004, 0x3400);  // VirtualBox
    }
    halt()
}

#[inline(always)]
pub unsafe fn io_wait() {
    outb(0x80, 0);
}

#[inline(always)]
pub fn halt() -> ! {
    loop {
        unsafe {
            asm!("cli; hlt", options(nomem, nostack));
        }
    }
}

pub fn reboot() -> ! {
    unsafe {
        // Pulse CPU reset line through 8042 keyboard controller
        let mut guard: u32 = 100_000;
        while (inb(0x64) & 0x02) != 0 && guard > 0 {
            guard -= 1;
        }
        outb(0x64, 0xFE);
        io_wait();
    }
    // Fallback: triple fault via empty IDT
    unsafe {
        let null_idtr: [u8; 6] = [0; 6];
        asm!(
            "lidt [{0}]",
            "int 3",
            in(reg) null_idtr.as_ptr(),
            options(nostack)
        );
    }
    halt()
}

#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    let mut i = 0;
    while i < n {
        *dst.add(i) = *src.add(i);
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut u8, val: i32, n: usize) -> *mut u8 {
    let mut i = 0;
    while i < n {
        *dst.add(i) = val as u8;
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memmove(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    if (dst as usize) <= (src as usize) {
        memcpy(dst, src, n)
    } else {
        let mut i = n;
        while i > 0 {
            i -= 1;
            *dst.add(i) = *src.add(i);
        }
        dst
    }
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    let mut i = 0;
    while i < n {
        let x = *a.add(i);
        let y = *b.add(i);
        if x != y {
            return (x as i32) - (y as i32);
        }
        i += 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn bcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    memcmp(a, b, n)
}

static mut LAST_PIT0: u16 = 0;
static mut PIT0_ACC: u32 = 0;
static mut UPTIME_MS: u32 = 0;
static mut PIT0_INIT: bool = false;

/// Non-destructively latch PIT Channel 0 current count (1.193182 MHz down-counter).
/// Does NOT disturb Channel 2 (PC speaker) or require interrupts.
unsafe fn read_pit0() -> u16 {
    outb(0x43, 0x00);
    let lo = inb(0x40) as u16;
    let hi = inb(0x40) as u16;
    (hi << 8) | lo
}

/// Update internal millisecond uptime counter from PIT Channel 0 deltas and return uptime in ms.
pub fn uptime_ms() -> u32 {
    unsafe {
        let now = read_pit0();
        if !PIT0_INIT {
            PIT0_INIT = true;
            LAST_PIT0 = now;
            return UPTIME_MS;
        }
        // PIT counts down (wraps at 65536). Using wrapping_sub handles reload cleanly.
        let delta = LAST_PIT0.wrapping_sub(now) as u32;
        LAST_PIT0 = now;
        PIT0_ACC = PIT0_ACC.wrapping_add(delta);
        // 1193 ticks ≈ 1 ms
        if PIT0_ACC >= 1193 {
            let ms = PIT0_ACC / 1193;
            PIT0_ACC %= 1193;
            UPTIME_MS = UPTIME_MS.wrapping_add(ms);
        }
        UPTIME_MS
    }
}

/// Hardware-accurate millisecond delay using non-destructive PIT Channel 0 latching.
/// Safe to call while PC speaker (`beep()`) is playing on Channel 2, and works with CLI.
pub fn sleep_ms(ms: u32) {
    if ms == 0 {
        return;
    }
    let start = uptime_ms();
    let mut guard: u32 = 0;
    while uptime_ms().wrapping_sub(start) < ms {
        guard = guard.wrapping_add(1);
        if guard > 200_000_000 {
            break;
        }
    }
}

/// Tiny hardware entropy read via RDTSC (low 32 bits) for minigame PRNG seeding.
pub fn rdtsc_low() -> u32 {
    let lo: u32;
    unsafe {
        asm!(
            "rdtsc",
            out("eax") lo,
            out("edx") _,
            options(nomem, nostack, preserves_flags)
        );
    }
    lo
}

/// Start playing a continuous square-wave tone on the PC speaker (PIT Channel 2).
pub fn speaker_on(freq_hz: u32) {
    if freq_hz < 20 || freq_hz > 20_000 {
        return;
    }
    let div: u32 = 1_193_182 / freq_hz;
    unsafe {
        outb(0x43, 0xB6); // Channel 2, lobyte/hibyte, mode 3 (square wave)
        outb(0x42, (div & 0xFF) as u8);
        outb(0x42, ((div >> 8) & 0xFF) as u8);
        let tmp = inb(0x61);
        if (tmp & 0x03) != 0x03 {
            outb(0x61, tmp | 0x03);
        }
    }
}

/// Silence the PC speaker.
pub fn speaker_off() {
    unsafe {
        let tmp = inb(0x61) & 0xFC;
        outb(0x61, tmp);
    }
}

/// Play a tone on the legacy PC speaker (PIT Channel 2) using PIT Channel 0 timing.
pub fn beep(freq_hz: u32, duration_ms: u32) {
    if freq_hz < 20 || freq_hz > 20_000 || duration_ms == 0 {
        return;
    }
    speaker_on(freq_hz);
    sleep_ms(duration_ms);
    speaker_off();
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub struct RtcTime {
    pub sec: u8,
    pub min: u8,
    pub hour: u8,
    pub day: u8,
    pub month: u8,
    pub year: u16,
}

unsafe fn cmos_read(reg: u8) -> u8 {
    outb(0x70, reg);
    io_wait();
    inb(0x71)
}

fn bcd_to_bin(val: u8) -> u8 {
    (val & 0x0F) + ((val >> 4) * 10)
}

unsafe fn read_rtc_once() -> RtcTime {
    let mut guard: u32 = 100_000;
    while (cmos_read(0x0A) & 0x80) != 0 && guard > 0 {
        guard -= 1;
    }
    let mut sec = cmos_read(0x00);
    let mut min = cmos_read(0x02);
    let mut hour = cmos_read(0x04);
    let mut day = cmos_read(0x07);
    let mut month = cmos_read(0x08);
    let mut year = cmos_read(0x09) as u16;
    let reg_b = cmos_read(0x0B);

    if (reg_b & 0x04) == 0 {
        sec = bcd_to_bin(sec);
        min = bcd_to_bin(min);
        hour = bcd_to_bin(hour & 0x7F) | (hour & 0x80);
        day = bcd_to_bin(day);
        month = bcd_to_bin(month);
        year = bcd_to_bin(year as u8) as u16;
    }
    if (reg_b & 0x02) == 0 && (hour & 0x80) != 0 {
        hour = ((hour & 0x7F) + 12) % 24;
    }
    RtcTime {
        sec,
        min,
        hour,
        day,
        month,
        year: 2000 + year,
    }
}

/// Read current date/time from hardware CMOS RTC (ports 0x70/0x71) with rollover protection.
pub fn read_rtc() -> RtcTime {
    unsafe {
        let mut last = read_rtc_once();
        for _ in 0..5 {
            let cur = read_rtc_once();
            if cur == last {
                return cur;
            }
            last = cur;
        }
        last
    }
}

/// Read the 12-byte CPU vendor ID using CPUID leaf 0.
pub fn cpuid_vendor() -> [u8; 12] {
    let mut out = [0u8; 12];
    let ebx_v: u32;
    let ecx_v: u32;
    let edx_v: u32;
    unsafe {
        asm!(
            "push ebx",
            "mov eax, 0",
            "cpuid",
            "mov {0}, ebx",
            "pop ebx",
            out(reg) ebx_v,
            out("ecx") ecx_v,
            out("edx") edx_v,
            out("eax") _,
            options(nomem)
        );
    }
    out[0..4].copy_from_slice(&ebx_v.to_le_bytes());
    out[4..8].copy_from_slice(&edx_v.to_le_bytes());
    out[8..12].copy_from_slice(&ecx_v.to_le_bytes());
    out
}

