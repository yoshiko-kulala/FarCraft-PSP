use crate::{
    game::label,
    graphics as ge,
    sky::{self, rect},
};
use alloc::string::String;
use core::fmt::Write;
use farcraft::{
    camera,
    inventory::{COMPASS, NAMES},
    life::Craft,
    play::{Game, Notice},
    simulation::Mode,
};
use psp::sys::*;
const INK: u32 = 0xff302116;
const MINT: u32 = 0xffafea67;
const SUN: u32 = 0xff80dcff;
const PANEL: u32 = 0xff453222;

pub unsafe fn loading(status: &str) {
    ge::begin(0xffecd6ac, camera::model(1., [0.; 3]));
    sky::sky(0.24, 0.12, 0xffecd6ac);
    sceGuDisable(GuState::DepthTest);
    sceGuDepthMask(1);
    for i in 0..60i32 {
        let h = 18 + (16 - (i - 12).abs()).max(0) * 4 + (11 - (i - 46).abs()).max(0) * 5;
        rect(8 * i, 192 - h, 8, h, 0xffad9881);
        let h = 8 + (14 - (i - 3).abs()).max(0) * 5 + (16 - (i - 51).abs()).max(0) * 4;
        rect(8 * i, 192 - h, 8, h, 0xff85633b);
    }
    rect(0, 192, 480, 80, INK);
    rect(0, 192, 480, 3, MINT);
    // Hand-drawn five-row wordmark.
    let letters = [
        [31, 16, 30, 16, 16],
        [14, 17, 31, 17, 17],
        [30, 17, 30, 20, 18],
        [15, 16, 16, 16, 15],
        [30, 17, 30, 20, 18],
        [14, 17, 31, 17, 17],
        [31, 16, 30, 16, 16],
        [31, 4, 4, 4, 4],
    ];
    for (dx, dy, color) in [(2, 3, INK), (0, 0, 0xfff2fcff)] {
        for (i, glyph) in letters.iter().enumerate() {
            for (j, bits) in glyph.iter().enumerate() {
                for k in 0..5 {
                    if bits & (16 >> k) != 0 {
                        let x = 99 + 36 * i as i32 + 6 * k;
                        let y = 69 + j as i32 * 6;
                        rect(x + dx, y + dy, 6, 6, color);
                    }
                }
            }
        }
    }
    rect(162, 115, 156, 18, INK);
    sceGuDepthMask(0);
    sceGuEnable(GuState::DepthTest);
    sceGuFinish();
    ge::wait();
    label(176, 120, "TIDEGLASS  / PSP\0");
    label(24, 226, status);
    label(352, 226, "FARCRAFT PSP\0");
    sceDisplayWaitVblankStart();
    sceGuSwapBuffers();
}

pub unsafe fn islands(lobby: &farcraft::rooms::Lobby, line: &mut String) {
    ge::begin(0xffecd6ac, camera::model(1., [0.; 3]));
    sky::sky(0.24, 0.12, 0xffecd6ac);
    sceGuDisable(GuState::DepthTest);
    sceGuDepthMask(1);
    rect(45, 28, 390, 214, INK);
    rect(45, 28, 390, 3, MINT);
    rect(65, 70, 350, 115, PANEL);
    if lobby.current().is_some() {
        let top = 74 + lobby.index() as i32 * 27;
        rect(69, top, 342, 26, 0xff664630);
        rect(69, top, 4, 26, SUN);
    }
    rect(65, 198, 350, 1, 0xff5d4532);
    sceGuDepthMask(0);
    sceGuEnable(GuState::DepthTest);
    sceGuFinish();
    ge::wait();
    label(69, 47, "NEARBY ISLANDS\0");
    label(313, 47, "PLAYERS\0");
    for (i, r) in lobby.entries().iter().enumerate() {
        line.clear();
        let y = 83 + i as i32 * 27;
        if r.number == 0 {
            label(88, y, "ISLE    CLASSIC\0");
        } else {
            write!(line, "ISLE    {}\0", r.number).unwrap();
            label(88, y, line);
            line.clear();
            write!(
                line,
                "{}/4  {}\0",
                r.players,
                if r.full() { "FULL" } else { "" }
            )
            .unwrap();
            label(316, y, line);
        }
    }
    if lobby.current().is_none() {
        label(88, 83, "SEARCHING...\0");
    } else {
        label(68, 213, "UP/DOWN    X JOIN\0");
    }
    label(313, 213, "START BACK\0");
    sceDisplayWaitVblankStart();
    sceGuSwapBuffers();
}

