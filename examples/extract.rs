//! Read one file off a Commodore disk image and save it on this computer.
//!
//! ```text
//! cargo run --example extract -- GAMES.D64 PACMAN pacman.prg
//! cargo run --example extract -- GAMES.D81 "GAMES/PACMAN" pacman.prg
//! ```
//!
//! The library does no file I/O: this program reads the image file,
//! hands the bytes to the library, and writes out what comes back. For a
//! PRG file the first two bytes are the load address, as on the disk.

use cbm_disk::{DiskImage, Volume, petscii::ascii_to_petscii};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [image_path, name, out_path] = args.as_slice() else {
        eprintln!("usage: cargo run --example extract -- DISK.D64 NAME OUT-FILE");
        std::process::exit(2);
    };

    // Open the disk: read the file, then give the bytes to the library.
    let vol = Volume::open(DiskImage::from_bytes(&std::fs::read(image_path)?)?)?;

    // Names on the disk are PETSCII bytes. Capitals and digits are the
    // same as ASCII, but `ascii_to_petscii` converts anything else too.
    // On a 1581, "DIR/NAME" reaches inside a partition (subdirectory).
    let data = vol.read(ascii_to_petscii(name)?)?;

    std::fs::write(out_path, &data)?;
    println!("Wrote {} bytes to {out_path}.", data.len());
    Ok(())
}
