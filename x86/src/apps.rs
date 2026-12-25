//! Built-in zero-allocation text apps for Blix OS.

use crate::io::{beep, cpuid_vendor, read_rtc, sleep_ms, speaker_off, speaker_on, uptime_ms};
use crate::keyboard::{poll_key, read_key, KeyEvent};
use crate::ramfs::{self, MAX_DATA};
use crate::vga;

// ---------------------------------------------------------------------------
// 1. Mini-Nano Text Editor (`edit <plik>`) with vertical scroll & theme restore
// ---------------------------------------------------------------------------
pub fn edit(name: &[u8]) {
    if name.is_empty() || name.len() > ramfs::MAX_NAME {
        vga::println_color("uzycie: edit <plik>", vga::COLOR_YELLOW);
        return;
    }

    let saved_attr = vga::color();
    let mut buf = [0u8; MAX_DATA];
    let mut len = ramfs::read_into(name, &mut buf).unwrap_or(0);

    let mut status_msg = "Ctrl+S=Zapisz  Ctrl+Q/ESC=Wyjdz";
    let mut status_col = vga::COLOR_CYAN;
    const VIEW_TOP: usize = 2;
    const VIEW_ROWS: usize = vga::HEIGHT - 4; // rows 2..22 (21 lines)

    loop {
        vga::set_color(vga::COLOR_DEFAULT);
        vga::clear();

        // Compute cursor logical (row, col) first so we can scroll properly
        let mut cur_r = 0usize;
        let mut cur_c = 0usize;
        for &b in &buf[..len] {
            if b == b'\n' {
                cur_r += 1;
                cur_c = 0;
            } else {
                cur_c += 1;
                if cur_c >= vga::WIDTH {
                    cur_c = 0;
                    cur_r += 1;
                }
            }
        }
        let scroll_r = if cur_r >= VIEW_ROWS { cur_r - VIEW_ROWS + 1 } else { 0 };

        // Top bar (row 0)
        for c in 0..vga::WIDTH {
            vga::put_at(c, 0, b' ', 0x1F);
        }
        vga::write_at(1, 0, "BLIX EDIT: ", 0x1F);
        let mut col = 12;
        for &b in name {
            vga::put_at(col, 0, b, 0x1E);
            col += 1;
        }
        vga::write_at(58, 0, "Rozmiar: ", 0x1F);
        vga::write_usize_at(67, 0, len, 0x1E);
        vga::write_at(71, 0, "/512 B", 0x1F);

        // Render buffer slice visible between scroll_r..scroll_r + VIEW_ROWS
        let mut r = 0usize;
        let mut c = 0usize;
        for &b in &buf[..len] {
            if b == b'\n' {
                r += 1;
                c = 0;
            } else {
                if r >= scroll_r && r < scroll_r + VIEW_ROWS {
                    vga::put_at(c, VIEW_TOP + (r - scroll_r), b, vga::COLOR_WHITE);
                }
                c += 1;
                if c >= vga::WIDTH {
                    c = 0;
                    r += 1;
                }
            }
        }
        if cur_r >= scroll_r && cur_r < scroll_r + VIEW_ROWS {
            vga::put_at(cur_c, VIEW_TOP + (cur_r - scroll_r), b'_', vga::COLOR_GREEN);
        }

        // Bottom status bar (row 24)
        for x in 0..vga::WIDTH {
            vga::put_at(x, vga::HEIGHT - 1, b' ', 0x1F);
        }
        vga::write_at(1, vga::HEIGHT - 1, status_msg, status_col | 0x10);

        match read_key() {
            KeyEvent::Char(ch) => {
                if len < MAX_DATA {
                    buf[len] = ch;
                    len += 1;
                    status_msg = "Zmodyfikowano  |  Ctrl+S=Zapisz  Ctrl+Q/ESC=Wyjdz";
                    status_col = vga::COLOR_YELLOW;
                } else {
                    status_msg = "Limit 512 B osiagniety!";
                    status_col = vga::COLOR_RED;
                }
            }
            KeyEvent::Tab => {
                for _ in 0..2 {
                    if len < MAX_DATA {
                        buf[len] = b' ';
                        len += 1;
                    }
                }
                status_msg = "Zmodyfikowano  |  Ctrl+S=Zapisz  Ctrl+Q/ESC=Wyjdz";
                status_col = vga::COLOR_YELLOW;
            }
            KeyEvent::Enter => {
                if len < MAX_DATA {
                    buf[len] = b'\n';
                    len += 1;
                    status_msg = "Zmodyfikowano  |  Ctrl+S=Zapisz  Ctrl+Q/ESC=Wyjdz";
                    status_col = vga::COLOR_YELLOW;
                }
            }
            KeyEvent::Backspace => {
                if len > 0 {
                    len -= 1;
                    status_msg = "Zmodyfikowano  |  Ctrl+S=Zapisz  Ctrl+Q/ESC=Wyjdz";
                    status_col = vga::COLOR_YELLOW;
                }
            }
            KeyEvent::CtrlS => match ramfs::write_file(name, &buf[..len]) {
                Ok(()) => {
                    status_msg = "Zapisano do BlixFS! (wpisz 'save' aby zapisac na dysk)";
                    status_col = vga::COLOR_GREEN;
                }
                Err(_) => {
                    status_msg = "Blad zapisu (ramfs pelny?)";
                    status_col = vga::COLOR_RED;
                }
            },
            KeyEvent::CtrlQ | KeyEvent::Escape => break,
            _ => {}
        }
    }

    vga::set_color(saved_attr);
    vga::clear();
}

