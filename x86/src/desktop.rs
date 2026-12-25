//! SVVIEW Desktop GUI & Settings for Blix OS.
//! When SVVIEW mode is enabled, the artificial 64 KB RAM cap is lifted (flat 32-bit PM)
//! and Blix OS launches into a classic keyboard-driven graphical text-mode desktop.

use crate::apps;
use crate::games;
use crate::io::{read_rtc, sleep_ms};
use crate::keyboard::{poll_key, read_key, KeyEvent};
use crate::ramfs;
use crate::vga;

const CFG_NAME: &[u8] = b"blix.cfg";

pub fn save_config() {
    let mut buf = [0u8; 32];
    let mut n = 0usize;
    let sv = if is_svview_enabled() { b"svview=1\n" } else { b"svview=0\n" };
    buf[n..n + sv.len()].copy_from_slice(sv);
    n += sv.len();
    let c_line: &[u8] = match vga::color() {
        vga::COLOR_GREEN => b"color=green\n",
        vga::COLOR_YELLOW => b"color=amber\n",
        vga::COLOR_CYAN => b"color=cyan\n",
        vga::COLOR_WHITE => b"color=white\n",
        _ => b"color=gray\n",
    };
    buf[n..n + c_line.len()].copy_from_slice(c_line);
    n += c_line.len();
    let _ = ramfs::write_file(CFG_NAME, &buf[..n]);
}

pub fn load_config() {
    let Some(data) = ramfs::read_file(CFG_NAME) else {
        return;
    };
    let mut start = 0usize;
    for i in 0..=data.len() {
        if i == data.len() || data[i] == b'\n' {
            let line = &data[start..i];
            match line {
                b"svview=1" => set_svview(true),
                b"svview=0" => set_svview(false),
                b"color=green" => vga::set_color(vga::COLOR_GREEN),
                b"color=amber" => vga::set_color(vga::COLOR_YELLOW),
                b"color=cyan" => vga::set_color(vga::COLOR_CYAN),
                b"color=white" => vga::set_color(vga::COLOR_WHITE),
                b"color=gray" => vga::set_color(vga::COLOR_DEFAULT),
                _ => {}
            }
            start = i + 1;
        }
    }
}

static mut SVVIEW_ENABLED: bool = false;

pub fn is_svview_enabled() -> bool {
    unsafe { SVVIEW_ENABLED }
}

pub fn set_svview(on: bool) {
    unsafe { SVVIEW_ENABLED = on; }
}

fn fill_row(row: usize, ch: u8, attr: u8) {
    for c in 0..vga::WIDTH {
        vga::put_at(c, row, ch, attr);
    }
}

fn fill_rect(x: usize, y: usize, w: usize, h: usize, ch: u8, attr: u8) {
    for r in y..(y + h) {
        for c in x..(x + w) {
            vga::put_at(c, r, ch, attr);
        }
    }
}

fn write_2d_at(col: usize, row: usize, val: u8, attr: u8) {
    vga::put_at(col, row, b'0' + (val / 10), attr);
    vga::put_at(col + 1, row, b'0' + (val % 10), attr);
}

fn draw_clock_at(col: usize, row: usize, attr: u8) {
    let t = read_rtc();
    write_2d_at(col, row, t.hour, attr);
    vga::put_at(col + 2, row, b':', attr);
    write_2d_at(col + 3, row, t.min, attr);
    vga::put_at(col + 5, row, b':', attr);
    write_2d_at(col + 6, row, t.sec, attr);
}

/// Draw a simple shadowed window frame centered on the desktop.
fn draw_window(x: usize, y: usize, w: usize, h: usize, title: &str) {
    // Drop shadow
    fill_rect(x + 1, y + 1, w, h, b' ', 0x08);
    // Body (light gray bg, black fg)
    fill_rect(x, y, w, h, b' ', 0x70);
    // Title bar (cyan/blue bg, white fg)
    fill_rect(x, y, w, 1, b' ', 0x3F);
    vga::write_at(x + 2, y, title, 0x3F);
}

