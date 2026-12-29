use farcraft::{
    lod::Horizon,
    meshing::{mesh, Method},
    render::{Mesh, Work},
    stream::Stream,
    terrain::{Terrain, LIMIT},
};
use farcraft_me::{worker::*, Error, Job};

#[test]
fn terrain_mesh_and_apron() {
    for t in [
        Terrain::classic(7),
        Terrain::islands(73),
        Terrain::islands(u32::MAX),
    ] {
        let mut task = Task::new(Command::new(t, 0, 0));
        for (x, z) in [
            (0, 0),
            (-16, 32),
            (-224, -16),
            (LIMIT - 16, -LIMIT),
            (1234567, -7654321),
        ] {
            for y in [0, 16, 32, 48, 64, 80] {
                task.cmd = Command {
                    y,
                    ..Command::new(t, x, z)
                };
                for stage in &PIPELINE[..7] {
                    task.cmd.stage = *stage;
                    task.execute().unwrap();
                }
                let d = &task.data;
                for i in 0..256 {
                    assert_eq!(
                        d.biome_map()[i],
                        t.biome(x + i as i32 % 16, z + i as i32 / 16) as u8
                    );
                }
                for (i, b) in d.section().dense().into_iter().enumerate() {
                    assert_eq!(
                        b,
                        t.block(
                            x + i as i32 % 16,
                            y + i as i32 / 256,
                            z + (i as i32 / 16) % 16
                        )
                    );
                }
                let mut masks = [[0u16; 256]; 6];
                mesh(d.section(), Method::Visible, |f| {
                    let [u, v, w] = f.origin.map(usize::from);
                    masks[f.dir as usize][16 * v + w] |= 1 << u;
                });
                assert_eq!(d.visible(), &masks);
                let mut faces = vec![];
                mesh(d.section(), Method::Greedy, |f| faces.push(f));
                assert_eq!(d.faces(), faces);
                let mut reference = Mesh::default();
                assert!(reference.append(d.section(), y, QUADS));
                assert_eq!(reference.vertices, d.vertices_ref());
            }
            task.cmd.stage = Stage::Chunk;
            task.execute().unwrap();
            let mut reference = Work::default();
            assert!(reference.generate(t, x, z));
            assert_eq!(reference.mesh.vertices, task.data.vertices_ref());
        }
    }
}
#[test]
fn lod_patch_matches_horizon() {
    for far in [256, 512, 1024] {
        let t = Terrain::islands(7);
        let mut stream = Stream::new(t, 4, QUADS);
        stream.center = [-4, 0];
        let mut lod = Horizon::new(far);
        lod.sync(&stream, |_| {});
        let mut task = Task::new(Command::new(t, 0, 0));
        task.cmd.step = if far == 1024 { 16 } else { 8 };
        for (i, p) in lod.patches.iter().enumerate() {
            let [x, z] = p.key.unwrap();
            task.cmd.x = x * 64;
            task.cmd.z = z * 64;
            for stage in [Stage::Far, Stage::FarDirect] {
                task.cmd.stage = stage;
                task.execute().unwrap();
                assert_eq!(task.data.far_ref(), lod.patch(i));
            }
        }
    }
}
#[test]
fn invalid_dependency_or_position() {
    let mut task = Task::new(Command::new(Terrain::classic(1), 0, 0));
    for stage in [Stage::Fill, Stage::Cull, Stage::Ao, Stage::FarVertices] {
        task.cmd.stage = stage;
        assert_eq!(task.execute(), Err(Error::Invalid));
    }
    task.cmd.stage = Stage::Chunk;
    task.cmd.x = i32::MIN;
    assert_eq!(task.execute(), Err(Error::Invalid));
}
