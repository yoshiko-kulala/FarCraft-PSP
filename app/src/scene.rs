use crate::graphics as ge;
use alloc::vec::Vec;
use farcraft::{
    benchmark::texture,
    camera,
    render::{self, Mesh, Vertex, Work, BATCH},
    stream::{Key, Stream},
    terrain::Terrain,
};
use psp::sys::*;
pub struct Scene {
    pub stream: Option<Stream>,
    pub late: u32,
    pub gaps: u32,
    pub worst_step: u32,
    pub chunks: Vec<(i32, i32, Mesh)>,
    indices: Vec<u16>,
    pixels: psp::Align16<[u8; 512]>,
    palette: psp::Align16<[u32; 16]>,
}
impl Scene {
    pub fn new() -> Self {
        let (mut palette, tex) = texture("clut4");
        // Low-contrast grain avoids shimmering on distant columns.
        for (i, c) in palette.iter_mut().enumerate() {
            *c = 0xff000000 | (225 + i as u32 * 2) * 0x010101;
        }
        let mut pixels = [0; 512];
        pixels.copy_from_slice(&tex);
        Self {
            chunks: Vec::new(),
            stream: None,
            late: 0,
            gaps: 0,
            worst_step: 0,
            indices: render::indices(),
            pixels: psp::Align16(pixels),
            palette: psp::Align16(palette),
        }
    }
    pub unsafe fn load(&mut self, t: Terrain) {
        let mut w = Work::default();
        for z in -3..=1 {
            for x in -2..=2 {
                assert!(w.generate(t, x * 16, z * 16));
                ge::writeback(&w.mesh.vertices);
                self.chunks
                    .push((x * 16, z * 16, core::mem::take(&mut w.mesh)));
            }
        }
        self.upload();
    }
    unsafe fn upload(&self) {
        ge::writeback(&self.indices);
        ge::writeback(&self.palette.0);
        ge::writeback(&self.pixels.0);
    }
    pub unsafe fn preload(&mut self, t: Terrain, center: Key, r: i32) {
        let mut stream = Stream::new(t, r, 8 << 20);
        stream.focus(center, [0., -1.], [0.; 2]);
        while stream.pending() > 0 {
            if let Some(i) = stream.step() {
                ge::writeback(&stream.slots[i].mesh.vertices);
            }
        }
        self.stream = Some(stream);
        self.upload();
    }
    pub unsafe fn update(
        &mut self,
        center: Key,
        forward: [f32; 2],
        motion: [f32; 2],
        sliced: bool,
    ) {
        let t = crate::clock();
        let stream = self.stream.as_mut().unwrap();
        stream.focus(center, forward, motion);
        let mut n = 0;
        while stream.pending() > 0 {
            if let Some(i) = stream.step() {
                ge::writeback(&stream.slots[i].mesh.vertices);
            }
            n += 1;
            if sliced && (n >= 6 || crate::clock().wrapping_sub(t) >= 4000) {
                break;
            }
        }
        self.worst_step = self.worst_step.max(crate::clock().wrapping_sub(t));
        if stream.pending() > 0 {
            self.late += 1;
        }
        if !stream.has(center) {
            self.gaps += 1;
        }
    }
    fn meshes(&self) -> impl Iterator<Item = (i32, i32, &Mesh)> {
        let fixed = self.chunks.iter().map(|(x, z, m)| (*x, *z, m));
        fixed.chain(self.stream.iter().flat_map(|s| {
            s.slots.iter().filter_map(move |slot| {
                let [x, z] = slot.key?;
                Some(((x - s.center[0]) * 16, (z - s.center[1]) * 16, &slot.mesh))
            })
        }))
    }
    pub unsafe fn frame(&self, eye: [f32; 3], yaw: f32, pitch: f32) -> (usize, usize) {
        let sky = 0xffe8d8b3;
        ge::begin(sky, camera::view(eye, yaw, pitch));
        sceGuEnable(GuState::Fog);
        sceGuFog(35., 95., sky);
        ge::texture(
            TexturePixelFormat::PsmT4,
            false,
            self.pixels.0.as_ptr().cast(),
            self.palette.0.as_ptr().cast(),
        );
        sceGuTexScale(4., 4.);
        let mut calls = 0;
        let mut faces = 0;
        for (x, z, mesh) in self.meshes() {
            ge::matrix(
                MatrixMode::Model,
                camera::model(128., [x as f32, 0., z as f32]),
            );
            for chunk in mesh.vertices.chunks(BATCH * 4) {
                sceGuDrawArray(
                    GuPrimitive::Triangles,
                    VertexType::TEXTURE_8BIT
                        | VertexType::COLOR_5650
                        | VertexType::VERTEX_8BIT
                        | VertexType::INDEX_16BIT,
                    (chunk.len() / 4 * 6) as i32,
                    self.indices.as_ptr().cast(),
                    chunk.as_ptr().cast(),
                );
                calls += 1;
                faces += chunk.len() / 4;
            }
        }
        sceGuDisable(GuState::Texture2D);
        sceGuDisable(GuState::Fog);
        (faces, calls)
    }
    pub fn index_bytes(&self) -> usize {
        self.indices.len() * 2
    }
    pub fn vertex_bytes(&self) -> usize {
        self.meshes()
            .map(|(_, _, m)| m.vertices.len() * size_of::<Vertex>())
            .sum()
    }
}