fn file_browser() {
    let mut names = [[0u8; ramfs::MAX_NAME]; ramfs::MAX_FILES];
    let mut nlen = [0usize; ramfs::MAX_FILES];
    let mut sizes = [0usize; ramfs::MAX_FILES];
    let mut sel = 0usize;

    loop {
        let mut count = 0usize;
        ramfs::for_each_file(|name, size| {
            if count < ramfs::MAX_FILES {
                let n = name.len().min(ramfs::MAX_NAME);
                names[count][..n].copy_from_slice(&name[..n]);
                nlen[count] = n;
                sizes[count] = size;
                count += 1;
            }
        });
        if count > 0 && sel >= count {
            sel = count - 1;
        }

        draw_window(12, 3, 56, 18, "Menedzer plikow (BlixFS)");
        vga::write_at(14, 19, "Enter=Edytuj  D=Usun  S=Zapisz dysk  ESC=Zamknij", 0x71);

        if count == 0 {
            vga::write_at(16, 6, "(brak plikow)", 0x70);
        } else {
            let show = count.min(13);
            for i in 0..show {
                let row = 5 + i;
                let attr = if i == sel { 0x1F } else { 0x70 };
                fill_rect(14, row, 52, 1, b' ', attr);
                for c in 0..nlen[i] {
                    vga::put_at(15 + c, row, names[i][c], attr);
                }
                vga::write_usize_at(45, row, sizes[i], attr);
                vga::write_at(51, row, "B", attr);
            }
        }

        match read_key() {
            KeyEvent::Escape | KeyEvent::CtrlQ | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => {
                break;
            }
            KeyEvent::ArrowUp | KeyEvent::Char(b'w') | KeyEvent::Char(b'W') if sel > 0 => {
                sel -= 1;
            }
            KeyEvent::ArrowDown | KeyEvent::Char(b's') => {
                if sel + 1 < count {
                    sel += 1;
                }
            }
            KeyEvent::Enter if count > 0 => {
                apps::edit(&names[sel][..nlen[sel]]);
                // Stay in file browser and redraw desktop backdrop cleanly
                for r in 1..(vga::HEIGHT - 1) {
                    fill_row(r, b' ', 0x17);
                }
            }
            KeyEvent::Char(b'd') | KeyEvent::Char(b'D') if count > 0 => {
                let _ = ramfs::remove(&names[sel][..nlen[sel]]);
            }
            KeyEvent::Char(b'S') => {
                let _ = ramfs::save_to_disk();
                vga::write_at(14, 18, "Zapisano BlixFS na dysk!          ", 0x2F);
                sleep_ms(500);
            }
            _ => {}
        }
    }
}

fn info_popup(title: &str, msg: &str) {
    draw_window(18, 9, 44, 6, title);
    vga::write_at(21, 11, msg, 0x70);
    vga::write_at(28, 13, "[Nacisnij dowolny klawisz]", 0x71);
    let _ = read_key();
}

const ICONS: &[(&str, &str)] = &[
    ("Pliki",      "BlixFS"),
    ("Edytor",     "edit"),
    ("Zegar",      "RTC"),
    ("Piano",      "Audio"),
    ("Snake",      "Gra"),
    ("Pong",       "Gra"),
    ("TTT",        "Gra"),
    ("Refleks",    "Gra"),
    ("Info",       "System"),
    ("Ustaw.",     "SVVIEW"),
    ("Zapisz",     "Dysk"),
    ("Terminal",   "blix>"),
];

/// Launch the interactive SVVIEW graphical text-mode desktop.
pub fn svwiew_desktop() {
    set_svview(true);
    let saved_attr = vga::color();
    vga::hide_cursor();
    let mut sel: usize = 0;

    'desktop: loop {
        // Wallpaper (classic blue)
        for r in 1..(vga::HEIGHT - 1) {
            fill_row(r, b' ', 0x17);
        }
        // Top bar
        fill_row(0, b' ', 0x3F);
        vga::write_at(1, 0, "Blix OS 0.1  [SVVIEW]", 0x3F);
        vga::write_at(28, 0, "RAM: Bez limitu 64KB (flat 32-bit PM)", 0x3E);
        draw_clock_at(71, 0, 0x3F);

        // 4x3 grid of desktop icons
        for idx in 0..ICONS.len() {
            let col = idx % 4;
            let row = idx / 4;
            let x = 6 + col * 18;
            let y = 3 + row * 6;
            let (title, sub) = ICONS[idx];
            let active = idx == sel;
            let bg = if active { 0x2F } else { 0x70 };
            let sub_attr = if active { 0x2E } else { 0x71 };

            // Shadow + tile
            fill_rect(x + 1, y + 1, 14, 4, b' ', 0x08);
            fill_rect(x, y, 14, 4, b' ', bg);
            vga::write_at(x + 2, y + 1, title, bg);
            vga::write_at(x + 2, y + 2, sub, sub_attr);
        }

        // Bottom taskbar
        fill_row(vga::HEIGHT - 1, b' ', 0x70);
        vga::write_at(1, vga::HEIGHT - 1, "[START]", 0x2F);
        vga::write_at(10, vga::HEIGHT - 1, "Strzalki/Tab=Wybierz  Enter=Otworz  Q/ESC=Terminal", 0x70);
        draw_clock_at(71, vga::HEIGHT - 1, 0x70);

        // Wait for key while updating RTC clock smoothly
        let ev = loop {
            draw_clock_at(71, 0, 0x3F);
            draw_clock_at(71, vga::HEIGHT - 1, 0x70);
            if let Some(k) = poll_key() {
                break k;
            }
            sleep_ms(50);
        };

        match ev {
            KeyEvent::Escape | KeyEvent::CtrlQ | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => {
                break 'desktop;
            }
            KeyEvent::ArrowRight | KeyEvent::Char(b'd') | KeyEvent::Char(b'D') | KeyEvent::Tab => {
                sel = (sel + 1) % ICONS.len();
            }
            KeyEvent::ArrowLeft | KeyEvent::Char(b'a') | KeyEvent::Char(b'A') => {
                sel = (sel + ICONS.len() - 1) % ICONS.len();
            }
            KeyEvent::ArrowDown | KeyEvent::Char(b's') | KeyEvent::Char(b'S') => {
                if sel + 4 < ICONS.len() {
                    sel += 4;
                }
            }
            KeyEvent::ArrowUp | KeyEvent::Char(b'w') | KeyEvent::Char(b'W') => {
                if sel >= 4 {
                    sel -= 4;
                }
            }
            KeyEvent::Enter => match sel {
                0 => file_browser(),
                1 => apps::edit(b"notes.txt"),
                2 => apps::clock(),
                3 => apps::piano(),
                4 => games::snake(),
                5 => games::pong(),
                6 => {
                    vga::set_color(vga::COLOR_DEFAULT);
                    vga::clear();
                    vga::show_cursor();
                    games::tictactoe();
                    vga::hide_cursor();
                }
                7 => games::reaction(),
                8 => {
                    vga::set_color(vga::COLOR_DEFAULT);
                    vga::clear();
                    apps::print_sysinfo();
                    vga::println("");
                    vga::println_color("[Nacisnij dowolny klawisz...]", vga::COLOR_DIM);
                    let _ = read_key();
                }
                9 => {
                    settings();
                    if !is_svview_enabled() {
                        break 'desktop;
                    }
                }
                10 => match ramfs::save_to_disk() {
                    Ok(()) => info_popup("Zapis BlixFS", "Zapisano pliki na dysk (LBA 160)!"),
                    Err(_) => info_popup("Blad zapisu", "Nie udalo sie zapisac na dysk."),
                },
                11 => break 'desktop,
                _ => {}
            },
            _ => {}
        }
    }

    vga::set_color(saved_attr);
    vga::clear();
    vga::show_cursor();
}

