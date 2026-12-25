//! x86 32-bit IDT, 8259 PIC remapping, IRQ0 (PIT timer) and IRQ1 (PS/2 keyboard ring buffer).
//! Safely suspends/resumes around real-mode BIOS INT 13h calls so `save`/`load`/`diskread` keep working.

use core::arch::{asm, global_asm};
use crate::io::{inb, io_wait, outb};

#[repr(C, packed)]
#[derive(Copy, Clone)]
struct IdtEntry {
    offset_low: u16,
    selector: u16,
    zero: u8,
    type_attr: u8,
    offset_high: u16,
}

impl IdtEntry {
    const fn empty() -> Self {
        Self {
            offset_low: 0,
            selector: 0,
            zero: 0,
            type_attr: 0,
            offset_high: 0,
        }
    }
    fn set(&mut self, handler: usize) {
        self.offset_low = (handler & 0xFFFF) as u16;
        self.selector = 0x08;
        self.zero = 0;
        self.type_attr = 0x8E; // Present, DPL=0, 32-bit interrupt gate
        self.offset_high = ((handler >> 16) & 0xFFFF) as u16;
    }
}

#[repr(C, packed)]
struct Idtr {
    limit: u16,
    base: u32,
}

const IDT_LEN: usize = 48;
static mut IDT: [IdtEntry; IDT_LEN] = [IdtEntry::empty(); IDT_LEN];
static mut ENABLED: bool = false;

static mut IRQ0_TICKS: u32 = 0;

// 64-byte PS/2 scancode ring buffer fed by IRQ1
const KBD_BUF_SIZE: usize = 64;
static mut KBD_BUF: [u8; KBD_BUF_SIZE] = [0; KBD_BUF_SIZE];
static mut KBD_HEAD: usize = 0;
static mut KBD_TAIL: usize = 0;

extern "C" {
    fn isr_exc_stub();
    fn isr_irq0_stub();
    fn isr_irq1_stub();
    fn isr_irq_spurious();
}

global_asm!(
    r#"
.section .text
.code32

.global isr_exc_stub
isr_exc_stub:
    cli
    mov byte ptr [0xB809C], '!'
    mov byte ptr [0xB809D], 0x4F
1:
    hlt
    jmp 1b

.global isr_irq0_stub
isr_irq0_stub:
    pushad
    call irq0_handler
    popad
    iretd

.global isr_irq1_stub
isr_irq1_stub:
    pushad
    call irq1_handler
    popad
    iretd

.global isr_irq_spurious
isr_irq_spurious:
    pushad
    mov al, 0x20
    out 0x20, al
    popad
    iretd
"#
);

#[no_mangle]
extern "C" fn irq0_handler() {
    unsafe {
        IRQ0_TICKS = IRQ0_TICKS.wrapping_add(1);
        outb(0x20, 0x20); // EOI to master PIC
    }
}

#[no_mangle]
extern "C" fn irq1_handler() {
    unsafe {
        let status = inb(0x64);
        if (status & 0x01) != 0 {
            let sc = inb(0x60);
            // Ignore AUX (PS/2 mouse) bytes
            if (status & 0x20) == 0 {
                let next = (KBD_HEAD + 1) % KBD_BUF_SIZE;
                if next != KBD_TAIL {
                    KBD_BUF[KBD_HEAD] = sc;
                    KBD_HEAD = next;
                }
            }
        }
        outb(0x20, 0x20); // EOI to master PIC
    }
}

fn pic_remap(offset1: u8, offset2: u8) {
    unsafe {
        outb(0x20, 0x11);
        io_wait();
        outb(0xA0, 0x11);
        io_wait();
        outb(0x21, offset1);
        io_wait();
        outb(0xA1, offset2);
        io_wait();
        outb(0x21, 4);
        io_wait();
        outb(0xA1, 2);
        io_wait();
        outb(0x21, 0x01);
        io_wait();
        outb(0xA1, 0x01);
        io_wait();
    }
}

fn load_pm_idt() {
    unsafe {
        let idtr = Idtr {
            limit: (core::mem::size_of::<[IdtEntry; IDT_LEN]>() - 1) as u16,
            base: core::ptr::addr_of!(IDT) as u32,
        };
        asm!("lidt [{0}]", in(reg) &idtr, options(readonly, nostack));
    }
}

fn load_rm_ivt() {
    unsafe {
        let idtr = Idtr {
            limit: 0x03FF,
            base: 0x0000,
        };
        asm!("lidt [{0}]", in(reg) &idtr, options(readonly, nostack));
    }
}

pub fn init() {
    unsafe {
        for i in 0..32 {
            IDT[i].set(isr_exc_stub as *const () as usize);
        }
        for i in 32..IDT_LEN {
            IDT[i].set(isr_irq_spurious as *const () as usize);
        }
        IDT[32].set(isr_irq0_stub as *const () as usize);
        IDT[33].set(isr_irq1_stub as *const () as usize);

        pic_remap(0x20, 0x28);
        // Unmask IRQ0 (timer) and IRQ1 (keyboard) only
        outb(0x21, 0xFC);
        outb(0xA1, 0xFF);

        // Drain any stale PS/2 byte before enabling IRQs
        while (inb(0x64) & 0x01) != 0 {
            let _ = inb(0x60);
        }

        load_pm_idt();
        ENABLED = true;
        asm!("sti", options(nomem, nostack));
    }
}

/// Temporarily restore real-mode IVT and BIOS PIC mapping before calling BIOS INT 13h.
pub fn suspend_for_bios() {
    unsafe {
        if !ENABLED {
            return;
        }
        asm!("cli", options(nomem, nostack));
        pic_remap(0x08, 0x70);
        outb(0x21, 0x00);
        outb(0xA1, 0x00);
        load_rm_ivt();
    }
}

/// Restore protected-mode IDT and PIC mapping after returning from BIOS INT 13h.
pub fn resume_after_bios() {
    unsafe {
        if !ENABLED {
            return;
        }
        asm!("cli", options(nomem, nostack));
        pic_remap(0x20, 0x28);
        outb(0x21, 0xFC);
        outb(0xA1, 0xFF);
        load_pm_idt();
        asm!("sti", options(nomem, nostack));
    }
}

pub fn is_enabled() -> bool {
    unsafe { ENABLED }
}

pub fn irq0_ticks() -> u32 {
    unsafe { IRQ0_TICKS }
}

pub fn pop_scancode() -> Option<u8> {
    unsafe {
        if KBD_TAIL == KBD_HEAD {
            return None;
        }
        let sc = KBD_BUF[KBD_TAIL];
        KBD_TAIL = (KBD_TAIL + 1) % KBD_BUF_SIZE;
        Some(sc)
    }
}

#[inline(always)]
pub fn idle_hlt() {
    unsafe {
        asm!("hlt", options(nomem, nostack));
    }
}
