use crate::{
    game::label,
    graphics as ge,
    sky::{self, rect},
};
use alloc::string::String;
use core::fmt::Write;
use farcraft::{
    camera,
    inventory::{bucket, name, pack_item, COMPASS, LAVA_BUCKET, NAMES, PACK_LEN, WATER_BUCKET},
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
    label(
        69,
        47,
        if lobby.shared_pack() {
            "TEAM   SHARED PACK\0"
        } else {
            "NEARBY ISLANDS\0"
        },
    );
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
pub unsafe fn text(g: &Game, line: &mut String, copy_only: bool) {
    // Revision protection persists across notice dismissal and pause/resume.
    let protected = g.save_target == g.world && copy_only;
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
    let verb = if protected {
        "COPY ONLY "
    } else if g.save_target == g.world {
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
            0 if env!("PV_LINK") == "0" && !g.bag.creative=>("SURVIVAL TEAM\0","HOST SHARES PACK\nWITH ALL GUESTS\nTRUSTED PLAYERS ONLY\n\nSTART LEAVES TEAM\nHOST SAVES AFTERWARD\nX   RESUME SOLO\0"),
            0|1 if g.rider().is_some()=>("CART\0","FACE KEYS   LOOK\nUP          GET OUT\n\nLEAVE CART BEFORE\nCHANGING PLAY STYLE\0"),
            1=>("PLAY STYLE\0",if g.bag.creative {"CREATIVE\n\nTRIANGLE   SURVIVAL\nX   FLIGHT / WALK\0"}else{"SURVIVAL\n\nTRIANGLE   CREATIVE\nX   RESUME\0"}),
            2=>("CAMERA\0", if g.bag.invert {"TRIANGLE  INVERT Y\n\nY INVERTED\n\nR  DAY / NIGHT\0"}else{"TRIANGLE  INVERT Y\n\nY NORMAL\n\nR  DAY / NIGHT\0"}),
            4=>("CHOOSE WORLD\0","LEFT / RIGHT   SLOT\nX    LOAD\n\nTRIANGLE    NEW SEED\nSQUARE   CREATE NEW\nEMPTY SLOT ONLY\nUNSAVED WORK IS LOST\0"),
            3 if protected=>("PROTECTED SLOT\0","ORIGINAL KEPT\n\nLEFT / RIGHT   SLOT\nPICK AN EMPTY SLOT\n\nX   SAVE A COPY\0"),
            3 if matches!(g.notice,Some(Notice::ConfirmSave(_)))=>("SLOT IN USE\0","X AGAIN  REPLACE\nSTART    CANCEL\n\nLEFT / RIGHT TO SAVE\nIN AN EMPTY SLOT\n\nKEEP POWER ON\0"),
            3 if g.save_target!=g.world=>("SAVE COPY\0","EMPTY SLOT ONLY\n\nX   SAVE AND SWITCH\nTO THE NEW SLOT\n\nORIGINAL KEPT\0"),
            3=>("WORLD  /  MANUAL SAVE\0","X   SAVE WORLD\nLEFT / RIGHT   COPY\n\nTWO GENERATIONS\n\nKEEP POWER ON WHILE\nSAVING.\0"),
            5=>("FLIGHT TEST  /  5 S\0","TRIANGLE  RACE 100 M\nX    TEST 200 M HIGH\n30 M/S   512 M VIEW\n\nUSE EXTERNAL POWER\nSTAY WITH THE DEVICE\nSTART TO CANCEL\0"),
            6=>("LEAVE WORLD\0","NO AUTOMATIC SAVE.\n\nUSE SAVE WORLD FIRST\nTO KEEP YOUR CHANGES.\0"),
            _ if g.can_swim()=>("SWIM\0",if g.building{"HOLD L+R   SWIM UP\nRELEASE    SINK\nSTICK      MOVE\nFACE KEYS  LOOK\nDOWN       EXPLORE\nSELECT     BAG\0"}else{"HOLD R     SWIM UP\nRELEASE    SINK\nSTICK      MOVE\nFACE KEYS  LOOK\nDOWN       BUILD\nSELECT     STATS\0"}),
            _ if g.building=>("BUILD\0","LEFT RIGHT  MATERIAL\nL           REMOVE\nR           PLACE\nHOLD        REPEAT\nDOWN        EXPLORE\nL+R    JUMP ON FOOT\nSELECT BAG    UP USE\0"),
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
            None if protected && g.selected == 3 => "LEFT / RIGHT   CHOOSE COPY SLOT\0",
            Some(Notice::Failed(e)) => crate::storage::message(e),
            Some(Notice::Stopped) => "TEST CANCELLED\0",
            Some(Notice::Power) => "CHECK POWER AND TEMPERATURE\0",
            Some(Notice::Memory) => "NOT ENOUGH FREE MEMORY\0",
            _ if env!("PV_LINK") == "0" && g.selected == 0 && !g.bag.creative => {
                "TEAM   SQUARE HOST   TRIANGLE FIND\0"
            }
            _ if env!("PV_LINK") == "0" && g.selected == 0 && g.bag.creative => {
                "AD HOC   SQUARE HOST   TRIANGLE FIND\0"
            }
            _ => "UP / DOWN   CHOOSE     X   OK\0",
        },
    );
    label(348, 226, "START  BACK\0");
}

