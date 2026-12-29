//! Palette in ABGR word order. 0 denotes air.
pub const PALETTE: [u32; 16] = [
    0, 0xff6ac29d, 0xff5b93b2, 0xff9f9498, 0xffa7d8f4, 0xffd9b04c, 0xff476b84, 0xff63993f,
    0xff82cfcb, 0xffebece9, 0xff6490e4, 0xff96ba44, 0xff7e5362, 0xff467894, 0xff5ba8c9, 0xffdcfafb,
];
pub fn shade(material: u8, dir: u8) -> u32 {
    let color = PALETTE[material as usize % 16];
    let brightness = [167, 212, 116, 255, 184, 229][dir as usize];
    let rb = ((color & 0xff00ff) * brightness >> 8) & 0xff00ff;
    let g = ((color & 0x00ff00) * brightness >> 8) & 0x00ff00;
    0xff000000 | rb | g
}
