//! BlixFS — ultra-compact fixed-size RAM filesystem with persistent disk save/load.
//! Placed in the `.ramfs` section (0x0800..0x2C00) and zero-initialized at boot.
//! On-disk image starts at LBA 160 (0x14000 in blix-os.img):
//!   [0..8]   magic    = "BLIXFS01"
//!   [8..12]  checksum = FNV-1a 32-bit over the 8512-byte RamFs image
//!   [12..16] reserved = 0
//!   [16..8528] raw RamFs bytes (17 sectors total = 8704 bytes)

use crate::boot;

pub const MAX_FILES: usize = 16;
pub const MAX_NAME: usize = 16;
pub const MAX_DATA: usize = 512;

pub const DISK_LBA_START: u16 = 160;
pub const DISK_SECTORS: usize = 17;
const HEADER_SIZE: usize = 16;
const MAGIC: &[u8; 8] = b"BLIXFS01";
const BOUNCE_BUF: *mut u8 = 0x0580 as *mut u8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FileEntry {
    pub used: bool,
    pub name_len: u8,
    pub size: u16,
    pub name: [u8; MAX_NAME],
    pub data: [u8; MAX_DATA],
}

#[repr(C)]
pub struct RamFs {
    pub files: [FileEntry; MAX_FILES],
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum FsError {
    BadName,
    Full,
    NotFound,
    TooLarge,
}

#[link_section = ".ramfs"]
static mut FS: RamFs = RamFs {
    files: [FileEntry {
        used: false,
        name_len: 0,
        size: 0,
        name: [0; MAX_NAME],
        data: [0; MAX_DATA],
    }; MAX_FILES],
};

fn fs_mut() -> &'static mut RamFs {
    unsafe { &mut *core::ptr::addr_of_mut!(FS) }
}

fn fs_ref() -> &'static RamFs {
    unsafe { &*core::ptr::addr_of!(FS) }
}

fn name_eq(entry: &FileEntry, name: &[u8]) -> bool {
    if !entry.used || entry.name_len as usize != name.len() {
        return false;
    }
    for i in 0..name.len() {
        if entry.name[i] != name[i] {
            return false;
        }
    }
    true
}

fn valid_name(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > MAX_NAME {
        return false;
    }
    for &b in name {
        if !(0x21..=0x7E).contains(&b) || b == b'/' || b == b'\\' {
            return false;
        }
    }
    true
}

fn find_index(name: &[u8]) -> Option<usize> {
    let fs = fs_ref();
    for i in 0..MAX_FILES {
        if name_eq(&fs.files[i], name) {
            return Some(i);
        }
    }
    None
}

fn clear_fs() {
    let ptr = core::ptr::addr_of_mut!(FS) as *mut u8;
    let len = core::mem::size_of::<RamFs>();
    unsafe {
        for i in 0..len {
            *ptr.add(i) = 0;
        }
    }
}

