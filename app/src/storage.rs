//! Only our development directory is touched. No savedata API or system paths.
use crate::{clock, emit};
use alloc::{format, vec, vec::Vec};
use core::ffi::CStr;
use farcraft::{
    play::Game,
    save::{self, Error, Snapshot},
    terrain::Terrain,
};
use psp::sys::*;

struct Store {
    device: &'static CStr,
    root: &'static CStr,
    files: [&'static CStr; 2],
}
const INTERNAL: Store = Store {
    device: c"ef0:",
    root: c"ef0:/PSP/FARCRAFT_DEV",
    files: [
        c"ef0:/PSP/FARCRAFT_DEV/A.FCS",
        c"ef0:/PSP/FARCRAFT_DEV/B.FCS",
    ],
};
const STICK: Store = Store {
    device: c"ms0:",
    root: c"ms0:/PSP/FARCRAFT_DEV",
    files: [
        c"ms0:/PSP/FARCRAFT_DEV/A.FCS",
        c"ms0:/PSP/FARCRAFT_DEV/B.FCS",
    ],
};

unsafe fn directory(path: &CStr) -> bool {
    let f = sceIoDopen(path.as_ptr().cast());
    f.0 >= 0 && sceIoDclose(f) >= 0
}
unsafe fn open(create: bool) -> Result<Store, Error> {
    let s = if directory(c"ef0:/PSP") {
        INTERNAL
    } else {
        STICK
    };
    if !directory(s.root) {
        if !create {
            return Err(Error::Empty);
        }
        if sceIoMkdir(s.root.as_ptr().cast(), 0o700) < 0 {
            return Err(Error::Io);
        }
    }
    Ok(s)
}
unsafe fn read(path: &CStr) -> Result<Option<Vec<u8>>, Error> {
    let fd = sceIoOpen(path.as_ptr().cast(), IoOpenFlags::RD_ONLY, 0);
    if fd.0 as u32 == 0x80010002 {
        return Ok(None);
    }
    if fd.0 < 0 {
        return Err(Error::Io);
    }
    let result = (|| {
        let n = sceIoLseek(fd, 0, IoWhence::End);
        if n < 0 {
            return Err(Error::Io);
        }
        if n > save::MAX_BYTES as i64 {
            // An unreadable tag protects this slot but lets the other one load.
            return Ok(Some(Vec::new()));
        }
        if sceIoLseek(fd, 0, IoWhence::Set) != 0 {
            return Err(Error::Io);
        }
        let mut v = vec![0u8; n as usize];
        let mut at = 0;
        while at < v.len() {
            let n = sceIoRead(fd, v[at..].as_mut_ptr().cast(), (v.len() - at) as u32);
            if n <= 0 {
                return Err(Error::Io);
            }
            at += n as usize;
        }
        Ok(Some(v))
    })();
    if sceIoClose(fd) < 0 {
        return Err(Error::Io);
    }
    result
}
pub unsafe fn load() -> Result<(Snapshot, bool), Error> {
    let s = open(false)?;
    let slots = [read(s.files[0])?, read(s.files[1])?];
    let (_, snapshot, recovered) = save::newest(slots.each_ref().map(|s| s.as_deref()))?;
    Ok((snapshot, recovered))
}
pub unsafe fn write(g: &Game) -> Result<u32, Error> {
    let s = open(true)?;
    let slots = [read(s.files[0])?, read(s.files[1])?];
    let (i, seq) = save::destination(slots.each_ref().map(|s| s.as_deref()))?;
    let flags = IoOpenFlags::WR_ONLY
        | if slots[i].is_none() {
            IoOpenFlags::CREAT | IoOpenFlags::EXCL
        } else {
            IoOpenFlags::TRUNC
        };
    drop(slots);
    let bytes = save::encode(g, seq);
    // Check state before opening an older generation for truncation.
    save::decode(&bytes)?;
    let path = s.files[i];
    let fd = sceIoOpen(path.as_ptr().cast(), flags, 0o600);
    if fd.0 < 0 {
        return Err(Error::Io);
    }
    let mut at = 0;
    while at < bytes.len() {
        let n = sceIoWrite(fd, bytes[at..].as_ptr().cast(), bytes.len() - at);
        if n <= 0 {
            break;
        }
        at += n as usize;
    }
    if sceIoClose(fd) < 0
        || at != bytes.len()
        || sceIoSync(s.device.as_ptr().cast(), 0) < 0
        || read(path)?.as_deref() != Some(bytes.as_slice())
    {
        return Err(Error::Io);
    }
    Ok(seq)
}
pub fn message(e: Error) -> &'static str {
    match e {
        Error::Empty => "NO SAVE FOUND\0",
        Error::Version => "UNKNOWN SAVE VERSION\0",
        Error::Invalid => "INVALID SAVE\0",
        Error::Io => "STORAGE ERROR\0",
        Error::Protected => "SLOT PROTECTED\0",
    }
}
// Executed only in the separate PPSSPP storage test binary.
pub unsafe fn probe() {
    if !directory(c"ms0:/FC_TEST_ONLY") || directory(c"ef0:/PSP") {
        return;
    }
    let mut game = Game::new(Terrain::classic(7));
    let now = clock();
    match load() {
        Ok((s, recovered)) => {
            emit(&format!(
                "FC LOAD {} {} {} {}\n",
                s.sequence,
                recovered as u8,
                s.edits.0.len(),
                clock().wrapping_sub(now)
            ));
            s.restore(&mut game);
        }
        Err(e) => emit(&format!("FC LOAD {e:?}\n")),
    }
    let count = env!("FC_SEED")
        .parse::<usize>()
        .unwrap()
        .min(farcraft::edit::MAX_EDITS);
    for x in game.edits.0.len()..count {
        game.edits.set(game.terrain, [x as i32 - 1, 94, -16], 10);
    }
    game.player.sensitivity = game.player.sensitivity % 6 + 1;
    let now = clock();
    let res = write(&game);
    emit(&format!("FC WRITE {res:?} {}\n", clock().wrapping_sub(now)));
}
