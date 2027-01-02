use crate::{clock, graphics as ge, scene::Scene, sky};
use alloc::string::String;
use core::fmt::Write;
use farcraft::{
    camera,
    input::Input,
    inventory::{name, COMPASS},
    play::{Action, CampStatus, Game, Notice},
    save::LoadState,
    simulation::Mode,
    terrain::Terrain,
};
use psp::sys::*;
pub unsafe fn read() -> Input {
    let mut pad = SceCtrlData::default();
    if sceCtrlPeekBufferPositive(&mut pad, 1) <= 0 {
        return Input::default();
    }
    Input {
        keys: pad.buttons.bits() as u16,
        x: (pad.lx as i16 - 128) as i8,
        y: (pad.ly as i16 - 128) as i8,
    }
}
#[repr(C)]
struct Corner {
    color: u32,
    pos: [f32; 3],
}
// Cached vertices are overwritten only in the ordinary single-list path
// after ge::wait(). The replay and PSPLink paths retain inline vertices.
fn cache_animals() -> bool {
    crate::RENDER == "herd"
        || crate::MODE == "mixed192"
        || (crate::SCENE == "play"
            && env!("PV_LINK") == "0"
            && option_env!("FC_ANIMALS") != Some("inline"))
}
fn parcel_limit() -> usize {
    let mode = if crate::SCENE == "play" && env!("PV_LINK") == "0" {
        option_env!("FC_ITEMS").unwrap_or("parcels")
    } else {
        crate::RENDER
    };
    match mode {
        "singles" => 1,
        "parcels" => farcraft::actor::BATCH,
        _ => 0,
    }
}

