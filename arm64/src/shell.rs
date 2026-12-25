use crate::apps;
use crate::boot;
use crate::games;
use crate::ramfs::{self, FsError};
use crate::uart;

const MAX_LINE: usize = 80;
const MAX_VARS: usize = 8;

#[derive(Copy, Clone)]
struct Var {
    used: bool,
    nlen: u8,
    vlen: u8,
    name: [u8; 8],
    val: [u8; 32],
}

static mut VARS: [Var; MAX_VARS] = [Var { used: false, nlen: 0, vlen: 0, name: [0; 8], val: [0; 32] }; MAX_VARS];

fn trim(mut s: &[u8]) -> &[u8] {
    while let Some(&b) = s.first() {
        if b == b' ' || b == b'\t' || b == b'\r' { s = &s[1..]; } else { break; }
    }
    while let Some(&b) = s.last() {
        if b == b' ' || b == b'\t' || b == b'\r' { s = &s[..s.len() - 1]; } else { break; }
    }
    s
}

fn split_once_ws(s: &[u8]) -> (&[u8], &[u8]) {
    let s = trim(s);
    let mut i = 0;
    while i < s.len() && s[i] != b' ' && s[i] != b'\t' { i += 1; }
    let rest = if i < s.len() { trim(&s[i..]) } else { b"" };
    (&s[..i], rest)
}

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
    if name.is_empty() || name.len() > 8 || val.len() > 32 { return false; }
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
                v.name = [0; 8];
                v.name[..name.len()].copy_from_slice(name);
                v.val[..val.len()].copy_from_slice(val);
                return true;
            }
        }
    }
    false
}

fn expand_vars(input: &[u8], out: &mut [u8; MAX_LINE]) -> usize {
    let mut i = 0;
    let mut o = 0;
    while i < input.len() && o < MAX_LINE {
        if input[i] == b'$' && i + 1 < input.len() {
            let start = i + 1;
            let mut end = start;
            while end < input.len() && (input[end].is_ascii_alphanumeric() || input[end] == b'_') { end += 1; }
            if let Some(v) = get_var(&input[start..end]) {
                let n = v.len().min(MAX_LINE - o);
                out[o..o + n].copy_from_slice(&v[..n]);
                o += n;
                i = end;
                continue;
            }
        }
        out[o] = input[i];
        o += 1;
        i += 1;
    }
    o
}

fn print_fs_err(e: FsError) {
    let msg = match e {
        FsError::BadName => "blad: zla nazwa pliku (1..16 ASCII)",
        FsError::Full => "blad: BlixFS pelny (max 16 plikow)",
        FsError::NotFound => "blad: nie znaleziono pliku",
        FsError::TooLarge => "blad: plik za duzy (max 512 B)",
    };
    uart::println_color(msg, uart::RED);
}

fn cmd_help() {
    uart::println_color("Blix OS ARM64 v0.1 - komendy:", uart::CYAN);
    uart::println("  Pliki : ls, cat, touch, write, append, rm, cp, wc, grep, find, hexdump");
    uart::println("  Skrypt: run <plik.blx>, set k=v, vars, repeat <n> <cmd>, >, >>, |");
    uart::println("  Aplik : calc <wyr>, base <n>, banner <txt>, sysinfo, uptime, logo, clear");
    uart::println("  Gry   : games (guess, ttt, hangman, rps, mathquiz, reaction)");
    uart::println("  System: ver, echo, reboot, poweroff");
}

fn run_script(name: &[u8]) {
    let mut buf = [0u8; ramfs::MAX_DATA];
    let Some(n) = ramfs::read_into(name, &mut buf) else {
        return print_fs_err(FsError::NotFound);
    };
    let mut start = 0;
    for i in 0..=n {
        if i == n || buf[i] == b'\n' {
            let line = trim(&buf[start..i]);
            if !line.is_empty() && line[0] != b'#' {
                execute(line);
            }
            start = i + 1;
        }
    }
}

