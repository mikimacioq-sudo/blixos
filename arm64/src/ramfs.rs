//! BlixFS — compact RAM filesystem for Blix OS ARM64 (16 files x 512 B).

pub const MAX_FILES: usize = 16;
pub const MAX_NAME: usize = 16;
pub const MAX_DATA: usize = 512;

#[derive(Copy, Clone)]
pub struct FileEntry {
    pub used: bool,
    pub name_len: u8,
    pub size: u16,
    pub name: [u8; MAX_NAME],
    pub data: [u8; MAX_DATA],
}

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

fn valid_name(name: &[u8]) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name.iter().all(|&b| (0x21..=0x7E).contains(&b) && b != b'/' && b != b'\\')
}

fn find_index(name: &[u8]) -> Option<usize> {
    let fs = fs_ref();
    for i in 0..MAX_FILES {
        let f = &fs.files[i];
        if f.used && f.name_len as usize == name.len() && &f.name[..name.len()] == name {
            return Some(i);
        }
    }
    None
}

pub fn init_defaults() {
    let _ = write_file(
        b"readme.txt",
        b"Witaj w Blix OS ARM64 (AArch64)!\n\
System tekstowy napisany w Rust no_std.\n\
Wpisz 'help' po liste komend i 'games' po gry.\n",
    );
    let _ = write_file(
        b"info.txt",
        b"Arch: AArch64 (ARMv8-A, QEMU virt)\n\
UART: PL011 @ 0x09000000\n\
RAM base: 0x40000000\n\
FS: BlixFS (16 x 512 B)\n",
    );
    let _ = write_file(
        b"demo.blx",
        b"# Skrypt demo Blix OS ARM64\n\
banner BLIX ARM64\n\
sysinfo\n\
calc (12+8)*3\n\
echo Gotowe!\n",
    );
}

pub fn touch(name: &[u8]) -> Result<(), FsError> {
    if !valid_name(name) {
        return Err(FsError::BadName);
    }
    if find_index(name).is_some() {
        return Ok(());
    }
    let fs = fs_mut();
    for f in &mut fs.files {
        if !f.used {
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
    let mut buf = [0u8; MAX_DATA];
    let mut pos = read_into(name, &mut buf).unwrap_or(0);
    let need_nl = pos > 0 && buf[pos - 1] != b'\n';
    if pos + line.len() + usize::from(need_nl) + 1 > MAX_DATA {
        return Err(FsError::TooLarge);
    }
    if need_nl {
        buf[pos] = b'\n';
        pos += 1;
    }
    buf[pos..pos + line.len()].copy_from_slice(line);
    pos += line.len();
    buf[pos] = b'\n';
    pos += 1;
    write_file(name, &buf[..pos])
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
    for f in &fs_ref().files {
        if f.used {
            cb(&f.name[..f.name_len as usize], f.size as usize);
        }
    }
}

pub fn stats() -> (usize, usize) {
    let mut files = 0usize;
    let mut bytes = 0usize;
    for f in &fs_ref().files {
        if f.used {
            files += 1;
            bytes += f.size as usize;
        }
    }
    (files, bytes)
}
