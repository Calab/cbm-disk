//! Copy a file from this computer onto a Commodore disk image.
//!
//! ```text
//! cargo run --example add -- GAMES.D64 HELLO hello.prg
//! cargo run --example add -- GAMES.D81 "GAMES/HELLO" hello.prg
//! ```
//!
//! The file is stored as a PRG, so it should start with its two-byte
//! load address (`$0801` for a BASIC program). The disk is changed in
//! memory, then saved. Keep a backup of any disk you care about.

use cbm_disk::{DiskImage, FileType, Volume, petscii::ascii_to_petscii};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [image_path, name, file_path] = args.as_slice() else {
        eprintln!("usage: cargo run --example add -- DISK.D64 NAME FILE");
        std::process::exit(2);
    };

    let mut vol = Volume::open(DiskImage::from_bytes(&std::fs::read(image_path)?)?)?;
    let data = std::fs::read(file_path)?;
    let name = ascii_to_petscii(name)?;

    // Refused (with a plain-English error) if the name is bad, the file
    // exists already, or the disk is full. A refused write changes
    // nothing: every change is all or nothing.
    // To replace an existing file, call `vol.set_overwrite(true)` first.
    vol.write(&name, FileType::Prg, &data)?;

    // Save: write the new image beside the old one, then swap it in, so
    // a crash part-way can't leave a half-written disk.
    let temp = format!("{image_path}.tmp");
    std::fs::write(&temp, vol.image().to_bytes())?;
    std::fs::rename(&temp, image_path)?;

    println!(
        "Added {} bytes to {image_path}; {} blocks free.",
        data.len(),
        vol.blocks_free()
    );
    Ok(())
}
