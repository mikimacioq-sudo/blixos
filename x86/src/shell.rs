use crate::apps;
use crate::desktop;
use crate::games;
use crate::games2;
use crate::io;
use crate::keyboard::{poll_key, read_key, KeyEvent};
use crate::ramfs::{self, FsError};
use crate::serial;
use crate::vga;

const MAX_LINE: usize = 72;
const HIST_LEN: usize = 4;
const MAX_SCRIPT_DEPTH: u8 = 4;
const MAX_VARS: usize = 8;
const VAR_NAME_LEN: usize = 8;
const VAR_VAL_LEN: usize = 32;

static mut SCRIPT_DEPTH: u8 = 0;

#[derive(Copy, Clone)]
struct VarEntry {
    used: bool,
    nlen: u8,
    vlen: u8,
    name: [u8; VAR_NAME_LEN],
    val: [u8; VAR_VAL_LEN],
}

static mut VARS: [VarEntry; MAX_VARS] = [VarEntry {
    used: false,
    nlen: 0,
    vlen: 0,
    name: [0; VAR_NAME_LEN],
    val: [0; VAR_VAL_LEN],
}; MAX_VARS];

fn get_var(name: &[u8]) -> Option<&'static [u8]> {
    unsafe {
        let vars = &*core::ptr::addr_of!(VARS);
        for v in vars {
            if v.used && v.nlen as usize == name.len() && &v.name[..v.nlen as usize] == name {
                return Some(&v.val[..v.vlen as usize]);
            }
        }
    }
    None
}

fn set_var(name: &[u8], val: &[u8]) -> bool {
    if name.is_empty() || name.len() > VAR_NAME_LEN || val.len() > VAR_VAL_LEN {
        return false;
    }
    unsafe {
        let vars = &mut *core::ptr::addr_of_mut!(VARS);
        for v in vars.iter_mut() {
            if v.used && v.nlen as usize == name.len() && &v.name[..v.nlen as usize] == name {
                v.val[..val.len()].copy_from_slice(val);
                v.vlen = val.len() as u8;
                return true;
            }
        }
        for v in vars.iter_mut() {
            if !v.used {
                v.used = true;
                v.nlen = name.len() as u8;
                v.vlen = val.len() as u8;
                v.name = [0; VAR_NAME_LEN];
                v.name[..name.len()].copy_from_slice(name);
                v.val[..val.len()].copy_from_slice(val);
                return true;
            }
        }
    }
    false
}

/// Expand `$var` references into `out` buffer (returns expanded length).
fn expand_vars(input: &[u8], out: &mut [u8; MAX_LINE]) -> usize {
    let mut i = 0usize;
    let mut o = 0usize;
    while i < input.len() && o < MAX_LINE {
        if input[i] == b'$' && i + 1 < input.len() {
            let start = i + 1;
            let mut end = start;
            while end < input.len()
                && (input[end].is_ascii_alphanumeric() || input[end] == b'_')
            {
                end += 1;
            }
            if end > start {
                if let Some(val) = get_var(&input[start..end]) {
                    let n = val.len().min(MAX_LINE - o);
                    out[o..o + n].copy_from_slice(&val[..n]);
                    o += n;
                    i = end;
                    continue;
                }
            }
        }
        out[o] = input[i];
        o += 1;
        i += 1;
    }
    o
}

const COMMANDS: &[&[u8]] = &[
    b"help", b"man", b"ls", b"cat", b"more", b"edit", b"touch", b"write",
    b"append", b"rm", b"cp", b"mv", b"wc", b"head", b"grep", b"find",
    b"diff", b"hexdump", b"diskread", b"run", b"repeat", b"set", b"vars",
    b"save", b"load", b"format", b"serial", b"peek", b"poke", b"inb",
    b"outb", b"calc", b"base", b"clock", b"time", b"date", b"timer",
    b"uptime", b"beep", b"piano", b"banner", b"color", b"sysinfo",
    b"settings", b"svwiew", b"logo", b"mem", b"ver", b"echo", b"clear", b"games",
    b"snake", b"pong", b"guess", b"ttt", b"reaction", b"breakout",
    b"flappy", b"hangman", b"rps", b"mines", b"dodger", b"mathquiz",
    b"memory", b"catcher", b"maze", b"reboot", b"poweroff",
];

extern "C" {
    static __kernel_start: u8;
    static __kernel_end: u8;
    static __ramfs_start: u8;
    static __ramfs_end: u8;
    static __stack_bottom: u8;
    static __stack_top: u8;
}

