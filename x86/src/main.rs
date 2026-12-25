#![no_std]
#![no_main]

mod apps;
mod boot;
mod desktop;
mod games;
mod games2;
mod idt;
mod io;
mod keyboard;
mod ramfs;
mod serial;
mod shell;
mod vga;

use core::panic::PanicInfo;

#[no_mangle]
#[link_section = ".text.blix_main"]
pub extern "C" fn blix_main() -> ! {
    vga::set_color(vga::COLOR_DEFAULT);
    vga::clear();
    vga::print_logo();
    vga::println("");
    vga::println_color("Blix OS uruchomiony (Rust no_std, tryb tekstowy + SVVIEW).", vga::COLOR_GREEN);

    match ramfs::load_from_disk() {
        Ok(true) => vga::println_color("BlixFS: wczytano zapisane pliki z dysku (LBA 160).", vga::COLOR_CYAN),
        Ok(false) => {
            ramfs::init_defaults();
            vga::println_color("BlixFS: zaladowano domyslne pliki (uzyj 'save' aby zapisac).", vga::COLOR_YELLOW);
        }
        Err(code) => {
            ramfs::init_defaults();
            vga::print_color("BlixFS: blad odczytu dysku (AH=", vga::COLOR_RED);
            vga::print_usize(code as usize);
            vga::println_color("), uzywam ramfs.", vga::COLOR_RED);
        }
    }

    // Initialize PIT Channel 0 uptime tracking, COM1 UART & IDT/PIC (IRQ0 + IRQ1)
    let _ = io::uptime_ms();
    serial::init();
    serial::write_bytes(b"Blix OS 0.1 booted\n");
    idt::init();

    // Load saved theme & SVVIEW config from blix.cfg if present
    desktop::load_config();

    vga::println("Wpisz 'help' (lub 'demo.blx' aby uruchomic skrypt demo).");
    vga::println("");

    // Classic DOS-style startup script support
    if ramfs::read_file(b"autoexec.blx").is_some() {
        shell::run_autoexec();
    }

    if desktop::is_svview_enabled() {
        desktop::svwiew_desktop();
    }

    shell::run()
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    vga::println_color("\n[KERNEL PANIC] Blix OS zatrzymany.", vga::COLOR_RED);
    io::halt()
}
