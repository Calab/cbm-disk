//! Check the writer against the real drives, run in VICE (`x64sc` with the
//! drive ROMs, `-drive9truedrive`). Each scenario is a list of changes (save a
//! PRG or SEQ file, scratch, rename) made to a freshly formatted disk twice:
//! once by this crate, once by a BASIC program run on a C64 with the real
//! drive. The disk's BAM, directory, and every block of every file, but for the
//! unused end of each file's last block (which the drive fills from its
//! buffer), must then be the same.
//!
//! Needs VICE (`x64sc`, `c1541`, `petcat` on the path and the drive ROMs).
//! Skipped when they are missing, and ignored unless asked for:
//!
//! ```text
//! cargo test --test vice_oracle -- --ignored --nocapture
//! ```

use cbm_disk::{DiskImage, FileType, Layout, SectorUse, Volume};
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
enum Op {
    Write(String, FileType, usize),
    Scratch(String),
    Rename(String, String),
}

/// What the BASIC program writes: `x`, which is PETSCII `$58`.
const FILL: u8 = 0x58;

fn type_letter(t: FileType) -> &'static str {
    match t {
        FileType::Seq => "s",
        _ => "p",
    }
}

/// The BASIC program that does the ops on drive 9.
fn program(ops: &[Op]) -> String {
    let mut s = String::from("10 open15,9,15:b$=\"\":for i=1 to 127:b$=b$+\"x\":next\n");
    let mut line = 20;
    for op in ops {
        match op {
            // (Lower case in the program is the unshifted PETSCII the crate's ASCII
            // names mean.)
            Op::Write(name, t, size) => {
                s += &format!(
                    "{line} n$=\"{}\":n={size}:t$=\"{}\":gosub 1000\n",
                    name.to_lowercase(),
                    type_letter(*t)
                )
            }
            Op::Scratch(name) => s += &format!("{line} print#15,\"s0:{}\"\n", name.to_lowercase()),
            Op::Rename(a, b) => {
                s += &format!(
                    "{line} print#15,\"r0:{}={}\"\n",
                    b.to_lowercase(),
                    a.to_lowercase()
                )
            }
        }
        line += 1;
    }
    s += &format!("{line} close15:end\n");
    s += "1000 open2,9,2,\"0:\"+n$+\",\"+t$+\",w\"\n";
    s += "1010 if n>=254 then print#2,b$;b$;:n=n-254:goto 1010\n";
    // (b$ holds 127 characters, so a remainder of more than that takes two prints.)
    s += "1020 if n>127 then print#2,b$;:n=n-127\n";
    s += "1025 if n>0 then print#2,left$(b$,n);\n";
    s += "1030 close2:return\n";
    s
}