fn fnv1a_32(data: &[u8]) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for &b in data {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

pub fn init_defaults() {
    clear_fs();
    let _ = write_file(
        b"readme.txt",
        b"Witaj w Blix OS 0.1!\n\
System tekstowy w 64 KB RAM.\n\
Wpisz 'help' po liste komend.\n\
Uzyj 'edit plik', 'save' i 'run plik.blx'.\n",
    );
    let _ = write_file(
        b"info.txt",
        b"Arch: x86 MBR -> 32-bit flat PM\n\
RAM: 64 KB (0x0000 - 0xFFFF)\n\
FS: BlixFS 16x512 B (LBA 160)\n\
Kernel: Rust no_std\n",
    );
    let _ = write_file(
        b"demo.blx",
        b"# Skrypt demo Blix OS\n\
color cyan\n\
banner BLIX DEMO\n\
beep 523 100\n\
beep 659 100\n\
beep 784 150\n\
time\n\
color gray\n\
echo Gotowe! Mozesz edytowac: edit demo.blx\n",
    );
}

/// Try loading BlixFS from disk LBA 64..80. Returns true if a valid saved FS was found.
pub fn load_from_disk() -> Result<bool, u8> {
    let fs_len = core::mem::size_of::<RamFs>();
    let mut header = [0u8; HEADER_SIZE];

    // Read sector 0 (header + first 496 bytes of RamFs)
    let rc = boot::disk_io(0x02, DISK_LBA_START, 1, BOUNCE_BUF as u16);
    if rc != 0 {
        return Err(rc);
    }
    unsafe {
        for i in 0..HEADER_SIZE {
            header[i] = *BOUNCE_BUF.add(i);
        }
    }
    if &header[0..8] != MAGIC {
        return Ok(false);
    }
    let expected_crc = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);

    let dst = core::ptr::addr_of_mut!(FS) as *mut u8;
    let first_chunk = (512 - HEADER_SIZE).min(fs_len);
    unsafe {
        for i in 0..first_chunk {
            *dst.add(i) = *BOUNCE_BUF.add(HEADER_SIZE + i);
        }
    }
    let mut copied = first_chunk;

    for s in 1..DISK_SECTORS {
        if copied >= fs_len {
            break;
        }
        let rc = boot::disk_io(0x02, DISK_LBA_START + s as u16, 1, BOUNCE_BUF as u16);
        if rc != 0 {
            clear_fs();
            return Err(rc);
        }
        let chunk = (fs_len - copied).min(512);
        unsafe {
            for i in 0..chunk {
                *dst.add(copied + i) = *BOUNCE_BUF.add(i);
            }
        }
        copied += chunk;
    }

    let raw = unsafe { core::slice::from_raw_parts(dst, fs_len) };
    if fnv1a_32(raw) != expected_crc {
        clear_fs();
        return Ok(false);
    }

    // Sanitize loaded metadata defensively
    let fs = fs_mut();
    for f in &mut fs.files {
        if f.used {
            if f.name_len == 0 || f.name_len as usize > MAX_NAME || f.size as usize > MAX_DATA {
                f.used = false;
                f.name_len = 0;
                f.size = 0;
            }
        }
    }
    Ok(true)
}

/// Save entire BlixFS persistently to disk LBA 64..80 via BIOS INT 13h.
pub fn save_to_disk() -> Result<(), u8> {
    let fs_len = core::mem::size_of::<RamFs>();
    let src = core::ptr::addr_of!(FS) as *const u8;
    let raw = unsafe { core::slice::from_raw_parts(src, fs_len) };
    let crc = fnv1a_32(raw).to_le_bytes();

    // Sector 0: header + first 496 bytes
    unsafe {
        for i in 0..512 {
            *BOUNCE_BUF.add(i) = 0;
        }
        for i in 0..8 {
            *BOUNCE_BUF.add(i) = MAGIC[i];
        }
        for i in 0..4 {
            *BOUNCE_BUF.add(8 + i) = crc[i];
        }
        let first_chunk = (512 - HEADER_SIZE).min(fs_len);
        for i in 0..first_chunk {
            *BOUNCE_BUF.add(HEADER_SIZE + i) = *src.add(i);
        }
    }
    let rc = boot::disk_io(0x03, DISK_LBA_START, 1, BOUNCE_BUF as u16);
    if rc != 0 {
        return Err(rc);
    }

    let mut written = (512 - HEADER_SIZE).min(fs_len);
    for s in 1..DISK_SECTORS {
        if written >= fs_len {
            break;
        }
        let chunk = (fs_len - written).min(512);
        unsafe {
            for i in 0..chunk {
                *BOUNCE_BUF.add(i) = *src.add(written + i);
            }
            for i in chunk..512 {
                *BOUNCE_BUF.add(i) = 0;
            }
        }
        let rc = boot::disk_io(0x03, DISK_LBA_START + s as u16, 1, BOUNCE_BUF as u16);
        if rc != 0 {
            return Err(rc);
        }
        written += chunk;
    }
    Ok(())
}

