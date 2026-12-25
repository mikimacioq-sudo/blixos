//! Minimal COM1 (0x3F8) 115200 8N1 UART serial port driver.

use crate::io::{inb, outb};
use crate::keyboard::{poll_key, KeyEvent};
use crate::vga;

const COM1: u16 = 0x3F8;
static mut INITIALIZED: bool = false;

pub fn init() {
    unsafe {
        outb(COM1 + 1, 0x00); // Disable interrupts
        outb(COM1 + 3, 0x80); // Enable DLAB
        outb(COM1 + 0, 0x01); // Divisor = 1 (115200 baud)
        outb(COM1 + 1, 0x00);
        outb(COM1 + 3, 0x03); // 8N1
        outb(COM1 + 2, 0xC7); // Enable FIFO, clear
        outb(COM1 + 4, 0x0B); // IRQs enabled, RTS/DSR set
        INITIALIZED = true;
    }
}

fn ensure_init() {
    unsafe {
        if !INITIALIZED {
            init();
        }
    }
}

pub fn write_byte(b: u8) {
    ensure_init();
    unsafe {
        let mut guard: u32 = 100_000;
        while (inb(COM1 + 5) & 0x20) == 0 && guard > 0 {
            guard -= 1;
        }
        outb(COM1, b);
    }
}

pub fn write_bytes(s: &[u8]) {
    for &b in s {
        if b == b'\n' {
            write_byte(b'\r');
        }
        write_byte(b);
    }
}

pub fn try_read_byte() -> Option<u8> {
    ensure_init();
    unsafe {
        if (inb(COM1 + 5) & 0x01) != 0 {
            Some(inb(COM1))
        } else {
            None
        }
    }
}

/// Interactive COM1 receiver terminal (ESC / Ctrl+C to exit).
pub fn recv_console() {
    ensure_init();
    vga::println_color("COM1 Nasluch (115200 8N1) - ESC/Ctrl+C konczy.", vga::COLOR_CYAN);
    loop {
        if let Some(b) = try_read_byte() {
            vga::put_byte(b);
        }
        if let Some(ev) = poll_key() {
            match ev {
                KeyEvent::Escape | KeyEvent::CtrlC => {
                    vga::put_byte(b'\n');
                    return;
                }
                KeyEvent::Char(ch) => write_byte(ch),
                KeyEvent::Enter => write_bytes(b"\n"),
                _ => {}
            }
        }
    }
}
