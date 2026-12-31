use klicky::SoundPack;
use std::{collections::HashSet, path::PathBuf, sync::Arc, time::Instant};

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut dirs: Vec<_> = std::fs::read_dir(root.join("sounds"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.push(root.join("examples/sound-packs/retro-pulse"));
    assert_eq!(dirs.len(), 11);
    println!("pack,round,loader,us,keys,logical_bytes,distinct_bytes");
    for dir in dirs {
        let name = dir.file_name().unwrap().to_str().unwrap();
        let load = |candidate| {
            if candidate {
                SoundPack::load_budgeted(&dir, &|| false)
            } else {
                SoundPack::load(&dir)
            }
            .unwrap()
        };
        {
            let a = load(false);
            let b = load(true);
            assert_eq!(a.samples.len(), 104);
            assert_eq!((a.channels, a.sample_rate), (b.channels, b.sample_rate));
            assert!(a.samples == b.samples, "PCM mismatch in {name}");
        }
        for i in 0..12 {
            for candidate in [i % 2 == 0, i % 2 != 0] {
                let start = Instant::now();
                let pack = load(candidate);
                let us = start.elapsed().as_micros();
                let mut seen = HashSet::new();
                let mut logical = 0;
                let mut distinct = 0;
                for data in pack.samples.values() {
                    logical += data.len() * 2;
                    if seen.insert(Arc::as_ptr(data)) {
                        distinct += data.len() * 2;
                    }
                }
                let loader = if candidate { "prototype" } else { "regular" };
                println!(
                    "{name},{i},{loader},{us},{},{logical},{distinct}",
                    pack.samples.len()
                );
            }
        }
    }
}