pub unsafe fn menu(g: &Game) {
    rect(20, 20, 440, 232, INK);
    rect(20, 20, 440, 3, MINT);
    rect(32, 60 + g.selected as i32 * 20, 192, 18, 0xff664630);
    rect(32, 60 + g.selected as i32 * 20, 4, 18, SUN);
    rect(236, 34, 212, 166, PANEL);
    rect(236, 34, 3, 25, if g.selected == 5 { SUN } else { MINT });
    rect(32, 210, 416, 1, 0xff5d4532);
    for (i, h) in [6, 11, 16, 9].into_iter().enumerate() {
        rect(
            36 + 5 * i as i32,
            50 - h,
            4,
            h,
            if i == 2 { SUN } else { MINT },
        );
    }
}
pub unsafe fn text(g: &Game, line: &mut String) {
    label(66, 39, "FARCRAFT PSP\0");
    label(48, 65, "RESUME\0");
    label(
        48,
        85,
        if g.rider().is_some() {
            "LEAVE CART\0"
        } else if !g.bag.creative {
            "SURVIVAL\0"
        } else if g.player.mode == Mode::Walk {
            "FREE FLIGHT\0"
        } else {
            "WALK\0"
        },
    );
    line.clear();
    write!(line, "LOOK SPEED   < {} >\0", g.player.sensitivity).unwrap();
    label(48, 105, line);
    line.clear();
    let verb = if g.save_target == g.world {
        "SAVE WORLD"
    } else {
        "SAVE COPY "
    };
    write!(line, "{verb} < {} >\0", g.save_target + 1).unwrap();
    label(48, 125, line);
    line.clear();
    write!(line, "WORLD      < {} >\0", g.target + 1).unwrap();
    label(48, 145, line);
    label(48, 165, "FLIGHT TEST    5 S\0");
    label(48, 185, "EXIT\0");
    if let Some(Notice::Choose(records)) = g.notice {
        label(252, 43, "SAVE CONFLICT\0");
        for (i, record) in records.iter().enumerate() {
            let y = 67 + 53 * i as i32;
            let file = (b'A' + (2 * g.target + i) as u8) as char;
            let key = if i == 0 { 'X' } else { 'R' };
            line.clear();
            write!(line, "{key}   LOAD {file}.FCS\0").unwrap();
            label(252, y, line);
            line.clear();
            write!(line, "    SEED {}\0", record.seed).unwrap();
            label(252, y + 15, line);
            line.clear();
            write!(line, "    TICK {}\0", record.ticks).unwrap();
            label(252, y + 30, line);
        }
        label(252, 181, "SAVE TO EMPTY SLOT\0");
    } else if let Some(Notice::Trial(t)) = g.notice {
        label(252, 43, "FLIGHT REPORT\0");
        line.clear();
        write!(line,"AVG  {}.{} FPS\n\n1%   {}.{} FPS\n\nP99  {}.{} MS\n\nGAPS {}    LOD {}\n\nMESH {} KIB\0",
            t.tenths/10,t.tenths%10,t.low_tenths/10,t.low_tenths%10,t.p99_us/1000,t.p99_us/100%10,t.missing,t.fallback,t.mesh_kib).unwrap();
        label(252, 72, line);
    } else {
        let (title,body)=match g.selected{
            0|1 if g.rider().is_some()=>("CART\0","FACE KEYS   LOOK\nUP          GET OUT\n\nLEAVE CART BEFORE\nCHANGING PLAY STYLE\0"),
            1=>("PLAY STYLE\0",if g.bag.creative {"CREATIVE\n\nTRIANGLE   SURVIVAL\nX   FLIGHT / WALK\0"}else{"SURVIVAL\n\nTRIANGLE   CREATIVE\nX   RESUME\0"}),
            2=>("CAMERA\0", if g.bag.invert {"TRIANGLE  INVERT Y\n\nY INVERTED\n\nR  DAY / NIGHT\0"}else{"TRIANGLE  INVERT Y\n\nY NORMAL\n\nR  DAY / NIGHT\0"}),
            4=>("CHOOSE WORLD\0","LEFT / RIGHT   SLOT\nX    LOAD\n\nTRIANGLE    NEW SEED\nSQUARE   CREATE NEW\nEMPTY SLOT ONLY\nUNSAVED WORK IS LOST\0"),
            3 if matches!(g.notice,Some(Notice::ConfirmSave(_)))=>("SLOT IN USE\0","X AGAIN  REPLACE\nSTART    CANCEL\n\nLEFT / RIGHT TO SAVE\nIN AN EMPTY SLOT\n\nKEEP POWER ON\0"),
            3 if g.save_target!=g.world=>("SAVE COPY\0","EMPTY SLOT ONLY\n\nX   SAVE AND SWITCH\nTO THE NEW SLOT\n\nORIGINAL KEPT\0"),
            3=>("WORLD  /  MANUAL SAVE\0","X   SAVE WORLD\nLEFT / RIGHT   COPY\n\nTWO GENERATIONS\n\nKEEP POWER ON WHILE\nSAVING.\0"),
            5=>("FLIGHT TEST  /  5 S\0","TRIANGLE  RACE 100 M\nX    TEST 200 M HIGH\n30 M/S   512 M VIEW\n\nUSE EXTERNAL POWER\nSTAY WITH THE DEVICE\nSTART TO CANCEL\0"),
            6=>("LEAVE WORLD\0","NO AUTOMATIC SAVE.\n\nUSE SAVE WORLD FIRST\nTO KEEP YOUR CHANGES.\0"),
            _ if g.building=>("BUILD\0","LEFT RIGHT  MATERIAL\nL           REMOVE\nR           PLACE\nHOLD        REPEAT\nDOWN        EXPLORE\n\nSELECT BAG    UP USE\0"),
            _ if g.player.mode==Mode::Glide=>("GLIDE\0","STICK       STEER\nR           BOOST\nL           BRAKE\nUP          LAND\n\nSELECT BAG    UP USE\0"),
            _=>("CONTROLS\0",if g.player.mode==Mode::Walk{"STICK       MOVE\nFACE KEYS   LOOK\nL  RUN      R  JUMP\nUP          GLIDE\nDOWN        BUILD\nSELECT      STATS\0"}else{"STICK       MOVE\nFACE KEYS   LOOK\nL  DOWN     R  UP\nUP          GLIDE\nDOWN        BUILD\nSELECT      STATS\0"}),
        };
        label(252, 43, title);
        for (i, row) in body.trim_end_matches('\0').split('\n').enumerate() {
            if !row.is_empty() {
                line.clear();
                write!(line, "{row}\0").unwrap();
                label(252, 67 + 15 * i as i32, line);
            }
        }
        line.clear();
        if g.selected == 5 && g.sprint.best != 0 {
            let best = g.sprint.best;
            write!(line, "BEST  {}.{:02} S\0", best / 60, best % 60 * 100 / 60).unwrap();
        } else {
            let seed = match g.selected {
                4 => g.seed(),
                5 => 7,
                _ => g.terrain.seed,
            };
            write!(line, "SEED  {seed}\0").unwrap();
        }
        label(252, 181, line);
    }
    label(
        36,
        226,
        match g.notice {
            Some(Notice::ConfirmCreate) => "SQUARE AGAIN TO START NEW\0",
            Some(Notice::Created) => "NEW WORLD. SAVE TO KEEP IT\0",
            Some(Notice::Saved) => "SAVED AND VERIFIED\0",
            Some(Notice::Loaded) => "WORLD LOADED\0",
            Some(Notice::Choose(_)) => "CHOOSE A FILE   D-PAD CANCEL\0",
            Some(Notice::Conflict(farcraft::save::Branch::First)) => "FIRST LOADED   COPY ONLY\0",
            Some(Notice::Conflict(farcraft::save::Branch::Second)) => "SECOND LOADED   COPY ONLY\0",
            Some(Notice::ProtectedBackup) => "BACKUP LOADED   COPY ONLY\0",
            Some(Notice::Recovered) => "USED VALID BACKUP\0",
            Some(Notice::ConfirmSave(_)) => "X AGAIN TO REPLACE SAVE\0",
            Some(Notice::ConfirmLoad) => "X AGAIN TO REPLACE WORLD\0",
            Some(Notice::Failed(e)) => crate::storage::message(e),
            Some(Notice::Stopped) => "TEST CANCELLED\0",
            Some(Notice::Power) => "CHECK POWER AND TEMPERATURE\0",
            Some(Notice::Memory) => "NOT ENOUGH FREE MEMORY\0",
            _ if env!("PV_LINK") == "0" && g.selected == 0 && g.bag.creative => {
                "AD HOC   SQUARE HOST   TRIANGLE FIND\0"
            }
            _ => "UP / DOWN   CHOOSE     X   OK\0",
        },
    );
    label(348, 226, "START  BACK\0");
}

