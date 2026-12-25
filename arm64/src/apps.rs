//! Built-in utilities for Blix OS ARM64.

use crate::boot;
use crate::ramfs;
use crate::uart;

pub fn sysinfo() {
    let (files, bytes) = ramfs::stats();
    uart::println_color("=== BLIX OS ARM64 v0.1 - INFORMACJE ===", uart::CYAN);
    uart::println("  Architektura : AArch64 (ARMv8-A, QEMU virt)");
    uart::print("  CurrentEL    : EL");
    uart::print_usize(boot::current_el() as usize);
    uart::put_byte(b'\n');
    uart::print("  MIDR_EL1     : ");
    uart::print_hex64(boot::midr_el1());
    uart::put_byte(b'\n');
    uart::print("  Timer Freq   : ");
    uart::print_usize((boot::cntfrq_el0() / 1_000_000) as usize);
    uart::println(" MHz");
    uart::print("  Uptime       : ");
    uart::print_usize((boot::uptime_ms() / 1000) as usize);
    uart::println(" s");
    uart::print("  BlixFS       : ");
    uart::print_usize(files);
    uart::print("/");
    uart::print_usize(ramfs::MAX_FILES);
    uart::print(" plikow, ");
    uart::print_usize(bytes);
    uart::print("/");
    uart::print_usize(ramfs::MAX_FILES * ramfs::MAX_DATA);
    uart::println(" B");
    uart::println("  Konsola      : PL011 UART0 @ 0x09000000");
}

pub fn banner(text: &[u8]) {
    if text.is_empty() {
        return;
    }
    let n = text.len().min(60);
    uart::print(uart::CYAN);
    uart::put_byte(b'+');
    for _ in 0..(n + 2) { uart::put_byte(b'-'); }
    uart::put_byte(b'+');
    uart::put_byte(b'\n');
    uart::print("| ");
    uart::print(uart::YELLOW);
    uart::write_bytes(&text[..n]);
    uart::print(uart::CYAN);
    uart::println(" |");
    uart::put_byte(b'+');
    for _ in 0..(n + 2) { uart::put_byte(b'-'); }
    uart::put_byte(b'+');
    uart::print(uart::RESET);
    uart::put_byte(b'\n');
}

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
    fn parse_num(&mut self) -> Result<i64, &'static str> {
        let neg = if self.peek() == Some(b'-') { self.i += 1; true } else { false };
        if self.peek() == Some(b'(') {
            self.i += 1;
            let v = self.parse_expr()?;
            if self.peek() != Some(b')') { return Err("brak ')'"); }
            self.i += 1;
            return if neg { v.checked_neg().ok_or("overflow") } else { Ok(v) };
        }
        let start = self.i;
        let mut v: i64 = 0;
        while self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
            v = v.checked_mul(10).and_then(|x| x.checked_add((self.s[self.i] - b'0') as i64)).ok_or("za duza liczba")?;
            self.i += 1;
        }
        if self.i == start { return Err("oczekiwano liczby"); }
        Ok(if neg { -v } else { v })
    }
    fn parse_term(&mut self) -> Result<i64, &'static str> {
        let mut acc = self.parse_num()?;
        loop {
            match self.peek() {
                Some(b'*') => { self.i += 1; acc = acc.checked_mul(self.parse_num()?).ok_or("overflow")?; }
                Some(b'/') => {
                    self.i += 1;
                    let d = self.parse_num()?;
                    if d == 0 { return Err("dzielenie przez zero"); }
                    acc = acc.checked_div(d).ok_or("overflow")?;
                }
                Some(b'%') => {
                    self.i += 1;
                    let d = self.parse_num()?;
                    if d == 0 { return Err("modulo przez zero"); }
                    acc = acc.checked_rem(d).ok_or("overflow")?;
                }
                _ => break,
            }
        }
        Ok(acc)
    }
    fn parse_expr(&mut self) -> Result<i64, &'static str> {
        let mut acc = self.parse_term()?;
        loop {
            match self.peek() {
                Some(b'+') => { self.i += 1; acc = acc.checked_add(self.parse_term()?).ok_or("overflow")?; }
                Some(b'-') => { self.i += 1; acc = acc.checked_sub(self.parse_term()?).ok_or("overflow")?; }
                _ => break,
            }
        }
        Ok(acc)
    }
}

pub fn calc(expr: &[u8]) {
    if expr.is_empty() {
        uart::println_color("uzycie: calc <wyrazenie>", uart::YELLOW);
        return;
    }
    let mut p = Parser { s: expr, i: 0 };
    match p.parse_expr() {
        Ok(res) => {
            p.skip_ws();
            if p.i != p.s.len() {
                uart::println_color("blad: nieoczekiwany znak", uart::RED);
                return;
            }
            uart::print_color("= ", uart::GREEN);
            if res < 0 {
                uart::put_byte(b'-');
                uart::print_usize(res.unsigned_abs() as usize);
            } else {
                uart::print_usize(res as usize);
            }
            uart::print("  (");
            uart::print_hex64(res as u64);
            uart::println(")");
        }
        Err(msg) => {
            uart::print_color("blad: ", uart::RED);
            uart::println_color(msg, uart::RED);
        }
    }
}

