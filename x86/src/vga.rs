use core::ptr;
use crate::io::outb;

pub const VGA_ADDR: *mut u8 = 0xB8000 as *mut u8;
pub const WIDTH: usize = 80;
pub const HEIGHT: usize = 25;

pub const COLOR_DEFAULT: u8 = 0x07; // Light gray on black
pub const COLOR_GREEN: u8 = 0x0A;   // Bright green on black
pub const COLOR_CYAN: u8 = 0x0B;    // Bright cyan on black
pub const COLOR_RED: u8 = 0x0C;     // Bright red on black
pub const COLOR_YELLOW: u8 = 0x0E;  // Yellow on black
pub const COLOR_WHITE: u8 = 0x0F;   // White on black
pub const COLOR_DIM: u8 = 0x08;     // Dark gray on black

static mut ROW: usize = 0;
static mut COL: usize = 0;
static mut ATTR: u8 = COLOR_DEFAULT;

// Optional output capture hook for shell redirection (`>` and `>>`)
static mut CAP_PTR: *mut u8 = core::ptr::null_mut();
static mut CAP_LEN: usize = 0;
static mut CAP_MAX: usize = 0;

pub fn begin_capture(buf: *mut u8, max_len: usize) {
    unsafe {
        CAP_PTR = buf;
        CAP_LEN = 0;
        CAP_MAX = max_len;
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

pub fn set_color(color: u8) {
    unsafe {
        ATTR = color;
    }
}

pub fn color() -> u8 {
    unsafe { ATTR }
}

fn update_cursor() {
    unsafe {
        let pos: u16 = (ROW * WIDTH + COL) as u16;
        outb(0x3D4, 0x0F);
        outb(0x3D5, (pos & 0xFF) as u8);
        outb(0x3D4, 0x0E);
        outb(0x3D5, ((pos >> 8) & 0xFF) as u8);
    }
}

pub fn clear() {
    unsafe {
        let attr = ATTR;
        for i in 0..(WIDTH * HEIGHT) {
            ptr::write_volatile(VGA_ADDR.add(i * 2), b' ');
            ptr::write_volatile(VGA_ADDR.add(i * 2 + 1), attr);
        }
        ROW = 0;
        COL = 0;
        update_cursor();
    }
}

pub fn hide_cursor() {
    unsafe {
        outb(0x3D4, 0x0A);
        outb(0x3D5, 0x20);
    }
}

pub fn show_cursor() {
    unsafe {
        outb(0x3D4, 0x0A);
        outb(0x3D5, 0x0D);
        outb(0x3D4, 0x0B);
        outb(0x3D5, 0x0E);
        update_cursor();
    }
}

pub fn put_at(col: usize, row: usize, ch: u8, attr: u8) {
    if col >= WIDTH || row >= HEIGHT {
        return;
    }
    unsafe {
        let idx = (row * WIDTH + col) * 2;
        ptr::write_volatile(VGA_ADDR.add(idx), ch);
        ptr::write_volatile(VGA_ADDR.add(idx + 1), attr);
    }
}

pub fn write_at(col: usize, row: usize, s: &str, attr: u8) {
    let mut c = col;
    for &b in s.as_bytes() {
        if c >= WIDTH {
            break;
        }
        put_at(c, row, b, attr);
        c += 1;
    }
}

pub fn write_usize_at(col: usize, row: usize, mut n: usize, attr: u8) {
    let mut buf = [0u8; 10];
    if n == 0 {
        put_at(col, row, b'0', attr);
        return;
    }
    let mut i = 0;
    while n > 0 {
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        i += 1;
    }
    let mut c = col;
    while i > 0 {
        i -= 1;
        put_at(c, row, buf[i], attr);
        c += 1;
    }
}

fn scroll_up() {
    unsafe {
        let row_bytes = WIDTH * 2;
        for r in 1..HEIGHT {
            let src = VGA_ADDR.add(r * row_bytes);
            let dst = VGA_ADDR.add((r - 1) * row_bytes);
            for i in 0..row_bytes {
                let v = ptr::read_volatile(src.add(i));
                ptr::write_volatile(dst.add(i), v);
            }
        }
        let last = VGA_ADDR.add((HEIGHT - 1) * row_bytes);
        let attr = ATTR;
        for c in 0..WIDTH {
            ptr::write_volatile(last.add(c * 2), b' ');
            ptr::write_volatile(last.add(c * 2 + 1), attr);
        }
        ROW = HEIGHT - 1;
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
        match b {
            b'\n' => {
                COL = 0;
                ROW += 1;
                if ROW >= HEIGHT {
                    scroll_up();
                }
            }
            b'\r' => {
                COL = 0;
            }
            0x08 => {
                backspace();
            }
            b'\t' => {
                let spaces = 4 - (COL % 4);
                for _ in 0..spaces {
                    put_byte(b' ');
                }
                return;
            }
            ch => {
                let ch = if (0x20..=0x7E).contains(&ch) { ch } else { b'?' };
                let idx = (ROW * WIDTH + COL) * 2;
                ptr::write_volatile(VGA_ADDR.add(idx), ch);
                ptr::write_volatile(VGA_ADDR.add(idx + 1), ATTR);
                COL += 1;
                if COL >= WIDTH {
                    COL = 0;
                    ROW += 1;
                    if ROW >= HEIGHT {
                        scroll_up();
                    }
                }
            }
        }
        update_cursor();
    }
}

pub fn backspace() {
    unsafe {
        if COL > 0 {
            COL -= 1;
        } else if ROW > 0 {
            ROW -= 1;
            COL = WIDTH - 1;
        } else {
            return;
        }
        let idx = (ROW * WIDTH + COL) * 2;
        ptr::write_volatile(VGA_ADDR.add(idx), b' ');
        ptr::write_volatile(VGA_ADDR.add(idx + 1), ATTR);
        update_cursor();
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

pub fn print_color(s: &str, c: u8) {
    let old = color();
    set_color(c);
    print(s);
    set_color(old);
}

pub fn println_color(s: &str, c: u8) {
    print_color(s, c);
    put_byte(b'\n');
}

pub fn print_usize(mut n: usize) {
    let mut buf = [0u8; 10];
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

pub fn print_hex16(val: usize) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    print("0x");
    for shift in (0..4).rev() {
        let nibble = (val >> (shift * 4)) & 0xF;
        put_byte(HEX[nibble]);
    }
}

/// Render the Blix OS logo: blue square with white geometric `b` icon + `Blix` (blue) + `OS` (gray).
/// Uses pure CP437 block characters (0xDB full, 0xDF top half, 0xDC bottom half) on VGA 80x25.
pub fn print_logo() {
    let saved = color();
    // 10x5 badge rows: spaces = blue bg (0x1F), '#' = white block (0xDB on 0x1F)
    const ICON: [&[u8]; 5] = [
        b"  #   ### ",
        b"  #  #   #",
        b"  # # #  #",
        b"  ##  ### ",
        b"  ######  ",
    ];
    const WORD_BLIX: [&str; 5] = [
        "  ____  _ _       ",
        " | __ )| (_)_  __ ",
        " |  _ \\| | \\ \\/ / ",
        " | |_) | | |>  <  ",
        " |____/|_|_/_/\\_\\ ",
    ];
    const WORD_OS: [&str; 5] = [
        "  ___  ____ ",
        " / _ \\/ ___|",
        "| | | \\___ \\",
        "| |_| |___) |",
        " \\___/|____/  v0.1",
    ];

    put_byte(b'\n');
    for row in 0..5 {
        set_color(COLOR_DEFAULT);
        print("  ");
        // Blue square icon with white glyph
        set_color(0x1F);
        for &ch in ICON[row] {
            if ch == b'#' {
                // Direct CP437 full block 0xDB so it isn't replaced by '?'
                unsafe {
                    if !CAP_PTR.is_null() {
                        if CAP_LEN < CAP_MAX {
                            *CAP_PTR.add(CAP_LEN) = b'#';
                            CAP_LEN += 1;
                        }
                    } else {
                        let idx = (ROW * WIDTH + COL) * 2;
                        ptr::write_volatile(VGA_ADDR.add(idx), 0xDB);
                        ptr::write_volatile(VGA_ADDR.add(idx + 1), 0x1F);
                        COL += 1;
                        if COL >= WIDTH {
                            COL = 0;
                            ROW += 1;
                            if ROW >= HEIGHT {
                                scroll_up();
                            }
                        }
                    }
                }
            } else {
                put_byte(b' ');
            }
        }
        set_color(COLOR_DEFAULT);
        print("  ");
        print_color(WORD_BLIX[row], 0x09); // Bright blue "Blix"
        print_color(WORD_OS[row], COLOR_DEFAULT); // Gray "OS"
        put_byte(b'\n');
    }
    set_color(saved);
}
