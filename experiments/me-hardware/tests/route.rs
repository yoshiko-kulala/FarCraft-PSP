use farcraft::edit::Change;
use farcraft_hw::{model::*, *};
use farcraft_me::{
    game::{Far, Fused, Packet, Payload},
    trace::route,
    worker::Stage,
    Job,
};

#[test]
fn t07_to_t10_reference() {
    let mut m = HostMockBackend::create(4).unwrap();
    m.initialize().unwrap();
    let (mut near, mut far, mut edited, mut cancelled) = (0, 0, 0, 0);
    let mut bytes = 0u64;
    for side in [9, 13, 17] {
        for distance in [256, 512, 1024] {
            let old = (near, far, edited, cancelled);
            for batch in route(side, distance) {
                if batch.name == "jump" {
                    m.change_world().unwrap()
                }
                for c in batch.jobs {
                    let distant = c.stage == Stage::Far;
                    let scale = if distant { 64 } else { 16 };
                    let key = [c.x / scale, c.z / scale];
                    let seed = c.terrain.seed;
                    if batch.name == "build" {
                        m.change_edit().unwrap()
                    }
                    let t = m
                        .submit(if distant {
                            Task::Far {
                                seed,
                                key,
                                step: c.step as u32,
                            }
                        } else {
                            Task::Near {
                                seed,
                                key,
                                edited: c.edit,
                            }
                        })
                        .unwrap();
                    if batch.name == "stop" {
                        m.cancel(t).unwrap();
                        m.step(t).unwrap();
                        assert!(!m.poll(t).unwrap());
                        cancelled += 1;
                        continue;
                    }
                    m.step(t).unwrap();
                    assert!(m.poll(t).unwrap());
                    let data = if distant {
                        let p = Far {
                            key,
                            ..Default::default()
                        };
                        Payload::Far(Box::new([p]), 1, c.step)
                    } else {
                        let mut f = Fused::new();
                        f.skylight = true;
                        if c.edit {
                            f.edits.0.push(Change {
                                cell: [c.x + 8, 32, c.z + 8],
                                material: 15,
                            });
                            edited += 1
                        }
                        Payload::Fused(Box::new(f))
                    };
                    let mut reference = Packet {
                        terrain: c.terrain,
                        key,
                        revision: 0,
                        data,
                    };
                    reference.execute().unwrap();
                    let mut expect = Vec::new();
                    match reference.data {
                        Payload::Far(p, _, s) => {
                            for v in &p[0].vertices[..if s == 8 { 256 } else { 64 }] {
                                expect.extend(v.color.to_le_bytes());
                                expect.extend(v.xyz.map(i16::to_le_bytes).concat());
                            }
                            far += 1;
                        }
                        Payload::Fused(f) => {
                            for v in &f.work.mesh.vertices {
                                expect.extend(v.uv);
                                expect.extend(v.color.to_le_bytes());
                                expect.extend(v.xyz.map(|x| x as u8));
                                expect.push(v.pad);
                            }
                            near += 1
                        }
                        _ => unreachable!(),
                    }
                    assert!(
                        m.vertices(t).unwrap() == expect,
                        "side={side} d={distance} key={key:?} edit={}",
                        c.edit
                    );
                    bytes += expect.len() as u64;
                    m.fence(t).unwrap();
                }
            }
            println!(
                "ROUTE {side},{distance},{},{},{},{}",
                near - old.0,
                far - old.1,
                edited - old.2,
                cancelled - old.3
            )
        }
    }
    m.drain().unwrap();
    m.acknowledge(m.epoch(), true, true).unwrap();
    m.shutdown().unwrap();
    assert_eq!((near + far, edited, cancelled), (16005, 36, 117));
    assert!(m.safe_to_release());
    println!("TOTAL near={near} far={far} edited={edited} cancelled={cancelled} bytes={bytes}");
}