pub fn base_convert(s: &[u8]) {
    if s.is_empty() {
        uart::println_color("uzycie: base <42|0x2A|0b1010>", uart::YELLOW);
        return;
    }
    let val: Option<u64> = if s.len() > 2 && s[0] == b'0' && (s[1] == b'x' || s[1] == b'X') {
        let mut v = 0u64;
        for &b in &s[2..] {
            let d = match b {
                b'0'..=b'9' => (b - b'0') as u64,
                b'a'..=b'f' => (b - b'a' + 10) as u64,
                b'A'..=b'F' => (b - b'A' + 10) as u64,
                _ => return uart::println_color("blad: zla liczba hex", uart::RED),
            };
            match v.checked_mul(16).and_then(|x| x.checked_add(d)) {
                Some(n) => v = n,
                None => return uart::println_color("blad: liczba hex za duza", uart::RED),
            }
        }
        Some(v)
    } else if s.len() > 2 && s[0] == b'0' && (s[1] == b'b' || s[1] == b'B') {
        let mut v = 0u64;
        for &b in &s[2..] {
            if b != b'0' && b != b'1' { return uart::println_color("blad: zla liczba bin", uart::RED); }
            v = v.saturating_mul(2).saturating_add((b - b'0') as u64);
        }
        Some(v)
    } else {
        let mut v = 0u64;
        for &b in s {
            if !b.is_ascii_digit() { return uart::println_color("blad: zla liczba dec", uart::RED); }
            v = v.saturating_mul(10).saturating_add((b - b'0') as u64);
        }
        Some(v)
    };
    if let Some(v) = val {
        uart::print("DEC: ");
        uart::print_usize(v as usize);
        uart::print("  HEX: ");
        uart::print_hex64(v);
        uart::print("  BIN: 0b");
        let mut started = false;
        for shift in (0..64).rev() {
            let bit = (v >> shift) & 1;
            if bit != 0 || started || shift == 0 {
                started = true;
                uart::put_byte(if bit != 0 { b'1' } else { b'0' });
            }
        }
        uart::put_byte(b'\n');
    }
}

pub fn wc(name: &[u8]) {
    let Some(data) = ramfs::read_file(name) else {
        return uart::println_color("blad: nie znaleziono pliku", uart::RED);
    };
    let mut lines = 0usize;
    let mut words = 0usize;
    let mut in_w = false;
    for &b in data {
        if b == b'\n' { lines += 1; }
        let ws = b == b' ' || b == b'\t' || b == b'\n' || b == b'\r';
        if !ws && !in_w { words += 1; }
        in_w = !ws;
    }
    if !data.is_empty() && data[data.len() - 1] != b'\n' { lines += 1; }
    uart::print("linie: ");
    uart::print_usize(lines);
    uart::print("  slowa: ");
    uart::print_usize(words);
    uart::print("  bajty: ");
    uart::print_usize(data.len());
    uart::put_byte(b'\n');
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.len() >= needle.len() && (0..=(hay.len() - needle.len())).any(|i| &hay[i..i + needle.len()] == needle)
}

pub fn grep(pat: &[u8], name: &[u8]) {
    let Some(data) = ramfs::read_file(name) else {
        return uart::println_color("blad: nie znaleziono pliku", uart::RED);
    };
    let mut start = 0usize;
    for i in 0..=data.len() {
        if i == data.len() || data[i] == b'\n' {
            let line = &data[start..i];
            if contains(line, pat) {
                uart::write_bytes(line);
                uart::put_byte(b'\n');
            }
            start = i + 1;
        }
    }
}

pub fn find_all(pat: &[u8]) {
    if pat.is_empty() { return uart::println_color("uzycie: find <tekst>", uart::YELLOW); }
    ramfs::for_each_file(|name, _| {
        if let Some(data) = ramfs::read_file(name) {
            let mut start = 0usize;
            for i in 0..=data.len() {
                if i == data.len() || data[i] == b'\n' {
                    let line = &data[start..i];
                    if contains(line, pat) {
                        uart::print(uart::CYAN);
                        uart::write_bytes(name);
                        uart::print(uart::RESET);
                        uart::print(": ");
                        uart::write_bytes(line);
                        uart::put_byte(b'\n');
                    }
                    start = i + 1;
                }
            }
        }
    });
}

pub fn hexdump(name: &[u8]) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let Some(data) = ramfs::read_file(name) else {
        return uart::println_color("blad: nie znaleziono pliku", uart::RED);
    };
    let mut off = 0usize;
    while off < data.len() {
        uart::print_hex64(off as u64);
        uart::print(": ");
        let end = (off + 8).min(data.len());
        for i in off..end {
            let b = data[i];
            uart::put_byte(HEX[(b >> 4) as usize]);
            uart::put_byte(HEX[(b & 0xF) as usize]);
            uart::put_byte(b' ');
        }
        uart::print(" |");
        for i in off..end {
            let b = data[i];
            uart::put_byte(if (0x20..=0x7E).contains(&b) { b } else { b'.' });
        }
        uart::println("|");
        off += 8;
    }
}