fn trim(mut s: &[u8]) -> &[u8] {
    while let Some(&b) = s.first() {
        if b == b' ' || b == b'\t' || b == b'\r' {
            s = &s[1..];
        } else {
            break;
        }
    }
    while let Some(&b) = s.last() {
        if b == b' ' || b == b'\t' || b == b'\r' {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

/// Split slice at the first whitespace run into (first_token, remainder).
fn split_once_ws(s: &[u8]) -> (&[u8], &[u8]) {
    let s = trim(s);
    let mut i = 0;
    while i < s.len() && s[i] != b' ' && s[i] != b'\t' {
        i += 1;
    }
    let head = &s[..i];
    let rest = if i < s.len() { trim(&s[i..]) } else { b"" };
    (head, rest)
}

fn starts_with(s: &[u8], prefix: &[u8]) -> bool {
    if prefix.len() > s.len() {
        return false;
    }
    for i in 0..prefix.len() {
        if s[i] != prefix[i] {
            return false;
        }
    }
    true
}

fn print_fs_err(e: FsError) {
    let msg = match e {
        FsError::BadName => "blad: nazwa 1..16 znakow (ASCII bez spacji i /)",
        FsError::Full => "blad: ramfs pelny (max 16 plikow)",
        FsError::NotFound => "blad: nie znaleziono pliku",
        FsError::TooLarge => "blad: plik za duzy (max 512 B)",
    };
    vga::println_color(msg, vga::COLOR_RED);
}

fn parse_u32(s: &[u8]) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    let mut v: u32 = 0;
    for &b in s {
        if !b.is_ascii_digit() {
            return None;
        }
        v = v.saturating_mul(10).saturating_add((b - b'0') as u32);
    }
    Some(v)
}

fn parse_hex(s: &[u8]) -> Option<u32> {
    let s = if s.len() > 2 && s[0] == b'0' && (s[1] == b'x' || s[1] == b'X') {
        &s[2..]
    } else {
        s
    };
    if s.is_empty() {
        return None;
    }
    let mut v: u32 = 0;
    for &b in s {
        let d = match b {
            b'0'..=b'9' => (b - b'0') as u32,
            b'a'..=b'f' => (b - b'a' + 10) as u32,
            b'A'..=b'F' => (b - b'A' + 10) as u32,
            _ => return None,
        };
        v = v.checked_mul(16)?.checked_add(d)?;
    }
    Some(v)
}

pub fn run_autoexec() {
    run_script(b"autoexec.blx");
}

fn cmd_help() {
    vga::println_color("Blix OS 0.1 - komendy, aplikacje i skrypty (man <komenda>):", vga::COLOR_CYAN);
    vga::println("  Pliki : ls, cat, more, edit, touch, write, append, rm, cp, mv");
    vga::println("          wc, head, grep, find, diff, hexdump  (>, >>, |)");
    vga::println("  Dysk  : save, load, format, diskread, run, repeat, set, vars");
    vga::println("  HW/IO : serial, peek, poke, inb, outb");
    vga::println("  Aplik : calc, base, clock, time, timer, piano, beep, banner, color");
    vga::println("  Pulpit: settings, svwiew (wlacza pulpit bez limitu 64 KB!)");
    vga::println("  System: sysinfo, uptime, mem, ver, echo, clear, reboot, poweroff");
    vga::println("  Gry   : games (15 gier! snake, pong, breakout, flappy, mines, ...)");
}

fn cmd_ls() {
    let mut count = 0usize;
    ramfs::for_each_file(|name, size| {
        vga::write_bytes(name);
        let pad = if name.len() < 20 { 20 - name.len() } else { 2 };
        for _ in 0..pad {
            vga::put_byte(b' ');
        }
        vga::print_usize(size);
        vga::println(" B");
        count += 1;
    });
    if count == 0 {
        vga::println("(brak plikow)");
    } else {
        let st = ramfs::stats();
        vga::print_color("Pliki: ", vga::COLOR_DIM);
        vga::print_usize(st.files_used);
        vga::print("/");
        vga::print_usize(ramfs::MAX_FILES);
        vga::print("  Dane: ");
        vga::print_usize(st.bytes_used);
        vga::print("/");
        vga::print_usize(st.bytes_capacity);
        vga::println(" B");
    }
}

fn cmd_mem() {
    let k_start = core::ptr::addr_of!(__kernel_start) as usize;
    let k_end = core::ptr::addr_of!(__kernel_end) as usize;
    let r_start = core::ptr::addr_of!(__ramfs_start) as usize;
    let r_end = core::ptr::addr_of!(__ramfs_end) as usize;
    let s_bot = core::ptr::addr_of!(__stack_bottom) as usize;
    let s_top = core::ptr::addr_of!(__stack_top) as usize;
    let st = ramfs::stats();

    vga::println_color("Mapa pamieci Blix OS (budzet: 65536 B / 64 KB):", vga::COLOR_CYAN);
    vga::println("  0x0000 - 0x04FF   IVT + BIOS Data Area  (1280 B)");
    vga::println("  0x0500 - 0x07FF   Disk bounce + scratch (768 B)");

    vga::print("  ");
    vga::print_hex16(r_start);
    vga::print(" - ");
    vga::print_hex16(r_end);
    vga::print("   BlixFS pool           (");
    vga::print_usize(r_end - r_start);
    vga::print(" B, zajete: ");
    vga::print_usize(st.bytes_used);
    vga::println(" B)");

    vga::println("  0x7C00 - 0x7DFF   MBR Bootloader        (512 B)");

    vga::print("  ");
    vga::print_hex16(k_start);
    vga::print(" - ");
    vga::print_hex16(k_end);
    vga::print("   Kernel (Rust no_std)  (");
    vga::print_usize(k_end - k_start);
    vga::println(" B)");

    vga::print("  ");
    vga::print_hex16(s_bot);
    vga::print(" - ");
    vga::print_hex16(s_top);
    vga::print("   Stack                 (");
    vga::print_usize(s_top - s_bot);
    vga::println(" B)");

    vga::println("  0xB8000           VGA Text Buffer       (VRAM)");
}

fn run_script(name: &[u8]) {
    if name.is_empty() {
        vga::println_color("uzycie: run <plik.blx>", vga::COLOR_YELLOW);
        return;
    }
    unsafe {
        if SCRIPT_DEPTH >= MAX_SCRIPT_DEPTH {
            vga::println_color("blad: zbyt gleboka rekurencja skryptow", vga::COLOR_RED);
            return;
        }
    }
    let mut script_buf = [0u8; ramfs::MAX_DATA];
    let Some(n) = ramfs::read_into(name, &mut script_buf) else {
        print_fs_err(FsError::NotFound);
        return;
    };

    unsafe { SCRIPT_DEPTH += 1; }
    let data = &script_buf[..n];
    let mut start = 0usize;
    for i in 0..=n {
        if i == n || data[i] == b'\n' {
            if let Some(ev) = poll_key() {
                if matches!(ev, KeyEvent::CtrlC | KeyEvent::Escape) {
                    vga::println_color("\n[Przerwano skrypt]", vga::COLOR_YELLOW);
                    break;
                }
            }
            let line = trim(&data[start..i]);
            if !line.is_empty() && line[0] != b'#' {
                execute(line);
            }
            start = i + 1;
        }
    }
    unsafe { SCRIPT_DEPTH -= 1; }
}

/// Find `>>` (append) or `>` (overwrite) redirection at the end of a command line.
fn split_redirect(line: &[u8]) -> (&[u8], Option<(&[u8], bool)>) {
    for i in 0..line.len() {
        if line[i] == b'>' {
            let append = i + 1 < line.len() && line[i + 1] == b'>';
            let target_start = if append { i + 2 } else { i + 1 };
            let cmd_part = trim(&line[..i]);
            let (file_name, _) = split_once_ws(&line[target_start..]);
            if !file_name.is_empty() {
                return (cmd_part, Some((file_name, append)));
            }
        }
    }
    (line, None)
}

/// Split `cmd1 | cmd2` at the first pipe symbol.
fn split_pipe(line: &[u8]) -> Option<(&[u8], &[u8])> {
    for i in 0..line.len() {
        if line[i] == b'|' {
            let left = trim(&line[..i]);
            let right = trim(&line[i + 1..]);
            if !left.is_empty() && !right.is_empty() {
                return Some((left, right));
            }
        }
    }
    None
}

fn execute(raw_line: &[u8]) {
    let mut expanded = [0u8; MAX_LINE];
    let elen = expand_vars(raw_line, &mut expanded);
    let line_all = &expanded[..elen];

    // Pipe support: `cmd1 | cmd2` (saves cmd1 output into temporary `__pipe__` slot for cmd2)
    if let Some((left, right)) = split_pipe(line_all) {
        let mut cap = [0u8; ramfs::MAX_DATA];
        vga::begin_capture(cap.as_mut_ptr(), ramfs::MAX_DATA);
        execute_single(left);
        let n = vga::end_capture();

        const TMP: &[u8] = b".pipe";
        if let Err(e) = ramfs::write_file(TMP, &cap[..n]) {
            print_fs_err(e);
            return;
        }
        let mut piped = [0u8; MAX_LINE];
        let mut p = right.len().min(MAX_LINE);
        piped[..p].copy_from_slice(&right[..p]);
        if p + 1 + TMP.len() <= MAX_LINE {
            piped[p] = b' ';
            p += 1;
            piped[p..p + TMP.len()].copy_from_slice(TMP);
            p += TMP.len();
        }
        execute_single(&piped[..p]);
        let _ = ramfs::remove(TMP);
        return;
    }

    execute_single(line_all);
}

fn execute_single(raw_line: &[u8]) {
    let (line, redir) = split_redirect(raw_line);
    if let Some((target, append)) = redir {
        let mut cap = [0u8; ramfs::MAX_DATA];
        vga::begin_capture(cap.as_mut_ptr(), ramfs::MAX_DATA);
        execute_inner(line);
        let n = vga::end_capture();
        let res = if append {
            let mut merged = [0u8; ramfs::MAX_DATA];
            let cur = ramfs::read_into(target, &mut merged).unwrap_or(0);
            if cur + n > ramfs::MAX_DATA {
                Err(FsError::TooLarge)
            } else {
                merged[cur..cur + n].copy_from_slice(&cap[..n]);
                ramfs::write_file(target, &merged[..cur + n])
            }
        } else {
            ramfs::write_file(target, &cap[..n])
        };
        if let Err(e) = res {
            print_fs_err(e);
        }
        return;
    }
    execute_inner(line);
}

fn execute_inner(line: &[u8]) {
    let (cmd, args) = split_once_ws(line);
    if cmd.is_empty() {
        return;
    }

    match cmd {
        b"help" | b"?" => cmd_help(),
        b"man" => {
            let (name, _) = split_once_ws(args);
            apps::man(name);
        }
        b"ls" | b"dir" => cmd_ls(),
        b"clear" | b"cls" => vga::clear(),
        b"mem" => cmd_mem(),
        b"ver" | b"uname" => {
            vga::println_color("Blix OS 0.1 (x86, Rust no_std, BlixFS LBA160, SVVIEW)", vga::COLOR_GREEN);
        }
        b"logo" => vga::print_logo(),
        b"echo" => {
            vga::write_bytes(args);
            vga::put_byte(b'\n');
        }
        b"sleep" => {
            let ms = parse_u32(args).unwrap_or(100).min(10_000);
            io::sleep_ms(ms);
        }
        b"wait" => {
            vga::println_color("[Nacisnij dowolny klawisz...]", vga::COLOR_DIM);
            let _ = read_key();
        }
        b"touch" => {
            let (name, _) = split_once_ws(args);
            if let Err(e) = ramfs::touch(name) {
                print_fs_err(e);
            }
        }
        b"cat" => {
            let (name, _) = split_once_ws(args);
            if name.is_empty() {
                vga::println_color("uzycie: cat <plik>", vga::COLOR_YELLOW);
                return;
            }
            match ramfs::read_file(name) {
                Some(data) => {
                    vga::write_bytes(data);
                    if !data.is_empty() && data[data.len() - 1] != b'\n' {
                        vga::put_byte(b'\n');
                    }
                }
                None => print_fs_err(FsError::NotFound),
            }
        }
        b"write" => {
            let (name, text) = split_once_ws(args);
            if name.is_empty() {
                vga::println_color("uzycie: write <plik> <tekst>", vga::COLOR_YELLOW);
                return;
            }
            match ramfs::write_file(name, text) {
                Ok(()) => {
                    vga::print_color("Zapisano ", vga::COLOR_GREEN);
                    vga::print_usize(text.len());
                    vga::println_color(" B.", vga::COLOR_GREEN);
                }
                Err(e) => print_fs_err(e),
            }
        }
        b"append" => {
            let (name, text) = split_once_ws(args);
            if name.is_empty() {
                vga::println_color("uzycie: append <plik> <tekst>", vga::COLOR_YELLOW);
                return;
            }
            match ramfs::append_line(name, text) {
                Ok(()) => vga::println_color("Dopisano.", vga::COLOR_GREEN),
                Err(e) => print_fs_err(e),
            }
        }
        b"rm" | b"del" => {
            let (name, _) = split_once_ws(args);
            if name.is_empty() {
                vga::println_color("uzycie: rm <plik>", vga::COLOR_YELLOW);
                return;
            }
            match ramfs::remove(name) {
                Ok(()) => vga::println_color("Usunieto.", vga::COLOR_GREEN),
                Err(e) => print_fs_err(e),
            }
        }
        b"edit" => {
            let (name, _) = split_once_ws(args);
            apps::edit(name);
        }
        b"cp" => {
            let (src, dst) = split_once_ws(args);
            let (dst, _) = split_once_ws(dst);
            if src.is_empty() || dst.is_empty() {
                vga::println_color("uzycie: cp <zrodlo> <cel>", vga::COLOR_YELLOW);
                return;
            }
            let mut copy_buf = [0u8; ramfs::MAX_DATA];
            let Some(copy_len) = ramfs::read_into(src, &mut copy_buf) else {
                print_fs_err(FsError::NotFound);
                return;
            };
            match ramfs::write_file(dst, &copy_buf[..copy_len]) {
                Ok(()) => vga::println_color("Skopiowano.", vga::COLOR_GREEN),
                Err(e) => print_fs_err(e),
            }
        }
        b"mv" => {
            let (src, dst) = split_once_ws(args);
            let (dst, _) = split_once_ws(dst);
            if src.is_empty() || dst.is_empty() {
                vga::println_color("uzycie: mv <zrodlo> <cel>", vga::COLOR_YELLOW);
                return;
            }
            if src == dst {
                if ramfs::read_file(src).is_some() {
                    vga::println_color("Przeniesiono.", vga::COLOR_GREEN);
                } else {
                    print_fs_err(FsError::NotFound);
                }
                return;
            }
            let mut copy_buf = [0u8; ramfs::MAX_DATA];
            let Some(copy_len) = ramfs::read_into(src, &mut copy_buf) else {
                print_fs_err(FsError::NotFound);
                return;
            };
            match ramfs::write_file(dst, &copy_buf[..copy_len]) {
                Ok(()) => {
                    let _ = ramfs::remove(src);
                    vga::println_color("Przeniesiono.", vga::COLOR_GREEN);
                }
                Err(e) => print_fs_err(e),
            }
        }
        b"wc" => {
            let (name, _) = split_once_ws(args);
            apps::wc(name);
        }
        b"head" => {
            let (name, _) = split_once_ws(args);
            apps::head(name);
        }
        b"grep" => {
            let (pat, rest) = split_once_ws(args);
            let (name, _) = split_once_ws(rest);
            apps::grep(pat, name);
        }
        b"hexdump" | b"hex" => {
            let (name, _) = split_once_ws(args);
            apps::hexdump(name);
        }
        b"more" => {
            let (name, _) = split_once_ws(args);
            apps::more(name);
        }
        b"find" => apps::find_all(args),
        b"diff" => {
            let (a, b) = split_once_ws(args);
            let (b, _) = split_once_ws(b);
            apps::diff(a, b);
        }
        b"serial" => {
            let (sub, rest) = split_once_ws(args);
            match sub {
                b"send" => {
                    serial::write_bytes(rest);
                    serial::write_bytes(b"\n");
                    vga::println_color("Wyslano przez COM1.", vga::COLOR_GREEN);
                }
                b"recv" | b"" => serial::recv_console(),
                _ => vga::println_color("uzycie: serial <send <txt>|recv>", vga::COLOR_YELLOW),
            }
        }
        b"peek" => {
            let (addr_s, _) = split_once_ws(args);
            match parse_hex(addr_s) {
                Some(addr) => {
                    let val = unsafe { core::ptr::read_volatile(addr as *const u8) };
                    vga::print_hex16(addr as usize);
                    vga::print(" = ");
                    vga::print_usize(val as usize);
                    vga::print(" (");
                    vga::print_hex16(val as usize);
                    vga::println(")");
                }
                None => vga::println_color("uzycie: peek <hex_adres>", vga::COLOR_YELLOW),
            }
        }
        b"poke" => {
            let (addr_s, val_s) = split_once_ws(args);
            let (val_s, _) = split_once_ws(val_s);
            match (parse_hex(addr_s), parse_hex(val_s)) {
                (Some(addr), Some(val)) if val <= 0xFF => {
                    unsafe { core::ptr::write_volatile(addr as *mut u8, val as u8); }
                    vga::println_color("OK.", vga::COLOR_GREEN);
                }
                _ => vga::println_color("uzycie: poke <hex_adres> <hex_bajt>", vga::COLOR_YELLOW),
            }
        }
        b"inb" => {
            let (port_s, _) = split_once_ws(args);
            match parse_hex(port_s) {
                Some(port) if port <= 0xFFFF => {
                    let val = unsafe { io::inb(port as u16) };
                    vga::print_hex16(port as usize);
                    vga::print(" -> ");
                    vga::print_hex16(val as usize);
                    vga::print(" (");
                    vga::print_usize(val as usize);
                    vga::println(")");
                }
                _ => vga::println_color("uzycie: inb <hex_port>", vga::COLOR_YELLOW),
            }
        }
        b"outb" => {
            let (port_s, val_s) = split_once_ws(args);
            let (val_s, _) = split_once_ws(val_s);
            match (parse_hex(port_s), parse_hex(val_s)) {
                (Some(port), Some(val)) if port <= 0xFFFF && val <= 0xFF => {
                    unsafe { io::outb(port as u16, val as u8); }
                    vga::println_color("OK.", vga::COLOR_GREEN);
                }
                _ => vga::println_color("uzycie: outb <hex_port> <hex_bajt>", vga::COLOR_YELLOW),
            }
        }
        b"diskread" => {
            let (lba_s, _) = split_once_ws(args);
            match parse_u32(lba_s) {
                Some(lba) if lba <= 2879 => apps::diskread(lba as u16),
                _ => vga::println_color("uzycie: diskread <0..2879>", vga::COLOR_YELLOW),
            }
        }
        b"repeat" => {
            let (n_s, rest) = split_once_ws(args);
            let count = parse_u32(n_s).unwrap_or(0).min(20);
            if count == 0 || rest.is_empty() {
                vga::println_color("uzycie: repeat <1..20> <komenda>", vga::COLOR_YELLOW);
                return;
            }
            for _ in 0..count {
                if let Some(ev) = poll_key() {
                    if matches!(ev, KeyEvent::CtrlC | KeyEvent::Escape) {
                        vga::println_color("[Przerwano]", vga::COLOR_YELLOW);
                        break;
                    }
                }
                execute(rest);
            }
        }
        b"set" => {
            if let Some(eq) = args.iter().position(|&b| b == b'=') {
                let k = trim(&args[..eq]);
                let v = trim(&args[eq + 1..]);
                if set_var(k, v) {
                    vga::println_color("OK.", vga::COLOR_GREEN);
                } else {
                    vga::println_color("blad: max 8 zmiennych (nazwa<=8, wartosc<=32)", vga::COLOR_RED);
                }
            } else {
                vga::println_color("uzycie: set <nazwa>=<wartosc>", vga::COLOR_YELLOW);
            }
        }
        b"vars" => {
            let mut any = false;
            unsafe {
                let vars = &*core::ptr::addr_of!(VARS);
                for v in vars {
                    if v.used {
                        vga::set_color(vga::COLOR_CYAN);
                        vga::write_bytes(&v.name[..v.nlen as usize]);
                        vga::set_color(vga::COLOR_DEFAULT);
                        vga::print(" = ");
                        vga::write_bytes(&v.val[..v.vlen as usize]);
                        vga::put_byte(b'\n');
                        any = true;
                    }
                }
            }
            if !any {
                vga::println("(brak zmiennych)");
            }
        }
        b"run" => {
            let (name, _) = split_once_ws(args);
            run_script(name);
        }
        b"save" | b"sync" => {
            desktop::save_config();
            match ramfs::save_to_disk() {
                Ok(()) => vga::println_color("Zapisano BlixFS + blix.cfg na dysk (LBA 160).", vga::COLOR_GREEN),
                Err(code) => {
                    vga::print_color("Blad zapisu dysku (AH=", vga::COLOR_RED);
                    vga::print_usize(code as usize);
                    vga::println_color(")", vga::COLOR_RED);
                }
            }
        }
        b"load" | b"reload" => match ramfs::load_from_disk() {
            Ok(true) => vga::println_color("Wczytano BlixFS z dysku.", vga::COLOR_GREEN),
            Ok(false) => vga::println_color("Brak zapisanego BlixFS na dysku (uzyj 'save').", vga::COLOR_YELLOW),
            Err(code) => {
                vga::print_color("Blad odczytu dysku (AH=", vga::COLOR_RED);
                vga::print_usize(code as usize);
                vga::println_color(")", vga::COLOR_RED);
            }
        },
        b"format" => {
            ramfs::init_defaults();
            vga::println_color("Przywrocono domyslne pliki (uzyj 'save' aby zapisac na dysk).", vga::COLOR_YELLOW);
        }
        b"calc" => apps::calc(args),
        b"base" => apps::base_convert(args),
        b"clock" => apps::clock(),
        b"time" | b"date" => apps::print_time(),
        b"timer" => {
            let secs = parse_u32(args).unwrap_or(0);
            apps::timer(secs);
        }
        b"uptime" => {
            let ms = io::uptime_ms();
            let s = ms / 1000;
            vga::print("Uptime: ");
            vga::print_usize(s as usize);
            vga::print(" s (");
            vga::print_usize(ms as usize);
            vga::println(" ms)");
        }
        b"settings" | b"config" => {
            let (opt, val) = split_once_ws(args);
            let (val, _) = split_once_ws(val);
            if opt == b"svwiew" || opt == b"svview" {
                match val {
                    b"on" | b"1" => {
                        desktop::set_svview(true);
                        desktop::svwiew_desktop();
                    }
                    b"off" | b"0" => {
                        desktop::set_svview(false);
                        vga::println_color("SVVIEW wylaczony.", vga::COLOR_YELLOW);
                    }
                    _ => vga::println_color("uzycie: settings svwiew <on|off>", vga::COLOR_YELLOW),
                }
            } else {
                desktop::settings();
            }
        }
        b"svwiew" | b"svview" | b"desktop" => desktop::svwiew_desktop(),
        b"sysinfo" => apps::print_sysinfo(),
        b"banner" => apps::banner(args),
        b"piano" => apps::piano(),
        b"beep" => {
            let (f_s, d_s) = split_once_ws(args);
            let (d_s, _) = split_once_ws(d_s);
            let freq = parse_u32(f_s).unwrap_or(660);
            let dur = parse_u32(d_s).unwrap_or(150).min(2000);
            io::beep(freq, dur);
        }
        b"color" => {
            let (c, _) = split_once_ws(args);
            match c {
                b"green" => vga::set_color(vga::COLOR_GREEN),
                b"amber" | b"yellow" => vga::set_color(vga::COLOR_YELLOW),
                b"cyan" => vga::set_color(vga::COLOR_CYAN),
                b"white" => vga::set_color(vga::COLOR_WHITE),
                b"gray" | b"default" => vga::set_color(vga::COLOR_DEFAULT),
                _ => vga::println_color("uzycie: color <green|amber|cyan|white|gray>", vga::COLOR_YELLOW),
            }
        }
        b"games" => {
            vga::println_color("Minigierki Blix OS (15 gier, 0 B sterty):", vga::COLOR_CYAN);
            vga::println("  1. snake     - klasyczny waz        9.  hangman  - wisielec IT");
            vga::println("  2. pong      - Pong vs CPU          10. rps      - papier kamien nozyce");
            vga::println("  3. guess     - zgadnij 1..100       11. mines    - saper 6x6");
            vga::println("  4. ttt       - kolko i krzyzyk      12. dodger   - kosmiczny unik");
            vga::println("  5. reaction  - test refleksu (ms)   13. mathquiz - szybka matma");
            vga::println("  6. breakout  - Arkanoid             14. memory   - zapamietaj cyfry");
            vga::println("  7. flappy    - Flappy Blix          15. catcher  - lapacz gwiazdek");
            vga::println("  8. maze      - labirynt");
        }
        b"snake" => games::snake(),
        b"pong" => games::pong(),
        b"guess" => games::guess(),
        b"ttt" | b"tictactoe" => games::tictactoe(),
        b"reaction" => games::reaction(),
        b"breakout" => games2::breakout(),
        b"flappy" => games2::flappy(),
        b"hangman" => games2::hangman(),
        b"rps" => games2::rps(),
        b"mines" => games2::mines(),
        b"dodger" => games2::dodger(),
        b"mathquiz" => games2::mathquiz(),
        b"memory" => games2::memory(),
        b"catcher" => games2::catcher(),
        b"maze" => games2::maze(),
        b"reboot" => {
            vga::println_color("Restartowanie...", vga::COLOR_YELLOW);
            io::reboot();
        }
        b"poweroff" | b"shutdown" | b"halt" => {
            vga::println_color("Wylaczanie systemu...", vga::COLOR_YELLOW);
            io::poweroff();
        }
        _ => {
            // Convenience: typing a filename directly runs it as a Blix script!
            if ramfs::read_file(cmd).is_some() {
                run_script(cmd);
            } else {
                vga::print_color("Nieznana komenda: ", vga::COLOR_RED);
                vga::write_bytes(cmd);
                vga::println(" (wpisz 'help')");
            }
        }
    }
}

fn replace_input(buf: &mut [u8; MAX_LINE], len: &mut usize, new_text: &[u8]) {
    while *len > 0 {
        *len -= 1;
        vga::backspace();
    }
    let n = new_text.len().min(MAX_LINE);
    buf[..n].copy_from_slice(&new_text[..n]);
    *len = n;
    vga::write_bytes(&buf[..n]);
}

fn tab_complete(buf: &mut [u8; MAX_LINE], len: &mut usize) {
    let cur = &buf[..*len];
    // Find start of current word
    let mut word_start = cur.len();
    while word_start > 0 && cur[word_start - 1] != b' ' {
        word_start -= 1;
    }
    let prefix = &cur[word_start..];
    if prefix.is_empty() {
        return;
    }

    let mut matched = [0u8; MAX_LINE];
    let mut matched_len = 0usize;
    let mut match_count = 0usize;

    if word_start == 0 {
        for &c in COMMANDS {
            if starts_with(c, prefix) {
                let n = c.len().min(MAX_LINE);
                matched[..n].copy_from_slice(&c[..n]);
                matched_len = n;
                match_count += 1;
            }
        }
    }
    ramfs::for_each_file(|name, _| {
        if starts_with(name, prefix) {
            let n = name.len().min(MAX_LINE);
            matched[..n].copy_from_slice(&name[..n]);
            matched_len = n;
            match_count += 1;
        }
    });

    if match_count == 1 {
        let mut tmp = [0u8; MAX_LINE];
        let mut n = word_start;
        tmp[..n].copy_from_slice(&buf[..word_start]);
        let copy_m = matched_len.min(MAX_LINE - n);
        tmp[n..n + copy_m].copy_from_slice(&matched[..copy_m]);
        n += copy_m;
        replace_input(buf, len, &tmp[..n]);
    }
}

fn print_prompt() {
    vga::print_color("blix", vga::COLOR_GREEN);
    vga::print_color("> ", vga::COLOR_WHITE);
}

pub fn run() -> ! {
    let mut buf = [0u8; MAX_LINE];
    let mut hist = [[0u8; MAX_LINE]; HIST_LEN];
    let mut hist_len = [0usize; HIST_LEN];
    let mut hist_count = 0usize;
    let mut hist_head = 0usize;

    loop {
        print_prompt();
        let mut len = 0usize;
        let mut hist_pos: usize = 0; // 0 = current input, 1..=hist_count = older

        loop {
            let _ = io::uptime_ms();
            match read_key() {
                KeyEvent::Char(ch) => {
                    if len < MAX_LINE {
                        buf[len] = ch;
                        len += 1;
                        vga::put_byte(ch);
                    }
                }
                KeyEvent::Backspace => {
                    if len > 0 {
                        len -= 1;
                        vga::backspace();
                    }
                }
                KeyEvent::Tab => tab_complete(&mut buf, &mut len),
                KeyEvent::ArrowUp => {
                    if hist_pos < hist_count {
                        hist_pos += 1;
                        let idx = (hist_head + HIST_LEN - hist_pos) % HIST_LEN;
                        replace_input(&mut buf, &mut len, &hist[idx][..hist_len[idx]]);
                    }
                }
                KeyEvent::ArrowDown => {
                    if hist_pos > 1 {
                        hist_pos -= 1;
                        let idx = (hist_head + HIST_LEN - hist_pos) % HIST_LEN;
                        replace_input(&mut buf, &mut len, &hist[idx][..hist_len[idx]]);
                    } else if hist_pos == 1 {
                        hist_pos = 0;
                        replace_input(&mut buf, &mut len, b"");
                    }
                }
                KeyEvent::Enter => {
                    vga::put_byte(b'\n');
                    if len > 0 {
                        let slot = hist_head;
                        hist[slot][..len].copy_from_slice(&buf[..len]);
                        hist_len[slot] = len;
                        hist_head = (hist_head + 1) % HIST_LEN;
                        if hist_count < HIST_LEN {
                            hist_count += 1;
                        }
                    }
                    execute(&buf[..len]);
                    break;
                }
                KeyEvent::ClearScreen => {
                    vga::clear();
                    break;
                }
                _ => {}
            }
        }
    }
}