// ---------------------------------------------------------------------------
// 2. Integer Expression Calculator (`calc <wyrazenie>`) with overflow checks
// ---------------------------------------------------------------------------
struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.i < self.s.len() && (self.s[self.i] == b' ' || self.s[self.i] == b'\t') {
            self.i += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.s.get(self.i).copied()
    }

    fn parse_num(&mut self) -> Result<i32, &'static str> {
        self.skip_ws();
        let neg = if self.peek() == Some(b'-') {
            self.i += 1;
            true
        } else if self.peek() == Some(b'+') {
            self.i += 1;
            false
        } else {
            false
        };
        self.skip_ws();
        if self.peek() == Some(b'(') {
            self.i += 1;
            let v = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return Err("brak nawiasu ')'");
            }
            self.i += 1;
            return if neg {
                v.checked_neg().ok_or("przepelnienie")
            } else {
                Ok(v)
            };
        }
        let start = self.i;
        let mut val: u32 = 0;
        while self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
            let d = (self.s[self.i] - b'0') as u32;
            val = val
                .checked_mul(10)
                .and_then(|v| v.checked_add(d))
                .ok_or("liczba za duza")?;
            self.i += 1;
        }
        if self.i == start {
            return Err("oczekiwano liczby");
        }
        if neg {
            if val == (i32::MAX as u32) + 1 {
                Ok(i32::MIN)
            } else if val <= i32::MAX as u32 {
                Ok(-(val as i32))
            } else {
                Err("liczba za duza")
            }
        } else if val <= i32::MAX as u32 {
            Ok(val as i32)
        } else {
            Err("liczba za duza")
        }
    }

    fn parse_term(&mut self) -> Result<i32, &'static str> {
        let mut acc = self.parse_num()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.i += 1;
                    acc = acc.checked_mul(self.parse_num()?).ok_or("przepelnienie")?;
                }
                Some(b'/') => {
                    self.i += 1;
                    let d = self.parse_num()?;
                    if d == 0 {
                        return Err("dzielenie przez zero");
                    }
                    acc = acc.checked_div(d).ok_or("przepelnienie")?;
                }
                Some(b'%') => {
                    self.i += 1;
                    let d = self.parse_num()?;
                    if d == 0 {
                        return Err("modulo przez zero");
                    }
                    acc = acc.checked_rem(d).ok_or("przepelnienie")?;
                }
                _ => break,
            }
        }
        Ok(acc)
    }

    fn parse_expr(&mut self) -> Result<i32, &'static str> {
        let mut acc = self.parse_term()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.i += 1;
                    acc = acc.checked_add(self.parse_term()?).ok_or("przepelnienie")?;
                }
                Some(b'-') => {
                    self.i += 1;
                    acc = acc.checked_sub(self.parse_term()?).ok_or("przepelnienie")?;
                }
                _ => break,
            }
        }
        Ok(acc)
    }
}

