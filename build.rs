use image::imageops::FilterType;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=assets/chest.png");

    let png_path = Path::new("assets/chest.png");
    let ico_path = Path::new("assets/chest.ico");

    let img = image::open(png_path).expect("failed to open assets/chest.png");

    // Generate crisp multi-size ICO with nearest-neighbor scaling to preserve pixel art.
    let sizes = [16u32, 24, 32, 48, 64, 128];
    let mut frames = Vec::with_capacity(sizes.len());
    for size in sizes {
        let resized = img.resize_exact(size, size, FilterType::Nearest).to_rgba8();
        frames.push((size, resized));
    }

    let file = File::create(ico_path).expect("failed to create assets/chest.ico");
    let writer = BufWriter::new(file);
    let encoder = image::codecs::ico::IcoEncoder::new(writer);
    let ico_images: Vec<image::codecs::ico::IcoFrame<'_>> = frames
        .iter()
        .map(|(size, buf)| {
            image::codecs::ico::IcoFrame::as_png(
                buf.as_raw(),
                *size,
                *size,
                image::ExtendedColorType::Rgba8,
            )
            .expect("failed to encode ICO frame")
        })
        .collect();
    encoder
        .encode_images(&ico_images)
        .expect("failed to write assets/chest.ico");

    let mut res = winres::WindowsResource::new();
    res.set_icon("assets/chest.ico");
    res.compile().expect("failed to compile Windows resources");
}
