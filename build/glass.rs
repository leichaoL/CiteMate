//! 三套配色从上到下排列。每套的上半区是浅色主题，下半区是深色主题。
use std::path::Path;
#[path = "../src/gui/glass/scene.rs"]
mod scene;

pub fn bake(out: &Path) {
    let palettes: [([Rgb; 6], [Rgb; 6]); scene::PALETTES] = [
        (
            // 青瓷与浅金
            [
                [245., 244., 233.],
                [185., 207., 193.],
                [116., 177., 159.],
                [208., 170., 121.],
                [51., 107., 94.],
                [255., 254., 240.],
            ],
            [
                [18., 27., 26.],
                [39., 72., 65.],
                [59., 139., 121.],
                [165., 125., 73.],
                [4., 27., 24.],
                [211., 226., 189.],
            ],
        ),
        (
            // 暖银灰
            [
                [248., 247., 244.],
                [205., 205., 201.],
                [163., 174., 171.],
                [184., 172., 160.],
                [86., 96., 97.],
                [255., 255., 255.],
            ],
            [
                [23., 25., 25.],
                [68., 70., 71.],
                [123., 133., 131.],
                [143., 133., 119.],
                [14., 19., 19.],
                [221., 222., 211.],
            ],
        ),
        (
            // 杏茶色
            [
                [254., 244., 223.],
                [233., 197., 168.],
                [231., 179., 127.],
                [194., 122., 90.],
                [140., 72., 47.],
                [255., 253., 236.],
            ],
            [
                [32., 23., 20.],
                [93., 55., 37.],
                [201., 124., 69.],
                [133., 74., 53.],
                [44., 24., 19.],
                [255., 212., 143.],
            ],
        ),
    ];
    let mut pixels = vec![0; scene::SIDE * scene::HEIGHT * 3];
    let blocks = pixels.chunks_exact_mut(scene::SIDE * scene::SIDE * 3);
    for (block, (light, dark)) in blocks.zip(palettes) {
        bake_palette(block, light, dark);
    }
    let bytes = zstd::bulk::compress(&pixels, 16).expect("压缩玻璃底图");
    std::fs::write(out.join("glass.rgb.zst"), bytes).expect("写入玻璃底图");
}

fn bake_palette(pixels: &mut [u8], light: [Rgb; 6], dark: [Rgb; 6]) {
    use scene::{SIDE, SPLIT};
    for (dark, colors) in [(false, light), (true, dark)] {
        for welcome in [true, false] {
            let [x, y, w, h] = scene::tile(dark, welcome);
            let rgb = texture(dark, welcome, w, h, colors);
            let top = if dark { SIDE / 2 } else { 0 };
            let columns = if welcome { 0..SPLIT } else { SPLIT..SIDE };
            let plain = if dark { [26, 31, 39] } else { [255; 3] };
            for row in top..top + SIDE / 2 {
                if !welcome && row < top + scene::PLAIN_HEIGHT {
                    for dst in
                        pixels[(row * SIDE + SPLIT) * 3..(row + 1) * SIDE * 3].chunks_exact_mut(3)
                    {
                        dst.copy_from_slice(&plain);
                    }
                    continue;
                }
                let sy = row.saturating_sub(y).min(h - 1);
                for col in columns.clone() {
                    let sx = col.saturating_sub(x).min(w - 1);
                    let src = 3 * (sy * w + sx);
                    let dst = 3 * (row * SIDE + col);
                    pixels[dst..dst + 3].copy_from_slice(&rgb[src..src + 3]);
                }
            }
        }
    }
}

type Rgb = [f32; 3];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
}