fn print_i32(v: i32) {
    if v < 0 {
        vga::put_byte(b'-');
        vga::print_usize(v.unsigned_abs() as usize);
    } else {
        vga::print_usize(v as usize);
    }
}

fn print_hex32(val: u32) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    vga::print("0x");
    let mut started = false;
    for shift in (0..8).rev() {
        let n = ((val >> (shift * 4)) & 0xF) as usize;
        if n != 0 || started || shift == 0 {
            started = true;
            vga::put_byte(HEX[n]);
        }
    }
}

fn print_bin32(val: u32) {
    vga::print("0b");
    let mut started = false;
    for shift in (0..32).rev() {
        let bit = (val >> shift) & 1;
        if bit != 0 || started || shift == 0 {
            started = true;
            vga::put_byte(if bit != 0 { b'1' } else { b'0' });
        }
    }
}

pub fn calc(expr: &[u8]) {
    if expr.is_empty() {
        vga::println_color("uzycie: calc <wyrazenie>  np. calc (12+8)*3", vga::COLOR_YELLOW);
        return;
    }
    let mut p = Parser { s: expr, i: 0 };
    match p.parse_expr() {
        Ok(res) => {
            p.skip_ws();
            if p.i != p.s.len() {
                vga::println_color("blad: nieoczekiwany znak w wyrazeniu", vga::COLOR_RED);
                return;
            }
            vga::print_color("= ", vga::COLOR_GREEN);
            print_i32(res);
            vga::print_color("  (", vga::COLOR_DIM);
            print_hex32(res as u32);
            vga::println_color(")", vga::COLOR_DIM);
        }
        Err(msg) => {
            vga::print_color("blad: ", vga::COLOR_RED);
            vga::println_color(msg, vga::COLOR_RED);
        }
    }
}

/// Number base converter (`base <42|0x2A|0b101010>`).
pub fn base_convert(s: &[u8]) {
    if s.is_empty() {
        vga::println_color("uzycie: base <42|0x2A|0b1010>", vga::COLOR_YELLOW);
        return;
    }
    let val: Option<u32> = if s.len() > 2 && s[0] == b'0' && (s[1] == b'x' || s[1] == b'X') {
        let mut v = 0u32;
        let mut ok = true;
        for &b in &s[2..] {
            let d = match b {
                b'0'..=b'9' => (b - b'0') as u32,
                b'a'..=b'f' => (b - b'a' + 10) as u32,
                b'A'..=b'F' => (b - b'A' + 10) as u32,
                _ => { ok = false; break; }
            };
            match v.checked_mul(16).and_then(|x| x.checked_add(d)) {
                Some(n) => v = n,
                None => { ok = false; break; }
            }
        }
        if ok { Some(v) } else { None }
    } else if s.len() > 2 && s[0] == b'0' && (s[1] == b'b' || s[1] == b'B') {
        let mut v = 0u32;
        let mut ok = true;
        for &b in &s[2..] {
            if b != b'0' && b != b'1' { ok = false; break; }
            match v.checked_mul(2).and_then(|x| x.checked_add((b - b'0') as u32)) {
                Some(n) => v = n,
                None => { ok = false; break; }
            }
        }
        if ok { Some(v) } else { None }
    } else {
        let mut v = 0u32;
        let mut ok = true;
        for &b in s {
            if !b.is_ascii_digit() { ok = false; break; }
            match v.checked_mul(10).and_then(|x| x.checked_add((b - b'0') as u32)) {
                Some(n) => v = n,
                None => { ok = false; break; }
            }
        }
        if ok { Some(v) } else { None }
    };

    let Some(v) = val else {
        vga::println_color("blad: niepoprawna liczba", vga::COLOR_RED);
        return;
    };
    vga::print("DEC: ");
    vga::print_usize(v as usize);
    vga::print("   HEX: ");
    print_hex32(v);
    vga::print("   BIN: ");
    print_bin32(v);
    vga::put_byte(b'\n');
}

