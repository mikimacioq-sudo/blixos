//! 10 additional zero-allocation retro VGA minigames for Blix OS.

use crate::io::{rdtsc_low, sleep_ms};
use crate::keyboard::{poll_key, read_key, KeyEvent};
use crate::vga;

struct Rng(u32);

impl Rng {
    fn new() -> Self {
        let s = rdtsc_low() ^ 0x5A3C_96E1;
        Self(if s == 0 { 1 } else { s })
    }
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    fn range(&mut self, max: usize) -> usize {
        if max == 0 { 0 } else { (self.next() as usize) % max }
    }
}

fn quit_key(ev: KeyEvent) -> bool {
    matches!(ev, KeyEvent::Escape | KeyEvent::CtrlC | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q'))
}

fn draw_box(x: usize, y: usize, w: usize, h: usize, attr: u8) {
    vga::put_at(x, y, b'+', attr);
    vga::put_at(x + w + 1, y, b'+', attr);
    vga::put_at(x, y + h + 1, b'+', attr);
    vga::put_at(x + w + 1, y + h + 1, b'+', attr);
    for c in 0..w {
        vga::put_at(x + 1 + c, y, b'-', attr);
        vga::put_at(x + 1 + c, y + h + 1, b'-', attr);
    }
    for r in 0..h {
        vga::put_at(x, y + 1 + r, b'|', attr);
        vga::put_at(x + w + 1, y + 1 + r, b'|', attr);
    }
}

// ---------------------------------------------------------------------------
// 1. BREAKOUT (Arkanoid)
// ---------------------------------------------------------------------------
pub fn breakout() {
    const W: usize = 40;
    const H: usize = 16;
    const OX: usize = 19;
    const OY: usize = 4;
    const PW: i32 = 7;

    let saved = vga::color();
    vga::hide_cursor();

    'game: loop {
        vga::set_color(vga::COLOR_DEFAULT);
        vga::clear();
        vga::write_at(17, 1, "BLIX BREAKOUT | A/D lub Strzalki | Q/ESC=Wyjdz", vga::COLOR_CYAN);
        draw_box(OX, OY, W, H, vga::COLOR_WHITE);

        let mut bricks = [[true; 10]; 4];
        let mut left = 40usize;
        let mut px: i32 = (W as i32 - PW) / 2;
        let mut bx: i32 = (W / 2) as i32;
        let mut by: i32 = (H - 3) as i32;
        let mut vx: i32 = 1;
        let mut vy: i32 = -1;
        let mut score = 0usize;

        for r in 0..4 {
            let col = [vga::COLOR_RED, vga::COLOR_YELLOW, vga::COLOR_GREEN, vga::COLOR_CYAN][r];
            for c in 0..10 {
                vga::write_at(OX + 1 + c * 4, OY + 2 + r, "###", col);
            }
        }

        loop {
            vga::write_at(OX, OY - 1, "Wynik: ", vga::COLOR_YELLOW);
            vga::write_usize_at(OX + 7, OY - 1, score, vga::COLOR_GREEN);

            for i in 0..PW {
                vga::put_at(OX + 1 + (px + i) as usize, OY + H, b'=', vga::COLOR_WHITE);
            }
            vga::put_at(OX + 1 + bx as usize, OY + 1 + by as usize, b'O', vga::COLOR_YELLOW);

            sleep_ms(60);

            for i in 0..PW {
                vga::put_at(OX + 1 + (px + i) as usize, OY + H, b' ', vga::COLOR_DEFAULT);
            }
            vga::put_at(OX + 1 + bx as usize, OY + 1 + by as usize, b' ', vga::COLOR_DEFAULT);

            while let Some(ev) = poll_key() {
                if quit_key(ev) { break 'game; }
                match ev {
                    KeyEvent::ArrowLeft | KeyEvent::Char(b'a') | KeyEvent::Char(b'A') => {
                        if px > 1 { px -= 2; } else { px = 0; }
                    }
                    KeyEvent::ArrowRight | KeyEvent::Char(b'd') | KeyEvent::Char(b'D') => {
                        if px + PW + 2 <= W as i32 { px += 2; } else { px = W as i32 - PW; }
                    }
                    _ => {}
                }
            }

            bx += vx;
            by += vy;
            if bx <= 0 { bx = 0; vx = 1; }
            if bx >= W as i32 - 1 { bx = W as i32 - 1; vx = -1; }
            if by <= 0 { by = 0; vy = 1; }

            // Brick collision
            if by >= 1 && by < 5 {
                let br = (by - 1) as usize;
                let bc = (bx / 4) as usize;
                if bc < 10 && bricks[br][bc] {
                    bricks[br][bc] = false;
                    left -= 1;
                    score += 10;
                    vga::write_at(OX + 1 + bc * 4, OY + 2 + br, "   ", vga::COLOR_DEFAULT);
                    vy = -vy;
                }
            }

            // Paddle bounce
            if by >= H as i32 - 1 {
                if bx >= px && bx < px + PW {
                    by = H as i32 - 2;
                    vy = -1;
                } else {
                    vga::write_at(OX + 14, OY + 8, "GAME OVER!", vga::COLOR_RED);
                    vga::write_at(OX + 5, OY + 10, "R/Enter=Nowa  Q/ESC=Wyjdz", vga::COLOR_WHITE);
                    loop {
                        let k = read_key();
                        if quit_key(k) { break 'game; }
                        if matches!(k, KeyEvent::Enter | KeyEvent::Char(b'r') | KeyEvent::Char(b'R')) { break; }
                    }
                    break;
                }
            }

            if left == 0 {
                vga::write_at(OX + 14, OY + 8, "WYGRALES!", vga::COLOR_GREEN);
                vga::write_at(OX + 5, OY + 10, "R/Enter=Nowa  Q/ESC=Wyjdz", vga::COLOR_WHITE);
                loop {
                    let k = read_key();
                    if quit_key(k) { break 'game; }
                    if matches!(k, KeyEvent::Enter | KeyEvent::Char(b'r') | KeyEvent::Char(b'R')) { break; }
                }
                break;
            }
        }
    }

    vga::set_color(saved);
    vga::clear();
    vga::show_cursor();
}

// ---------------------------------------------------------------------------
// 2. FLAPPY BLIX
// ---------------------------------------------------------------------------
pub fn flappy() {
    const W: usize = 44;
    const H: usize = 16;
    const OX: usize = 17;
    const OY: usize = 4;

    let saved = vga::color();
    let mut rng = Rng::new();
    vga::hide_cursor();

    'game: loop {
        vga::set_color(vga::COLOR_DEFAULT);
        vga::clear();
        vga::write_at(17, 1, "BLIX FLAPPY | SPACJA/W=Skok | Q/ESC=Wyjdz", vga::COLOR_CYAN);
        draw_box(OX, OY, W, H, vga::COLOR_WHITE);

        let mut by: i32 = (H / 2) as i32;
        let mut px: i32 = W as i32 - 2;
        let mut gap_y: usize = 5;
        let mut score = 0usize;
        let mut tick = 0u32;

        loop {
            vga::write_at(OX, OY - 1, "Wynik: ", vga::COLOR_YELLOW);
            vga::write_usize_at(OX + 7, OY - 1, score, vga::COLOR_GREEN);

            // Draw pipe
            for r in 0..H {
                if r < gap_y || r > gap_y + 4 {
                    vga::put_at(OX + 1 + px as usize, OY + 1 + r, b'#', vga::COLOR_GREEN);
                }
            }
            vga::put_at(OX + 9, OY + 1 + by as usize, b'>', vga::COLOR_YELLOW);

            sleep_ms(85);

            // Clear pipe & bird
            for r in 0..H {
                vga::put_at(OX + 1 + px as usize, OY + 1 + r, b' ', vga::COLOR_DEFAULT);
            }
            vga::put_at(OX + 9, OY + 1 + by as usize, b' ', vga::COLOR_DEFAULT);

            let mut flap = false;
            while let Some(ev) = poll_key() {
                if quit_key(ev) { break 'game; }
                if matches!(ev, KeyEvent::Char(b' ') | KeyEvent::ArrowUp | KeyEvent::Char(b'w') | KeyEvent::Char(b'W')) {
                    flap = true;
                }
            }

            if flap {
                by -= 2;
            } else if tick % 2 == 0 {
                by += 1;
            }
            tick = tick.wrapping_add(1);
            px -= 1;
            if px < 0 {
                px = W as i32 - 1;
                gap_y = 2 + rng.range(H - 8);
                score += 1;
            }

            let hit_pipe = px == 8 && ((by as usize) < gap_y || (by as usize) > gap_y + 4);
            if by < 0 || by >= H as i32 || hit_pipe {
                vga::write_at(OX + 16, OY + 7, "GAME OVER!", vga::COLOR_RED);
                vga::write_at(OX + 8, OY + 9, "R/Enter=Nowa  Q/ESC=Wyjdz", vga::COLOR_WHITE);
                loop {
                    let k = read_key();
                    if quit_key(k) { break 'game; }
                    if matches!(k, KeyEvent::Enter | KeyEvent::Char(b'r') | KeyEvent::Char(b'R')) { break; }
                }
                break;
            }
        }
    }

    vga::set_color(saved);
    vga::clear();
    vga::show_cursor();
}

// ---------------------------------------------------------------------------
// 3. HANGMAN (Wisielec)
// ---------------------------------------------------------------------------
pub fn hangman() {
    const WORDS: &[&[u8]] = &[
        b"kernel", b"rust", b"memory", b"sector", b"buffer",
        b"screen", b"clock", b"script", b"reboot", b"binary",
    ];
    let mut rng = Rng::new();
    let word = WORDS[rng.range(WORDS.len())];
    let mut guessed = [false; 26];
    let mut lives: i32 = 6;

    vga::println_color("=== WISIELEC (hasla IT, Q/ESC=wyjdz) ===", vga::COLOR_CYAN);
    loop {
        vga::print("Slowo: ");
        let mut solved = true;
        for &ch in word {
            let idx = (ch - b'a') as usize;
            if guessed[idx] {
                vga::put_byte(ch);
            } else {
                vga::put_byte(b'_');
                solved = false;
            }
            vga::put_byte(b' ');
        }
        vga::print("   Zycia: ");
        vga::print_usize(lives.max(0) as usize);
        vga::put_byte(b'\n');

        if solved {
            vga::println_color("BRAWO! Odgadles haslo!", vga::COLOR_GREEN);
            return;
        }
        if lives <= 0 {
            vga::print_color("PRZEGRANA! Haslo to: ", vga::COLOR_RED);
            vga::write_bytes(word);
            vga::put_byte(b'\n');
            return;
        }

        vga::print_color("Podaj litere: ", vga::COLOR_YELLOW);
        let k = read_key();
        if quit_key(k) {
            vga::println("\nKoniec gry.");
            return;
        }
        if let KeyEvent::Char(ch) = k {
            let l = ch.to_ascii_lowercase();
            if !l.is_ascii_lowercase() {
                continue;
            }
            vga::put_byte(l);
            vga::put_byte(b'\n');
            let idx = (l - b'a') as usize;
            if !guessed[idx] {
                guessed[idx] = true;
                if !word.contains(&l) {
                    lives -= 1;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 4. RPS (Papier, Kamien, Nozyce)
// ---------------------------------------------------------------------------
pub fn rps() {
    let mut rng = Rng::new();
    let mut w = 0usize;
    let mut l = 0usize;
    let names = ["Kamien", "Papier", "Nozyce"];
    vga::println_color("=== PAPIER, KAMIEN, NOZYCE ===", vga::COLOR_CYAN);
    vga::println("K=Kamien  P=Papier  N=Nozyce  Q/ESC=Wyjdz");
    loop {
        vga::print("Wynik ");
        vga::print_usize(w);
        vga::print(":");
        vga::print_usize(l);
        vga::print(" > ");
        let k = read_key();
        if quit_key(k) {
            vga::println("");
            return;
        }
        let me = match k {
            KeyEvent::Char(b'k') | KeyEvent::Char(b'K') => 0usize,
            KeyEvent::Char(b'p') | KeyEvent::Char(b'P') => 1usize,
            KeyEvent::Char(b'n') | KeyEvent::Char(b'N') => 2usize,
            _ => continue,
        };
        let cpu = rng.range(3);
        vga::print(names[me]);
        vga::print(" vs ");
        vga::print(names[cpu]);
        vga::print(" -> ");
        if me == cpu {
            vga::println_color("REMIS", vga::COLOR_YELLOW);
        } else if (me + 3 - cpu) % 3 == 1 {
            w += 1;
            vga::println_color("WYGRANA!", vga::COLOR_GREEN);
        } else {
            l += 1;
            vga::println_color("PRZEGRANA", vga::COLOR_RED);
        }
    }
}

// ---------------------------------------------------------------------------
// 5. MINES (Saper 6x6, 5 min)
// ---------------------------------------------------------------------------
pub fn mines() {
    const N: usize = 6;
    const MINES_COUNT: usize = 5;
    const OX: usize = 30;
    const OY: usize = 7;

    let saved = vga::color();
    let mut rng = Rng::new();
    vga::hide_cursor();

    let mut mine = [[false; N]; N];
    let mut rev = [[false; N]; N];
    let mut flag = [[false; N]; N];
    let mut placed = 0usize;
    while placed < MINES_COUNT {
        let r = rng.range(N);
        let c = rng.range(N);
        if !mine[r][c] {
            mine[r][c] = true;
            placed += 1;
        }
    }
    let mut cr = 0usize;
    let mut cc = 0usize;
    let mut dead = false;

    loop {
        vga::set_color(vga::COLOR_DEFAULT);
        vga::clear();
        vga::write_at(16, 2, "BLIX SAPER 6x6 | Strzalki | Spacja=Odkryj | F=Flaga | Q=Wyjdz", vga::COLOR_CYAN);
        draw_box(OX - 1, OY - 1, N * 3, N, vga::COLOR_WHITE);

        let mut safe_left = 0usize;
        for r in 0..N {
            for c in 0..N {
                if !mine[r][c] && !rev[r][c] { safe_left += 1; }
                let (ch, mut attr) = if rev[r][c] {
                    if mine[r][c] {
                        (b'*', vga::COLOR_RED)
                    } else {
                        let mut cnt = 0u8;
                        for dr in -1i32..=1 {
                            for dc in -1i32..=1 {
                                let nr = r as i32 + dr;
                                let nc = c as i32 + dc;
                                if nr >= 0 && nc >= 0 && nr < N as i32 && nc < N as i32 && mine[nr as usize][nc as usize] {
                                    cnt += 1;
                                }
                            }
                        }
                        if cnt == 0 { (b'.', vga::COLOR_DIM) } else { (b'0' + cnt, vga::COLOR_GREEN) }
                    }
                } else if flag[r][c] {
                    (b'F', vga::COLOR_YELLOW)
                } else {
                    (b'#', vga::COLOR_WHITE)
                };
                if r == cr && c == cc {
                    attr = 0x1F;
                }
                vga::put_at(OX + c * 3 + 1, OY + r, ch, attr);
            }
        }

        if dead {
            // Reveal all mines on game over
            for mr in 0..N {
                for mc in 0..N {
                    if mine[mr][mc] {
                        vga::put_at(OX + mc * 3 + 1, OY + mr, b'*', vga::COLOR_RED);
                    }
                }
            }
            vga::write_at(28, 16, "BOOM! TRAFILES NA MINE!", vga::COLOR_RED);
            vga::write_at(27, 18, "Nacisnij dowolny klawisz", vga::COLOR_WHITE);
            let _ = read_key();
            break;
        }
        if safe_left == 0 {
            vga::write_at(28, 16, "BRAWO! PLANSZA WYCZYSZCZONA!", vga::COLOR_GREEN);
            let _ = read_key();
            break;
        }

        let k = read_key();
        if quit_key(k) { break; }
        match k {
            KeyEvent::ArrowUp | KeyEvent::Char(b'w') | KeyEvent::Char(b'W') if cr > 0 => cr -= 1,
            KeyEvent::ArrowDown | KeyEvent::Char(b's') | KeyEvent::Char(b'S') if cr + 1 < N => cr += 1,
            KeyEvent::ArrowLeft | KeyEvent::Char(b'a') | KeyEvent::Char(b'A') if cc > 0 => cc -= 1,
            KeyEvent::ArrowRight | KeyEvent::Char(b'd') | KeyEvent::Char(b'D') if cc + 1 < N => cc += 1,
            KeyEvent::Char(b'f') | KeyEvent::Char(b'F') if !rev[cr][cc] => flag[cr][cc] = !flag[cr][cc],
            KeyEvent::Char(b' ') | KeyEvent::Enter if !flag[cr][cc] => {
                rev[cr][cc] = true;
                if mine[cr][cc] {
                    dead = true;
                }
            }
            _ => {}
        }
    }

    vga::set_color(saved);
    vga::clear();
    vga::show_cursor();
}

// ---------------------------------------------------------------------------
// 6. DODGER (Kosmiczny unik)
// ---------------------------------------------------------------------------
pub fn dodger() {
    const W: usize = 32;
    const H: usize = 16;
    const OX: usize = 23;
    const OY: usize = 4;

    let saved = vga::color();
    let mut rng = Rng::new();
    vga::hide_cursor();

    'game: loop {
        vga::set_color(vga::COLOR_DEFAULT);
        vga::clear();
        vga::write_at(19, 1, "BLIX DODGER | A/D lub Strzalki | Q/ESC=Wyjdz", vga::COLOR_CYAN);
        draw_box(OX, OY, W, H, vga::COLOR_WHITE);

        let mut px = W / 2;
        let mut mx = [0usize; 6];
        let mut my = [0usize; 6];
        for i in 0..6 {
            mx[i] = rng.range(W);
            my[i] = i * 2;
        }
        let mut score = 0usize;

        loop {
            vga::write_at(OX, OY - 1, "Wynik: ", vga::COLOR_YELLOW);
            vga::write_usize_at(OX + 7, OY - 1, score, vga::COLOR_GREEN);
            for i in 0..6 {
                vga::put_at(OX + 1 + mx[i], OY + 1 + my[i], b'v', vga::COLOR_RED);
            }
            vga::put_at(OX + 1 + px, OY + H, b'A', vga::COLOR_CYAN);

            sleep_ms(95);

            for i in 0..6 {
                vga::put_at(OX + 1 + mx[i], OY + 1 + my[i], b' ', vga::COLOR_DEFAULT);
            }
            vga::put_at(OX + 1 + px, OY + H, b' ', vga::COLOR_DEFAULT);

            while let Some(ev) = poll_key() {
                if quit_key(ev) { break 'game; }
                match ev {
                    KeyEvent::ArrowLeft | KeyEvent::Char(b'a') | KeyEvent::Char(b'A') if px > 0 => px -= 1,
                    KeyEvent::ArrowRight | KeyEvent::Char(b'd') | KeyEvent::Char(b'D') if px + 1 < W => px += 1,
                    _ => {}
                }
            }

            let mut hit = false;
            for i in 0..6 {
                my[i] += 1;
                if my[i] == H - 1 && mx[i] == px {
                    hit = true;
                }
                if my[i] >= H {
                    my[i] = 0;
                    mx[i] = rng.range(W);
                    score += 1;
                }
            }
            if hit {
                vga::write_at(OX + 10, OY + 7, "KOLIZJA!", vga::COLOR_RED);
                vga::write_at(OX + 3, OY + 9, "R/Enter=Nowa  Q/ESC=Wyjdz", vga::COLOR_WHITE);
                loop {
                    let k = read_key();
                    if quit_key(k) { break 'game; }
                    if matches!(k, KeyEvent::Enter | KeyEvent::Char(b'r') | KeyEvent::Char(b'R')) { break; }
                }
                break;
            }
        }
    }

    vga::set_color(saved);
    vga::clear();
    vga::show_cursor();
}

// ---------------------------------------------------------------------------
// 7. MATH QUIZ (Szybka matma)
// ---------------------------------------------------------------------------
pub fn mathquiz() {
    let mut rng = Rng::new();
    let mut score = 0usize;
    vga::println_color("=== SZYBKA MATMA (10 pytan, Q/ESC=wyjdz) ===", vga::COLOR_CYAN);
    for q in 1..=10 {
        let a = (rng.range(12) + 1) as i32;
        let b = (rng.range(12) + 1) as i32;
        let op = rng.range(3);
        let (sym, ans) = match op {
            0 => (" + ", a + b),
            1 => (" - ", a - b),
            _ => (" * ", a * b),
        };
        vga::print_usize(q);
        vga::print(") ");
        vga::print_usize(a as usize);
        vga::print(sym);
        vga::print_usize(b as usize);
        vga::print(" = ");

        let mut buf = [0u8; 8];
        let mut len = 0usize;
        loop {
            match read_key() {
                KeyEvent::Escape | KeyEvent::CtrlC => { vga::println(""); return; }
                KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => { vga::println(""); return; }
                KeyEvent::Char(ch) if len < buf.len() && (ch.is_ascii_digit() || ch == b'-') => {
                    buf[len] = ch;
                    len += 1;
                    vga::put_byte(ch);
                }
                KeyEvent::Backspace if len > 0 => { len -= 1; vga::backspace(); }
                KeyEvent::Enter if len > 0 => { vga::put_byte(b'\n'); break; }
                _ => {}
            }
        }
        let mut val: i32 = 0;
        let mut neg = false;
        let mut i = 0;
        if len > 0 && buf[0] == b'-' { neg = true; i = 1; }
        while i < len {
            if buf[i].is_ascii_digit() { val = val.saturating_mul(10).saturating_add((buf[i] - b'0') as i32); }
            i += 1;
        }
        if neg { val = -val; }
        if val == ans {
            score += 1;
            vga::println_color("Dobrze!", vga::COLOR_GREEN);
        } else {
            vga::print_color("Zle! Poprawna: ", vga::COLOR_RED);
            if ans < 0 {
                vga::put_byte(b'-');
                vga::print_usize(ans.unsigned_abs() as usize);
            } else {
                vga::print_usize(ans as usize);
            }
            vga::put_byte(b'\n');
        }
    }
    vga::print_color("Wynik koncowy: ", vga::COLOR_CYAN);
    vga::print_usize(score);
    vga::println("/10");
}

// ---------------------------------------------------------------------------
// 8. MEMORY (Zapamietaj liczbe)
// ---------------------------------------------------------------------------
pub fn memory() {
    let mut rng = Rng::new();
    let mut seq = [0u8; 16];
    let mut round = 1usize;
    vga::println_color("=== ZAPAMIETAJ CYFRY (Q/ESC=wyjdz) ===", vga::COLOR_CYAN);
    sleep_ms(500);

    loop {
        if round > seq.len() {
            vga::println_color("MISTRZ PAMIECI!", vga::COLOR_GREEN);
            return;
        }
        seq[round - 1] = b'0' + rng.range(10) as u8;
        vga::print("Zapamietaj: ");
        vga::set_color(vga::COLOR_YELLOW);
        vga::write_bytes(&seq[..round]);
        vga::set_color(vga::COLOR_DEFAULT);
        sleep_ms(700 + (round as u32) * 250);
        vga::clear();
        vga::print_color("Wpisz sekwencje: ", vga::COLOR_CYAN);

        let mut ok = true;
        let mut i = 0usize;
        while i < round {
            let k = read_key();
            if quit_key(k) { vga::println(""); return; }
            if let KeyEvent::Char(ch) = k {
                if !ch.is_ascii_digit() {
                    continue;
                }
                vga::put_byte(ch);
                if ch != seq[i] { ok = false; break; }
                i += 1;
            }
        }
        vga::put_byte(b'\n');
        if !ok {
            vga::print_color("Blad! Doszedles do poziomu ", vga::COLOR_RED);
            vga::print_usize(round);
            vga::put_byte(b'\n');
            return;
        }
        vga::println_color("OK! Nastepny poziom...", vga::COLOR_GREEN);
        sleep_ms(400);
        round += 1;
    }
}

// ---------------------------------------------------------------------------
// 9. CATCHER (Lapacz gwiazdek)
// ---------------------------------------------------------------------------
pub fn catcher() {
    const W: usize = 34;
    const H: usize = 15;
    const OX: usize = 22;
    const OY: usize = 4;

    let saved = vga::color();
    let mut rng = Rng::new();
    vga::hide_cursor();

    'game: loop {
        vga::set_color(vga::COLOR_DEFAULT);
        vga::clear();
        vga::write_at(17, 1, "BLIX CATCHER | Lap '*' unikaj 'X' | Q/ESC=Wyjdz", vga::COLOR_CYAN);
        draw_box(OX, OY, W, H, vga::COLOR_WHITE);

        let mut px = W / 2;
        let mut ox = rng.range(W);
        let mut oy = 0usize;
        let mut good = true;
        let mut score = 0usize;
        let mut lives = 3i32;

        loop {
            vga::write_at(OX, OY - 1, "Pkt: ", vga::COLOR_YELLOW);
            vga::write_usize_at(OX + 5, OY - 1, score, vga::COLOR_GREEN);
            vga::write_at(OX + 18, OY - 1, "Zycia: ", vga::COLOR_CYAN);
            vga::write_usize_at(OX + 25, OY - 1, lives.max(0) as usize, vga::COLOR_WHITE);

            vga::put_at(OX + 1 + ox, OY + 1 + oy, if good { b'*' } else { b'X' }, if good { vga::COLOR_YELLOW } else { vga::COLOR_RED });
            vga::write_at(OX + 1 + px, OY + H, "[=]", vga::COLOR_GREEN);

            sleep_ms(75);

            vga::put_at(OX + 1 + ox, OY + 1 + oy, b' ', vga::COLOR_DEFAULT);
            vga::write_at(OX + 1 + px, OY + H, "   ", vga::COLOR_DEFAULT);

            while let Some(ev) = poll_key() {
                if quit_key(ev) { break 'game; }
                match ev {
                    KeyEvent::ArrowLeft | KeyEvent::Char(b'a') | KeyEvent::Char(b'A') if px > 0 => px -= 1,
                    KeyEvent::ArrowRight | KeyEvent::Char(b'd') | KeyEvent::Char(b'D') if px + 3 < W => px += 1,
                    _ => {}
                }
            }

            oy += 1;
            if oy >= H {
                let caught = ox >= px && ox < px + 3;
                if caught {
                    if good { score += 1; } else { lives -= 1; }
                } else if good {
                    lives -= 1;
                }
                oy = 0;
                ox = rng.range(W);
                good = rng.range(3) != 0;
            }
            if lives <= 0 {
                vga::write_at(OX + 12, OY + 7, "GAME OVER!", vga::COLOR_RED);
                vga::write_at(OX + 4, OY + 9, "R/Enter=Nowa  Q/ESC=Wyjdz", vga::COLOR_WHITE);
                loop {
                    let k = read_key();
                    if quit_key(k) { break 'game; }
                    if matches!(k, KeyEvent::Enter | KeyEvent::Char(b'r') | KeyEvent::Char(b'R')) { break; }
                }
                break;
            }
        }
    }

    vga::set_color(saved);
    vga::clear();
    vga::show_cursor();
}

// ---------------------------------------------------------------------------
// 10. MAZE (Labirynt)
// ---------------------------------------------------------------------------
pub fn maze() {
    const MAP: [&[u8]; 9] = [
        b"###############",
        b"#@  #     #   #",
        b"# # # ### # # #",
        b"# #   #   # # #",
        b"# ##### ### # #",
        b"#       #   # #",
        b"####### # ### #",
        b"#         #  E#",
        b"###############",
    ];
    let saved = vga::color();
    vga::hide_cursor();
    let mut pr = 1usize;
    let mut pc = 1usize;
    let mut steps = 0usize;

    loop {
        vga::set_color(vga::COLOR_DEFAULT);
        vga::clear();
        vga::write_at(19, 3, "BLIX LABIRYNT | Dojdz do 'E' | Q/ESC=Wyjdz", vga::COLOR_CYAN);
        for r in 0..MAP.len() {
            for c in 0..MAP[r].len() {
                let ch = MAP[r][c];
                let (d, attr) = if r == pr && c == pc {
                    (b'@', vga::COLOR_YELLOW)
                } else if ch == b'E' {
                    (b'E', vga::COLOR_GREEN)
                } else if ch == b'#' {
                    (b'#', vga::COLOR_WHITE)
                } else {
                    (b' ', vga::COLOR_DEFAULT)
                };
                vga::put_at(32 + c, 7 + r, d, attr);
            }
        }
        vga::write_at(32, 18, "Kroki: ", vga::COLOR_CYAN);
        vga::write_usize_at(39, 18, steps, vga::COLOR_WHITE);

        if MAP[pr][pc] == b'E' {
            vga::write_at(28, 20, "BRAWO! WYJSCIE ZNALEZIONE!", vga::COLOR_GREEN);
            let _ = read_key();
            break;
        }

        let k = read_key();
        if quit_key(k) { break; }
        let (nr, nc) = match k {
            KeyEvent::ArrowUp | KeyEvent::Char(b'w') | KeyEvent::Char(b'W') => (pr - 1, pc),
            KeyEvent::ArrowDown | KeyEvent::Char(b's') | KeyEvent::Char(b'S') => (pr + 1, pc),
            KeyEvent::ArrowLeft | KeyEvent::Char(b'a') | KeyEvent::Char(b'A') => (pr, pc - 1),
            KeyEvent::ArrowRight | KeyEvent::Char(b'd') | KeyEvent::Char(b'D') => (pr, pc + 1),
            _ => (pr, pc),
        };
        if (nr != pr || nc != pc) && MAP[nr][nc] != b'#' {
            pr = nr;
            pc = nc;
            steps += 1;
        }
    }

    vga::set_color(saved);
    vga::clear();
    vga::show_cursor();
}