/// Interactive Settings menu (`settings`).
pub fn settings() {
    let saved_attr = vga::color();
    vga::hide_cursor();
    let mut sel: usize = 0;

    loop {
        vga::set_color(vga::COLOR_DEFAULT);
        vga::clear();
        draw_window(16, 4, 48, 15, "Ustawienia Blix OS 0.1");

        let sv_txt = if is_svview_enabled() {
            "[ON ] SVVIEW Pulpit (bez limitu 64KB)"
        } else {
            "[OFF] SVVIEW Pulpit (wlacz pulpit!)"
        };
        let items = [
            sv_txt,
            "Uruchom pulpit SVVIEW teraz",
            "Motyw: Zielony (Green)",
            "Motyw: Bursztyn (Amber)",
            "Motyw: Cyjan (Cyan)",
            "Motyw: Szary (Domyslny)",
            "Zapisz BlixFS na dysk (LBA 160)",
            "Wroc",
        ];

        for i in 0..items.len() {
            let attr = if i == sel { 0x1F } else { 0x70 };
            fill_rect(18, 6 + i, 44, 1, b' ', attr);
            vga::write_at(19, 6 + i, items[i], attr);
        }

        vga::write_at(18, 16, "Strzalki=Wybierz  Enter=Zatwierdz  ESC=Wroc", 0x71);

        match read_key() {
            KeyEvent::Escape | KeyEvent::CtrlQ | KeyEvent::Char(b'q') | KeyEvent::Char(b'Q') => {
                break;
            }
            KeyEvent::ArrowUp | KeyEvent::Char(b'w') | KeyEvent::Char(b'W') if sel > 0 => {
                sel -= 1;
            }
            KeyEvent::ArrowDown | KeyEvent::Char(b's') | KeyEvent::Char(b'S') if sel + 1 < items.len() => {
                sel += 1;
            }
            KeyEvent::Enter => match sel {
                0 => {
                    let next = !is_svview_enabled();
                    set_svview(next);
                }
                1 => {
                    svwiew_desktop();
                    return;
                }
                2 => {
                    vga::set_color(vga::COLOR_GREEN);
                    vga::clear();
                    vga::show_cursor();
                    return;
                }
                3 => {
                    vga::set_color(vga::COLOR_YELLOW);
                    vga::clear();
                    vga::show_cursor();
                    return;
                }
                4 => {
                    vga::set_color(vga::COLOR_CYAN);
                    vga::clear();
                    vga::show_cursor();
                    return;
                }
                5 => {
                    vga::set_color(vga::COLOR_DEFAULT);
                    vga::clear();
                    vga::show_cursor();
                    return;
                }
                6 => {
                    save_config();
                    match ramfs::save_to_disk() {
                        Ok(()) => info_popup("Zapis BlixFS", "Zapisano pliki i blix.cfg na dysk!"),
                        Err(_) => info_popup("Blad zapisu", "Blad zapisu BIOS INT 13h."),
                    }
                }
                7 => break,
                _ => {}
            },
            _ => {}
        }
    }

    vga::set_color(saved_attr);
    vga::clear();
    vga::show_cursor();
}
