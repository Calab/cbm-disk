//! Look at, or change, one sector (256 bytes) of a disk image.
//!
//! ```text
//! cargo run --example sectors -- GAMES.D64 18 0        # hex dump
//! cargo run --example sectors -- GAMES.D64 1 0 E5      # fill with $E5
//! ```
//!
//! Sectors are addressed by track and sector, as CBM DOS does: track 18
//! sector 0 is the 1541's BAM and disk header. This works on any image,
//! even one with no CBM DOS file system on it. Filling a sector changes
//! the disk, and can damage it: use a copy.

use cbm_disk::{DiskImage, SECTOR_SIZE};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !(3..=4).contains(&args.len()) {
        eprintln!("usage: cargo run --example sectors -- DISK.D64 TRACK SECTOR [FILL-BYTE-IN-HEX]");
        std::process::exit(2);
    }
    let path = &args[0];
    let track: u8 = args[1].parse()?;
    let sector: u8 = args[2].parse()?;

    let mut image = DiskImage::from_bytes(&std::fs::read(path)?)?;

    // A bad track or sector number is an error, not a panic.
    let bytes = image.sector(track, sector)?;
    println!("{path}, track {track} sector {sector}:");
    for (i, row) in bytes.chunks(16).enumerate() {
        let hex: Vec<String> = row.iter().map(|b| format!("{b:02X}")).collect();
        let text: String = row
            .iter()
            .map(|&b| {
                if (0x20..0x7F).contains(&b) {
                    b as char
                } else {
                    '.'
                }
            })
            .collect();
        println!("{:02X}: {}  {text}", i * 16, hex.join(" "));
    }

    if let Some(fill) = args.get(3) {
        let byte = u8::from_str_radix(fill, 16)?;
        // `write_sector` takes exactly one sector's worth of bytes.
        image.write_sector(track, sector, &[byte; SECTOR_SIZE])?;
        std::fs::write(path, image.to_bytes())?;
        println!("Filled the sector with ${byte:02X} and saved {path}.");
    }
    Ok(())
}