pub unsafe fn swatch(x: i32, y: i32, id: u8) {
    if bucket(id) {
        // 16px silhouette, bright rim, inset contents and a raised handle.
        rect(x, y, 16, 16, INK);
        rect(x + 4, y + 1, 8, 2, 0xffd5cabe);
        rect(x + 2, y + 3, 2, 3, 0xffd5cabe);
        rect(x + 12, y + 3, 2, 3, 0xffd5cabe);
        rect(x + 2, y + 6, 12, 7, 0xffb5a494);
        rect(x + 3, y + 13, 10, 2, 0xff98836c);
        rect(x + 1, y + 5, 14, 2, 0xfffcf6e9);
        let fill = match id {
            WATER_BUCKET => 0xfff5b646,
            LAVA_BUCKET => 0xff246afa,
            _ => PANEL,
        };
        rect(x + 4, y + 6, 8, 6, fill);
        return;
    }
    let color = farcraft::voxel::shade(id, 3);
    rect(x, y, 16, 16, farcraft::voxel::shade(id, 4));
    rect(x, y, 16, 10, color);
    rect(x + 11, y + 10, 5, 6, farcraft::voxel::shade(id, 0));
}
unsafe fn chest_panel(g: &Game, chest: farcraft::depot::Chest) {
    use farcraft::inventory::MAX_STACK;
    let stock = g.bag.count(chest.display_item());
    let (stored, count, limit) = chest.preview(g);
    let positive = limit.is_ok()
        || (chest.moved().is_some() && limit != Err(farcraft::depot::Transfer::Changed));
    rect(16, 14, 448, 244, INK);
    rect(16, 14, 448, 3, MINT);
    swatch(32, 28, farcraft::depot::CHEST);
    for (x, id, count) in [(32, chest.display_item(), stock), (252, stored, count)] {
        let source = (x == 252) == chest.take;
        rect(x, 56, 196, 78, PANEL);
        if source {
            rect(x, 56, 3, 78, SUN);
        }
        if id != 0 {
            swatch(x + 12, 85, id);
        }
        rect(x + 12, 114, 172, 5, INK);
        let fill = if x == 32 && g.bag.creative && !chest.take {
            172
        } else {
            (172 * count as i32 + MAX_STACK as i32 - 1) / MAX_STACK as i32
        };
        rect(x + 12, 114, fill, 5, if source { SUN } else { MINT });
    }
    if limit.is_ok() {
        let dx = if chest.take { -1 } else { 1 };
        rect(233, 92, 14, 3, MINT);
        for i in 0..4 {
            rect(239 + dx * (6 - 2 * i), 92 - 2 * i, 2, 3 + 4 * i, MINT);
        }
    }
    for (x, selected) in [(32, !chest.take), (243, chest.take)] {
        rect(x, 144, 205, 23, if selected { 0xff664630 } else { PANEL });
        if selected {
            rect(x, 144, 3, 23, SUN);
        }
    }
    rect(32, 174, 416, 24, PANEL);
    rect(32, 174, 3, 24, if positive { MINT } else { 0xff7579f4 });
}

