//! Phase 7 benchmark driver: large-directory listing, sorting, search
//! index, archive listing and properties walks, plus peak-memory figures.
//!
//! Run:  cargo run --offline --bin bench
//! Fixtures are generated under /var/tmp/nova-bench (local disk) unless
//! `--keep` reuses an existing tree.

use nova_explorer::filesystem::{self, EntryMeta, SortKey, SortOrder};
use nova_explorer::{indexing, properties, search};
use std::path::{Path, PathBuf};
use std::time::Instant;

const ROOT: &str = "/var/tmp/nova-bench";

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    xs[xs.len() / 2]
}

fn timed<F: FnMut()>(runs: usize, mut f: F) -> f64 {
    let mut xs = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        f();
        xs.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    median(xs)
}

fn hwm_mb() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find(|l| l.starts_with("VmHWM:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|kb| kb.parse::<f64>().ok())
        .map(|kb| kb / 1024.0)
        .unwrap_or(0.0)
}

fn gen_flat(dir: &Path, n: usize) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for i in 0..n {
        let name = match i % 5 {
            0 => format!("file{}.txt", i),
            1 => format!("img{}.png", i),
            2 => format!("doc{}.pdf", i),
            3 => format!("archive{}.zip", i),
            _ => format!("data{}.csv", i),
        };
        std::fs::write(dir.join(name), vec![b'x'; i % 97])?;
    }
    for d in 0..(n / 500).max(4) {
        std::fs::create_dir_all(dir.join(format!("sub_{d:03}")))?;
    }
    Ok(())
}

fn gen_tree(dir: &Path, dirs: usize, per: usize) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for d in 0..dirs {
        let sub = dir.join(format!("bucket_{d:03}"));
        std::fs::create_dir_all(&sub)?;
        for i in 0..per {
            let ext = ["txt", "png", "pdf", "zip", "csv"][i % 5];
            std::fs::write(sub.join(format!("entry_{i}.{ext}")), b"bench")?;
        }
    }
    Ok(())
}

fn ensure_tree(name: &str, n: usize, make: impl Fn(&Path) -> std::io::Result<()>) -> PathBuf {
    let dir = Path::new(ROOT).join(name);
    if !dir.exists() {
        make(&dir).expect("fixture generation failed");
    }
    let _ = n;
    dir
}

fn row(label: &str, ms: f64, extra: &str) {
    println!("| {label:<44} | {ms:>9.2} ms | {extra} |");
}

fn main() {
    let keep = std::env::args().any(|a| a == "--keep");
    if !keep {
        let _ = std::fs::remove_dir_all(ROOT);
    }
    std::fs::create_dir_all(ROOT).expect("create bench root");
    println!("NOVA bench — fixtures in {ROOT} (keep={keep})");
    println!("size_of::<EntryMeta>() = {} bytes", std::mem::size_of::<EntryMeta>());

    let t = Instant::now();
    let flat1k = ensure_tree("flat1k", 1_000, |d| gen_flat(d, 1_000));
    let flat10k = ensure_tree("flat10k", 10_000, |d| gen_flat(d, 10_000));
    let flat50k = ensure_tree("flat50k", 50_000, |d| gen_flat(d, 50_000));
    let tree = ensure_tree("tree20k", 20_000, |d| gen_tree(d, 100, 200));
    println!("fixtures ready in {:.1}s\n", t.elapsed().as_secs_f64());

    println!("| scenario                                       |   median   | notes |");
    println!("| ---------------------------------------------- | ---------- | ----- |");

    // ---- listing ----
    let mut entries50k: Vec<EntryMeta> = Vec::new();
    for (label, dir, runs) in [
        ("list_dir flat 1k", &flat1k, 7),
        ("list_dir flat 10k", &flat10k, 5),
        ("list_dir flat 50k", &flat50k, 3),
        ("list_dir tree bucket (200)", &tree.join("bucket_000"), 7),
    ] {
        let ms = timed(runs, || {
            let v = filesystem::list_dir(dir).expect("list");
            if label.contains("50k") {
                entries50k = v;
            }
        });
        let n = filesystem::list_dir(dir).map(|v| v.len()).unwrap_or(0);
        row(label, ms, &format!("{n} entries"));
    }

    // ---- sorting (fresh clone outside the timer) ----
    for (label, key) in [
        ("sort 50k by name (natural, default)", SortKey::Name),
        ("sort 50k by modified (date desc)", SortKey::Modified),
        ("sort 50k by size", SortKey::Size),
        ("sort 50k by kind (type column)", SortKey::Kind),
    ] {
        let order = if key == SortKey::Modified {
            SortOrder::Desc
        } else {
            SortOrder::Asc
        };
        let mut clone = entries50k.clone();
        let ms = timed(3, || filesystem::sort_entries(&mut clone, key, order));
        row(label, ms, "");
    }

    // ---- search index + queries ----
    let roots = vec![tree.clone(), flat10k.clone()];
    let ms = timed(3, || {
        let _ = indexing::FileIndex::build(&roots);
    });
    let index = indexing::FileIndex::build(&roots);
    row("index build (tree20k + flat10k)", ms, &format!(
        "{} indexed entries", index.entries.len()));

    for q in ["entry_17", "ext:png img", "archive"] {
        let ms = timed(5, || {
            let _ = search::search(&index, &search::Query::parse(q));
        });
        let out = search::search(&index, &search::Query::parse(q));
        row(&format!("search {q:?}"), ms, &format!(
            "{} shown / {} total", out.results.len(), out.total));
    }

    // ---- properties walk ----
    let ms = timed(3, || {
        let _ = properties::measure_dir(&flat50k);
    });
    let m = properties::measure_dir(&flat50k);
    row("properties measure_dir flat50k", ms, &format!(
        "{} files, complete={}", m.files, m.complete));

    // ---- archive listing ----
    let zip_path = Path::new(ROOT).join("members.zip");
    if !zip_path.exists() {
        let owned: Vec<(String, Vec<u8>)> = (0..2_000)
            .map(|i| (format!("folder_{}/member_{i:04}.txt", i % 40), b"payload".to_vec()))
            .collect();
        let refs: Vec<(&str, &[u8])> = owned
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect();
        nova_explorer::archive::write_zip(&zip_path, &refs).expect("write zip");
    }
    let ms = timed(5, || {
        let _ = nova_explorer::archive::list_zip(&zip_path).expect("list zip");
    });
    let n = nova_explorer::archive::list_zip(&zip_path).map(|v| v.len()).unwrap_or(0);
    row("list_zip 2k members (dirs synthesized)", ms, &format!("{n} rows"));

    println!("\npeak RSS (VmHWM): {:.1} MB", hwm_mb());
}