// ---------------------------------------------------------------------------
// 3. Hardware RTC Clock (`time`, `date`, `clock`) & Countdown `timer`
// ---------------------------------------------------------------------------
fn write_2d_at(col: usize, row: usize, val: u8, attr: u8) {
    vga::put_at(col, row, b'0' + (val / 10), attr);
    vga::put_at(col + 1, row, b'0' + (val % 10), attr);
}

fn print_2d(val: u8) {
    vga::put_byte(b'0' + (val / 10));
    vga::put_byte(b'0' + (val % 10));
}

pub fn print_time() {
    let t = read_rtc();
    print_2d(t.hour);
    vga::put_byte(b':');
    print_2d(t.min);
    vga::put_byte(b':');
    print_2d(t.sec);
    vga::print("  ");
    vga::print_usize(t.year as usize);
    vga::put_byte(b'-');
    print_2d(t.month);
    vga::put_byte(b'-');
    print_2d(t.day);
    vga::println(" (RTC UTC)");
}

pub fn clock() {
    let saved_attr = vga::color();
    vga::hide_cursor();
    vga::set_color(vga::COLOR_DEFAULT);
    vga::clear();
    vga::write_at(24, 6, "BLIX OS  -  ZEGAR SPRZETOWY RTC", vga::COLOR_CYAN);
    vga::write_at(26, 17, "Nacisnij Q lub ESC aby wyjsc", vga::COLOR_DIM);

    loop {
        let t = read_rtc();
        write_2d_at(36, 10, t.hour, vga::COLOR_GREEN);
        vga::put_at(38, 10, b':', vga::COLOR_WHITE);
        write_2d_at(39, 10, t.min, vga::COLOR_GREEN);
        vga::put_at(41, 10, b':', vga::COLOR_WHITE);
        write_2d_at(42, 10, t.sec, vga::COLOR_YELLOW);

        vga::write_usize_at(35, 12, t.year as usize, vga::COLOR_WHITE);
        vga::put_at(39, 12, b'-', vga::COLOR_DIM);
        write_2d_at(40, 12, t.month, vga::COLOR_WHITE);
        vga::put_at(42, 12, b'-', vga::COLOR_DIM);
        write_2d_at(43, 12, t.day, vga::COLOR_WHITE);

        for _ in 0..10 {
            if let Some(ev) = poll_key() {
                if matches!(ev, KeyEvent::Escape | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q')) {
                    vga::set_color(saved_attr);
                    vga::clear();
                    vga::show_cursor();
                    return;
                }
            }
            sleep_ms(20);
        }
    }
}

pub fn timer(secs: u32) {
    if secs == 0 || secs > 3600 {
        vga::println_color("uzycie: timer <1..3600>", vga::COLOR_YELLOW);
        return;
    }
    vga::println_color("Odliczanie... (Q/ESC/Ctrl+C anuluje)", vga::COLOR_CYAN);
    for left in (1..=secs).rev() {
        vga::print("\rPozostalo: ");
        vga::print_usize(left as usize);
        vga::print(" s   ");
        let t0 = uptime_ms();
        while uptime_ms().wrapping_sub(t0) < 1000 {
            if let Some(ev) = poll_key() {
                if matches!(ev, KeyEvent::Escape | KeyEvent::CtrlC | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q')) {
                    vga::println("\nAnulowano.");
                    return;
                }
            }
        }
    }
    vga::println_color("\rCZAS MINAL!         ", vga::COLOR_GREEN);
    for _ in 0..3 {
        beep(880, 120);
        sleep_ms(80);
    }
}

