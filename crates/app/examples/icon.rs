//! Draws the app icon with our own renderer: `cargo run -p toplark --example icon [preview.png]`
//! rewrites `res/toplark.ico`.
use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::ExtendedColorType;
use toplark_gfx::*;

/// The same mark the app shows in About, on a 64-unit grid.
fn draw(px: u32) -> Canvas {
    let mut c = Canvas::new(64., 64., px as f32 / 64.);
    toplark_ui::app_mark(&mut c, rect(1., 1., 62., 62.));
    c
}

fn main() {
    let straight = |c: &Canvas| -> Vec<u8> {
        c.pixels()
            .chunks_exact(4)
            .flat_map(|p| {
                let a = p[3] as u32;
                let f = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a).min(255) as u8 };
                [f(p[0]), f(p[1]), f(p[2]), p[3]]
            })
            .collect()
    };
    let frames: Vec<IcoFrame> = [16, 20, 24, 32, 40, 48, 64, 128, 256]
        .iter()
        .map(|&n| IcoFrame::as_png(&straight(&draw(n)), n, n, ExtendedColorType::Rgba8).expect("encode"))
        .collect();
    let out = concat!(env!("CARGO_MANIFEST_DIR"), "/res/toplark.ico");
    IcoEncoder::new(std::fs::File::create(out).expect("create")).encode_images(&frames).expect("write");
    if let Some(p) = std::env::args().nth(1) {
        let mut sheet = Canvas::new(560., 280., 1.);
        sheet.fill_rect(sheet.bounds(), Color::hex(0x8a8f98));
        sheet.image_rect(&draw(256).to_image(), rect(10., 10., 256., 256.), 1.);
        let mut x = 280.;
        for n in [16u32, 24, 32, 48, 64] {
            sheet.image_rect(&draw(n).to_image(), rect(x, 10., n as f32, n as f32), 1.);
            x += n as f32 + 10.;
        }
        sheet.image_rect(&draw(16).to_image(), rect(280., 110., 128., 128.), 1.);
        sheet.save_png(p).expect("save");
    }
}
