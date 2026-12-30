//! Only our development directory is touched. No savedata API or system paths.
use crate::{clock, emit};
use alloc::{format, vec, vec::Vec};
use core::ffi::CStr;
use farcraft::{
    play::Game,
    save::{self, Error, LoadState, Plan, Revision, Snapshot},
    terrain::Terrain,
};
use psp::sys::*;

struct Store {
    device: &'static CStr,
    root: &'static CStr,
    files: [&'static CStr; 2],
}
#[cfg(not(any(
    feature = "play-preview",
    feature = "play-cycle",
    feature = "play-timing"
)))]
const INTERNAL: Store = Store {
    device: c"ef0:",
    root: c"ef0:/PSP/FARCRAFT_DEV",
    files: [
        c"ef0:/PSP/FARCRAFT_DEV/A.FCS",
        c"ef0:/PSP/FARCRAFT_DEV/B.FCS",
    ],
};
#[cfg(not(any(
    feature = "play-preview",
    feature = "play-cycle",
    feature = "play-timing"
)))]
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
#[cfg(not(any(
    feature = "play-preview",
    feature = "play-cycle",
    feature = "play-timing"
)))]
unsafe fn select_store(world: usize) -> Result<Store, Error> {
    let mut s = if directory(c"ef0:/PSP") {
        INTERNAL
    } else {
        STICK
    };
    let internal = s.device == INTERNAL.device;
    s.files = match (internal, world) {
        (_, 0) => s.files,
        (true, 1) => [
            c"ef0:/PSP/FARCRAFT_DEV/C.FCS",
            c"ef0:/PSP/FARCRAFT_DEV/D.FCS",
        ],
        (true, 2) => [
            c"ef0:/PSP/FARCRAFT_DEV/E.FCS",
            c"ef0:/PSP/FARCRAFT_DEV/F.FCS",
        ],
        (false, 1) => [
            c"ms0:/PSP/FARCRAFT_DEV/C.FCS",
            c"ms0:/PSP/FARCRAFT_DEV/D.FCS",
        ],
        (false, 2) => [
            c"ms0:/PSP/FARCRAFT_DEV/E.FCS",
            c"ms0:/PSP/FARCRAFT_DEV/F.FCS",
        ],
        _ => return Err(Error::Protected),
    };
    Ok(s)
}

#[cfg(any(
    feature = "play-preview",
    feature = "play-cycle",
    feature = "play-timing"
))]
unsafe fn select_store(world: usize) -> Result<Store, Error> {
    // Keep even read-only probes away from the normal save generations.
    let files = match world {
        0 => [
            c"ms0:/PSP/FARCRAFT_PREVIEW/A.FCS",
            c"ms0:/PSP/FARCRAFT_PREVIEW/B.FCS",
        ],
        1 => [
            c"ms0:/PSP/FARCRAFT_PREVIEW/C.FCS",
            c"ms0:/PSP/FARCRAFT_PREVIEW/D.FCS",
        ],
        2 => [
            c"ms0:/PSP/FARCRAFT_PREVIEW/E.FCS",
            c"ms0:/PSP/FARCRAFT_PREVIEW/F.FCS",
        ],
        _ => return Err(Error::Protected),
    };
    Ok(Store {
        device: c"ms0:",
        root: c"ms0:/PSP/FARCRAFT_PREVIEW",
        files,
    })
}

unsafe fn open(create: bool, world: usize) -> Result<Store, Error> {
    let s = select_store(world)?;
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
    read_bounded(path, save::MAX_BYTES)
}

#[cfg(feature = "local-tiles")]
pub unsafe fn terrain_tiles(atlas: &mut [u8; farcraft::voxel::BYTES]) {
    use farcraft::voxel::tiles;
    if env!("PV_LINK") != "0" {
        return;
    }
    let path = c"ms0:/PSP/FARCRAFT_PREVIEW/TERRAIN.FCT";
    let status = match read_bounded(path, tiles::MAX_BYTES) {
        Ok(None) => "FC TILES DEFAULT\n",
        Ok(Some(data)) if tiles::apply(&data, atlas) => "FC TILES LOCAL\n",
        _ => "FC TILES INVALID\n",
    };
    emit(status);
}

unsafe fn read_bounded(path: &CStr, limit: usize) -> Result<Option<Vec<u8>>, Error> {
    let fd = sceIoOpen(path.as_ptr().cast(), IoOpenFlags::RD_ONLY, 0);
    if fd.0 as u32 == 0x80010002 {
        // PPSSPP also reports file-not-found for an existing directory.
        // Never offer such a path as a vacant generation.
        if directory(path) {
            return Err(Error::Io);
        }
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
        if n > limit as i64 {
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
pub unsafe fn vacant(world: usize) -> Result<(), Error> {
    let s = match open(false, world) {
        Err(Error::Empty) => return Ok(()),
        other => other?,
    };
    for file in s.files {
        if read(file)?.is_some() {
            return Err(Error::Protected);
        }
    }
    Ok(())
}
pub unsafe fn load(
    world: usize,
    choice: Option<save::Choice>,
) -> Result<(Snapshot, LoadState, Revision), Error> {
    let s = open(false, world)?;
    let slots = s.files.map(|file| read(file));
    save::resume(
        slots
            .each_ref()
            .map(|slot| slot.as_ref().map(|v| v.as_deref()).map_err(|e| *e)),
        choice,
    )
}
pub enum Outcome {
    Saved(Revision),
    Confirm(Revision),
}
pub unsafe fn write(g: &Game, expected: Option<Revision>) -> Result<Outcome, Error> {
    if g.save_target == g.world && expected.is_some_and(Revision::copy_only) {
        return Err(Error::Protected);
    }
    let s = open(true, g.save_target)?;
    let slots = [read(s.files[0])?, read(s.files[1])?];
    let (i, seq) = match save::plan(
        slots.each_ref().map(|s| s.as_deref()),
        g.save_target == g.world,
        expected,
    )? {
        Plan::Write(i, seq) => (i, seq),
        Plan::Confirm(stamp) => return Ok(Outcome::Confirm(stamp)),
    };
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
    Ok(Outcome::Saved(Revision::from_verified(&bytes)?))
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
    emit(&format!("FC LIMIT {}\n", save::MAX_BYTES));
    let mut game = Game::new(Terrain::classic(7));
    let now = clock();
    let mut revision = None;
    match load(0, None) {
        Ok((s, state, stamp)) => {
            revision = Some(stamp);
            if let LoadState::Recovered(error) = state {
                emit(&format!("FC RECOVERY {error:?}\n"));
            }
            emit(&format!(
                "FC LOAD {} {} {} {}\n",
                s.sequence,
                match state {
                    LoadState::Clean => 0,
                    LoadState::Recovered(_) => 1,
                    LoadState::Conflict(_) => 2,
                },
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
    let res = write(&game, revision).and_then(|result| match result {
        Outcome::Saved(revision) => Ok(revision.sequence),
        Outcome::Confirm(_) => Err(Error::Protected),
    });
    emit(&format!("FC WRITE {res:?} {}\n", clock().wrapping_sub(now)));
}
