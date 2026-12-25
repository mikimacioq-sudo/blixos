#![no_std]
#![no_main]

mod apps;
mod boot;
mod games;
mod ramfs;
mod shell;
mod uart;

use core::panic::PanicInfo;

#[no_mangle]
#[link_section = ".text.blix_main"]
pub extern "C" fn blix_main() -> ! {
    uart::clear();
    uart::print_logo();
    uart::println("");
    uart::println_color("Blix OS ARM64 (aarch64-unknown-none, Rust no_std) uruchomiony!", uart::GREEN);
    uart::println("Wpisz 'help' (lub 'demo.blx' aby uruchomic skrypt demo).");
    uart::println("");

    ramfs::init_defaults();
    shell::run()
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    uart::println_color("\n[KERNEL PANIC] Blix OS ARM64 zatrzymany.", uart::RED);
    boot::halt()
}