fn execute(raw_line: &[u8]) {
    let mut exp = [0u8; MAX_LINE];
    let elen = expand_vars(raw_line, &mut exp);
    let line = &exp[..elen];

    // Pipe: cmd1 | cmd2
    if let Some(pos) = line.iter().position(|&b| b == b'|') {
        let left = trim(&line[..pos]);
        let right = trim(&line[pos + 1..]);
        if !left.is_empty() && !right.is_empty() {
            let mut cap = [0u8; ramfs::MAX_DATA];
            uart::begin_capture(cap.as_mut_ptr(), ramfs::MAX_DATA);
            execute_single(left);
            let n = uart::end_capture();
            if let Err(e) = ramfs::write_file(b".pipe", &cap[..n]) {
                return print_fs_err(e);
            }
            let mut cmd = [0u8; MAX_LINE];
            let mut len = right.len().min(MAX_LINE);
            cmd[..len].copy_from_slice(&right[..len]);
            if len + 6 <= MAX_LINE {
                cmd[len..len + 6].copy_from_slice(b" .pipe");
                len += 6;
            }
            execute_single(&cmd[..len]);
            let _ = ramfs::remove(b".pipe");
            return;
        }
    }

    execute_single(line);
}

fn execute_single(line: &[u8]) {
    // Redirection: > or >>
    if let Some(pos) = line.iter().position(|&b| b == b'>') {
        let append = pos + 1 < line.len() && line[pos + 1] == b'>';
        let (target, _) = split_once_ws(&line[pos + if append { 2 } else { 1 }..]);
        let cmd = trim(&line[..pos]);
        if !target.is_empty() {
            let mut cap = [0u8; ramfs::MAX_DATA];
            uart::begin_capture(cap.as_mut_ptr(), ramfs::MAX_DATA);
            execute_inner(cmd);
            let n = uart::end_capture();
            let res = if append {
                let mut m = [0u8; ramfs::MAX_DATA];
                let cur = ramfs::read_into(target, &mut m).unwrap_or(0);
                if cur + n > ramfs::MAX_DATA { Err(FsError::TooLarge) }
                else { m[cur..cur + n].copy_from_slice(&cap[..n]); ramfs::write_file(target, &m[..cur + n]) }
            } else {
                ramfs::write_file(target, &cap[..n])
            };
            if let Err(e) = res { print_fs_err(e); }
            return;
        }
    }
    execute_inner(line);
}