// ---------------------------------------------------------------------------
// 4. Interactive PC-Speaker Mini Piano (`piano`)
// ---------------------------------------------------------------------------
pub fn piano() {
    let saved_attr = vga::color();
    vga::hide_cursor();
    vga::set_color(vga::COLOR_DEFAULT);
    vga::clear();
    vga::write_at(20, 4, "BLIX PIANO (PC Speaker - PIT Ch.2)", vga::COLOR_CYAN);
    vga::write_at(14, 7, "Czarne:   [W]=C#  [E]=D#       [T]=F#  [Y]=G#  [U]=A#", vga::COLOR_YELLOW);
    vga::write_at(14, 9, "Biale : [A]=C [S]=D [D]=E [F]=F [G]=G [H]=A [J]=B [K]=C5", vga::COLOR_WHITE);
    vga::write_at(25, 16, "Nacisnij Q lub ESC aby wyjsc", vga::COLOR_DIM);

    loop {
        match read_key() {
            KeyEvent::Escape | KeyEvent::CtrlC | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => {
                speaker_off();
                break;
            }
            KeyEvent::Char(ch) => {
                let (freq, label) = match ch.to_ascii_lowercase() {
                    b'a' => (262, "C4  (262 Hz)"),
                    b'w' => (277, "C#4 (277 Hz)"),
                    b's' => (294, "D4  (294 Hz)"),
                    b'e' => (311, "D#4 (311 Hz)"),
                    b'd' => (330, "E4  (330 Hz)"),
                    b'f' => (349, "F4  (349 Hz)"),
                    b't' => (370, "F#4 (370 Hz)"),
                    b'g' => (392, "G4  (392 Hz)"),
                    b'y' => (415, "G#4 (415 Hz)"),
                    b'h' => (440, "A4  (440 Hz)"),
                    b'u' => (466, "A#4 (466 Hz)"),
                    b'j' => (494, "B4  (494 Hz)"),
                    b'k' => (523, "C5  (523 Hz)"),
                    _ => (0, ""),
                };
                if freq > 0 {
                    vga::write_at(28, 12, "Nuta: ", vga::COLOR_GREEN);
                    vga::write_at(34, 12, label, vga::COLOR_YELLOW);
                    speaker_on(freq);
                    sleep_ms(160);
                    speaker_off();
                }
            }
            _ => {}
        }
    }

    vga::set_color(saved_attr);
    vga::clear();
    vga::show_cursor();
}

// ---------------------------------------------------------------------------
// 5. Hardware Info (`sysinfo`) & Banner (`banner <txt>`)
// ---------------------------------------------------------------------------
pub fn print_sysinfo() {
    let vendor = cpuid_vendor();
    let st = ramfs::stats();
    vga::println_color("=== BLIX OS 0.1 - INFORMACJE O SYSTEMIE ===", vga::COLOR_CYAN);
    vga::print("  CPU Vendor : ");
    vga::write_bytes(&vendor);
    vga::put_byte(b'\n');
    vga::println("  Tryb CPU   : x86 32-bit flat PM (MBR 16-bit Real Mode)");
    vga::print("  RAM (BIOS) : ");
    vga::print_usize(crate::io::detected_ram_kb() as usize);
    vga::println(" KB wykryto (INT 15h)");
    vga::print("  Czas RTC   : ");
    print_time();
    vga::print("  Uptime     : ");
    vga::print_usize((uptime_ms() / 1000) as usize);
    vga::print(" s  (IRQ0: ");
    vga::print_usize(crate::idt::irq0_ticks() as usize);
    vga::println(")");
    vga::print("  BlixFS     : ");
    vga::print_usize(st.files_used);
    vga::print("/");
    vga::print_usize(ramfs::MAX_FILES);
    vga::print(" plikow, ");
    vga::print_usize(st.bytes_used);
    vga::print("/");
    vga::print_usize(st.bytes_capacity);
    vga::println(" B (dysk LBA 160)");
    vga::println("  Ekran/Audio: VGA 80x25 + PC Speaker (PIT Ch.2)");
}

pub fn banner(text: &[u8]) {
    if text.is_empty() {
        return;
    }
    let inner = text.len().min(70);
    vga::set_color(vga::COLOR_CYAN);
    vga::put_byte(b'+');
    for _ in 0..(inner + 2) {
        vga::put_byte(b'-');
    }
    vga::put_byte(b'+');
    vga::put_byte(b'\n');
    vga::print("| ");
    vga::set_color(vga::COLOR_YELLOW);
    vga::write_bytes(&text[..inner]);
    vga::set_color(vga::COLOR_CYAN);
    vga::println(" |");
    vga::put_byte(b'+');
    for _ in 0..(inner + 2) {
        vga::put_byte(b'-');
    }
    vga::put_byte(b'+');
    vga::put_byte(b'\n');
    vga::set_color(vga::COLOR_DEFAULT);
}

