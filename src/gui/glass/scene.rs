//! 同一份布局供构建脚本绘图和界面取样。每个区域留出边距供线性过滤。
pub const SIDE: usize = 2048;
pub const PALETTES: usize = 3;
pub const HEIGHT: usize = SIDE * PALETTES;
pub const SPLIT: usize = 1344;
pub const PLAIN_HEIGHT: usize = 192;

pub fn tile(dark: bool, welcome: bool) -> [usize; 4] {
    let top = if dark { SIDE / 2 } else { 0 };
    if welcome {
        [16, top + 16, SPLIT - 32, SIDE / 2 - 32]
    } else {
        [SPLIT + 16, top + 260, SIDE - SPLIT - 32, 504]
    }
}