unsafe fn chest_text(g: &Game, chest: farcraft::depot::Chest, line: &mut String) {
    use farcraft::{depot::Transfer, inventory::name};
    line.clear();
    write!(
        line,
        "CHEST    /    SLOT {}  {} \0",
        g.material + 1,
        name(g.bag.bar[g.material])
    )
    .unwrap();
    label(58, 32, line);
    label(
        353,
        32,
        if g.bag.creative {
            "UNLIMITED\0"
        } else {
            "SURVIVAL\0"
        },
    );
    let (stored, count, limit) = chest.preview(g);
    for (x, id, count) in [
        (44, chest.display_item(), g.bag.count(chest.display_item())),
        (264, stored, count),
    ] {
        label(x, 68, if x == 44 { "PACK\0" } else { "CHEST\0" });
        line.clear();
        if x == 264 && limit == Err(Transfer::Changed) {
            label(x + 26, 89, "OUT OF REACH\0");
            continue;
        }
        if x == 44 && g.bag.creative && !chest.take {
            line.push_str("NO LIMIT\0");
        } else if limit.is_ok() {
            let after = if (x == 264) == chest.take {
                count - chest.amount
            } else {
                count + chest.amount
            };
            write!(line, "{count} > {after}\0").unwrap();
        } else {
            write!(line, "{count} / 999\0").unwrap();
        }
        label(x + 79, 68, line);
        label(
            x + 26,
            89,
            if id == 0 {
                "EMPTY\0"
            } else {
                line.clear();
                write!(line, "{}\0", name(id)).unwrap();
                line
            },
        );
    }
    label(80, 152, "UP    STORE\0");
    label(289, 152, "DOWN    TAKE\0");
    line.clear();
    match (chest.moved(), limit) {
        (_, Err(Transfer::Changed)) => line.push_str("TARGET CHANGED    CLOSE AND REOPEN\0"),
        (Some((item, amount)), next) => {
            let action = if chest.take { "TOOK" } else { "STORED" };
            let hint = match next {
                Ok(_) => "X AGAIN FOR 1",
                Err(Transfer::StockChanged) => "STOCK CHANGED",
                Err(Transfer::BagFull) => "PACK FULL",
                Err(Transfer::ChestFull) => "CHEST FULL",
                _ if chest.take => "CHEST EMPTY",
                _ => "DOWN TO TAKE",
            };
            write!(line, "{action} {amount} {}    {hint}\0", name(item)).unwrap();
        }
        (None, Ok(max)) => write!(
            line,
            "AMOUNT   {} / {}             X CONFIRM\0",
            chest.amount, max
        )
        .unwrap(),
        (None, Err(reason)) => line.push_str(match reason {
            Transfer::EmptyChest => "CHEST EMPTY    UP TO STORE\0",
            Transfer::EmptyBag => "NO STOCK    CHOOSE ANOTHER ITEM\0",
            Transfer::BagFull => "PACK FULL    MAKE SPACE FIRST\0",
            Transfer::ChestFull => "CHEST FULL    DOWN TO TAKE\0",
            Transfer::DifferentItem => "DIFFERENT ITEM    EMPTY CHEST FIRST\0",
            Transfer::StockChanged => "STOCK CHANGED    CHECK AMOUNT AGAIN\0",
            Transfer::Changed => "TARGET CHANGED    CLOSE AND REOPEN\0",
        }),
    }
    label(46, 182, line);
    if limit == Err(Transfer::StockChanged) {
        label(38, 213, "UP/DOWN  REFRESH AND RESET AMOUNT TO 1\0");
    } else if limit != Err(Transfer::Changed) {
        label(38, 213, "LEFT/RIGHT  1    L/R  10    TRIANGLE  MAX/1\0");
    }
    label(38, 233, "SQUARE  PACK                O  CLOSE\0");
}
pub unsafe fn bag(g: &Game) {
    if let Some(chest) = g.chest() {
        return chest_panel(g, chest);
    }
    rect(16, 14, 448, 244, INK);
    rect(16, 14, 448, 3, MINT);
    let start = g.cursor / 15 * 15;
    for i in 0..15.min(PACK_LEN - start) {
        let x = 28 + (i % 3) as i32 * 143;
        let y = 54 + (i / 3) as i32 * 31;
        let selected = start + i == g.cursor;
        rect(x, y, 138, 28, if selected { 0xff664630 } else { PANEL });
        if selected {
            rect(x, y, 3, 28, SUN);
        }
        swatch(x + 8, y + 6, pack_item(start + i));
    }
}
pub unsafe fn bag_text(g: &Game, line: &mut String) {
    if let Some(chest) = g.chest() {
        return chest_text(g, chest, line);
    }
    let start = g.cursor / 15 * 15;
    line.clear();
    write!(
        line,
        "PACK {}/{}   /  SLOT {}   /  {}   /  FACING {}\0",
        start / 15 + 1,
        PACK_LEN.div_ceil(15),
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
    for i in 0..15.min(PACK_LEN - start) {
        let id = pack_item(start + i);
        line.clear();
        if g.bag.creative {
            write!(line, "{}\0", name(id)).unwrap();
        } else {
            write!(line, "{} {}\0", name(id), g.bag.count(id)).unwrap();
        }
        label(58 + (i % 3) as i32 * 143, 64 + (i / 3) as i32 * 31, line);
    }
    label(32, 214, "D-PAD CHOOSE    L/R PAGE    TRIANGLE ROTATE\0");
    label(32, 227, "X ASSIGN        SQUARE DROP        O BACK\0");
    let item = pack_item(g.cursor);
    if let Some((status, costs)) = g.ingredients(item) {
        line.clear();
        if g.crafted == Some(item) {
            let next = match status {
                Craft::Ready => "START AGAIN",
                Craft::Missing => "X ASSIGN",
                Craft::Full => "STACK FULL",
            };
            write!(line, "MADE 1 {}    {next}\0", name(item)).unwrap();
            label(32, 242, line);
            return;
        }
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
            WATER_BUCKET | LAVA_BUCKET => "FILL BUCKET AT SOURCE    R POUR ON LAND\0",
            farcraft::life::ALLOY => "KILN   REFINE SHALE OR BASALT\0",
            farcraft::life::GRAIN => "PLANT SEED ON FIELD AND HARVEST\0",
            farcraft::life::PLUME => "HUNT TUFT OR KEEL AND COLLECT DROPS\0",
            _ => "HOLD L IN BUILD TO GATHER BLOCKS\0",
        };
        label(32, 242, hint);
    }
}