// ---------------------------------------------------------------------------
// 6. File utilities: wc, head, grep, hexdump
// ---------------------------------------------------------------------------
pub fn wc(name: &[u8]) {
    if name.is_empty() {
        vga::println_color("uzycie: wc <plik>", vga::COLOR_YELLOW);
        return;
    }
    let Some(data) = ramfs::read_file(name) else {
        vga::println_color("blad: nie znaleziono pliku", vga::COLOR_RED);
        return;
    };
    let mut lines = 0usize;
    let mut words = 0usize;
    let mut in_word = false;
    for &b in data {
        if b == b'\n' {
            lines += 1;
        }
        let ws = b == b' ' || b == b'\t' || b == b'\n' || b == b'\r';
        if !ws && !in_word {
            words += 1;
        }
        in_word = !ws;
    }
    if !data.is_empty() && data[data.len() - 1] != b'\n' {
        lines += 1;
    }
    vga::print("linie: ");
    vga::print_usize(lines);
    vga::print("  slowa: ");
    vga::print_usize(words);
    vga::print("  bajty: ");
    vga::print_usize(data.len());
    vga::put_byte(b'\n');
}

pub fn head(name: &[u8]) {
    if name.is_empty() {
        vga::println_color("uzycie: head <plik>", vga::COLOR_YELLOW);
        return;
    }
    let Some(data) = ramfs::read_file(name) else {
        vga::println_color("blad: nie znaleziono pliku", vga::COLOR_RED);
        return;
    };
    let mut lines = 0usize;
    for &b in data {
        vga::put_byte(b);
        if b == b'\n' {
            lines += 1;
            if lines >= 10 {
                break;
            }
        }
    }
    if !data.is_empty() && data[data.len() - 1] != b'\n' && lines < 10 {
        vga::put_byte(b'\n');
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > hay.len() {
        return false;
    }
    for i in 0..=(hay.len() - needle.len()) {
        let mut ok = true;
        for j in 0..needle.len() {
            if hay[i + j] != needle[j] {
                ok = false;
                break;
            }
        }
        if ok {
            return true;
        }
    }
    false
}

pub fn grep(pattern: &[u8], name: &[u8]) {
    if pattern.is_empty() || name.is_empty() {
        vga::println_color("uzycie: grep <tekst> <plik>", vga::COLOR_YELLOW);
        return;
    }
    let Some(data) = ramfs::read_file(name) else {
        vga::println_color("blad: nie znaleziono pliku", vga::COLOR_RED);
        return;
    };
    let mut start = 0usize;
    let mut found = 0usize;
    for i in 0..=data.len() {
        if i == data.len() || data[i] == b'\n' {
            let line = &data[start..i];
            if contains(line, pattern) {
                vga::write_bytes(line);
                vga::put_byte(b'\n');
                found += 1;
            }
            start = i + 1;
        }
    }
    if found == 0 {
        vga::println_color("(brak dopasowan)", vga::COLOR_DIM);
    }
}

pub fn hexdump(name: &[u8]) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    if name.is_empty() {
        vga::println_color("uzycie: hexdump <plik>", vga::COLOR_YELLOW);
        return;
    }
    let Some(data) = ramfs::read_file(name) else {
        vga::println_color("blad: nie znaleziono pliku", vga::COLOR_RED);
        return;
    };
    if data.is_empty() {
        vga::println("(pusty plik)");
        return;
    }
    let mut off = 0usize;
    let mut rows = 0usize;
    while off < data.len() {
        vga::print_hex16(off);
        vga::print(": ");
        let end = (off + 8).min(data.len());
        for i in off..end {
            let b = data[i];
            vga::put_byte(HEX[(b >> 4) as usize]);
            vga::put_byte(HEX[(b & 0xF) as usize]);
            vga::put_byte(b' ');
        }
        for _ in end..(off + 8) {
            vga::print("   ");
        }
        vga::print(" |");
        for i in off..end {
            let b = data[i];
            vga::put_byte(if (0x20..=0x7E).contains(&b) { b } else { b'.' });
        }
        vga::println("|");
        off += 8;
        rows += 1;
        if rows >= 16 && off < data.len() {
            vga::print_color("[Q=przerwij, inny=dalej]", vga::COLOR_DIM);
            let k = read_key();
            vga::put_byte(b'\n');
            if matches!(k, KeyEvent::Escape | KeyEvent::CtrlC | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q')) {
                break;
            }
            rows = 0;
        }
    }
}