unsafe fn send_parcels(pool: &farcraft::actor::Parcels, start: usize, n: usize) {
    sceGuDrawArray(
        GuPrimitive::Triangles,
        VertexType::COLOR_8888 | VertexType::VERTEX_32BITF | VertexType::INDEX_8BIT,
        (n * 36) as i32,
        farcraft::actor::indices().as_ptr().cast(),
        pool.range(start, n).as_ptr().cast(),
    );
}
// Publish immutable vertices and indices once before the first draw.
pub unsafe fn upload_actors() {
    use farcraft::rail::model;
    for m in [&model::CART, &model::EMPTY, &model::LOADED] {
        ge::writeback(m.vertices());
    }
    ge::writeback(model::CART.indices());
    if crate::RENDER == "animals" {
        use farcraft::wild::model as animals;
        for keel in [false, true] {
            for face in 0..4 {
                ge::writeback(animals::points(keel, face));
            }
        }
        ge::writeback(animals::indices());
    } else if cache_animals() || parcel_limit() > 0 {
        ge::writeback(farcraft::actor::indices());
    }
}
// Reserve space at the end of this list for UI and debug drawing.
unsafe fn actors(game: &Game, rider_pos: [f32; 3], scene: &mut Scene) -> (usize, usize) {
    let smooth = crate::RENDER == "carts"
        || (crate::SCENE == "play"
            && env!("PV_LINK") == "0"
            && option_env!("FC_CARTS") == Some("smooth"));
    if game.sim.bodies == 0 && game.visitors.is_empty() {
        if smooth {
            scene.fleet.finish();
        }
        return (0, 0);
    }
    let mut drawn = 0;
    let mut changes = 0;
    let mut animal = 0;
    let mut item = 0;
    let mut group = 0;
    let [a, b] = game.player.base;
    ge::matrix(MatrixMode::Model, camera::model(1., [0.; 3]));
    let passenger = if smooth && game.visitor {
        scene.fleet.passenger(game, scene.guest_us)
    } else {
        [0.; 3]
    };
    let trace = option_env!("FC_ROOM_TRACE") == Some("1") && game.visitor;
    let absolute_x = |local: f32| libm::roundf((local - 0.5 + (a * 16) as f32) * 1024.) as i32;
    let mut host_x = 0;
    for (i, &[x, y, z]) in game.visitors.iter().enumerate() {
        let shift = if i == 0 { passenger } else { [0.; 3] };
        let (x, y, z) = (
            (x - a * 16) as f32 + 0.5 + shift[0],
            y as f32 + shift[1],
            (z - b * 16) as f32 + 0.5 + shift[2],
        );
        if trace && i == 0 {
            host_x = absolute_x(x);
        }
        cuboid([x, y + 0.91, z], [0.31, 0.40, 0.21], 10);
        cuboid([x, y + 1.52, z], [0.26, 0.24, 0.26], 11);
        for dx in [-0.15, 0.15] {
            cuboid([x + dx, y + 0.25, z], [0.115, 0.25, 0.14], 12);
        }
    }
    for body in game.sim.active([a, b]) {
        if sceGuCheckList() > 100 * 1024 {
            break;
        }
        drawn += 1;
        let [x, y, z] = body.cell;
        let center = [
            (x - a * 16) as f32 + 0.5,
            y as f32 + 0.5,
            (z - b * 16) as f32 + 0.5,
        ];
        if parcel_limit() > 0 {
            let small = body.kind == farcraft::depot::DROP;
            if small || body.kind == farcraft::dynamics::FALL {
                if scene.parcels.prepare(item, center, body.item, small) {
                    ge::writeback(scene.parcels.range(item, 1));
                    changes += 1;
                }
                item += 1;
                group += 1;
                if group == parcel_limit() {
                    send_parcels(&scene.parcels, item - group, group);
                    group = 0;
                }
                continue;
            }
            // Keep the original draw order across animals and rolling stock.
            if group > 0 {
                send_parcels(&scene.parcels, item - group, group);
                group = 0;
            }
        }
        if matches!(body.kind, farcraft::rail::RIDE | farcraft::rail::HAUL) {
            use farcraft::rail::model;
            let car = if body.kind == farcraft::rail::RIDE {
                &model::CART
            } else if body.count == 0 {
                &model::EMPTY
            } else {
                &model::LOADED
            };
            let occupied = body.kind == farcraft::rail::RIDE && body.flags & 1 != 0;
            let center = if occupied && !game.visitor {
                [rider_pos[0], rider_pos[1] + 0.5, rider_pos[2]]
            } else if smooth && !game.building {
                let delta = if occupied {
                    passenger
                } else if game.visitor {
                    scene.fleet.offset_at(game, body, scene.guest_us)
                } else {
                    scene.fleet.offset(game, body)
                };
                core::array::from_fn(|i| center[i] + delta[i])
            } else {
                center
            };
            if trace && occupied {
                scene.peer_cart = Some([x, host_x, absolute_x(center[0])]);
            }
            if matches!(crate::MODE, "depot" | "shuttle") {
                scene.depot_x = [
                    x,
                    libm::roundf((center[0] - 0.5 + (a * 16) as f32) * 1024.) as i32,
                ];
            }
            ge::matrix(MatrixMode::Model, model::transform(body.face, center));
            sceGuDrawArray(
                GuPrimitive::Triangles,
                VertexType::COLOR_8888 | VertexType::VERTEX_8BIT | VertexType::INDEX_8BIT,
                car.indices().len() as i32,
                car.indices().as_ptr().cast(),
                car.vertices().as_ptr().cast(),
            );
            ge::matrix(MatrixMode::Model, camera::model(1., [0.; 3]));
            continue;
        }
        if let Some(species) = farcraft::wild::species(body.kind) {
            let [x, y, z] = center;
            let keel = species.model == farcraft::wild::Model::Keel;
            if crate::RENDER == "animals" {
                use farcraft::wild::model;
                ge::matrix(MatrixMode::Model, camera::model(1., center));
                sceGuDrawArray(
                    GuPrimitive::Triangles,
                    VertexType::COLOR_8888 | VertexType::VERTEX_32BITF | VertexType::INDEX_8BIT,
                    model::indices().len() as i32,
                    model::indices().as_ptr().cast(),
                    model::points(keel, body.face).as_ptr().cast(),
                );
                ge::matrix(MatrixMode::Model, camera::model(1., [0.; 3]));
                continue;
            }
            if cache_animals() {
                use farcraft::wild::model;
                let (points, dirty) = scene.animals.prepare(animal, keel, body.face, center);
                animal += 1;
                if dirty {
                    ge::writeback(points);
                    changes += 1;
                }
                sceGuDrawArray(
                    GuPrimitive::Triangles,
                    VertexType::COLOR_8888 | VertexType::VERTEX_32BITF | VertexType::INDEX_8BIT,
                    model::indices().len() as i32,
                    model::indices().as_ptr().cast(),
                    points.as_ptr().cast(),
                );
                continue;
            }
            let shell = if keel { 12 } else { 11 };
            let face = farcraft::inventory::DIRECTIONS[body.face as usize];
            let [dx, dz] = [face[0] as f32, face[2] as f32];
            cuboid([x, y - 0.07, z], [0.39, 0.36, 0.39], shell);
            cuboid(
                [x + dx * 0.18, y + 0.33, z + dz * 0.18],
                [0.27, 0.24, 0.27],
                if keel { 3 } else { 8 },
            );
            for side in [-0.17, 0.17] {
                cuboid(
                    [
                        x + dx * 0.46 + dz * side,
                        y + 0.35,
                        z + dz * 0.46 + dx * side,
                    ],
                    [0.053; 3],
                    if keel { 17 } else { 12 },
                );
                cuboid(
                    [
                        x - dx * 0.02 + dz * side,
                        y + 0.63,
                        z - dz * 0.02 + dx * side,
                    ],
                    [0.06, if keel { 0.12 } else { 0.2 }, 0.06],
                    shell,
                );
            }
            continue;
        }
        let (scale, id) = match body.kind {
            farcraft::depot::DROP => ([0.19; 3], body.item),
            _ => ([0.45; 3], body.item),
        };
        cuboid(center, scale, id);
    }
    if group > 0 {
        send_parcels(&scene.parcels, item - group, group);
    }
    if smooth {
        scene.fleet.finish();
    }
    (drawn, changes)
}
unsafe fn cuboid(center: [f32; 3], scale: [f32; 3], id: u8) {
    let v = sceGuGetMemory((36 * size_of::<Corner>()) as i32).cast::<Corner>();
    let mut at = 0;
    for f in 0..6 {
        for corner in [0, 1, 2, 2, 1, 3] {
            let mut pos = center;
            for (i, side) in [f & 1, corner & 1, corner >> 1].into_iter().enumerate() {
                let axis = (f / 2 + i) % 3;
                pos[axis] += if side == 0 { -scale[axis] } else { scale[axis] };
            }
            v.add(at).write(Corner {
                color: farcraft::voxel::shade(id, f as u8),
                pos,
            });
            at += 1;
        }
    }
    sceGuDrawArray(
        GuPrimitive::Triangles,
        VertexType::COLOR_8888 | VertexType::VERTEX_32BITF,
        36,
        core::ptr::null(),
        v.cast(),
    );
}
#[derive(Clone, Copy)]
pub(crate) enum PlacementHint {
    Message(&'static str),
    EmptyBagItem(u8),
    FullStack(u8),
}

unsafe fn outline(game: &Game) -> Option<PlacementHint> {
    use farcraft::life::Placement;
    let hit = game.hit?;
    wire(game, hit.cell, 0xff87ffff);
    if crate::SCENE != "play" || env!("PV_LINK") != "0" {
        if !game.player.overlaps(hit.adjacent) && (1..96).contains(&hit.adjacent[1]) {
            wire(game, hit.adjacent, 0xffabea67);
        }
        return None;
    }
    if game.digging() {
        let m = game.block(hit.cell);
        if game.requires_pail(hit.cell, m) {
            return Some(PlacementHint::Message("USE EMPTY PAIL\0"));
        }
        if let Some(full) = game.full_drop(m) {
            return Some(PlacementHint::FullStack(full));
        }
        if matches!(m, farcraft::fluid::STREAM | farcraft::fluid::MOLTEN) {
            return Some(PlacementHint::Message("FLOW  NO DROP\0"));
        }
        return None;
    }
    let selected = game.bag.bar[game.material];
    let message = match game.placement(hit, selected) {
        #[cfg(feature = "water-pail")]
        Placement::Block(cell) if cell == hit.cell => {
            return Some(PlacementHint::Message("R REPLACE WATER\0"));
        }
        Placement::Vehicle(cell) | Placement::Block(cell) => {
            wire(game, cell, 0xffabea67);
            return None;
        }
        Placement::Bucket { cell, material, .. } => {
            if material != 0 {
                wire(game, cell, 0xffabea67);
            }
            return None;
        }
        Placement::NeedSource => "AIM AT SOURCE\0",
        Placement::BucketFull => "AIM AT LAND\0",
        Placement::PackFull => "PACK FULL\0",
        Placement::Personal | Placement::Equipped | Placement::HostOnly => return None,
        Placement::Supply => "NOT A BLOCK\0",
        Placement::Empty => return Some(PlacementHint::EmptyBagItem(selected)),
        Placement::NeedField => "PLANT ON FIELD\0",
        Placement::NeedTrack => "AIM AT TRACK\0",
        Placement::Blocked => "SPACE BLOCKED\0",
        Placement::Capacity => "WORLD LIMIT\0",
    };
    Some(PlacementHint::Message(message))
}
unsafe fn wire(game: &Game, [x, y, z]: [i32; 3], color: u32) {
    let [a, b] = game.player.base;
    ge::matrix(
        MatrixMode::Model,
        camera::model(1., [(x - a * 16) as f32, y as f32, (z - b * 16) as f32]),
    );
    let v = sceGuGetMemory((24 * size_of::<Corner>()) as i32).cast::<Corner>();
    let mut i = 0;
    for axis in 0..3 {
        for j in 0..4 {
            for k in 0..2 {
                let mut pos = [0.; 3];
                for (n, val) in [k, j & 1, j >> 1].into_iter().enumerate() {
                    pos[(axis + n) % 3] = if val == 0 { -0.009 } else { 1.009 };
                }
                v.add(i).write(Corner { color, pos });
                i += 1;
            }
        }
    }
    sceGuDrawArray(
        GuPrimitive::Lines,
        VertexType::COLOR_8888 | VertexType::VERTEX_32BITF,
        24,
        core::ptr::null(),
        v.cast(),
    );
}
fn recovery_hint() -> bool {
    crate::SCENE == "play" && env!("PV_LINK") == "0"
}

pub unsafe fn frame(game: &mut Game, scene: &mut Scene) -> (usize, usize) {
    let p = if crate::MODE == "railstep" {
        game.player
    } else {
        game.rider_view()
    };
    let (s, c) = libm::sincosf(p.yaw);
    let speed = libm::sqrtf(p.velocity[0] * p.velocity[0] + p.velocity[2] * p.velocity[2]).max(1.);
    if crate::scene::pool_walls_enabled() {
        scene.pool.refresh(game, p.base, p.eye());
    }
    #[cfg(feature = "water-grade")]
    let edited = !game.pending.is_empty();
    #[cfg(all(feature = "shallows", not(feature = "water-grade")))]
    scene.shallows.begin(
        game,
        p.base,
        p.eye(),
        if crate::RENDER == "sky-shallows" || env!("FC_SHALLOWS") == "4" {
            4
        } else {
            8
        },
    );
    if !game.pending.is_empty() {
        scene.seed_status = None;
        scene.den = None;
        scene.edit_started.get_or_insert(clock());
        let stream = scene.stream.as_mut().unwrap();
        for (k, mask) in game.pending.drain(..) {
            stream.dirty_sections(k, mask);
        }
    }
    if crate::VIEW != "fixed" {
        scene.update(
            p.base,
            [s, -c],
            [p.velocity[0] / speed, p.velocity[2] / speed],
            true,
            &game.edits,
            Some((game.origin, &game.tile)),
        );
    }
    #[cfg(feature = "water-grade")]
    {
        #[cfg(feature = "play-water")]
        let enabled = game.water_effects;
        #[cfg(not(feature = "play-water"))]
        let enabled = true;
        if enabled {
            scene.shallows.begin_resident(
                game,
                p.base,
                p.eye(),
                4,
                scene.stream.as_ref().unwrap(),
                edited,
            );
        } else {
            scene.shallows.disable();
        }
    }
    if crate::SCENE == "play"
        || matches!(
            crate::VIEW,
            "workshop" | "relamp" | "tower-deck" | "tower-farm" | "current" | "bend"
        )
        || matches!(crate::MODE, "workshop" | "relamp")
    {
        scene.daylight = game.sun();
    }
    #[cfg(feature = "lava-current")]
    let metrics = scene.draw_scene(p.eye(), p.yaw, p.pitch, Some(game));
    #[cfg(not(feature = "lava-current"))]
    let metrics = scene.frame(p.eye(), p.yaw, p.pitch);
    if matches!(crate::VIEW, "nohud" | "sky" | "faronly" | "nearonly") {
        return metrics;
    }
    if matches!(
        crate::MODE,
        "herd12" | "herd24" | "herd48" | "items96" | "items192" | "mixed192"
    ) {
        let start = sceGuCheckList();
        let t = clock();
        let (drawn, changes) = actors(game, p.pos, scene);
        let us = clock().wrapping_sub(t);
        let end = sceGuCheckList();
        let mut msg = String::with_capacity(64);
        let tag = if matches!(crate::MODE, "items96" | "items192" | "mixed192") {
            "YARD"
        } else {
            "HERD"
        };
        writeln!(
            msg,
            "FC {tag} {} {} {} {} {} {} {changes}",
            game.ticks,
            game.sim.bodies,
            drawn,
            us,
            end - start,
            end
        )
        .unwrap();
        crate::emit(&msg);
    } else if matches!(crate::MODE, "depot" | "shuttle") {
        let start = clock();
        scene.depot_x = [0; 2];
        actors(game, p.pos, scene);
        scene.depot_us = clock().wrapping_sub(start);
    } else {
        actors(game, p.pos, scene);
    }
    #[cfg(feature = "shallows")]
    scene.water(camera::view(p.eye(), p.yaw, p.pitch));
    scene.placement_hint = if game.building { outline(game) } else { None };
    if game.panel || game.paused {
        scene.placement_hint = None;
    }
    sceGuDisable(GuState::DepthTest);
    sceGuDepthMask(1);
    if crate::scene::pool_walls_enabled() && option_env!("FC_POOL") != Some("walls") {
        if let Some(colors) = scene.pool.tint(p.eye()[1]) {
            sky::immersion(colors);
        }
    }
    scene.junction = None;
    scene.kiln = None;
    scene.harvester = None;
    scene.sorter = None;
    let previous_seed = scene.seed_status.take();
    let previous_den = scene.den.take();
    scene.detail_warning = crate::SCENE == "play"
        && env!("PV_LINK") == "0"
        && !game.panel
        && !game.paused
        && scene.stream.as_ref().is_some_and(|s| s.detail_limited);
    if game.panel {
        crate::ui::bag(game);
    } else if game.paused {
        crate::ui::menu(game);
    } else {
        let width = if game.building && !game.bag.creative {
            154
        } else {
            110
        };
        sky::rect(12, 12, width, 18, 0xff322318);
        sky::rect(12, 12, 4, 18, 0xffa2eb65);
        #[cfg(feature = "tower")]
        {
            let top = crate::tower::HUD_TOP;
            sky::rect(238, top, 230, 18, 0xff322318);
            sky::rect(238, top, 4, 18, 0xff80dcff);
        }
        sky::rect(235, 135, 11, 3, 0xff382819);
        sky::rect(239, 131, 3, 11, 0xff382819);
        sky::rect(236, 136, 9, 1, 0xffffffff);
        sky::rect(240, 132, 1, 9, 0xffffffff);
        if p.mode == Mode::Glide {
            if game.sprint.elapsed != 0 {
                sky::rect(154, 12, 314, 18, 0xff322318);
                sky::rect(
                    154,
                    12,
                    4,
                    18,
                    if game.sprint.metres == 100 {
                        0xffa2eb65
                    } else {
                        0xff80dcff
                    },
                );
            }
            if !game.bag.creative {
                sky::rect(308, 244, 160, 18, 0xff322318);
            }
            sky::rect(12, 244, 246, 18, 0xff322318);
            sky::rect(15, 249, (p.airspeed() * 2.3) as i32, 7, 0xff80e5ff);
        }
        if !game.bag.creative {
            if recovery_hint() && game.life.has_recovery() {
                // "RECOVER BEHIND  X YY Z", including signs and two margins.
                let [x, _, z] = game.life.grave;
                let columns = |v: i32| {
                    1 + v.unsigned_abs().checked_ilog10().unwrap_or(0) as i32 + i32::from(v < 0)
                };
                let width = 16 + 8 * (20 + columns(x) + columns(z)).max(24);
                sky::rect(12, 163, width, 18, 0xff322318);
                sky::rect(12, 163, 4, 18, 0xff80dcff);
                if game.recovery_storage().is_some() {
                    // Leave the mining bar at x=215 clear even for WATER PAIL.
                    sky::rect(12, 143, 196, 18, 0xff322318);
                    sky::rect(12, 143, 4, 18, 0xff7579f4);
                }
            }
            sky::rect(12, 183, 208, 42, 0xff322318);
            sky::rect(20, 201, game.life.hp as i32 * 4, 4, 0xff7579f4);
            sky::rect(108, 201, game.life.food as i32 * 3, 4, 0xff74d4f8);
            sky::rect(173, 201, game.life.breath as i32 * 2 / 5, 4, 0xfffce380);
        }
        let progress = game.mining_percent();
        if progress != 0 {
            sky::rect(215, 152, 50, 3, 0xff35271e);
            sky::rect(215, 152, i32::from(progress) / 2, 3, 0xff80dcff);
        }
        if !game.building
            && p.mode == Mode::Walk
            && crate::SCENE == "play"
            && env!("PV_LINK") == "0"
        {
            scene.junction = game.rider_junction();
        }
        if game.building {
            if let Some(status) = camp_status(game) {
                let accent = match status {
                    CampStatus::Available => 0xff80dcff,
                    CampStatus::Registered => 0xffa2eb65,
                    CampStatus::HomeBlocked | CampStatus::Blocked => 0xff7579f4,
                };
                sky::rect(174, 12, 294, 18, 0xff322318);
                sky::rect(174, 12, 4, 18, accent);
            } else if let Some((cell, n)) = game
                .hit
                .and_then(|h| game.sim.node(h.cell).map(|n| (h.cell, n)))
            {
                if crate::SCENE == "play" && env!("PV_LINK") == "0" && farcraft::rail::track(n.kind)
                {
                    scene.junction = game.junction(cell);
                }
                if show_liquid(n.kind) {
                    sky::rect(174, 12, 294, 18, 0xff322318);
                    let stripe = if farcraft::fluid::hot(n.kind) {
                        0xff2564fe
                    } else {
                        0xffe3b360
                    };
                    sky::rect(174, 12, 4, 18, stripe);
                }
                if show_crop(n.kind) {
                    use farcraft::farm::Growth;
                    use farcraft::life::{FIELD, GRAIN, SEED};
                    let accent = match n.kind {
                        SEED => {
                            // A light query can visit many cells. Share its result
                            // until the next world step, edit or target change.
                            let step = game.ticks / 6;
                            let status = previous_seed
                                .filter(|&(at, t, _, _)| at == cell && t == step)
                                .map_or_else(|| game.growth(cell), |(_, _, _, status)| status);
                            scene.seed_status = Some((cell, step, n.level, status));
                            if status == Growth::Growing {
                                0xffa2eb65
                            } else {
                                0xff80dcff
                            }
                        }
                        FIELD if n.level > 0 => 0xffe3b360,
                        GRAIN if game.full_drop(GRAIN).is_some() => 0xff7579f4,
                        GRAIN => 0xffa2eb65,
                        _ => 0xff80dcff,
                    };
                    sky::rect(174, 12, 294, 18, 0xff322318);
                    sky::rect(174, 12, 4, 18, accent);
                }
                if show_den(n.kind) {
                    // The den checks its spawn conditions on simulation steps.
                    // Sample light only while aiming, once per six ticks or on edits.
                    let step = game.ticks / 6;
                    scene.den = previous_den
                        .filter(|&(key, at, _)| key == cell && at == step)
                        .or_else(|| game.den_info(cell).map(|info| (cell, step, info)));
                    if let Some((_, _, info)) = scene.den {
                        den_panel(info);
                    }
                }
                if show_harvester(n.kind) {
                    scene.harvester = game.harvester(cell);
                    if let Some(info) = scene.harvester {
                        harvester_panel(info);
                    }
                }
                if show_kiln(n.kind) {
                    scene.kiln = game.kiln(cell);
                    if let Some(k) = scene.kiln {
                        kiln_panel(k);
                    }
                }
                if show_sorter(n.kind) {
                    scene.sorter = game.sorter(cell);
                    if let Some(s) = scene.sorter {
                        sorter_panel(s);
                    }
                } else if farcraft::rail::track(n.kind) || farcraft::depot::container(n.kind) {
                    let height = if n.count > 0 { 30 } else { 18 };
                    sky::rect(174, 12, 294, height, 0xff322318);
                    sky::rect(174, 12, 4, height, 0xff80dcff);
                }
            }
            if scene.placement_hint.is_some() {
                sky::rect(326, 205, 138, 19, 0xff322318);
                sky::rect(326, 205, 4, 19, 0xff80dcff);
            }
            sky::rect(16, 231, 448, 29, 0xff322318);
            for (i, &id) in game.bag.bar.iter().enumerate() {
                let x = 21 + i as i32 * 24;
                if i == game.material {
                    sky::rect(x, 234, 22, 23, 0xff80dcff);
                }
                crate::ui::swatch(x + 3, 237, id);
            }
        }
        if let Some(route) = &scene.junction {
            junction_map(route);
        }
        if env!("FC_SCENE") == "play" && game.route_name.is_some() {
            sky::rect(252, 12, 216, 18, 0xff322318);
        }
        if scene.detail_warning {
            sky::rect(12, 86, 124, 18, 0xff322318);
            sky::rect(12, 86, 4, 18, 0xff7579f4);
        }
        if game.debug {
            sky::rect(12, 34, 276, 48, 0xff322318);
        } else if !game.building && p.mode != Mode::Glide && game.ticks < 480 {
            sky::rect(12, 240, 394, 20, 0xff322318);
        }
    }
    sceGuDepthMask(0);
    sceGuEnable(GuState::DepthTest);
    metrics
}
// Draw the same snapshot that will supply the text after GE completion.
unsafe fn junction_map(route: &farcraft::rail::Junction) {
    let (x, y) = (325, 61);
    sky::rect(300, 32, 168, 52, 0xff322318);
    sky::rect(349, 39, 1, 38, 0xff685545);
    for (i, height) in route.exits.iter().enumerate() {
        if height.is_none() {
            continue;
        }
        let [dx, _, dz] = farcraft::inventory::DIRECTIONS[i];
        let color = if route.chosen != Some(i as u8) {
            0xff967964
        } else if route.blocked {
            0xff6871ff
        } else {
            0xffa2eb65
        };
        let (u, v) = (x + 14 * dx, y + 14 * dz);
        sky::rect(
            x.min(u) - 1,
            y.min(v) - 1,
            14 * dx.abs() + 3,
            14 * dz.abs() + 3,
            color,
        );
        sky::rect(u - 2, v - 2, 5, 5, color);
    }
    sky::rect(x - 3, y - 3, 7, 7, 0xff80dcff);
}

fn show_crop(kind: u8) -> bool {
    use farcraft::life::{FIELD, GRAIN, SEED};
    ((crate::SCENE == "play" && env!("PV_LINK") == "0") || crate::VIEW == "tower-farm")
        && matches!(kind, FIELD | SEED | GRAIN)
}

fn show_harvester(kind: u8) -> bool {
    crate::SCENE == "play"
        && env!("PV_LINK") == "0"
        && matches!(kind, farcraft::life::CUTTER | farcraft::life::REAPER)
}

unsafe fn harvester_panel(info: farcraft::farm::Harvester) {
    use farcraft::farm::HarvestState::*;
    let color = match info.state {
        Ready => 0xffa2eb65,
        NoPower | Waiting => 0xff80dcff,
        Blocked | IntakeBusy | Limit => 0xff7579f4,
    };
    sky::rect(292, 12, 176, 46, 0xff322318);
    sky::rect(292, 12, 4, 46, color);
}

unsafe fn harvester_labels(info: farcraft::farm::Harvester, line: &mut String) {
    use farcraft::farm::HarvestState::*;
    let crop = info.kind == farcraft::life::REAPER;
    let item = if crop { "GRAIN" } else { "BASALT" };
    line.clear();
    write!(
        line,
        "{} {}   SIGNAL {:2}\0",
        name(info.kind),
        COMPASS[info.face as usize],
        info.power
    )
    .unwrap();
    label(302, 18, line);
    line.clear();
    write!(line, "INPUT  {item}\0").unwrap();
    label(302, 31, line);
    label(
        302,
        44,
        match info.state {
            Ready => "READY\0",
            NoPower => "NEEDS POWER\0",
            Waiting if crop => "WAIT FOR GRAIN\0",
            Waiting => "WAIT FOR BASALT\0",
            Blocked => "CLEAR ABOVE REAR\0",
            IntakeBusy => "CHECK REAR INTAKE\0",
            Limit => "CAPACITY LIMIT\0",
        },
    );
}

fn show_den(kind: u8) -> bool {
    crate::SCENE == "play" && env!("PV_LINK") == "0" && kind == farcraft::life::DEN
}

unsafe fn den_panel(info: farcraft::wild::DenInfo) {
    use farcraft::wild::{DenState, DEN_LIGHT_LIMIT};
    let accent = match info.state {
        DenState::Ready => 0xffa2eb65,
        DenState::Occupied => 0xfffce380,
        DenState::Powered | DenState::Sleeping => 0xff80dcff,
        _ => 0xff7579f4,
    };
    sky::rect(292, 12, 176, 62, 0xff322318);
    sky::rect(292, 12, 4, 62, accent);
    sky::rect(302, 45, 150, 4, 0xff59463a);
    if let Some(v) = info.light.filter(|&v| v != 0) {
        let tint = if v <= DEN_LIGHT_LIMIT {
            0xffa2eb65
        } else {
            0xff7579f4
        };
        sky::rect(302, 45, 10 * i32::from(v), 4, tint);
    }
    sky::rect(302 + 10 * i32::from(DEN_LIGHT_LIMIT), 43, 1, 8, 0xffffffff);
}

unsafe fn den_labels(info: farcraft::wild::DenInfo, line: &mut String) {
    use farcraft::wild::{DenState, DEN_LIGHT_LIMIT};
    line.clear();
    write!(line, "KEEL DEN   SIGNAL {:2}\0", info.power).unwrap();
    label(302, 18, line);
    line.clear();
    if let Some(v) = info.light {
        write!(line, "LIGHT {:2}     MAX {:2}\0", v, DEN_LIGHT_LIMIT).unwrap();
    } else {
        line.push_str("HEIGHT LIMIT\0");
    }
    label(302, 31, line);
    label(
        302,
        57,
        match info.state {
            DenState::Ready => "READY TO SPAWN\0",
            DenState::Powered => "SIGNAL STOPS SPAWN\0",
            DenState::Blocked => "CLEAR SPACE ABOVE\0",
            DenState::Bright => "TOO BRIGHT\0",
            DenState::Occupied => "SPACE OCCUPIED\0",
            DenState::Sleeping => "OUT OF RANGE\0",
            DenState::Full => "POPULATION LIMIT\0",
        },
    );
}

fn show_sorter(kind: u8) -> bool {
    crate::SCENE == "play" && env!("PV_LINK") == "0" && kind == farcraft::depot::FILTER
}

unsafe fn sorter_panel(s: farcraft::depot::Sorter) {
    use farcraft::depot::Destination;
    let color = match s.destination {
        Destination::Idle => 0xff80dcff,
        Destination::Ready(_) => 0xffa2eb65,
        _ => 0xff7579f4,
    };
    sky::rect(292, 12, 176, 60, 0xff322318);
    sky::rect(292, 12, 4, 60, color);
}

unsafe fn sorter_labels(s: farcraft::depot::Sorter, line: &mut String) {
    use farcraft::depot::Destination;
    let front = COMPASS[s.face as usize];
    let side = COMPASS[(s.face as usize + 1) % 4];
    label(302, 18, "FILTER        UP SET\0");
    line.clear();
    if s.setting == 0 {
        write!(line, "UNSET      ALL > {side}\0").unwrap();
    } else {
        write!(line, "{} > {front}  ELSE > {side}\0", name(s.setting)).unwrap();
    }
    label(302, 31, line);
    if s.destination == Destination::Idle {
        label(302, 44, "WAITING FOR ITEMS\0");
        label(302, 57, "UP SETS HOTBAR ITEM\0");
        return;
    }
    line.clear();
    write!(
        line,
        "{} X{} > {}\0",
        name(s.item),
        s.count,
        COMPASS[s.direction as usize]
    )
    .unwrap();
    label(302, 44, line);
    line.clear();
    match s.destination {
        Destination::Idle => return,
        Destination::Missing => line.push_str("ADD CONTAINER\0"),
        Destination::Occupied(item) => write!(line, "CLEAR {}\0", name(item)).unwrap(),
        Destination::Full => line.push_str("OUTPUT FULL  999/999\0"),
        Destination::Ready(n) => write!(line, "OUTPUT       {n:3}/999\0").unwrap(),
    }
    label(302, 57, line);
}

fn show_kiln(kind: u8) -> bool {
    crate::SCENE == "play" && env!("PV_LINK") == "0" && kind == farcraft::life::KILN
}

unsafe fn kiln_panel(k: farcraft::life::Kiln) {
    use farcraft::life::{KilnState, KILN_STEPS};
    let color = match k.state {
        KilnState::Heating => 0xffa2eb65,
        KilnState::Empty | KilnState::MissingChest => 0xff80dcff,
        _ => 0xff7579f4,
    };
    sky::rect(292, 12, 176, 55, 0xff322318);
    sky::rect(292, 12, 4, 55, color);
    sky::rect(302, 56, 160, 4, 0xff564231);
    if k.progress > 0 {
        sky::rect(
            302,
            56,
            160 * i32::from(k.progress) / i32::from(KILN_STEPS),
            4,
            color,
        );
    }
}

unsafe fn kiln_labels(k: farcraft::life::Kiln, line: &mut String) {
    use farcraft::life::{KilnState, KILN_STEPS};
    line.clear();
    write!(
        line,
        "KILN {}         {:2}/{}\0",
        COMPASS[k.face as usize], k.progress, KILN_STEPS
    )
    .unwrap();
    label(302, 18, line);
    line.clear();
    if let Some(id) = k.product {
        write!(line, "{} X{} > {}\0", name(k.input), k.count, name(id)).unwrap();
    } else if k.count > 0 {
        write!(line, "{} X{}\0", name(k.input), k.count).unwrap();
    } else if k.state == KilnState::Empty {
        line.push_str("REAR CHEST EMPTY\0");
    } else {
        line.push_str("REAR CHEST REQUIRED\0");
    }
    label(302, 31, line);
    label(
        302,
        44,
        match k.state {
            KilnState::MissingChest => "PLACE BEHIND KILN\0",
            KilnState::Empty => "ADD RAW MATERIAL\0",
            KilnState::Unsupported => "NO RECIPE\0",
            KilnState::Heating => "HEATING\0",
            KilnState::MissingOutput => "ADD OUTPUT IN FRONT\0",
            KilnState::OtherStack => "CLEAR OUTPUT STACK\0",
            KilnState::Full => "OUTPUT FULL\0",
        },
    );
}

fn camp_status(game: &Game) -> Option<CampStatus> {
    if crate::SCENE == "play" && env!("PV_LINK") == "0" {
        game.camp_status()
    } else {
        None
    }
}

fn show_liquid(kind: u8) -> bool {
    crate::SCENE == "play" && env!("PV_LINK") == "0" && farcraft::fluid::liquid(kind)
}

fn liquid_text(
    game: &Game,
    cell: farcraft::edit::Cell,
    n: farcraft::dynamics::Node,
    line: &mut String,
) {
    use farcraft::fluid::{LAVA, MOLTEN, STREAM, WATER};
    line.clear();
    match n.kind {
        WATER => line.push_str("WATER SOURCE"),
        LAVA => line.push_str("LAVA SOURCE"),
        MOLTEN => write!(line, "LAVA FLOW {}/4", n.level).unwrap(),
        STREAM => {
            let direction = match game.current(cell) {
                Some(to) if to[1] < cell[1] => "DOWN",
                Some(to) => {
                    let delta = [to[0] - cell[0], 0, to[2] - cell[2]];
                    let face = farcraft::inventory::DIRECTIONS
                        .iter()
                        .position(|d| *d == delta)
                        .unwrap();
                    COMPASS[face]
                }
                None => "STILL",
            };
            write!(line, "WATER {direction} {}/7", n.level).unwrap();
        }
        _ => unreachable!(),
    }
    if game.can_swim() {
        line.push_str("   L+R SWIM UP");
    }
    line.push('\0');
}

pub unsafe fn building_labels(scene: &Scene, line: &mut String) {
    if let Some((_, _, level, status)) = scene.seed_status {
        use farcraft::farm::Growth;
        let hint = match status {
            Growth::NoField => "NEEDS FIELD BELOW",
            Growth::Dry => "ADD WATER BY FIELD",
            Growth::Dark => "NEEDS LIGHT",
            Growth::Growing => "GROWING",
        };
        line.clear();
        write!(line, "SEED {level}/5   {hint}\0").unwrap();
        label(185, 17, line);
    }
    if let Some((_, _, info)) = scene.den {
        den_labels(info, line);
    }
    if let Some(info) = scene.harvester {
        harvester_labels(info, line);
    }
    if let Some(s) = scene.sorter {
        sorter_labels(s, line);
    }
    if let Some(k) = scene.kiln {
        kiln_labels(k, line);
    }
    if scene.detail_warning {
        label(22, 91, "DETAIL LIMIT\0");
    }
    if let Some(hint) = scene.placement_hint {
        let message = match hint {
            PlacementHint::Message(message) => message,
            PlacementHint::FullStack(item) => {
                line.clear();
                write!(line, "{} FULL\0", name(item)).unwrap();
                line.as_str()
            }
            PlacementHint::EmptyBagItem(item) => {
                line.clear();
                write!(line, "BAG {} X0\0", name(item)).unwrap();
                line.as_str()
            }
        };
        label(338, 211, message);
    }
    let Some(route) = &scene.junction else { return };
    label(321, 35, "N\0");
    line.clear();
    if let Some(d) = route.chosen {
        let grade = match route.exits[d as usize] {
            Some(1) => "UP",
            Some(-1) => "DOWN",
            _ => "LEVEL",
        };
        let action = if route.blocked { "WAIT" } else { "NEXT" };
        write!(line, "{action} {} {grade}\0", COMPASS[d as usize]).unwrap();
    } else {
        line.push_str("NO EXIT\0");
    }
    label(358, 44, line);
    line.clear();
    write!(line, "POWER {}\0", route.power).unwrap();
    label(358, 64, line);
}

pub unsafe fn label(x: i32, y: i32, s: &str) {
    sceGuDebugPrint(x, y, 0xffffffff, s.as_ptr());
    sceGuDebugFlush();
}
pub enum Hud {
    Solo,
    CopyOnly,
    Team,
}

impl Hud {
    fn for_world(revision: Option<farcraft::save::Revision>) -> Self {
        if revision.is_some_and(farcraft::save::Revision::copy_only) {
            Self::CopyOnly
        } else {
            Self::Solo
        }
    }
}

pub unsafe fn hud(game: &Game, us: u32, faces: usize, line: &mut String) {
    draw_hud(game, us, faces, line, Hud::Solo);
}
pub unsafe fn draw_hud(game: &Game, us: u32, faces: usize, line: &mut String, mode: Hud) {
    if game.panel {
        crate::ui::bag_text(game, line);
    } else if game.paused {
        crate::ui::text(game, line, matches!(mode, Hud::CopyOnly));
    } else {
        overlay(
            game,
            us,
            faces,
            line,
            matches!(mode, Hud::Team),
            |x, y, s| label(x, y, s),
        );
    }
    sceGuDebugFlush();
}
pub(crate) unsafe fn overlay(
    game: &Game,
    us: u32,
    faces: usize,
    line: &mut String,
    in_room: bool,
    mut label: impl FnMut(i32, i32, &str),
) {
    let p = game.player;
    label(
        23,
        17,
        if game.rider().is_some() {
            "CART  UP OUT\0"
        } else if let Some((item, count)) = game.gathering() {
            line.clear();
            write!(line, "BUILD {} X{}\0", name(item), count).unwrap();
            line
        } else if game.building {
            "BUILD\0"
        } else if p.mode == Mode::Glide {
            "GLIDE\0"
        } else if p.mode == Mode::Fly {
            "FREE FLIGHT\0"
        } else {
            "EXPLORE\0"
        },
    );
    if p.mode == Mode::Glide {
        line.clear();
        write!(
            line,
            "{} M/S   {} M\0",
            p.airspeed() as i32,
            p.pos[1] as i32
        )
        .unwrap();
        label(136, 249, line);
        let s = &game.sprint;
        if s.elapsed > 0 {
            line.clear();
            write!(
                line,
                "{} /100 M  {}.{:02} S  BEST {}.{:02}\0",
                s.metres,
                s.elapsed / 60,
                s.elapsed % 60 * 100 / 60,
                s.best / 60,
                s.best % 60 * 100 / 60
            )
            .unwrap();
            label(165, 17, line);
        }
        if !game.bag.creative {
            line.clear();
            write!(
                line,
                "BOOST {}  {} T\0",
                game.bag.count(farcraft::life::BOOST),
                s.burn
            )
            .unwrap();
            label(320, 249, line);
        }
    }
    if game.building {
        line.clear();
        let m = game.bag.bar[game.material];
        if !game.visitor
            && game.hit.is_some_and(|hit| {
                game.sim
                    .node(hit.cell)
                    .is_some_and(|n| n.kind == farcraft::depot::CHEST)
            })
        {
            write!(line, "{}   SELECT CHEST\0", name(m)).unwrap();
        } else if farcraft::inventory::bucket(m) {
            let action = if !game.bag.creative && game.bag.count(m) == 0 {
                "NO STOCK"
            } else if m == farcraft::inventory::BUCKET {
                "R FILL"
            } else {
                "R POUR"
            };
            write!(line, "{}  {}  SELECT\0", name(m), action).unwrap();
        } else if game.host_gear(m) {
            write!(line, "{}  HOST ONLY  SELECT BAG\0", name(m)).unwrap();
        } else if game.life.equipped(m) {
            write!(line, "{} EQUIPPED  SELECT BAG\0", name(m)).unwrap();
        } else if farcraft::life::personal(m) && !game.bag.creative && game.bag.count(m) == 0 {
            write!(line, "{}  EMPTY   SELECT BAG\0", name(m)).unwrap();
        } else if farcraft::life::personal(m) {
            let action = if m == farcraft::life::RATION {
                "EAT"
            } else {
                "EQUIP"
            };
            write!(line, "{}  R {}  SELECT BAG\0", name(m), action).unwrap();
        } else {
            write!(
                line,
                "{}  {}   SELECT  BAG\0",
                name(m),
                COMPASS[game.bag.facing as usize]
            )
            .unwrap();
        }
        label(248, 241, line);
        if let Some(status) = camp_status(game) {
            let tip = match status {
                CampStatus::Available => "CAMP   UP SET HOME\0",
                CampStatus::Registered => "CAMP   HOME SET\0",
                CampStatus::Blocked => "CAMP   BLOCKED  CHECK ABOVE\0",
                CampStatus::HomeBlocked => "CAMP   HOME BLOCKED  CHECK ABOVE\0",
            };
            label(185, 17, tip);
        } else if let Some(wagon) = game.hit.and_then(|h| game.cart_on(h.cell)) {
            use farcraft::inventory::MAX_STACK;
            use farcraft::rail::{CARGO, CART, HAUL};
            let id = if wagon.kind == HAUL { CARGO } else { CART };
            line.clear();
            if wagon.count > 0 {
                // At most 35 cells between the build banner and the right
                // edge. Show room for this item, independent of the hotbar.
                write!(line, "{} X{}  ", name(wagon.item), wagon.count).unwrap();
                if game.visitor {
                    line.push_str("HOST ONLY\0");
                } else {
                    let held = game.bag.count(wagon.item);
                    let shortage = wagon.count.saturating_sub(MAX_STACK - held);
                    write!(line, "BAG {held}  ").unwrap();
                    if shortage > 0 {
                        write!(line, "FREE UP {shortage}\0").unwrap();
                    } else {
                        line.push_str("UP UNLOAD\0");
                    }
                }
            } else {
                let action = if game.visitor {
                    "HOST ONLY"
                } else if wagon.flags & 1 != 0 {
                    "OCCUPIED"
                } else if !game.bag.creative && game.bag.count(id) == MAX_STACK {
                    if id == CART {
                        "UP RIDE   BAG FULL"
                    } else {
                        "BAG FULL"
                    }
                } else if id == CART {
                    "UP RIDE   L PICK UP"
                } else {
                    "L PICK UP"
                };
                write!(line, "{}  {}\0", name(id), action).unwrap();
            }
            label(185, 17, line);
        } else if let Some((cell, n)) = game
            .hit
            .and_then(|h| game.sim.node(h.cell).map(|n| (h.cell, n)))
            .filter(|(_, n)| {
                !show_kiln(n.kind)
                    && !show_sorter(n.kind)
                    && !show_den(n.kind)
                    && !show_harvester(n.kind)
                    && !(show_crop(n.kind) && n.kind == farcraft::life::SEED)
            })
        {
            line.clear();
            let tip = if farcraft::depot::container(n.kind) {
                if n.kind == farcraft::depot::FILTER {
                    "UP SET FILTER"
                } else if n.count == 0 {
                    if game.bag.creative || game.bag.count(m) > 0 {
                        "UP STORE ONE"
                    } else {
                        "EMPTY"
                    }
                } else if game.visitor {
                    "HOST ONLY"
                } else if game.bag.count(n.item) > farcraft::inventory::MAX_STACK - n.count {
                    if n.kind == farcraft::depot::CHEST
                        && game.bag.count(n.item) < farcraft::inventory::MAX_STACK
                    {
                        "SELECT PART"
                    } else {
                        "BAG FULL"
                    }
                } else {
                    "UP TAKE ALL"
                }
            } else if farcraft::rail::track(n.kind)
                && matches!(m, farcraft::rail::CART | farcraft::rail::CARGO)
                && game.hit.is_some_and(|h| {
                    matches!(game.placement(h, m), farcraft::life::Placement::Vehicle(_))
                })
            {
                if m == farcraft::rail::CART {
                    "R PLACE CART"
                } else {
                    "R PLACE CARGO"
                }
            } else if crate::SCENE == "play"
                && env!("PV_LINK") == "0"
                && farcraft::rail::track(n.kind)
            {
                "NO CART"
            } else {
                "UP USE"
            };
            if show_liquid(n.kind) {
                liquid_text(game, cell, n, line);
            } else if show_crop(n.kind) {
                use farcraft::life::{FIELD, GRAIN, SEED};
                if n.kind == FIELD {
                    let hint = if n.level == 0 {
                        "ADD WATER BESIDE"
                    } else {
                        match game.block(farcraft::dynamics::above(cell)) {
                            0 => "PLANT SEED ON TOP",
                            SEED | GRAIN => "CROP ABOVE",
                            _ => "CLEAR TOP",
                        }
                    };
                    write!(line, "FIELD  WATER {}/7  {hint}\0", n.level).unwrap();
                } else if let Some(item) = game.full_drop(GRAIN) {
                    write!(line, "GRAIN   {} FULL\0", name(item)).unwrap();
                } else if game.bag.creative {
                    line.push_str("GRAIN   L REMOVE\0");
                } else {
                    line.push_str("GRAIN   HOLD L FOR GRAIN AND SEED\0");
                }
            } else if crate::SCENE == "play"
                && env!("PV_LINK") == "0"
                && farcraft::rail::track(n.kind)
                && n.kind != farcraft::rail::DETECT
            {
                if n.kind == farcraft::rail::SWITCH {
                    write!(line, "SWITCH SET {}    {tip}\0", COMPASS[n.face as usize]).unwrap();
                } else {
                    write!(line, "{}    {tip}\0", name(n.kind)).unwrap();
                }
            } else {
                write!(
                    line,
                    "{} {}  SIGNAL {}   {tip}\0",
                    name(n.kind),
                    COMPASS[n.face as usize],
                    n.signal
                )
                .unwrap();
            }
            label(185, 17, line);
            if !show_crop(n.kind) && matches!(n.kind, farcraft::life::FIELD | farcraft::life::SEED)
            {
                line.clear();
                if n.kind == farcraft::life::FIELD {
                    write!(line, "MOISTURE {}/7\0", n.level).unwrap();
                } else {
                    write!(line, "GROWTH {}/5\0", n.level).unwrap();
                }
                label(260, 29, line);
            } else if n.count > 0 {
                line.clear();
                write!(line, "{} X {}\0", name(n.item), n.count).unwrap();
                label(300, 29, line);
            }
        }
    }
    if !game.bag.creative {
        let [x, y, z] = game.life.grave;
        if recovery_hint() {
            if let Some(turn) = game.life.recovery_bearing(&p) {
                line.clear();
                write!(line, "RECOVER {turn}  {x} {y} {z}\0").unwrap();
                label(22, 168, line);
                if let Some((item, count)) = game.recovery_storage() {
                    line.clear();
                    write!(line, "STORE {} X{count}\0", name(item)).unwrap();
                    label(22, 148, line);
                }
            }
        } else if game.life.grave != [0; 3] {
            line.clear();
            write!(line, "RECOVER {x} {y} {z}\0").unwrap();
            label(16, 168, line);
        }
        label(20, 188, "HP         FOOD    AIR\0");
        line.clear();
        write!(
            line,
            "TOOL {} DEF {} N {}\0",
            game.life.wear,
            game.life.armor,
            game.bag.count(game.bag.bar[game.material])
        )
        .unwrap();
        label(14, 213, line);
    }
    if game.sim.blocked {
        label(270, 90, "SYSTEM CAPACITY REACHED\0");
    }
    if game.debug {
        let [x, y, z] = p.xyz();
        line.clear();
        write!(
            line,
            "{x} {y} {z}\n\n{} FPS  {faces} QUADS\n\n{} KIB FREE   {} EDITS\0",
            1_000_000 / us.max(1),
            sceKernelTotalFreeMemSize() / 1024,
            game.edits.0.len()
        )
        .unwrap();
        label(20, 38, line);
    } else if !game.building && p.mode != Mode::Glide && game.ticks < 480 {
        let hint = match (game.rider().is_some(), in_room) {
            (false, true) if game.can_swim() => "HOLD R SWIM UP   DOWN BUILD   START LEAVE\0",
            (false, false) if game.can_swim() => "HOLD R SWIM UP   DOWN BUILD   START PAUSE\0",
            (false, true) if !game.has_glider() => "R JUMP      DOWN BUILD    START LEAVE\0",
            (false, false) if !game.has_glider() => {
                "R JUMP      DOWN BUILD    START GUIDE / PAUSE\0"
            }
            (true, true) => "FACE KEYS LOOK   UP GET OUT   START LEAVE\0",
            (false, true) => "UP GLIDE    DOWN BUILD    START LEAVE\0",
            (true, false) => "FACE KEYS LOOK   UP GET OUT   START PAUSE\0",
            (false, false) => "UP GLIDE    DOWN BUILD    START GUIDE / PAUSE\0",
        };
        label(22, 246, hint);
    }
}
#[cfg(feature = "play-timing")]
mod pace;

pub unsafe fn run() {
    #[cfg(feature = "lava-light")]
    crate::emit("FC LAVA LIGHT\n");
    #[cfg(feature = "lava-bounds")]
    crate::emit("FC LAVA BOUNDS\n");
    #[cfg(feature = "play-prefix")]
    crate::emit("FC EDIT PREFIX\n");
    #[cfg(feature = "play-cycle")]
    crate::emit(match env!("FC_LIGHTING") {
        "initial" => "FC PREVIEW INITIAL\n",
        "batch" => "FC PREVIEW BATCH\n",
        "bank" => "FC PREVIEW BANK\n",
        "fair" => "FC PREVIEW FAIR\n",
        _ => "FC PREVIEW CYCLE\n",
    });
    #[cfg(feature = "play-preview")]
    crate::emit("FC PREVIEW QUADS\n");
    #[cfg(feature = "play-preview")]
    if option_env!("FC_EDIT_MS") == Some("auto") {
        crate::emit("FC EDIT AUTO\n");
        if crate::scene::early_sharing() {
            crate::emit("FC DENSE WORDS\n");
        }
    }
    if env!("PV_LINK") == "0" {
        psp::enable_home_button();
    }
    let t = Terrain::islands(env!("FC_SEED").parse().unwrap());
    let mut game = Game::new(t);
    let mut revision = None;
    #[cfg(feature = "local-tiles")]
    let mut scene = Scene::with_local_tiles();
    #[cfg(not(feature = "local-tiles"))]
    let mut scene = Scene::new();
    sceCtrlSetSamplingMode(CtrlMode::Analog);
    ge::init(false);
    upload_actors();
    crate::ui::loading("GENERATING ISLANDS...\0");
    scene.preload(t, game.player.base, 6);
    scene.extend(512, true);
    let mut line = String::with_capacity(128);
    // The PSPLink build is a bounded hardware test. No reset or host command is needed to exit.
    let linked = env!("PV_LINK") == "1";
    let restore_name = option_env!("FC_RESTORE_TRIAL").unwrap_or("off");
    // Both sharing thresholds use the same load and timing protocol.
    let restore_trial = if restore_name != "off" && crate::scene::early_sharing() {
        "spans"
    } else {
        restore_name
    };
    // Only the PPSSPP restore trials measure active play after a load.
    // Do not include the pause menu, disk I/O or the initial island.
    let profile_restore = !linked
        && matches!(
            restore_trial,
            "repeat" | "reserve" | "shared" | "windowed" | "spans" | "reference" | "frustum"
        );
    let cold_load = profile_restore || matches!(restore_trial, "full" | "packed" | "planned");
    let mut restored = false;
    let mut frames = 0u32;
    let mut elapsed = 0u32;
    let mut max_list = 0;
    let mut max_calls = 0;
    let mut max_faces = 0;
    let mut power = farcraft::trial::Power::default();
    let mut next_check = 0;
    if linked {
        crate::emit("FC LINK READY\n");
    }
    #[cfg(feature = "play-timing")]
    let mut timing = pace::Trace::new();
    #[cfg(feature = "shore-route")]
    let mut shore = None;
    let start = clock();
    let mut previous = start.wrapping_sub(16667);
    while !game.quit {
        let now = clock();
        if linked {
            let elapsed = now.wrapping_sub(start);
            if elapsed >= 20_000_000 {
                break;
            }
            if elapsed >= next_check {
                if !crate::trial::ready(&mut power) {
                    crate::emit("FC POWER STOP\n");
                    break;
                }
                next_check = elapsed + 500_000;
            }
        }
        let us = now.wrapping_sub(previous);
        previous = now;
        let input = read();
        let pressed = input.keys & !game.old;
        if env!("PV_LINK") == "0"
            && game.paused
            && game.selected == 0
            && pressed & (farcraft::input::SQUARE | farcraft::input::TRIANGLE) != 0
        {
            #[cfg(feature = "play-timing")]
            timing.interrupt();
            // Keep both peers on the tested opaque path. The previous
            // frame has retired and the solo setting stays on this device.
            #[cfg(feature = "play-water")]
            let water = core::mem::take(&mut game.water_effects);
            crate::adhoc::run(
                &mut game,
                &mut scene,
                &mut line,
                pressed & farcraft::input::SQUARE != 0,
            );
            #[cfg(feature = "play-water")]
            {
                game.water_effects = water;
            }
            previous = clock();
            game.old = read().keys;
            game.notice = None;
            // Draw the menu again before sleeping on an idle input.
            let (faces, _) = frame(&mut game, &mut scene);
            sceGuFinish();
            ge::wait();
            draw_hud(&game, us, faces, &mut line, Hud::for_world(revision));
            sceDisplayWaitVblankStart();
            sceGuSwapBuffers();
            continue;
        }
        let idle = (game.paused || game.panel) && input.keys == game.old;
        #[cfg(feature = "wade")]
        {
            // PPSSPP Headless injects buttons but not analog axes. Keep
            // the menu and START real, feed the stick once per fixed tick.
            let beach = game.world == 1 && !game.panel && !game.paused && input.keys == 0;
            game.advance(us, |tick| {
                if beach {
                    farcraft::benchmark::wade(tick)
                } else {
                    input
                }
            });
        }
        #[cfg(all(feature = "shore-route", not(feature = "wade")))]
        {
            let playing = !game.paused && !game.panel && input.keys == 0;
            game.advance(us, |tick| match shore {
                Some((start, returning)) if playing => {
                    #[cfg(feature = "camp-route")]
                    let pad = farcraft::benchmark::camp_recovery;
                    #[cfg(not(feature = "camp-route"))]
                    let pad = farcraft::benchmark::shore;
                    pad(tick.wrapping_sub(start), returning)
                }
                _ => input,
            });
        }
        #[cfg(not(any(feature = "wade", feature = "shore-route")))]
        game.advance(us, |_| input);
        #[cfg(feature = "play-timing")]
        if game.paused || game.panel || game.action.is_some() {
            timing.interrupt();
        }
        if idle && game.action.is_none() {
            sceDisplayWaitVblankStart();
            continue;
        }
        let mut restore_stats = None;
        if let Some(action) = game.action.take() {
            let measuring = !linked && restore_trial != "off" && matches!(action, Action::Load(_));
            let requested = if measuring { clock() } else { 0 };
            #[cfg(feature = "play-water")]
            let water = game.water_effects;
            game.notice = Some(match action {
                Action::Benchmark => {
                    let result = crate::trial::run(&mut line);
                    game.old = read().keys;
                    result
                }
                Action::Save => {
                    let expected = match game.notice {
                        Some(Notice::ConfirmSave(stamp)) => Some(stamp),
                        _ => revision,
                    };
                    match crate::storage::write(&game, expected) {
                        Ok(crate::storage::Outcome::Saved(stamp)) => {
                            revision = Some(stamp);
                            game.bind(game.save_target);
                            Notice::Saved
                        }
                        Ok(crate::storage::Outcome::Confirm(stamp)) => Notice::ConfirmSave(stamp),
                        Err(e) => Notice::Failed(e),
                    }
                }
                Action::Create => match crate::storage::vacant(game.target) {
                    Ok(()) => {
                        let world = game.target;
                        let t = Terrain::islands(game.seed());
                        crate::ui::loading("GENERATING ISLANDS...\0");
                        game = Game::new(t);
                        #[cfg(feature = "shore-route")]
                        {
                            shore = None;
                        }
                        revision = None;
                        game.bind(world);
                        game.old = input.keys;
                        game.paused = true;
                        game.selected = 3;
                        scene.preload(t, game.player.base, 6);
                        scene.extend(512, true);
                        Notice::Created
                    }
                    Err(e) => Notice::Failed(e),
                },
                Action::Load(choice) => match crate::storage::load(game.target, choice) {
                    Ok((_, LoadState::Conflict(records), _)) if choice.is_none() => {
                        Notice::Choose(records)
                    }
                    Ok((s, state, stamp)) => {
                        revision = Some(stamp);
                        crate::ui::loading("RESTORING WORLD...\0");
                        let world = game.target;
                        let before = if measuring { clock() } else { 0 };
                        // The old scene is still valid until Snapshot::restore
                        // replaces the world. Compare both edit maps here.
                        let mut kept = if !linked
                            && !cold_load
                            && (crate::RENDER == "stable" || cfg!(feature = "play-preview"))
                            && option_env!("FC_ROOM_TRACE") != Some("1")
                            && game.terrain == s.terrain
                            && game.pending.is_empty()
                        {
                            scene.retain_island(
                                s.terrain,
                                s.player.base,
                                6,
                                &game.edits,
                                &s.edits,
                                restore_trial != "reuse",
                            )
                        } else {
                            None
                        };
                        s.restore(&mut game);
                        #[cfg(feature = "shore-route")]
                        {
                            use farcraft::inventory::{BUCKET, WATER_BUCKET};
                            let island = world == 0 && game.terrain == Terrain::islands(8111);
                            let pails = (game.bag.count(BUCKET), game.bag.count(WATER_BUCKET));
                            #[cfg(not(feature = "camp-route"))]
                            {
                                shore = (island && matches!(pails, (1, 0) | (0, 1)))
                                    .then_some((game.ticks, pails.1 == 1));
                            }
                            #[cfg(feature = "camp-route")]
                            {
                                let at_home = game.player.xyz() == [8, 31, 5]
                                    && game.life.grave == [31, 21, 6]
                                    && game.life.lost[BUCKET as usize] == 1
                                    && pails == (0, 0);
                                let at_sea = game.player.xyz() == [24, 23, 7]
                                    && game.life.deaths == 0
                                    && pails == (1, 0);
                                shore = (island
                                    && !game.bag.creative
                                    && game.life.home == [8, 30, 5]
                                    && (at_home || at_sea))
                                    .then_some((game.ticks, at_home));
                            }
                        }
                        game.bind(world);
                        game.old = input.keys;
                        if kept.is_some() {
                            scene.load_chunks(&game.edits, usize::MAX);
                            if kept != Some(0) && scene.stream.as_ref().unwrap().stats.rejected != 0
                            {
                                // A retained allocation must never cost the restored
                                // world a detail chunk. Retry with a fresh cache.
                                kept = None;
                            }
                        }
                        if kept.is_none() {
                            scene.preload_restored(
                                game.terrain,
                                game.player.base,
                                6,
                                &mut game.edits,
                            );
                        }
                        let far = scene.restore_view();
                        if measuring {
                            let stream = scene.stream.as_ref().unwrap();
                            restore_stats = Some((
                                requested,
                                clock().wrapping_sub(before),
                                kept.unwrap_or(0),
                                stream.stats.generated,
                                stream.stats.rejected,
                                far,
                            ));
                        }
                        match choice {
                            Some(choice) => Notice::Conflict(choice.branch),
                            None if stamp.copy_only() => Notice::ProtectedBackup,
                            None if matches!(state, LoadState::Recovered(_)) => Notice::Recovered,
                            None => Notice::Loaded,
                        }
                    }
                    Err(e) => Notice::Failed(e),
                },
            });
            // Loading and creating replace Game, but not local preferences.
            #[cfg(feature = "play-water")]
            {
                game.water_effects = water;
            }
            previous = clock();
        }
        let (faces, calls) = frame(&mut game, &mut scene);
        let playing = profile_restore && restored && !game.paused && !game.panel;
        if playing {
            max_list = max_list.max(sceGuCheckList());
            max_calls = max_calls.max(calls);
            max_faces = max_faces.max(faces);
        }
        sceGuFinish();
        scene.prepare_next(&game);
        #[cfg(feature = "play-timing")]
        let t = clock();
        ge::wait();
        #[cfg(feature = "play-timing")]
        let u = clock();
        draw_hud(&game, us, faces, &mut line, Hud::for_world(revision));
        building_labels(&scene, &mut line);
        #[cfg(feature = "play-timing")]
        let v = clock();
        sceDisplayWaitVblankStart();
        #[cfg(feature = "play-timing")]
        let w = clock();
        sceGuSwapBuffers();
        #[cfg(feature = "play-timing")]
        timing.swapped(&game, &scene, [t, u, v, w], [faces, calls]);
        if playing {
            frames += 1;
            elapsed = elapsed.wrapping_add(clock().wrapping_sub(now));
        }
        if let Some((requested, load, kept, built, rejected, far)) = restore_stats {
            restored = true;
            let total = clock().wrapping_sub(requested);
            line.clear();
            writeln!(
                line,
                "FC RESTORE {restore_name} {kept} {built} {rejected} {load} {total}"
            )
            .unwrap();
            if restore_trial == "far" {
                writeln!(line, "FC HORIZON {far}").unwrap();
            }
            if profile_restore {
                let h = scene.horizon.as_ref().unwrap();
                writeln!(
                    line,
                    "FC RESERVE {} {}",
                    h.grid.is_some() as u8,
                    h.geometry.len() * size_of::<farcraft::lod::FarVertex>()
                )
                .unwrap();
            }
            if cold_load {
                let stream = scene.stream.as_ref().unwrap();
                let quads: usize = stream.slots.iter().map(|s| s.quads()).sum();
                writeln!(
                    line,
                    "FC DETAIL {} {} {} {} {}",
                    stream.stats.peak,
                    stream.stats.packed,
                    stream.stats.planned,
                    quads,
                    scene.horizon.as_ref().unwrap().fallback
                )
                .unwrap();
            }
            crate::emit(&line);
            if matches!(
                restore_trial,
                "reserve" | "shared" | "windowed" | "spans" | "reference" | "frustum"
            ) {
                line.clear();
                writeln!(
                    line,
                    "FC SPACE {} {} {}",
                    game.world,
                    sceKernelTotalFreeMemSize(),
                    sceKernelMaxFreeMemSize()
                )
                .unwrap();
                if matches!(
                    restore_trial,
                    "shared" | "windowed" | "spans" | "reference" | "frustum"
                ) {
                    let s = scene.stream.as_ref().unwrap();
                    writeln!(
                        line,
                        "FC LAYERS {} {}",
                        s.slots.iter().filter(|k| k.upper().is_some()).count(),
                        s.shared_bytes()
                    )
                    .unwrap();
                    if restore_trial == "spans" {
                        writeln!(
                            line,
                            "FC PARTS {} {}",
                            s.slots
                                .iter()
                                .filter_map(|k| k.upper())
                                .filter(|u| u.private_bytes() != 0)
                                .count(),
                            s.local_upper_bytes()
                        )
                        .unwrap();
                    }
                }
                crate::emit(&line);
            }
        }
    }
    if profile_restore {
        let stream = scene.stream.as_ref().unwrap();
        line.clear();
        writeln!(
            line,
            "FC QUEUE {} {} {} {} {} {} {}",
            stream.stats.generated,
            stream.stats.rejected,
            stream.pending(),
            scene.horizon.as_ref().unwrap().fallback,
            scene.profile[0],
            scene.profile[1],
            scene.late
        )
        .unwrap();
        writeln!(
            line,
            "FC DISPLAY {frames} {elapsed} {max_list} {max_calls} {max_faces}"
        )
        .unwrap();
        writeln!(
            line,
            "FC CAMERA {} {}",
            game.player.yaw.to_bits(),
            game.player.pitch.to_bits()
        )
        .unwrap();
        crate::emit(&line);
    }
    sceGuTerm();
    #[cfg(feature = "play-timing")]
    timing.report(&mut line);
    #[cfg(all(feature = "ripples", not(feature = "play-water")))]
    crate::emit("FC RIPPLES\n");
    #[cfg(all(feature = "water-grade", not(feature = "play-water")))]
    crate::emit("FC GRADE\n");
    #[cfg(all(feature = "water-falls", not(feature = "play-water")))]
    crate::emit("FC FALLS\n");
    #[cfg(feature = "renew-sources")]
    crate::emit("FC RENEW\n");
    #[cfg(feature = "wade")]
    crate::emit("FC WADE\n");
    #[cfg(all(feature = "shore-route", not(feature = "camp-route")))]
    crate::emit("FC SHORE\n");
    #[cfg(feature = "camp-route")]
    crate::emit("FC CAMP\n");
    #[cfg(feature = "sea-refill")]
    crate::emit("FC SEA REFILL\n");
    #[cfg(feature = "sea-pail")]
    crate::emit("FC SEA PAIL\n");
    #[cfg(feature = "water-pail")]
    crate::emit("FC WATER PAIL\n");
    #[cfg(all(feature = "shallows", not(feature = "play-water")))]
    {
        line.clear();
        writeln!(
            line,
            "FC SHALLOWS {} {} {}",
            env!("FC_SHALLOWS"),
            scene.shallows.bytes(),
            scene.shallows.fallbacks
        )
        .unwrap();
        crate::emit(&line);
    }
    #[cfg(any(feature = "play-cycle", feature = "lava-spare"))]
    if let Some(stream) = scene.stream.as_ref() {
        line.clear();
        writeln!(
            line,
            "FC RECALLED {} {}",
            stream.stats.recalled, stream.stats.generated
        )
        .unwrap();
        crate::emit(&line);
        #[cfg(feature = "lava-spare")]
        {
            let mode = if cfg!(feature = "lava-falls") {
                "falls"
            } else if cfg!(feature = "lava-streams") {
                "streams"
            } else if cfg!(feature = "lava-current") {
                "current"
            } else if cfg!(feature = "lava-hue") {
                "hue"
            } else if cfg!(feature = "lava-tone") {
                "tone"
            } else if cfg!(feature = "lava-rim") {
                "rim"
            } else if cfg!(feature = "lava-batch") {
                "batch"
            } else if cfg!(feature = "lava-bank") {
                "bank"
            } else {
                "spare"
            };
            line.clear();
            writeln!(
                line,
                "FC LAVA REUSE {mode} {} {}",
                stream.stats.peak,
                stream.history_bytes()
            )
            .unwrap();
            crate::emit(&line);
        }
    }
    crate::emit("FC EXIT\n");
}

pub fn underground(g: &mut Game) {
    let world = g.terrain;
    let [x, y, z] = (-64..64)
        .flat_map(|x| (-64..64).map(move |z| (x, z)))
        .find_map(|(x, z)| {
            let [low, high] = world.column(x, z).cave;
            (high >= low + 3).then_some([x, low as i32 + 1, z])
        })
        .unwrap();
    g.player.base = farcraft::stream::key(x, z);
    g.player.pos = [
        x.rem_euclid(16) as f32 + 0.5,
        y as f32,
        z.rem_euclid(16) as f32 + 0.5,
    ];
    g.player.switch(farcraft::simulation::Mode::Fly);
}

// Test island for paired camera captures. The passenger and slopes use
// the same rail and passenger code as normal play.
fn rail_course(g: &mut Game) {
    use farcraft::rail::{CART, RAIL};
    for x in -2..=27 {
        let y = if (6..15).contains(&x) { 79 } else { 78 };
        assert!(g.modify([x, y, 8], RAIL));
        if x % 5 == 3 {
            for z in [6, 10] {
                for height in 0..4 {
                    assert!(g.modify([x, y + height, z], if height == 3 { 10 } else { 6 }));
                }
            }
        }
    }
    g.bag.facing = 1;
    assert!(g.launch_cart([-2, 78, 8], CART) && g.board([-2, 78, 8]));
    g.player.yaw = core::f32::consts::FRAC_PI_2;
    g.player.pitch = -0.31;
    g.pending.clear();
}

// A warehouse above the islands for side-by-side material comparisons.
// The normal freight simulation moves stock between the two end chests.
fn depot_course(g: &mut Game) {
    use farcraft::{
        depot::{CHEST, EJECT, FILTER, INTAKE, PIPE},
        life::{KILN, REAPER},
        motion::{GATE, RAM},
        pulse::{CLOCK, LEVER, WIRE},
        rail::{CARGO, DETECT, RAIL},
        simulation::Mode,
    };
    for x in 1..=15 {
        for z in 3..=7 {
            assert!(g.modify([x, 79, z], 3));
        }
        for z in 3..=4 {
            assert!(g.modify([x, 80, z], 6));
        }
    }
    for (x, item) in [
        CHEST, KILN, CHEST, INTAKE, PIPE, FILTER, EJECT, RAM, GATE, WIRE, CLOCK, LEVER, REAPER,
    ]
    .into_iter()
    .enumerate()
    {
        assert!(g.modify([x as i32 + 2, 81, 4], item));
    }
    for x in 2..=14 {
        assert!(g.modify([x, 80, 6], if x == 8 { DETECT } else { RAIL }));
    }
    g.bag.facing = 2;
    assert!(g.modify([2, 80, 5], CHEST));
    assert!(g.deposit([2, 80, 5], 6, 32));
    g.bag.facing = 1;
    assert!(g.modify([14, 80, 5], CHEST));
    assert!(g.launch_cart([2, 80, 6], CARGO));
    g.player.pos = [3.5, 81.4, 9.5];
    g.player.yaw = 0.;
    g.player.pitch = -0.39;
    g.player.switch(Mode::Fly);
    g.pending.clear();
}

/// After the GE fence, inspect the exact detail grid used for this movie
/// frame. Private work in prepare_next is not resident until publication.
#[cfg(feature = "movie-coverage")]
fn trace_coverage(scene: &Scene, frame: usize, tick: u32, line: &mut String) {
    let stream = scene.stream.as_ref().unwrap();
    let [x, z] = stream.center;
    let r = stream.radius;
    let count = scene.horizon.as_ref().unwrap().fallback;
    line.clear();
    write!(
        line,
        "FC COVER {frame} {tick} {x} {z} {} {count} {}",
        stream.pending(),
        env!("FC_BUDGET")
    )
    .unwrap();
    for j in z - r..=z + r {
        let mut bits = 0u32;
        for i in 0..=2 * r {
            if !stream.has([x - r + i, j]) {
                bits |= 1 << i;
            }
        }
        write!(line, " {bits:x}").unwrap();
    }
    line.push('\n');
    crate::emit(line);
    line.clear();
}

// Headless PPSSPP only. A fixed step per frame keeps file I/O out of timing trials.
pub unsafe fn movie() {
    let path = c"ms0:/FCFRAMES.RAW";
    let fd = sceIoOpen(
        path.as_ptr().cast(),
        IoOpenFlags::WR_ONLY | IoOpenFlags::CREAT | IoOpenFlags::EXCL,
        0o600,
    );
    if fd.0 < 0 {
        return;
    }
    let seed = env!("FC_SEED").parse().unwrap();
    let t = if matches!(
        crate::MODE,
        "geology"
            | "tower"
            | "tower-pass"
            | "tower-lines"
            | "tower-unload"
            | "tower-water"
            | "tower-deck"
            | "tower-farm"
            | "current"
            | "bend"
            | "underground"
            | "rail"
            | "railstep"
            | "depot"
            | "shuttle"
            | "workshop"
            | "relamp"
            | "herd12"
            | "herd24"
            | "herd48"
            | "items96"
            | "items192"
            | "mixed192"
    ) {
        Terrain::islands(seed)
    } else {
        Terrain::classic(seed)
    };
    let mut g = Game::new(t);
    #[cfg(feature = "tower")]
    let Some(mut trial) = crate::tower::Trial::load(&mut g) else {
        sceIoClose(fd);
        return;
    };
    match crate::MODE {
        #[cfg(feature = "tower")]
        "tower" | "tower-pass" | "tower-lines" | "tower-unload" | "tower-water" | "tower-deck"
        | "tower-farm" | "current" | "bend" => {}
        "underground" => underground(&mut g),
        "rail" | "railstep" => rail_course(&mut g),
        "depot" => depot_course(&mut g),
        "workshop" => farcraft::benchmark::workshop(&mut g),
        "relamp" => farcraft::benchmark::relamp(&mut g),
        "shuttle" => {
            depot_course(&mut g);
            g.player.pos = [8.5, 84., 14.];
            g.player.pitch = -0.48;
        }
        "herd12" => farcraft::wild::herd(&mut g, 12),
        "herd24" => farcraft::wild::herd(&mut g, 24),
        "herd48" => farcraft::wild::herd(&mut g, 48),
        "items96" => farcraft::depot::yard(&mut g, 96, false),
        "items192" | "mixed192" => farcraft::depot::yard(&mut g, 192, crate::MODE == "mixed192"),
        "archive" => {
            g.edits = farcraft::benchmark::archive();
            g.player.pitch = -0.72;
        }
        "build" => g.player.pitch = -0.72,
        "walk" | "geology" => {}
        _ => g.route(crate::MODE),
    }
    ge::init(false);
    upload_actors();
    let mut scene = Scene::new();
    scene.preload_with(
        t,
        g.player.base,
        env!("FC_RADIUS").parse().unwrap(),
        &g.edits,
    );
    scene.extend(env!("FC_FAR").parse().unwrap(), true);
    let mut line = String::with_capacity(128);
    // Save-based routes can begin after settling the machinery.
    // Report elapsed simulation ticks on the same scale as flights.
    #[cfg(feature = "movie-coverage")]
    let first_tick = g.ticks;
    let per_tick = option_env!("FC_PER_TICK") == Some("1");
    // Replay overload deterministically at four simulation ticks per image.
    let (dt, rate) = if crate::MODE == "tower-lines" {
        (66_667, 15)
    } else if per_tick {
        (16_667, 60)
    } else {
        (33_334, 30)
    };
    let count = env!("PV_SECONDS").parse::<usize>().unwrap() * rate;
    let mut replay = crate::replay::Replay::default();
    for i in 0..count {
        if crate::replay::ENABLED {
            let (faces, _) = replay.submit(i, &mut g, &mut scene, 2);
            sceGuFinish();
            replay.prepare(i, count, &mut g, &mut scene, faces, &mut line, 2);
            ge::wait();
            replay.complete(&mut scene);
        } else {
            g.advance(dt, |tick| match crate::MODE {
                #[cfg(feature = "tower")]
                "tower" | "tower-pass" | "tower-lines" | "tower-unload" | "tower-water"
                | "tower-deck" | "tower-farm" | "current" | "bend" => trial.input(tick),
                "walk" | "geology" => Input::demo(tick),
                "build" | "archive" | "workshop" => Input::build(tick),
                "relamp" => farcraft::benchmark::lamp_input(tick),
                "depot" if tick < 360 => Input {
                    x: 38,
                    ..Input::default()
                },
                _ => Input::default(),
            });
            if crate::MODE == "underground" {
                g.player.yaw = g.ticks as f32 * (0.8 / 60.);
            }
            let before = scene.profile[3];
            let (faces, calls) = frame(&mut g, &mut scene);
            let bytes = sceGuFinish();
            scene.prepare_next(&g);
            ge::wait();
            if matches!(crate::MODE, "depot" | "shuttle") {
                line.clear();
                writeln!(
                    line,
                    "FC CART {} {} {} {}",
                    g.ticks, scene.depot_x[0], scene.depot_x[1], scene.depot_us
                )
                .unwrap();
                writeln!(
                    line,
                    "FC DEPOT {} {} {} {} {faces} {calls} {bytes} {}",
                    g.ticks,
                    g.total(6),
                    g.sim.node([2, 80, 5]).unwrap().count,
                    g.sim.node([14, 80, 5]).unwrap().count,
                    scene.profile[3].wrapping_sub(before)
                )
                .unwrap();
                crate::emit(&line);
                line.clear();
            }
            #[cfg(feature = "postwait")]
            let fence = clock();
            #[cfg(feature = "movie-coverage")]
            trace_coverage(&scene, i, g.ticks - first_tick, &mut line);
            #[cfg(feature = "postwait")]
            scene.post_wait(&g, fence);
            hud(&g, dt, faces, &mut line);
            #[cfg(feature = "tower")]
            {
                trial.observe(&g);
                trial.published(&g, scene.cutter_mask);
                trial.hud(&mut line);
                if crate::VIEW == "tower-farm" {
                    building_labels(&scene, &mut line);
                }
            }
        }
        sceDisplayWaitVblankStart();
        sceGuSwapBuffers();
        let base = sceGeEdramGetAddr().add((i % 2) * 512 * 272 * 4);
        if sceIoWrite(fd, base.cast(), 512 * 272 * 4) != 512 * 272 * 4 {
            break;
        }
    }
    sceIoClose(fd);
    #[cfg(feature = "tower")]
    {
        if matches!(crate::MODE, "current" | "bend") {
            let [x, y, z] = g.player.xyz();
            line.clear();
            writeln!(
                line,
                "PV {} PLAYER {} {x} {y} {z} {} {}",
                crate::RUN,
                g.ticks,
                g.paused as u8,
                g.player.impacts
            )
            .unwrap();
            crate::emit(&line);
        }
        trial.report(&mut g, &mut line);
    }
    #[cfg(feature = "postwait")]
    scene.report_post_wait();
    let stream = scene.stream.as_ref().unwrap();
    let far = scene.horizon.as_ref().unwrap();
    line.clear();
    writeln!(
        line,
        "FC MOVIE {} {} {} {} {} {}",
        stream.radius,
        stream.slots.len(),
        far.distance,
        far.patches.len(),
        scene.peak_fallback,
        far.fallback
    )
    .unwrap();
    crate::emit(&line);
    sceGuTerm();
}
