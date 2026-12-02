//! Checks DB-IP country lists with the program's own reader before the GeoIP mirror publishes
//! them (D89, `.github/workflows/geoip-mirror.yml`): each file must be named as DB-IP names it
//! (`dbip-country-lite-YYYY-MM.csv.gz`), be read whole by [`geoip::parse_csv`] and hold at least
//! [`MIN_RANGES`] country ranges, so a truncated or replaced file is never mirrored.
//!
//! `cargo run --release -p rookparcel-frontend --example geoip_check -- FILE...`; exit 0 when
//! every file passes, 1 when one does not, 2 for no files.

use std::path::Path;
use std::process::ExitCode;

use rookparcel_frontend::geoip;

/// DB-IP's lists of 2026 hold several hundred thousand; a list with fewer is not a whole one.
const MIN_RANGES: usize = 100_000;

/// The month (`yyyymm`) of a file named `dbip-country-lite-YYYY-MM.csv.gz`.
fn month_of_name(name: &str) -> Option<u32> {
    let ym = name.strip_prefix("dbip-country-lite-")?.strip_suffix(".csv.gz")?;
    let (y, m) = ym.split_once('-')?;
    let (y, m): (u32, u32) = (y.parse().ok()?, m.parse().ok()?);
    let month = y * 100 + m;
    ((2000..=9999).contains(&y) && (1..=12).contains(&m) && geoip::file_name(month) == name).then_some(month)
}

fn check(path: &Path) -> Result<String, String> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let month = month_of_name(name).ok_or("not named dbip-country-lite-YYYY-MM.csv.gz")?;
    let body = std::fs::read(path).map_err(|e| e.to_string())?;
    let table = geoip::parse_csv(&body, month).map_err(|e| format!("refused: {e:?}"))?;
    match table.ranges() {
        n if n < MIN_RANGES => Err(format!("only {n} ranges")),
        n => Ok(format!("{n} ranges, {} bytes", body.len())),
    }
}

fn main() -> ExitCode {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        eprintln!("usage: geoip_check FILE...");
        return ExitCode::from(2);
    }
    let mut ok = true;
    for f in &files {
        match check(Path::new(f)) {
            Ok(what) => println!("{f}: {what}"),
            Err(why) => {
                eprintln!("{f}: {why}");
                ok = false;
            }
        }
    }
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
