//! Interactive UART games for Blix OS ARM64.

use crate::boot;
use crate::uart;

struct Rng(u64);

impl Rng {
    fn new() -> Self {
        let s = boot::cntvct_el0() ^ 0xA5A5_5A5A_1234_5678;
        Self(if s == 0 { 1 } else { s })
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn range(&mut self, max: usize) -> usize {
        (self.next() as usize) % max
    }
}

fn read_line(buf: &mut [u8]) -> usize {
    let mut len = 0usize;
    loop {
        let b = uart::get_byte();
        match b {
            b'\r' | b'\n' => { uart::put_byte(b'\n'); return len; }
            0x08 | 0x7F => if len > 0 { len -= 1; uart::print("\x08 \x08"); },
            0x1B | 0x03 => { uart::put_byte(b'\n'); return usize::MAX; }
            ch if (0x20..=0x7E).contains(&ch) && len < buf.len() => {
                buf[len] = ch;
                len += 1;
                uart::put_byte(ch);
            }
            _ => {}
        }
    }
}

pub fn guess() {
    let mut rng = Rng::new();
    let secret = rng.range(100) + 1;
    let mut tries = 0usize;
    uart::println_color("=== ZGADNIJ LICZBE 1..100 (q=wyjdz) ===", uart::CYAN);
    let mut buf = [0u8; 8];
    loop {
        uart::print_color("? ", uart::YELLOW);
        let n = read_line(&mut buf);
        if n == usize::MAX { return; }
        if n == 0 { continue; }
        if buf[0] == b'q' || buf[0] == b'Q' { return; }
        let mut v = 0usize;
        let mut ok = true;
        for &b in &buf[..n] {
            if b.is_ascii_digit() { v = v.saturating_mul(10).saturating_add((b - b'0') as usize); }
            else { ok = false; break; }
        }
        if !ok || v < 1 || v > 100 { uart::println_color("Podaj 1..100!", uart::RED); continue; }
        tries += 1;
        if v < secret { uart::println_color("Za malo!", uart::YELLOW); }
        else if v > secret { uart::println_color("Za duzo!", uart::YELLOW); }
        else {
            uart::print_color("BRAWO! Proby: ", uart::GREEN);
            uart::print_usize(tries);
            uart::put_byte(b'\n');
            return;
        }
    }
}

fn ttt_win(b: &[u8; 9]) -> u8 {
    for l in [[0,1,2],[3,4,5],[6,7,8],[0,3,6],[1,4,7],[2,5,8],[0,4,8],[2,4,6]] {
        if b[l[0]] != 0 && b[l[0]] == b[l[1]] && b[l[1]] == b[l[2]] { return b[l[0]]; }
    }
    0
}

pub fn tictactoe() {
    let mut b = [0u8; 9];
    uart::println_color("=== KOLKO I KRZYZYK (1-9, r=nowa, q=wyjdz) ===", uart::CYAN);
    loop {
        for r in 0..3 {
            uart::print("  ");
            for c in 0..3 {
                let i = r * 3 + c;
                match b[i] {
                    b'X' => uart::print_color("X", uart::GREEN),
                    b'O' => uart::print_color("O", uart::RED),
                    _ => uart::put_byte(b'1' + i as u8),
                }
                if c < 2 { uart::print(" | "); }
            }
            uart::put_byte(b'\n');
            if r < 2 { uart::println(" ---+---+---"); }
        }
        let w = ttt_win(&b);
        let full = b.iter().all(|&x| x != 0);
        if w == b'X' { uart::println_color("WYGRALES!", uart::GREEN); }
        else if w == b'O' { uart::println_color("CPU wygral!", uart::RED); }
        else if full { uart::println_color("REMIS!", uart::YELLOW); }
        else { uart::print("Ruch (1-9): "); }

        let k = uart::get_byte();
        uart::put_byte(k);
        uart::put_byte(b'\n');
        if k == b'q' || k == b'Q' || k == 0x1B || k == 0x03 { return; }
        if k == b'r' || k == b'R' { b = [0; 9]; continue; }
        if (b'1'..=b'9').contains(&k) && w == 0 && !full {
            let idx = (k - b'1') as usize;
            if b[idx] == 0 {
                b[idx] = b'X';
                if ttt_win(&b) == 0 && !b.iter().all(|&x| x != 0) {
                    let mut moved = false;
                    for target in [b'O', b'X'] {
                        if moved { break; }
                        for i in 0..9 {
                            if b[i] == 0 {
                                b[i] = target;
                                let win = ttt_win(&b);
                                b[i] = 0;
                                if win == target { b[i] = b'O'; moved = true; break; }
                            }
                        }
                    }
                    if !moved {
                        for i in [4,0,2,6,8,1,3,5,7] {
                            if b[i] == 0 { b[i] = b'O'; break; }
                        }
                    }
                }
            }
        }
    }
}

pub fn hangman() {
    const WORDS: &[&[u8]] = &[b"aarch", b"kernel", b"rust", b"memory", b"uart", b"timer", b"script"];
    let mut rng = Rng::new();
    let word = WORDS[rng.range(WORDS.len())];
    let mut guessed = [false; 26];
    let mut lives = 6i32;
    uart::println_color("=== WISIELEC (q=wyjdz) ===", uart::CYAN);
    loop {
        let mut solved = true;
        uart::print("Slowo: ");
        for &c in word {
            if guessed[(c - b'a') as usize] { uart::put_byte(c); }
            else { uart::put_byte(b'_'); solved = false; }
            uart::put_byte(b' ');
        }
        uart::print("  Zycia: ");
        uart::print_usize(lives.max(0) as usize);
        uart::put_byte(b'\n');
        if solved { return uart::println_color("BRAWO!", uart::GREEN); }
        if lives <= 0 {
            uart::print_color("PRZEGRANA! Haslo: ", uart::RED);
            uart::write_bytes(word);
            return uart::put_byte(b'\n');
        }
        uart::print("Litera: ");
        let k = uart::get_byte().to_ascii_lowercase();
        if k == b'q' || k == 0x1B || k == 0x03 { return uart::put_byte(b'\n'); }
        if !k.is_ascii_lowercase() { uart::put_byte(b'\n'); continue; }
        uart::put_byte(k);
        uart::put_byte(b'\n');
        let idx = (k - b'a') as usize;
        if !guessed[idx] {
            guessed[idx] = true;
            if !word.contains(&k) { lives -= 1; }
        }
    }
}

pub fn rps() {
    let mut rng = Rng::new();
    let names = ["Kamien", "Papier", "Nozyce"];
    let mut w = 0usize;
    let mut l = 0usize;
    uart::println_color("=== K=Kamien P=Papier N=Nozyce Q=Wyjdz ===", uart::CYAN);
    loop {
        uart::print_usize(w);
        uart::print(":");
        uart::print_usize(l);
        uart::print(" > ");
        let k = uart::get_byte().to_ascii_lowercase();
        if k == b'q' || k == 0x1B || k == 0x03 { return uart::put_byte(b'\n'); }
        let me = match k { b'k' => 0, b'p' => 1, b'n' => 2, _ => { uart::put_byte(b'\n'); continue; } };
        let cpu = rng.range(3);
        uart::print(names[me]);
        uart::print(" vs ");
        uart::print(names[cpu]);
        uart::print(" -> ");
        if me == cpu { uart::println_color("REMIS", uart::YELLOW); }
        else if (me + 3 - cpu) % 3 == 1 { w += 1; uart::println_color("WYGRANA!", uart::GREEN); }
        else { l += 1; uart::println_color("PRZEGRANA", uart::RED); }
    }
}

pub fn mathquiz() {
    let mut rng = Rng::new();
    let mut score = 0usize;
    let mut buf = [0u8; 8];
    uart::println_color("=== SZYBKA MATMA (10 pytan) ===", uart::CYAN);
    for q in 1..=10 {
        let a = (rng.range(12) + 1) as i32;
        let b = (rng.range(12) + 1) as i32;
        let (sym, ans) = match rng.range(3) { 0 => (" + ", a + b), 1 => (" - ", a - b), _ => (" * ", a * b) };
        uart::print_usize(q);
        uart::print(") ");
        uart::print_usize(a as usize);
        uart::print(sym);
        uart::print_usize(b as usize);
        uart::print(" = ");
        let n = read_line(&mut buf);
        if n == usize::MAX || (n > 0 && (buf[0] == b'q' || buf[0] == b'Q')) { return; }
        let mut neg = false;
        let mut i = 0;
        if n > 0 && buf[0] == b'-' { neg = true; i = 1; }
        let mut v: i32 = 0;
        let mut ok = n > 0 && !(neg && n == 1);
        while i < n {
            if buf[i].is_ascii_digit() {
                v = v.saturating_mul(10).saturating_add((buf[i] - b'0') as i32);
            } else {
                ok = false;
                break;
            }
            i += 1;
        }
        if neg { v = -v; }
        if ok && v == ans {
            score += 1;
            uart::println_color("Dobrze!", uart::GREEN);
        } else {
            uart::print_color("Zle! Poprawna: ", uart::RED);
            if ans < 0 {
                uart::put_byte(b'-');
                uart::print_usize(ans.unsigned_abs() as usize);
            } else {
                uart::print_usize(ans as usize);
            }
            uart::put_byte(b'\n');
        }
    }
    uart::print_color("Wynik: ", uart::CYAN);
    uart::print_usize(score);
    uart::println("/10");
}

pub fn reaction() {
    let mut rng = Rng::new();
    uart::println_color("=== TEST REFLEKSU (Spacja/Enter, q=wyjdz) ===", uart::CYAN);
    uart::println("Czekaj na TERAZ!...");
    let delay = 1000u64 + rng.range(2000) as u64;
    boot::sleep_ms(delay);
    uart::println_color(">>> TERAZ! NACISNIJ KLAWISZ! <<<", uart::GREEN);
    let t0 = boot::uptime_ms();
    let k = uart::get_byte();
    let dt = boot::uptime_ms().wrapping_sub(t0);
    if k == b'q' || k == b'Q' || k == 0x1B || k == 0x03 { return; }
    uart::print_color("Twoj czas: ", uart::CYAN);
    uart::print_usize(dt as usize);
    uart::println(" ms");
}