/// Raw 512-byte disk sector hex/ASCII viewer (`diskread <lba>`).
pub fn diskread(lba: u16) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    const BOUNCE: *const u8 = 0x0580 as *const u8;
    let rc = crate::boot::disk_io(0x02, lba, 1, BOUNCE as u16);
    if rc != 0 {
        vga::print_color("Blad odczytu sektora (AH=", vga::COLOR_RED);
        vga::print_usize(rc as usize);
        vga::println_color(")", vga::COLOR_RED);
        return;
    }
    let mut off = 0usize;
    let mut rows = 0usize;
    while off < 512 {
        vga::print_hex16(off);
        vga::print(": ");
        for i in 0..8 {
            let b = unsafe { *BOUNCE.add(off + i) };
            vga::put_byte(HEX[(b >> 4) as usize]);
            vga::put_byte(HEX[(b & 0xF) as usize]);
            vga::put_byte(b' ');
        }
        vga::print(" |");
        for i in 0..8 {
            let b = unsafe { *BOUNCE.add(off + i) };
            vga::put_byte(if (0x20..=0x7E).contains(&b) { b } else { b'.' });
        }
        vga::println("|");
        off += 8;
        rows += 1;
        if rows >= 16 && off < 512 {
            vga::print_color("[Q=przerwij, inny=dalej]", vga::COLOR_DIM);
            let k = read_key();
            vga::put_byte(b'\n');
            if matches!(k, KeyEvent::Escape | KeyEvent::CtrlC | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q')) {
                break;
            }
            rows = 0;
        }
    }
}

/// Built-in concise manual page (`man <komenda>`).
pub fn man(cmd: &[u8]) {
    let text = match cmd {
        b"ls" => "ls - wypisuje liste plikow w BlixFS i zajetosc pamieci.",
        b"cat" => "cat <plik> - wyswietla cala zawartosc pliku.",
        b"more" => "more <plik> - stronicowany podglad pliku (22 linie/strone).",
        b"edit" => "edit <plik> - pelnoekranowy edytor (Ctrl+S zapis, Ctrl+Q/ESC wyjdz).",
        b"save" => "save - zapisuje BlixFS i blix.cfg trwale na dysk (LBA 160).",
        b"load" => "load - wczytuje zapisany BlixFS z dysku.",
        b"run" => "run <plik.blx> - uruchamia skrypt (lub wpisz nazwe pliku). Wspiera # i repeat.",
        b"repeat" => "repeat <n> <komenda> - powtarza komende n razy (max 20).",
        b"calc" => "calc <wyr> - kalkulator (+ - * / %, nawiasy, sprawdza przepelnienie).",
        b"base" => "base <42|0x2A|0b1010> - konwertuje DEC / HEX / BIN.",
        b"find" => "find <tekst> - szuka tekstu we wszystkich plikach BlixFS.",
        b"diff" => "diff <a.txt> <b.txt> - porownuje dwa pliki linia po linii.",
        b"hexdump" => "hexdump <plik> - podglad bajtow pliku w hex i ASCII.",
        b"diskread" => "diskread <lba> - surowy podglad 512 B sektora dysku (INT 13h).",
        b"serial" => "serial send <txt> | serial recv - port szeregowy COM1 (115200 8N1).",
        b"peek" => "peek <hex_adres> - odczytuje bajt z pamieci RAM.",
        b"poke" => "poke <hex_adres> <hex_bajt> - zapisuje bajt do pamieci RAM.",
        b"inb" => "inb <hex_port> - odczytuje bajt z portu I/O.",
        b"outb" => "outb <hex_port> <hex_bajt> - zapisuje bajt do portu I/O.",
        b"svwiew" | b"settings" => "svwiew / settings - pulpit graficzny i ustawienia (zapis w blix.cfg).",
        b"poweroff" => "poweroff - bezpieczne wylaczenie zasilania (QEMU/Bochs/VirtualBox ACPI).",
        _ => {
            vga::println_color("uzycie: man <ls|cat|edit|save|run|repeat|calc|base|find|diff|diskread|serial|peek|inb|svwiew|poweroff>", vga::COLOR_YELLOW);
            return;
        }
    };
    vga::println_color(text, vga::COLOR_CYAN);
}