fn execute_inner(line: &[u8]) {
    let (cmd, args) = split_once_ws(line);
    if cmd.is_empty() { return; }
    match cmd {
        b"help" | b"?" => cmd_help(),
        b"logo" => uart::print_logo(),
        b"clear" | b"cls" => uart::clear(),
        b"ver" => uart::println_color("Blix OS ARM64 v0.1 (AArch64, Rust no_std, PL011)", uart::GREEN),
        b"echo" => { uart::write_bytes(args); uart::put_byte(b'\n'); }
        b"sysinfo" => apps::sysinfo(),
        b"banner" => apps::banner(args),
        b"calc" => apps::calc(args),
        b"base" => apps::base_convert(args),
        b"uptime" => {
            let ms = boot::uptime_ms();
            uart::print("Uptime: ");
            uart::print_usize((ms / 1000) as usize);
            uart::print(" s (");
            uart::print_usize(ms as usize);
            uart::println(" ms)");
        }
        b"ls" | b"dir" => {
            ramfs::for_each_file(|name, size| {
                uart::write_bytes(name);
                for _ in name.len()..20 { uart::put_byte(b' '); }
                uart::print_usize(size);
                uart::println(" B");
            });
            let (f, b) = ramfs::stats();
            uart::print("Pliki: ");
            uart::print_usize(f);
            uart::print("/");
            uart::print_usize(ramfs::MAX_FILES);
            uart::print("  Dane: ");
            uart::print_usize(b);
            uart::println(" B");
        }
        b"cat" => {
            let (name, _) = split_once_ws(args);
            match ramfs::read_file(name) {
                Some(d) => { uart::write_bytes(d); if !d.is_empty() && d[d.len() - 1] != b'\n' { uart::put_byte(b'\n'); } }
                None => print_fs_err(FsError::NotFound),
            }
        }
        b"touch" => {
            let (name, _) = split_once_ws(args);
            if let Err(e) = ramfs::touch(name) { print_fs_err(e); }
        }
        b"write" => {
            let (name, text) = split_once_ws(args);
            match ramfs::write_file(name, text) {
                Ok(()) => uart::println_color("Zapisano.", uart::GREEN),
                Err(e) => print_fs_err(e),
            }
        }
        b"append" => {
            let (name, text) = split_once_ws(args);
            match ramfs::append_line(name, text) {
                Ok(()) => uart::println_color("Dopisano.", uart::GREEN),
                Err(e) => print_fs_err(e),
            }
        }
        b"rm" => {
            let (name, _) = split_once_ws(args);
            match ramfs::remove(name) {
                Ok(()) => uart::println_color("Usunieto.", uart::GREEN),
                Err(e) => print_fs_err(e),
            }
        }
        b"cp" => {
            let (src, dst) = split_once_ws(args);
            let (dst, _) = split_once_ws(dst);
            let mut tmp = [0u8; ramfs::MAX_DATA];
            match ramfs::read_into(src, &mut tmp) {
                Some(n) => if let Err(e) = ramfs::write_file(dst, &tmp[..n]) { print_fs_err(e); },
                None => print_fs_err(FsError::NotFound),
            }
        }
        b"wc" => { let (n, _) = split_once_ws(args); apps::wc(n); }
        b"grep" => {
            let (p, r) = split_once_ws(args);
            let (n, _) = split_once_ws(r);
            apps::grep(p, n);
        }
        b"find" => apps::find_all(args),
        b"hexdump" => { let (n, _) = split_once_ws(args); apps::hexdump(n); }
        b"run" => { let (n, _) = split_once_ws(args); run_script(n); }
        b"set" => {
            if let Some(eq) = args.iter().position(|&b| b == b'=') {
                if set_var(trim(&args[..eq]), trim(&args[eq + 1..])) {
                    uart::println_color("OK.", uart::GREEN);
                } else {
                    uart::println_color("blad: max 8 zmiennych", uart::RED);
                }
            } else {
                uart::println_color("uzycie: set <nazwa>=<wartosc>", uart::YELLOW);
            }
        }
        b"vars" => unsafe {
            for v in &*core::ptr::addr_of!(VARS) {
                if v.used {
                    uart::write_bytes(&v.name[..v.nlen as usize]);
                    uart::print(" = ");
                    uart::write_bytes(&v.val[..v.vlen as usize]);
                    uart::put_byte(b'\n');
                }
            }
        },
        b"repeat" => {
            let (n_s, rest) = split_once_ws(args);
            let mut cnt = 0usize;
            for &b in n_s {
                if b.is_ascii_digit() { cnt = cnt.saturating_mul(10).saturating_add((b - b'0') as usize); }
            }
            for _ in 0..cnt.min(20) { execute(rest); }
        }
        b"games" => {
            uart::println_color("Gry Blix OS ARM64:", uart::CYAN);
            uart::println("  guess, ttt, hangman, rps, mathquiz, reaction");
        }
        b"guess" => games::guess(),
        b"ttt" => games::tictactoe(),
        b"hangman" => games::hangman(),
        b"rps" => games::rps(),
        b"mathquiz" => games::mathquiz(),
        b"reaction" => games::reaction(),
        b"reboot" => { uart::println_color("Restartowanie (PSCI)...", uart::YELLOW); boot::reboot(); }
        b"poweroff" | b"shutdown" => { uart::println_color("Wylaczanie (PSCI)...", uart::YELLOW); boot::poweroff(); }
        _ => {
            if ramfs::read_file(cmd).is_some() {
                run_script(cmd);
            } else {
                uart::print_color("Nieznana komenda: ", uart::RED);
                uart::write_bytes(cmd);
                uart::println(" (wpisz 'help')");
            }
        }
    }
}

pub fn run() -> ! {
    let mut buf = [0u8; MAX_LINE];
    loop {
        uart::print_color("blix-arm", uart::GREEN);
        uart::print_color("> ", uart::WHITE);
        let mut len = 0usize;
        loop {
            match uart::get_byte() {
                b'\r' | b'\n' => {
                    uart::put_byte(b'\n');
                    execute(&buf[..len]);
                    break;
                }
                0x08 | 0x7F => {
                    if len > 0 {
                        len -= 1;
                        uart::print("\x08 \x08");
                    }
                }
                0x0C => {
                    uart::clear();
                    break;
                }
                ch if (0x20..=0x7E).contains(&ch) && len < MAX_LINE => {
                    buf[len] = ch;
                    len += 1;
                    uart::put_byte(ch);
                }
                _ => {}
            }
        }
    }
}