pub unsafe fn swatch(x: i32, y: i32, id: u8) {
    let color = farcraft::voxel::shade(id, 3);
    rect(x, y, 16, 16, farcraft::voxel::shade(id, 4));
    rect(x, y, 16, 10, color);
    rect(x + 11, y + 10, 5, 6, farcraft::voxel::shade(id, 0));
}
pub unsafe fn bag(g: &Game) {
    rect(16, 14, 448, 244, INK);
    rect(16, 14, 448, 3, MINT);
    let start = g.cursor / 15 * 15;
    for i in 0..15.min(NAMES.len() - 1 - start) {
        let x = 28 + (i % 3) as i32 * 143;
        let y = 54 + (i / 3) as i32 * 31;
        let selected = start + i == g.cursor;
        rect(x, y, 138, 28, if selected { 0xff664630 } else { PANEL });
        if selected {
            rect(x, y, 3, 28, SUN);
        }
        swatch(x + 8, y + 6, (start + i + 1) as u8);
    }
}
pub unsafe fn bag_text(g: &Game, line: &mut String) {
    let start = g.cursor / 15 * 15;
    line.clear();
    write!(
        line,
        "PACK {}/{}   /  SLOT {}   /  {}   /  FACING {}\0",
        start / 15 + 1,
        (NAMES.len() - 1).div_ceil(15),
        g.material + 1,
        if g.bag.creative {
            "UNLIMITED"
        } else {
            "SURVIVAL"
        },
        COMPASS[g.bag.facing as usize]
    )
    .unwrap();
    label(32, 31, line);
    for i in 0..15.min(NAMES.len() - 1 - start) {
        let id = start + i + 1;
        line.clear();
        if g.bag.creative {
            write!(line, "{}\0", NAMES[id]).unwrap();
        } else {
            write!(line, "{} {}\0", NAMES[id], g.bag.count(id as u8)).unwrap();
        }
        label(58 + (i % 3) as i32 * 143, 64 + (i / 3) as i32 * 31, line);
    }
    label(32, 214, "D-PAD CHOOSE    L/R PAGE    TRIANGLE ROTATE\0");
    label(32, 227, "X ASSIGN        SQUARE DROP        O BACK\0");
    let item = (g.cursor + 1) as u8;
    if let Some((status, costs)) = g.ingredients(item) {
        line.clear();
        line.push_str(match status {
            Craft::Ready => "START CRAFT",
            Craft::Missing => "NEED ITEMS",
            Craft::Full => "STACK FULL",
        });
        for (m, n) in costs {
            if n != 0 {
                write!(line, "   {} {}/{}", NAMES[m as usize], g.bag.count(m), n).unwrap();
            }
        }
        line.push('\0');
        label(32, 242, line);
    } else if !g.bag.creative {
        let hint = match item {
            farcraft::life::ALLOY => "KILN   REFINE SHALE OR BASALT\0",
            farcraft::life::GRAIN => "PLANT SEED ON FIELD AND HARVEST\0",
            farcraft::life::PLUME => "HUNT TUFT OR KEEL AND COLLECT DROPS\0",
            _ => "HOLD L IN BUILD TO GATHER BLOCKS\0",
        };
        label(32, 242, hint);
    }
}