/// Paginated file viewer (`more <plik>`): 22 lines per page.
pub fn more(name: &[u8]) {
    if name.is_empty() {
        vga::println_color("uzycie: more <plik>", vga::COLOR_YELLOW);
        return;
    }
    let Some(data) = ramfs::read_file(name) else {
        vga::println_color("blad: nie znaleziono pliku", vga::COLOR_RED);
        return;
    };
    let mut lines = 0usize;
    for &b in data {
        vga::put_byte(b);
        if b == b'\n' {
            lines += 1;
            if lines >= 22 {
                vga::print_color("-- Dalej: Spacja/Enter, Q=wyjdz --", vga::COLOR_DIM);
                let k = read_key();
                vga::put_byte(b'\n');
                if matches!(k, KeyEvent::Escape | KeyEvent::CtrlC | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q')) {
                    return;
                }
                lines = 0;
            }
        }
    }
    if !data.is_empty() && data[data.len() - 1] != b'\n' {
        vga::put_byte(b'\n');
    }
}

/// Search substring across ALL files in BlixFS (`find <tekst>`).
pub fn find_all(pattern: &[u8]) {
    if pattern.is_empty() {
        vga::println_color("uzycie: find <tekst>", vga::COLOR_YELLOW);
        return;
    }
    let mut hits = 0usize;
    ramfs::for_each_file(|name, _| {
        if let Some(data) = ramfs::read_file(name) {
            let mut start = 0usize;
            for i in 0..=data.len() {
                if i == data.len() || data[i] == b'\n' {
                    let line = &data[start..i];
                    if contains(line, pattern) {
                        vga::set_color(vga::COLOR_CYAN);
                        vga::write_bytes(name);
                        vga::set_color(vga::COLOR_DEFAULT);
                        vga::print(": ");
                        vga::write_bytes(line);
                        vga::put_byte(b'\n');
                        hits += 1;
                    }
                    start = i + 1;
                }
            }
        }
    });
    if hits == 0 {
        vga::println_color("(brak dopasowan)", vga::COLOR_DIM);
    }
}

/// Compare two BlixFS files (`diff <plik1> <plik2>`).
pub fn diff(a_name: &[u8], b_name: &[u8]) {
    if a_name.is_empty() || b_name.is_empty() {
        vga::println_color("uzycie: diff <plik1> <plik2>", vga::COLOR_YELLOW);
        return;
    }
    let (Some(a), Some(b)) = (ramfs::read_file(a_name), ramfs::read_file(b_name)) else {
        vga::println_color("blad: nie znaleziono pliku", vga::COLOR_RED);
        return;
    };
    if a == b {
        vga::println_color("Pliki sa identyczne.", vga::COLOR_GREEN);
        return;
    }
    let mut ai = 0usize;
    let mut bi = 0usize;
    let mut ln = 1usize;
    let mut diffs = 0usize;
    while ai < a.len() || bi < b.len() {
        let a_start = ai;
        while ai < a.len() && a[ai] != b'\n' { ai += 1; }
        let al = &a[a_start..ai];
        if ai < a.len() { ai += 1; }

        let b_start = bi;
        while bi < b.len() && b[bi] != b'\n' { bi += 1; }
        let bl = &b[b_start..bi];
        if bi < b.len() { bi += 1; }

        if al != bl {
            vga::print_color("L", vga::COLOR_YELLOW);
            vga::print_usize(ln);
            vga::println(":");
            vga::print_color("  - ", vga::COLOR_RED);
            vga::write_bytes(al);
            vga::put_byte(b'\n');
            vga::print_color("  + ", vga::COLOR_GREEN);
            vga::write_bytes(bl);
            vga::put_byte(b'\n');
            diffs += 1;
            if diffs >= 8 {
                vga::println_color("(wiecej roznic...)", vga::COLOR_DIM);
                break;
            }
        }
        ln += 1;
    }
}