pub fn touch(name: &[u8]) -> Result<(), FsError> {
    if !valid_name(name) {
        return Err(FsError::BadName);
    }
    if find_index(name).is_some() {
        return Ok(());
    }
    let fs = fs_mut();
    for i in 0..MAX_FILES {
        if !fs.files[i].used {
            let f = &mut fs.files[i];
            f.used = true;
            f.name_len = name.len() as u8;
            f.size = 0;
            f.name = [0; MAX_NAME];
            f.name[..name.len()].copy_from_slice(name);
            return Ok(());
        }
    }
    Err(FsError::Full)
}

pub fn write_file(name: &[u8], content: &[u8]) -> Result<(), FsError> {
    if !valid_name(name) {
        return Err(FsError::BadName);
    }
    if content.len() > MAX_DATA {
        return Err(FsError::TooLarge);
    }
    let idx = if let Some(i) = find_index(name) {
        i
    } else {
        touch(name)?;
        find_index(name).ok_or(FsError::Full)?
    };
    let f = &mut fs_mut().files[idx];
    f.data[..content.len()].copy_from_slice(content);
    f.size = content.len() as u16;
    Ok(())
}

pub fn append_line(name: &[u8], line: &[u8]) -> Result<(), FsError> {
    if !valid_name(name) {
        return Err(FsError::BadName);
    }
    // Check size BEFORE creating a new file so we never leave an empty orphan entry
    if let Some(idx) = find_index(name) {
        let f = &mut fs_mut().files[idx];
        let cur = f.size as usize;
        let need_nl = cur > 0 && f.data[cur - 1] != b'\n';
        let extra = line.len() + if need_nl { 1 } else { 0 } + 1;
        if cur + extra > MAX_DATA {
            return Err(FsError::TooLarge);
        }
        let mut pos = cur;
        if need_nl {
            f.data[pos] = b'\n';
            pos += 1;
        }
        f.data[pos..pos + line.len()].copy_from_slice(line);
        pos += line.len();
        f.data[pos] = b'\n';
        pos += 1;
        f.size = pos as u16;
        Ok(())
    } else {
        if line.len() + 1 > MAX_DATA {
            return Err(FsError::TooLarge);
        }
        touch(name)?;
        let idx = find_index(name).ok_or(FsError::Full)?;
        let f = &mut fs_mut().files[idx];
        f.data[..line.len()].copy_from_slice(line);
        f.data[line.len()] = b'\n';
        f.size = (line.len() + 1) as u16;
        Ok(())
    }
}

pub fn read_file(name: &[u8]) -> Option<&'static [u8]> {
    let idx = find_index(name)?;
    let f = &fs_ref().files[idx];
    Some(&f.data[..f.size as usize])
}

pub fn read_into(name: &[u8], dst: &mut [u8; MAX_DATA]) -> Option<usize> {
    let data = read_file(name)?;
    let n = data.len().min(MAX_DATA);
    dst[..n].copy_from_slice(&data[..n]);
    Some(n)
}

pub fn remove(name: &[u8]) -> Result<(), FsError> {
    let idx = find_index(name).ok_or(FsError::NotFound)?;
    let f = &mut fs_mut().files[idx];
    f.used = false;
    f.name_len = 0;
    f.size = 0;
    f.name = [0; MAX_NAME];
    Ok(())
}

pub fn for_each_file<F: FnMut(&[u8], usize)>(mut cb: F) {
    let fs = fs_ref();
    for i in 0..MAX_FILES {
        if fs.files[i].used {
            let f = &fs.files[i];
            cb(&f.name[..f.name_len as usize], f.size as usize);
        }
    }
}

pub struct FsStats {
    pub files_used: usize,
    pub bytes_used: usize,
    pub bytes_capacity: usize,
}

pub fn stats() -> FsStats {
    let fs = fs_ref();
    let mut files_used = 0;
    let mut bytes_used = 0;
    for i in 0..MAX_FILES {
        if fs.files[i].used {
            files_used += 1;
            bytes_used += fs.files[i].size as usize;
        }
    }
    FsStats {
        files_used,
        bytes_used,
        bytes_capacity: MAX_FILES * MAX_DATA,
    }
}
