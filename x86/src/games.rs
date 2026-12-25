//! Compact zero-allocation VGA minigames designed to fit inside Blix OS's 64 KB RAM budget.

use crate::io::{rdtsc_low, sleep_ms, uptime_ms};
use crate::keyboard::{poll_key, read_key, KeyEvent};
use crate::vga;

struct Rng(u32);

impl Rng {
    fn new() -> Self {
        let s = rdtsc_low() ^ 0xA5A5_5A5A;
        Self(if s == 0 { 1 } else { s })
    }
    fn next(&mut self) -> u32 {
        // xorshift32
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    fn range(&mut self, max: usize) -> usize {
        (self.next() as usize) % max
    }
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

fn spawn_food(rng: &mut Rng, w: usize, h: usize, bx: &[u8], by: &[u8], len: usize) -> (u8, u8) {
    let on_snake = |cx: u8, cy: u8| -> bool {
        for i in 0..len {
            if bx[i] == cx && by[i] == cy {
                return true;
            }
        }
        false
    };

    for _ in 0..50 {
        let cx = rng.range(w) as u8;
        let cy = rng.range(h) as u8;
        if !on_snake(cx, cy) {
            return (cx, cy);
        }
    }

    // Deterministic fallback scan if random probes hit the snake body
    for y in 0..h {
        for x in 0..w {
            if !on_snake(x as u8, y as u8) {
                return (x as u8, y as u8);
            }
        }
    }
    (0, 0)
}

// ---------------------------------------------------------------------------
// 1. SNAKE
// ---------------------------------------------------------------------------
pub fn snake() {
    const W: usize = 36;
    const H: usize = 16;
    const OX: usize = 21;
    const OY: usize = 4;
    const MAX_LEN: usize = 128;

    let mut rng = Rng::new();
    let mut bx = [0u8; MAX_LEN];
    let mut by = [0u8; MAX_LEN];

    let saved_attr = vga::color();
    vga::hide_cursor();

    'game: loop {
        vga::set_color(vga::COLOR_DEFAULT);
        vga::clear();
        vga::write_at(14, 1, "BLIX SNAKE  |  WASD/Strzalki  |  P=Pauza  |  Q/ESC=Wyjdz", vga::COLOR_CYAN);
        draw_box(OX, OY, W, H, vga::COLOR_WHITE);

        let mut len: usize = 4;
        for i in 0..len {
            bx[i] = (W / 2 - i) as u8;
            by[i] = (H / 2) as u8;
        }
        let mut dx: i8 = 1;
        let mut dy: i8 = 0;
        let mut score: usize = 0;

        let (mut fx, mut fy) = spawn_food(&mut rng, W, H, &bx, &by, len);
        let mut paused = false;

        loop {
            // HUD
            vga::write_at(OX, OY - 1, "Wynik: ", vga::COLOR_YELLOW);
            vga::write_usize_at(OX + 7, OY - 1, score, vga::COLOR_GREEN);
            if paused {
                vga::write_at(OX + 20, OY - 1, "[PAUZA]", vga::COLOR_RED);
            } else {
                vga::write_at(OX + 20, OY - 1, "       ", vga::COLOR_DEFAULT);
            }

            // Draw food & snake
            vga::put_at(OX + 1 + fx as usize, OY + 1 + fy as usize, b'*', vga::COLOR_RED);
            for i in 0..len {
                let ch = if i == 0 { b'@' } else { b'o' };
                let col = if i == 0 { vga::COLOR_YELLOW } else { vga::COLOR_GREEN };
                vga::put_at(OX + 1 + bx[i] as usize, OY + 1 + by[i] as usize, ch, col);
            }

            // Dynamic speed: faster as score grows (120ms down to 55ms)
            let speed = 120u32.saturating_sub((score as u32) * 4).max(55);
            sleep_ms(speed);

            // Process queued keys (snapshot current direction to prevent 180-deg self-reversal in one tick)
            let cur_dx = dx;
            let cur_dy = dy;
            while let Some(ev) = poll_key() {
                match ev {
                    KeyEvent::Escape | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => {
                        break 'game;
                    }
                    KeyEvent::Char(b'p') | KeyEvent::Char(b'P') => {
                        paused = !paused;
                    }
                    KeyEvent::ArrowUp | KeyEvent::Char(b'w') | KeyEvent::Char(b'W') if cur_dy == 0 => {
                        dx = 0; dy = -1;
                    }
                    KeyEvent::ArrowDown | KeyEvent::Char(b's') | KeyEvent::Char(b'S') if cur_dy == 0 => {
                        dx = 0; dy = 1;
                    }
                    KeyEvent::ArrowLeft | KeyEvent::Char(b'a') | KeyEvent::Char(b'A') if cur_dx == 0 => {
                        dx = -1; dy = 0;
                    }
                    KeyEvent::ArrowRight | KeyEvent::Char(b'd') | KeyEvent::Char(b'D') if cur_dx == 0 => {
                        dx = 1; dy = 0;
                    }
                    _ => {}
                }
            }

            if paused {
                continue;
            }

            let nx = bx[0] as i8 + dx;
            let ny = by[0] as i8 + dy;

            let hit_wall = nx < 0 || ny < 0 || nx >= W as i8 || ny >= H as i8;
            let ate = !hit_wall && nx as u8 == fx && ny as u8 == fy;
            // When not eating, the tail vacates its cell this tick so moving into it is safe.
            let check_len = if ate && len < MAX_LEN { len } else { len.saturating_sub(1) };
            let mut hit_self = false;
            if !hit_wall {
                for i in 0..check_len {
                    if bx[i] == nx as u8 && by[i] == ny as u8 {
                        hit_self = true;
                        break;
                    }
                }
            }

            if hit_wall || hit_self {
                vga::write_at(OX + 11, OY + H / 2, " GAME OVER! ", vga::COLOR_RED);
                vga::write_at(OX + 5, OY + H / 2 + 2, "R/Enter=Jeszcze raz  Q/ESC=Wyjdz", vga::COLOR_WHITE);
                loop {
                    match read_key() {
                        KeyEvent::Enter | KeyEvent::Char(b'r') | KeyEvent::Char(b'R') => break,
                        KeyEvent::Escape | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => break 'game,
                        _ => {}
                    }
                }
                break;
            }

            // Clear old tail before shifting
            let tx = bx[len - 1] as usize;
            let ty = by[len - 1] as usize;
            vga::put_at(OX + 1 + tx, OY + 1 + ty, b' ', vga::COLOR_DEFAULT);

            if ate && len < MAX_LEN {
                len += 1;
            }
            for i in (1..len).rev() {
                bx[i] = bx[i - 1];
                by[i] = by[i - 1];
            }
            bx[0] = nx as u8;
            by[0] = ny as u8;

            if ate {
                score += 1;
                if len < W * H {
                    let (nfx, nfy) = spawn_food(&mut rng, W, H, &bx, &by, len);
                    fx = nfx;
                    fy = nfy;
                }
            }
        }
    }

    vga::set_color(saved_attr);
    vga::clear();
    vga::show_cursor();
}

// ---------------------------------------------------------------------------
// 2. PONG
// ---------------------------------------------------------------------------
pub fn pong() {
    const W: usize = 50;
    const H: usize = 16;
    const OX: usize = 14;
    const OY: usize = 4;
    const PADDLE_H: i32 = 4;
    const WIN_SCORE: usize = 5;

    let saved_attr = vga::color();
    vga::hide_cursor();

    'game: loop {
        vga::set_color(vga::COLOR_DEFAULT);
        vga::clear();
        vga::write_at(16, 1, "BLIX PONG  |  W/S lub Strzalki  |  Q/ESC=Wyjdz", vga::COLOR_CYAN);
        draw_box(OX, OY, W, H, vga::COLOR_WHITE);

        let mut p1: i32 = (H as i32 - PADDLE_H) / 2;
        let mut p2: i32 = p1;
        let mut bx: i32 = (W / 2) as i32;
        let mut by: i32 = (H / 2) as i32;
        let mut vx: i32 = 1;
        let mut vy: i32 = 1;
        let mut s1: usize = 0;
        let mut s2: usize = 0;
        let mut frame: u32 = 0;

        loop {
            // Draw center net & score
            for r in 0..H {
                if r % 2 == 0 {
                    vga::put_at(OX + 1 + W / 2, OY + 1 + r, b':', vga::COLOR_DIM);
                }
            }
            vga::write_at(OX + 12, OY - 1, "TY: ", vga::COLOR_GREEN);
            vga::write_usize_at(OX + 16, OY - 1, s1, vga::COLOR_WHITE);
            vga::write_at(OX + 32, OY - 1, "CPU: ", vga::COLOR_RED);
            vga::write_usize_at(OX + 37, OY - 1, s2, vga::COLOR_WHITE);

            // Draw paddles & ball
            for r in 0..PADDLE_H {
                vga::put_at(OX + 2, OY + 1 + (p1 + r) as usize, b'#', vga::COLOR_GREEN);
                vga::put_at(OX + W - 1, OY + 1 + (p2 + r) as usize, b'#', vga::COLOR_RED);
            }
            vga::put_at(OX + 1 + bx as usize, OY + 1 + by as usize, b'O', vga::COLOR_YELLOW);

            if s1 >= WIN_SCORE || s2 >= WIN_SCORE {
                if s1 >= WIN_SCORE {
                    vga::write_at(OX + 19, OY + H / 2, " WYGRALES! ", vga::COLOR_GREEN);
                } else {
                    vga::write_at(OX + 18, OY + H / 2, " CPU WYGRAL! ", vga::COLOR_RED);
                }
                vga::write_at(OX + 10, OY + H / 2 + 2, "R/Enter=Jeszcze raz  Q/ESC=Wyjdz", vga::COLOR_WHITE);
                loop {
                    match read_key() {
                        KeyEvent::Enter | KeyEvent::Char(b'r') | KeyEvent::Char(b'R') => break,
                        KeyEvent::Escape | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => break 'game,
                        _ => {}
                    }
                }
                break;
            }

            sleep_ms(65);

            // Erase old sprites
            for r in 0..PADDLE_H {
                vga::put_at(OX + 2, OY + 1 + (p1 + r) as usize, b' ', vga::COLOR_DEFAULT);
                vga::put_at(OX + W - 1, OY + 1 + (p2 + r) as usize, b' ', vga::COLOR_DEFAULT);
            }
            vga::put_at(OX + 1 + bx as usize, OY + 1 + by as usize, b' ', vga::COLOR_DEFAULT);

            // Player input
            while let Some(ev) = poll_key() {
                match ev {
                    KeyEvent::Escape | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => {
                        break 'game;
                    }
                    KeyEvent::ArrowUp | KeyEvent::Char(b'w') | KeyEvent::Char(b'W') => {
                        if p1 > 0 { p1 -= 1; }
                    }
                    KeyEvent::ArrowDown | KeyEvent::Char(b's') | KeyEvent::Char(b'S') => {
                        if p1 + PADDLE_H < H as i32 { p1 += 1; }
                    }
                    _ => {}
                }
            }

            // Fair AI: reacts only when the ball moves towards it and skips every 3rd tick
            frame = frame.wrapping_add(1);
            if vx > 0 && frame % 3 != 0 {
                let ai_mid = p2 + PADDLE_H / 2;
                if ai_mid < by && p2 + PADDLE_H < H as i32 {
                    p2 += 1;
                } else if ai_mid > by && p2 > 0 {
                    p2 -= 1;
                }
            }

            // Ball physics
            bx += vx;
            by += vy;
            if by <= 0 {
                by = 0;
                vy = 1;
            } else if by >= H as i32 - 1 {
                by = H as i32 - 1;
                vy = -1;
            }

            if bx <= 1 && by >= p1 && by < p1 + PADDLE_H {
                bx = 2;
                vx = 1;
            } else if bx >= W as i32 - 2 && by >= p2 && by < p2 + PADDLE_H {
                bx = W as i32 - 3;
                vx = -1;
            } else if bx < 0 {
                s2 += 1;
                bx = (W / 2) as i32;
                by = (H / 2) as i32;
                vx = 1;
                vy = -vy;
                sleep_ms(300);
            } else if bx >= W as i32 {
                s1 += 1;
                bx = (W / 2) as i32;
                by = (H / 2) as i32;
                vx = -1;
                vy = -vy;
                sleep_ms(300);
            }
        }
    }