/// The same op done by this crate.
fn apply(vol: &mut Volume, op: &Op) -> cbm_disk::Result<()> {
    match op {
        Op::Write(name, t, size) => vol.write(name, *t, &vec![FILL; *size]),
        Op::Scratch(name) => vol.delete(name),
        Op::Rename(a, b) => vol.rename(a, b),
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// A scenario: random ops this crate can do (so the drive must too).
fn scenario(seed: u64, blank: &Volume) -> (Vec<Op>, Volume) {
    let mut rng = Rng(seed);
    let mut vol = Volume::open(blank.image().clone()).unwrap();
    let mut files: Vec<String> = Vec::new();
    let mut ops = Vec::new();
    let mut counter = 0;
    let wanted = 8 + rng.next(8);
    let mut tries = 0;
    while ops.len() < wanted as usize && tries < 100 {
        tries += 1;
        counter += 1;
        let size = match rng.next(8) {
            0 => 0,
            1 => [1, 253, 254, 255, 507, 508, 509][rng.next(7) as usize],
            2 => 254 * (1 + rng.next(20)) as usize,
            3 => 5000 + rng.next(15_000) as usize,
            _ => rng.next(4000) as usize,
        };
        let op = match rng.next(12) {
            0..=6 => Op::Write(
                format!("FILE{counter}"),
                if rng.next(3) == 0 {
                    FileType::Seq
                } else {
                    FileType::Prg
                },
                size,
            ),
            7..=9 if !files.is_empty() => {
                Op::Scratch(files[rng.next(files.len() as u64) as usize].clone())
            }
            10 | 11 if !files.is_empty() => Op::Rename(
                files[rng.next(files.len() as u64) as usize].clone(),
                format!("NEW{counter}"),
            ),
            _ => continue,
        };
        if apply(&mut vol, &op).is_err() {
            continue;
        }
        files = vol
            .list("")
            .unwrap()
            .into_iter()
            .map(|e| e.name_text())
            .collect();
        ops.push(op);
    }
    (ops, vol)
}

struct Tools {
    work: PathBuf,
}

fn tools() -> Option<Tools> {
    let found = |tool: &str| {
        Command::new(tool)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
    };
    (found("x64sc") && found("c1541") && found("petcat")).then(|| Tools {
        work: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("private/tmp/replay"),
    })
}

/// Run the ops on the real drive of this type, from this blank disk, and give
/// back the disk.
fn real(t: &Tools, tag: &str, drive: &str, ext: &str, blank: &[u8], ops: &[Op]) -> Vec<u8> {
    std::fs::create_dir_all(&t.work).unwrap();
    let (bas, prg) = (
        t.work.join(format!("{tag}.bas")),
        t.work.join(format!("{tag}.prg")),
    );
    let (boot, scen) = (
        t.work.join(format!("{tag}_boot.d64")),
        t.work.join(format!("{tag}_scen.{ext}")),
    );
    std::fs::write(&bas, program(ops)).unwrap();
    assert!(
        Command::new("petcat")
            .args(["-w2", "-o"])
            .arg(&prg)
            .arg("--")
            .arg(&bas)
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    let _ = std::fs::remove_file(&boot);
    assert!(
        Command::new("c1541")
            .args(["-format", "boot,01", "d64"])
            .arg(&boot)
            .arg("-attach")
            .arg(&boot)
            .arg("-write")
            .arg(&prg)
            .arg("p")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    std::fs::write(&scen, blank).unwrap();
    // Each op may take a good while of the drive's time; the machine runs flat out.
    let cycles = 100_000_000 + 70_000_000 * ops.len() as u64;
    let status = Command::new("x64sc")
        .env("SDL_VIDEODRIVER", "dummy")
        .args(["-console", "-default", "-warp", "+sound"])
        .args(["-drive8type", "1541", "-drive8truedrive"])
        .args(["-drive9type", drive, "-drive9truedrive"])
        .arg("-8")
        .arg(&boot)
        .arg("-9")
        .arg(&scen)
        .arg("-autostart")
        .arg(format!("{}:p", boot.display()))
        .args(["-limitcycles", &cycles.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    // (VICE's exit status says nothing: it stops at the cycle limit.)
    let _ = status;
    let after = std::fs::read(&scen).unwrap();
    assert_ne!(
        after, blank,
        "{tag}: the drive changed nothing: did VICE run?"
    );
    after
}

/// What differs between our disk and the drive's, as text: everything but
/// the unused end of each file's last block, and blocks nothing uses.
fn differences(ours: &Volume, theirs: &DiskImage) -> Vec<String> {
    let layout = ours.layout();
    let map = ours.sector_map().unwrap();
    let mut out = Vec::new();
    for (t, s) in layout.sectors() {
        let i = layout.index(t, s).unwrap();
        let (a, b) = (
            ours.image().sector(t, s).unwrap(),
            theirs.sector(t, s).unwrap(),
        );
        let compared = match &map[i] {
            SectorUse::System | SectorUse::Directory(_) | SectorUse::Reserved => a.len(),
            // A file's blocks: all of a block that links on, and to the last byte used of the last.
            SectorUse::File(_) if a[0] != 0 => a.len(),
            SectorUse::File(_) => usize::from(a[1]) + 1,
            _ => 0,
        };
        if a[..compared] != b[..compared] {
            let at = (0..compared).find(|&k| a[k] != b[k]).unwrap();
            out.push(format!(
                "block {t}/{s} ({}) differs at byte {at}: ours {:02X?}, theirs {:02X?}",
                map[i],
                &a[at..(at + 8).min(256)],
                &b[at..(at + 8).min(256)]
            ));
        }
    }
    out
}

fn replay(layout: Layout, drive: &str, seeds: std::ops::RangeInclusive<u64>) {
    let Some(t) = tools() else {
        println!("VICE (x64sc, c1541, petcat) not found: skipped");
        return;
    };
    let blank = Volume::format(layout, b"TEST", *b"01").unwrap();
    let mut failures = 0;
    for seed in seeds {
        let (ops, vol) = scenario(seed, &blank);
        let tag = format!("{}{seed}", layout.extension());
        let theirs = real(
            &t,
            &tag,
            drive,
            layout.extension(),
            &blank.image().to_bytes(),
            &ops,
        );
        let theirs = DiskImage::from_bytes(&theirs).unwrap();
        std::fs::write(
            t.work.join(format!("{tag}_ours.d64")),
            vol.image().to_bytes(),
        )
        .unwrap();
        let diff = differences(&vol, &theirs);
        if diff.is_empty() {
            println!("{layout:?} scenario {seed}: identical ({} ops)", ops.len());
        } else {
            failures += 1;
            println!("{layout:?} scenario {seed}: {} blocks differ", diff.len());
            for d in diff.iter().take(4) {
                println!("  {d}");
            }
            for op in &ops {
                println!("    {op:?}");
            }
        }
        // What the real drive wrote is sound as far as validate can tell.
        let again = Volume::open(theirs).unwrap();
        assert_eq!(
            again.validate().unwrap(),
            [],
            "{layout:?} {seed}: the drive's disk"
        );
        assert_eq!(vol.validate().unwrap(), [], "{layout:?} {seed}: our disk");
    }
    assert_eq!(
        failures, 0,
        "{failures} {layout:?} scenarios differ from the real drive"
    );
}

#[test]
#[ignore = "needs VICE"]
fn the_writer_matches_the_real_1541() {
    // (SEEDS=2 runs one scenario, SEEDS=1-6 a range.)
    let seeds = std::env::var("SEEDS").ok().map_or(1..=4, |v| {
        let (a, b) = v.split_once('-').unwrap_or((&v, &v));
        a.parse().unwrap()..=b.parse().unwrap()
    });
    replay(Layout::D64, "1541", seeds);
}

/// Tracks of a 1541 disk: sectors in each.
fn sectors_in(track: u8) -> u8 {
    match track {
        1..=17 => 21,
        18..=24 => 19,
        25..=30 => 18,
        _ => 17,
    }
}

/// A blank disk with a random free map on the tracks near the directory (blocks
/// marked in use that nothing uses, with every count right), to ask the drive
/// where it puts files.
fn random_free_map(seed: u64) -> Volume {
    let mut rng = Rng(seed ^ 0xA5A5);
    let mut vol = Volume::format(Layout::D64, b"TEST", *b"01").unwrap();
    let mut bam = vol.read_sector(18, 0).unwrap().to_vec();
    for track in 12..=23u8 {
        if track == 18 {
            continue;
        }
        let n = sectors_in(track);
        let used_chance = 2 + rng.next(6);
        let mut bits = [0u8; 3];
        let mut free = 0;
        for s in 0..n {
            if rng.next(8) >= used_chance {
                bits[usize::from(s / 8)] |= 1 << (s % 8);
                free += 1;
            }
        }
        let at = 4 * usize::from(track);
        bam[at] = free;
        bam[at + 1..at + 4].copy_from_slice(&bits);
    }
    vol.write_sector(18, 0, &bam).unwrap();
    vol
}

/// Where each file of a disk starts and its chain, by name.
fn chains(vol: &Volume) -> Vec<(String, Vec<(u8, u8)>)> {
    let layout = vol.layout();
    let map = vol.sector_map().unwrap();
    let mut out = Vec::new();
    for e in vol.list("").unwrap() {
        let mut chain = vec![e.start];
        let mut at = e.start;
        for _ in 0..300 {
            let b = vol.read_sector(at.0, at.1).unwrap();
            if b[0] == 0 {
                break;
            }
            at = (b[0], b[1]);
            chain.push(at);
        }
        let _ = (&map, layout);
        out.push((e.name_text(), chain));
    }
    out
}

#[test]
#[ignore = "needs VICE"]
fn allocation_on_random_free_maps_matches_the_real_1541() {
    let Some(t) = tools() else {
        return;
    };
    let seeds: Vec<u64> = std::env::var("SEEDS").ok().map_or((1..=6).collect(), |v| {
        let (a, b) = v.split_once('-').unwrap_or((&v, &v));
        (a.parse().unwrap()..=b.parse().unwrap()).collect()
    });
    let results: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = seeds
            .iter()
            .map(|&seed| {
                let t = &t;
                scope.spawn(move || {
                    let blank = random_free_map(seed);
                    let mut rng = Rng(seed);
                    // (ONEBLOCK=1: files of one block, so every choice is a first block.)
                    let max = if std::env::var("ONEBLOCK").is_ok() { 250 } else { 1100 };
                    let ops: Vec<Op> = (1..=24)
                        .map(|n| Op::Write(format!("F{n}"), FileType::Prg, 1 + rng.next(max) as usize))
                        .collect();
                    let mut vol = Volume::open(blank.image().clone()).unwrap();
                    let mut states = Vec::new();
                    for op in &ops {
                        states.push(Volume::open(vol.image().clone()).unwrap());
                        apply(&mut vol, op).unwrap();
                    }
                    let theirs = real(t, &format!("fm{seed}"), "1541", "d64", &blank.image().to_bytes(), &ops);
                    let theirs = Volume::open(DiskImage::from_bytes(&theirs).unwrap()).unwrap();
                    std::fs::write(t.work.join(format!("fm{seed}_ours.d64")), vol.image().to_bytes()).unwrap();
                    let (a, b) = (chains(&vol), chains(&theirs));
                    for (i, ((name, ca), (_, cb))) in a.iter().zip(&b).enumerate() {
                        if ca != cb {
                            let before = &states[i];
                            let map = before.sector_map().unwrap();
                            let l = Layout::D64;
                            let free = |tr: u8| -> Vec<u8> {
                                (0..sectors_in(tr))
                                    .filter(|&s| matches!(map[l.index(tr, s).unwrap()], SectorUse::Free))
                                    .collect()
                            };
                            let near: Vec<String> = (14..=21u8)
                                .filter(|&tr| tr != 18)
                                .map(|tr| format!("t{tr}:{:?}", free(tr)))
                                .collect();
                            return format!(
                                "seed {seed}: first difference at file {name} (#{i}, {} bytes)\n  earlier files: {:?}\n  ours   {:?}\n  theirs {:?}\n  free before: {}",
                                match &ops[i] { Op::Write(_, _, n) => *n, _ => 0 },
                                a[i.saturating_sub(3)..i].iter().map(|(n, c)| (n.clone(), c.first().copied(), c.last().copied(), c.len())).collect::<Vec<_>>(),
                                &ca[..ca.len().min(4)],
                                &cb[..cb.len().min(4)],
                                near.join(" ")
                            );
                        }
                    }
                    format!("seed {seed}: identical ({} files)", a.len())
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for r in &results {
        println!("{r}");
    }
    assert!(
        results.iter().all(|r| r.contains("identical")),
        "allocation differs from the real drive"
    );
}

#[test]
#[ignore = "needs VICE"]
fn the_writer_matches_the_real_1571() {
    replay(Layout::D71, "1571", 1..=3);
}

#[test]
#[ignore = "needs VICE"]
fn the_writer_matches_the_real_1581() {
    replay(Layout::D81, "1581", 1..=3);
}