fn fade(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// 光带横截面。一面快速变暗，另一面的反光逐渐散开。
fn fold(rgb: Rgb, ink: Rgb, light: Rgb, d: f32, amount: f32) -> Rgb {
    if d.abs() > 0.31 {
        return rgb;
    }
    let side = fade(0.5 + d * 138.);
    let shade = (1. - fade(d.abs() * 3.4)) * (0.10 + 0.75 * side);
    let shine = (1. - side) * (1. - fade(d.abs() * 7.)) * 0.53
        + (1. - fade(d.abs() * 330.)) * 0.84
        + (1. - fade((d - 0.016).abs() * 40.)) * side * 0.17
        + (1. - fade((d - 0.115).abs() * 6.5)) * side * 0.32;
    mix(mix(rgb, ink, amount * shade), light, amount * shine.min(1.))
}

fn texture(dark: bool, welcome: bool, w: usize, h: usize, colors: [Rgb; 6]) -> Vec<u8> {
    let mut pixels = vec![0; w * h * 3];
    let [base, middle, left, right, deep, light] = colors;
    let paper = if dark {
        [24., 29., 32.]
    } else {
        [249., 248., 243.]
    };
    for col in 0..w {
        let u = (col as f32 + 0.5) / w as f32;
        let crest = 0.79 - 0.65 * u + 0.135 * (6.1 * u - 0.62).sin();
        let arc = 0.24 + 0.68 * u + 0.11 * (5.5 * u + 0.5).sin();
        let lip = 0.87 - 0.39 * u + 0.18 * (5.4 * u - 1.03).sin();
        let ink = mix(deep, right, fade((u - 0.36) * 1.7));
        let glow = mix(left, light, fade(u * 2.));
        let lower = mix(left, right, fade(u * 1.15 - 0.1));
        let ribbon = 1.18 - 0.48 * (u * 3.2 + 1.42).cos().abs();
        for row in 0..h {
            let v = (row as f32 + 0.5) / h as f32;
            let upper = mix(base, middle, fade(0.68 * u + v * 0.74));
            let mut c = mix(upper, lower, 0.68 * fade(v * 1.33 - 0.25));
            c = fold(c, ink, light, arc - v, 0.69 * (1. - u));
            c = fold(c, ink, light, v - crest, 0.98);
            c = fold(c, deep, glow, lip - v, 0.83);
            c = fold(c, ink, light, (v - ribbon) * 1.4, 0.56);
            let t = if welcome {
                // 顶部先留出标题栏，压低深色主题右上角的亮线。
                fade((v - 0.052) / 0.15) * 0.95 + 0.05
            } else {
                // 光带穿过工具栏和底栏。中间区域由阅读面板柔化。
                let wave = 0.135 + 0.075 * (6.1 * u - 0.7).sin();
                c = fold(c, ink, glow, (v - wave) * 1.85, 0.89);
                c = fold(
                    c,
                    deep,
                    light,
                    (0.97 - v - 0.08 * (5.7 * u).sin()) * 2.4,
                    0.67,
                );
                let edge = fade(((u - 0.5).abs() - 0.27) * 4.4);
                let bar = fade(((v - 0.5).abs() - 0.22) * 5.);
                let t = if dark {
                    0.08 + 0.05 * edge.max(bar)
                } else {
                    0.12 + 0.15 * edge.max(bar)
                };
                t * (0.17 + 0.83 * fade(v * 22.))
            };
            let [r, g, b] = mix(paper, c, t).map(|n| n.round() as u8);
            let i = (row * w + col) * 3;
            pixels[i..i + 3].copy_from_slice(&[r, g, b]);
        }
    }
    if !welcome {
        // 压低窄亮边的锯齿，放大到高分屏时还保留光带的明暗转折。
        for step in [3, 3 * w] {
            let previous = pixels.clone();
            for i in step..pixels.len() - step {
                if step == 3 && (i / 3 % w == 0 || i / 3 % w == w - 1) {
                    continue;
                }
                let a = u16::from(previous[i - step]);
                let b = u16::from(previous[i]);
                let c = u16::from(previous[i + step]);
                pixels[i] = ((a + 2 * b + c + 2) / 4) as u8;
            }
        }
    }
    pixels
}
