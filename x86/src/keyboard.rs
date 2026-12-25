use crate::idt;
use crate::io::inb;

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum KeyEvent {
    Char(u8),
    Enter,
    Backspace,
    Tab,
    Escape,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    ClearScreen, // Ctrl+L
    CtrlC,
    CtrlS,
    CtrlQ,
}

static mut SHIFT: bool = false;
static mut CTRL: bool = false;
static mut CAPS: bool = false;
static mut EXTENDED: bool = false;

const SCANCODE_MAP: [u8; 58] = [
    0,    27,  b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', // 0x00 - 0x09
    b'9', b'0', b'-', b'=', 0x08, b'\t',                       // 0x0A - 0x0F
    b'q', b'w', b'e', b'r', b't', b'y', b'u', b'i', b'o', b'p',// 0x10 - 0x19
    b'[', b']', b'\n', 0,                                       // 0x1A - 0x1D
    b'a', b's', b'd', b'f', b'g', b'h', b'j', b'k', b'l', b';',// 0x1E - 0x27
    b'\'', b'`', 0, b'\\',                                      // 0x28 - 0x2B
    b'z', b'x', b'c', b'v', b'b', b'n', b'm', b',', b'.', b'/',// 0x2C - 0x35
    0, b'*', 0, b' ',                                           // 0x36 - 0x39
];

const SCANCODE_SHIFT_MAP: [u8; 58] = [
    0,    27,  b'!', b'@', b'#', b'$', b'%', b'^', b'&', b'*',
    b'(', b')', b'_', b'+', 0x08, b'\t',
    b'Q', b'W', b'E', b'R', b'T', b'Y', b'U', b'I', b'O', b'P',
    b'{', b'}', b'\n', 0,
    b'A', b'S', b'D', b'F', b'G', b'H', b'J', b'K', b'L', b':',
    b'"', b'~', 0, b'|',
    b'Z', b'X', b'C', b'V', b'B', b'N', b'M', b'<', b'>', b'?',
    0, b'*', 0, b' ',
];

/// Non-blocking key read: uses IRQ1 ring buffer when IDT is active, else polls PS/2 directly.
pub fn poll_key() -> Option<KeyEvent> {
    let sc = if idt::is_enabled() {
        idt::pop_scancode()?
    } else {
        let status = unsafe { inb(0x64) };
        if (status & 0x01) == 0 {
            return None;
        }
        // Ignore mouse (AUX) bytes if present
        if (status & 0x20) != 0 {
            let _ = unsafe { inb(0x60) };
            return None;
        }
        unsafe { inb(0x60) }
    };

    if sc == 0xE0 {
        unsafe { EXTENDED = true; }
        return None;
    }

    let released = (sc & 0x80) != 0;
    let code = sc & 0x7F;

    unsafe {
        if EXTENDED {
            EXTENDED = false;
            if code == 0x1D {
                CTRL = !released;
                return None;
            }
            if released {
                return None;
            }
            return match code {
                0x48 => Some(KeyEvent::ArrowUp),
                0x50 => Some(KeyEvent::ArrowDown),
                0x4B => Some(KeyEvent::ArrowLeft),
                0x4D => Some(KeyEvent::ArrowRight),
                _ => None,
            };
        }

        match code {
            0x2A | 0x36 => {
                SHIFT = !released;
                return None;
            }
            0x1D => {
                CTRL = !released;
                return None;
            }
            0x3A => {
                if !released {
                    CAPS = !CAPS;
                }
                return None;
            }
            _ => {}
        }

        if released {
            return None;
        }

        if code == 0x01 {
            return Some(KeyEvent::Escape);
        }
        if code == 0x1C {
            return Some(KeyEvent::Enter);
        }
        if code == 0x0E {
            return Some(KeyEvent::Backspace);
        }
        if code == 0x0F {
            return Some(KeyEvent::Tab);
        }
        if CTRL && code == 0x2E {
            return Some(KeyEvent::CtrlC);
        }
        if CTRL && code == 0x26 {
            return Some(KeyEvent::ClearScreen);
        }
        if CTRL && code == 0x1F {
            return Some(KeyEvent::CtrlS);
        }
        if CTRL && code == 0x10 {
            return Some(KeyEvent::CtrlQ);
        }

        if (code as usize) < SCANCODE_MAP.len() {
            let mut ch = if SHIFT {
                SCANCODE_SHIFT_MAP[code as usize]
            } else {
                SCANCODE_MAP[code as usize]
            };

            if CAPS && ch.is_ascii_alphabetic() {
                ch = if SHIFT {
                    ch.to_ascii_lowercase()
                } else {
                    ch.to_ascii_uppercase()
                };
            }

            if (0x20..=0x7E).contains(&ch) {
                return Some(KeyEvent::Char(ch));
            }
        }
    }
    None
}

/// Blocking key read: uses CPU `hlt` while waiting when IDT/IRQ1 is enabled.
pub fn read_key() -> KeyEvent {
    loop {
        if let Some(ev) = poll_key() {
            return ev;
        }
        if idt::is_enabled() {
            idt::idle_hlt();
        }
    }
}
