//! PL011 UART0 driver for QEMU virt (0x0900_0000) with ANSI color & capture hook.

use core::ptr;

const UART0_BASE: usize = 0x0900_0000;
const UART_DR: *mut u32 = UART0_BASE as *mut u32;
const UART_FR: *const u32 = (UART0_BASE + 0x18) as *const u32;
const FR_RXFE: u32 = 1 << 4;
const FR_TXFF: u32 = 1 << 5;

pub const RESET: &str = "\x1b[0m";
pub const GREEN: &str = "\x1b[92m";
pub const CYAN: &str = "\x1b[96m";
pub const YELLOW: &str = "\x1b[93m";
pub const RED: &str = "\x1b[91m";
pub const BLUE: &str = "\x1b[94m";
pub const DIM: &str = "\x1b[90m";
pub const WHITE: &str = "\x1b[97m";

static mut CAP_PTR: *mut u8 = core::ptr::null_mut();
static mut CAP_LEN: usize = 0;
static mut CAP_MAX: usize = 0;

pub fn begin_capture(buf: *mut u8, max: usize) {
    unsafe {
        CAP_PTR = buf;
        CAP_LEN = 0;
        CAP_MAX = max;
    }
}

pub fn end_capture() -> usize {
    unsafe {
        let n = CAP_LEN;
        CAP_PTR = core::ptr::null_mut();
        CAP_LEN = 0;
        CAP_MAX = 0;
        n
    }
}

pub fn put_byte(b: u8) {
    unsafe {
        if !CAP_PTR.is_null() {
            if CAP_LEN < CAP_MAX && b != b'\r' {
                *CAP_PTR.add(CAP_LEN) = b;
                CAP_LEN += 1;
            }
            return;
        }
        if b == b'\n' {
            while (ptr::read_volatile(UART_FR) & FR_TXFF) != 0 {}
            ptr::write_volatile(UART_DR, b'\r' as u32);
        }
        while (ptr::read_volatile(UART_FR) & FR_TXFF) != 0 {}
        ptr::write_volatile(UART_DR, b as u32);
    }
}

pub fn write_bytes(s: &[u8]) {
    for &b in s {
        put_byte(b);
    }
}

pub fn print(s: &str) {
    write_bytes(s.as_bytes());
}

pub fn println(s: &str) {
    print(s);
    put_byte(b'\n');
}

pub fn print_color(s: &str, col: &str) {
    unsafe {
        if CAP_PTR.is_null() {
            print(col);
            print(s);
            print(RESET);
        } else {
            print(s);
        }
    }
}

pub fn println_color(s: &str, col: &str) {
    print_color(s, col);
    put_byte(b'\n');
}

pub fn clear() {
    print("\x1b[2J\x1b[H");
}

pub fn try_get_byte() -> Option<u8> {
    unsafe {
        if (ptr::read_volatile(UART_FR) & FR_RXFE) != 0 {
            None
        } else {
            Some((ptr::read_volatile(UART_DR) & 0xFF) as u8)
        }
    }
}

pub fn get_byte() -> u8 {
    loop {
        if let Some(b) = try_get_byte() {
            return b;
        }
    }
}

pub fn print_usize(mut n: usize) {
    let mut buf = [0u8; 20];
    if n == 0 {
        put_byte(b'0');
        return;
    }
    let mut i = 0;
    while n > 0 {
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        i += 1;
    }
    while i > 0 {
        i -= 1;
        put_byte(buf[i]);
    }
}

pub fn print_hex64(val: u64) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    print("0x");
    let mut started = false;
    for shift in (0..16).rev() {
        let n = ((val >> (shift * 4)) & 0xF) as usize;
        if n != 0 || started || shift == 0 {
            started = true;
            put_byte(HEX[n]);
        }
    }
}

pub fn print_logo() {
    let rows = [
        ("  \x1b[44;97m  \x1b[107m \x1b[44m   \x1b[107m   \x1b[44m \x1b[0m  ", "  ____  _ _       ", "  ___  ____ "),
        ("  \x1b[44;97m  \x1b[107m \x1b[44m  \x1b[107m \x1b[44m   \x1b[107m \x1b[0m  ", " | __ )| (_)_  __ ", " / _ \\/ ___|"),
        ("  \x1b[44;97m  \x1b[107m \x1b[44m \x1b[107m \x1b[44m \x1b[107m \x1b[44m  \x1b[107m \x1b[0m  ", " |  _ \\| | \\ \\/ / ", "| | | \\___ \\"),
        ("  \x1b[44;97m  \x1b[107m  \x1b[44m  \x1b[107m   \x1b[44m \x1b[0m  ", " | |_) | | |>  <  ", "| |_| |___) |"),
        ("  \x1b[44;97m  \x1b[107m      \x1b[44m  \x1b[0m  ", " |____/|_|_/_/\\_\\ ", " \\___/|____/  ARM64 v0.1"),
    ];
    put_byte(b'\n');
    for (badge, blix, os) in rows {
        print(badge);
        print_color(blix, BLUE);
        print_color(os, DIM);
        put_byte(b'\n');
    }
}
