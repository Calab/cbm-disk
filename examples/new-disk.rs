//! Make a new, blank, formatted disk image.
//!
//! ```text
//! cargo run --example new-disk -- NEW.D64 "MY DISK" 01
//! cargo run --example new-disk -- NEW.D81 "MY DISK" 01
//! ```
//!
//! The kind of disk comes from the file's extension (`.d64`, `.d71` or
//! `.d81`). The disk name is up to 16 characters and the ID two.

use cbm_disk::{Layout, Volume, petscii::ascii_to_petscii};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, name, id] = args.as_slice() else {
        eprintln!("usage: cargo run --example new-disk -- NEW.D64 NAME ID");
        std::process::exit(2);
    };
    let layout = match path
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("d64") => Layout::D64,
        Some("d71") => Layout::D71,
        Some("d81") => Layout::D81,
        _ => return Err("the file name must end in .d64, .d71 or .d81".into()),
    };
    let id: [u8; 2] = ascii_to_petscii(id)?
        .try_into()
        .map_err(|_| "the disk ID must be exactly two characters")?;

    // The same as the drive's NEW command: a blank disk, ready to use.
    let vol = Volume::format(layout, ascii_to_petscii(name)?, id)?;

    // `create_new` refuses to overwrite a file that is already there.
    use std::io::Write;
    std::fs::File::create_new(path)?.write_all(&vol.image().to_bytes())?;

    println!(
        "Made {path}: a {} disk, {} blocks free.",
        layout.drive(),
        vol.blocks_free()
    );
    Ok(())
}