    vga::set_color(saved_attr);
    vga::clear();
    vga::show_cursor();
}

// ---------------------------------------------------------------------------
// 3. GUESS (Zgadnij liczbe 1..100)
// ---------------------------------------------------------------------------
pub fn guess() {
    let mut rng = Rng::new();
    let secret = rng.range(100) + 1;
    let mut tries = 0usize;

    vga::println_color("=== ZGADNIJ LICZBE (1..100) ===", vga::COLOR_CYAN);
    vga::println("Wpisz liczbe i Enter (lub 'q' aby wyjsc).");

    loop {
        vga::print_color("? ", vga::COLOR_YELLOW);
        let mut buf = [0u8; 8];
        let mut len = 0usize;

        loop {
            match read_key() {
                KeyEvent::Char(ch) if len < buf.len() => {
                    buf[len] = ch;
                    len += 1;
                    vga::put_byte(ch);
                }
                KeyEvent::Backspace if len > 0 => {
                    len -= 1;
                    vga::backspace();
                }
                KeyEvent::Enter => {
                    vga::put_byte(b'\n');
                    break;
                }
                KeyEvent::Escape => {
                    vga::println("");
                    vga::println("Koniec gry.");
                    return;
                }
                _ => {}
            }
        }

        if len == 0 {
            continue;
        }
        if buf[0] == b'q' || buf[0] == b'Q' {
            vga::println("Koniec gry.");
            return;
        }

        // Parse decimal integer safely (no overflow)
        let mut val = 0usize;
        let mut ok = true;
        for &b in &buf[..len] {
            if b.is_ascii_digit() {
                val = val.saturating_mul(10).saturating_add((b - b'0') as usize);
            } else {
                ok = false;
                break;
            }
        }
        if !ok || val < 1 || val > 100 {
            vga::println_color("Podaj liczbe od 1 do 100!", vga::COLOR_RED);
            continue;
        }

        tries += 1;
        if val < secret {
            vga::println_color("Za malo!", vga::COLOR_YELLOW);
        } else if val > secret {
            vga::println_color("Za duzo!", vga::COLOR_YELLOW);
        } else {
            vga::print_color("BRAWO! Zgadles w ", vga::COLOR_GREEN);
            vga::print_usize(tries);
            vga::println_color(" probach!", vga::COLOR_GREEN);
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// 4. TIC-TAC-TOE (Kolko i Krzyzyk vs CPU)
// ---------------------------------------------------------------------------
fn ttt_winner(b: &[u8; 9]) -> u8 {
    const LINES: [[usize; 3]; 8] = [
        [0, 1, 2], [3, 4, 5], [6, 7, 8],
        [0, 3, 6], [1, 4, 7], [2, 5, 8],
        [0, 4, 8], [2, 4, 6],
    ];
    for l in LINES {
        let v = b[l[0]];
        if v != 0 && v == b[l[1]] && v == b[l[2]] {
            return v;
        }
    }
    0
}

fn ttt_cpu_move(b: &mut [u8; 9]) {
    // 1. Try to win, 2. Block player, 3. Center, 4. Corner, 5. Any free
    for target in [b'O', b'X'] {
        for i in 0..9 {
            if b[i] == 0 {
                b[i] = target;
                let w = ttt_winner(b);
                b[i] = 0;
                if w == target {
                    b[i] = b'O';
                    return;
                }
            }
        }
    }
    for i in [4, 0, 2, 6, 8, 1, 3, 5, 7] {
        if b[i] == 0 {
            b[i] = b'O';
            return;
        }
    }
}

pub fn tictactoe() {
    let mut b = [0u8; 9];
    vga::println_color("=== KOLKO I KRZYZYK (Ty=X, CPU=O) ===", vga::COLOR_CYAN);
    vga::println("Klawisze 1..9 = ruch, R = nowa gra, Q/ESC = wyjdz.");

    loop {
        vga::println("");
        for row in 0..3 {
            vga::print("  ");
            for col in 0..3 {
                let idx = row * 3 + col;
                match b[idx] {
                    b'X' => vga::print_color("X", vga::COLOR_GREEN),
                    b'O' => vga::print_color("O", vga::COLOR_RED),
                    _ => {
                        vga::set_color(vga::COLOR_DIM);
                        vga::put_byte(b'1' + idx as u8);
                        vga::set_color(vga::COLOR_DEFAULT);
                    }
                }
                if col < 2 {
                    vga::print(" | ");
                }
            }
            vga::put_byte(b'\n');
            if row < 2 {
                vga::println(" ---+---+---");
            }
        }

        let w = ttt_winner(&b);
        let full = b.iter().all(|&c| c != 0);
        if w == b'X' {
            vga::println_color("WYGRALES! (R=nowa, Q=wyjdz)", vga::COLOR_GREEN);
        } else if w == b'O' {
            vga::println_color("CPU wygral! (R=nowa, Q=wyjdz)", vga::COLOR_RED);
        } else if full {
            vga::println_color("REMIS! (R=nowa, Q=wyjdz)", vga::COLOR_YELLOW);
        } else {
            vga::print_color("Twoj ruch (1-9): ", vga::COLOR_WHITE);
        }

        match read_key() {
            KeyEvent::Escape | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => return,
            KeyEvent::Char(b'r') | KeyEvent::Char(b'R') => {
                b = [0u8; 9];
            }
            KeyEvent::Char(ch) if (b'1'..=b'9').contains(&ch) && w == 0 && !full => {
                let idx = (ch - b'1') as usize;
                vga::put_byte(ch);
                vga::put_byte(b'\n');
                if b[idx] == 0 {
                    b[idx] = b'X';
                    if ttt_winner(&b) == 0 && !b.iter().all(|&c| c != 0) {
                        ttt_cpu_move(&mut b);
                    }
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// 5. REACTION (Test refleksu na PIT Channel 0)
// ---------------------------------------------------------------------------
pub fn reaction() {
    let saved_attr = vga::color();
    let mut rng = Rng::new();
    let mut best_ms: u32 = u32::MAX;

    vga::hide_cursor();
    'game: loop {
        vga::set_color(vga::COLOR_DEFAULT);
        vga::clear();
        vga::write_at(24, 3, "BLIX REFLEKS  |  SPACJA/ENTER  |  Q/ESC=Wyjdz", vga::COLOR_CYAN);
        if best_ms < u32::MAX {
            vga::write_at(30, 5, "Rekord: ", vga::COLOR_YELLOW);
            vga::write_usize_at(38, 5, best_ms as usize, vga::COLOR_GREEN);
            vga::write_at(43, 5, "ms", vga::COLOR_YELLOW);
        }
        vga::write_at(26, 11, "Czekaj na ZIELONY ekran...", vga::COLOR_RED);

        // Flush pending keys
        while poll_key().is_some() {}

        let delay = 1000u32 + (rng.range(2500) as u32);
        let wait_start = uptime_ms();
        let mut too_soon = false;
        while uptime_ms().wrapping_sub(wait_start) < delay {
            if let Some(ev) = poll_key() {
                match ev {
                    KeyEvent::Escape | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => break 'game,
                    KeyEvent::Enter | KeyEvent::Char(b' ') => {
                        too_soon = true;
                        break;
                    }
                    _ => {}
                }
            }
        }

        if too_soon {
            vga::write_at(26, 11, "ZA WCZESNIE! Poczekaj!    ", vga::COLOR_YELLOW);
            vga::write_at(24, 14, "ENTER=Jeszcze raz  Q/ESC=Wyjdz", vga::COLOR_WHITE);
        } else {
            // Paint bright green banner across center
            for r in 9..14 {
                for c in 15..65 {
                    vga::put_at(c, r, b' ', 0x2F);
                }
            }
            vga::write_at(31, 11, "TERAZ! NACISNIJ!", 0x2F);
            let t0 = uptime_ms();
            let reacted = loop {
                match read_key() {
                    KeyEvent::Escape | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => break 'game,
                    KeyEvent::Enter | KeyEvent::Char(b' ') => break uptime_ms().wrapping_sub(t0),
                    _ => {}
                }
            };
            if reacted < best_ms {
                best_ms = reacted;
            }
            vga::set_color(vga::COLOR_DEFAULT);
            vga::clear();
            vga::write_at(28, 10, "Twoj czas: ", vga::COLOR_CYAN);
            vga::write_usize_at(39, 10, reacted as usize, vga::COLOR_GREEN);
            vga::write_at(45, 10, "ms", vga::COLOR_CYAN);
            vga::write_at(28, 12, "Rekord:    ", vga::COLOR_YELLOW);
            vga::write_usize_at(39, 12, best_ms as usize, vga::COLOR_GREEN);
            vga::write_at(45, 12, "ms", vga::COLOR_YELLOW);
            vga::write_at(24, 15, "ENTER/R=Jeszcze raz  Q/ESC=Wyjdz", vga::COLOR_WHITE);
        }

        loop {
            match read_key() {
                KeyEvent::Enter | KeyEvent::Char(b'r') | KeyEvent::Char(b'R') | KeyEvent::Char(b' ') => break,
                KeyEvent::Escape | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => break 'game,
                _ => {}
            }
        }
    }

    vga::set_color(saved_attr);
    vga::clear();
    vga::show_cursor();
}

