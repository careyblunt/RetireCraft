//! RetireCraft development tasks.
//!
//! `cargo xtask ci` runs every check a pull request must pass: rustfmt, clippy with
//! `-D warnings`, the tests, `cargo deny check`, the `strings` scan for stray spaces in string literals, and the
//! `colours` and `sizes` scans for colour and size literals in the screens and charts (docs/07 C7).
//! Later M0 and M1 issues add the attribution check, the i18n scan and the neutrality scan to it (docs/07 §14.1).
//!
//! Adapted from CashCraft's `xtask/src/main.rs` (MIT OR Apache-2.0, used under MIT; ATTRIBUTION.md).

mod colours;
mod scan;
mod sizes;
mod strings;

use std::error::Error;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use image::ExtendedColorType;
use image::codecs::ico::{IcoEncoder, IcoFrame};
use retirecraft_icon::{APPLE_MARGIN, icns, launcher_png, render, render_with_margin};

/// The bundle id (docs/07 §13.3), which names the Linux icon files. The identity file that will
/// hold it (`crates/update/src/identity.rs`) does not exist yet.
const BUNDLE_ID: &str = "com.bluntindustries.retirecraft";

/// One step of `ci`: a cargo subcommand and its arguments.
struct Step {
    name: &'static str,
    args: &'static [&'static str],
}

const CI: &[Step] = &[
    Step { name: "rustfmt", args: &["fmt", "--all", "--check"] },
    Step { name: "clippy", args: &["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"] },
    Step { name: "tests", args: &["test", "--workspace", "--locked"] },
    Step { name: "licences and sources", args: &["deny", "--locked", "check"] },
];

/// Runs one step and says how it ended. A step that could not start is a failure, never a pass.
fn run(step: &Step) -> bool {
    println!("$ cargo {}", step.args.join(" "));
    match Command::new(env!("CARGO")).args(step.args).status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("error: {} failed ({status})", step.name);
            false
        }
        Err(e) => {
            eprintln!("error: {} could not start: {e}", step.name);
            false
        }
    }
}

/// Runs every step, even after a failure, so one run reports every broken check.
fn ci() -> bool {
    let mut failed: Vec<&str> = CI.iter().filter(|step| !run(step)).map(|step| step.name).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    if !strings::run(&root) {
        failed.push("strings");
    }
    if !colours::run(&root) {
        failed.push("colours");
    }
    if !sizes::run(&root) {
        failed.push("sizes");
    }
    if failed.is_empty() {
        println!("ci: all {} checks passed", CI.len() + 3);
        true
    } else {
        eprintln!("ci: failed: {}", failed.join(", "));
        if failed.contains(&"licences and sources") {
            eprintln!("ci: `cargo deny` needs cargo-deny: cargo install --locked cargo-deny");
        }
        false
    }
}

/// Writes `assets/app-icon/`: the Linux `hicolor` PNGs, the Windows `.ico`, the macOS 1024 px
/// master and `.icns`, and the launcher catalog PNG.
fn icons() -> Result<(), Box<dyn Error>> {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/app-icon");
    for size in [16, 24, 32, 48, 64, 128, 256, 512] {
        let dir = out.join(format!("hicolor/{size}x{size}/apps"));
        std::fs::create_dir_all(&dir)?;
        render(size)?.save(dir.join(format!("{BUNDLE_ID}.png")))?;
    }

    let mut frames = Vec::new();
    for size in [16, 20, 24, 32, 40, 48, 64, 128, 256] {
        let icon = render(size)?;
        frames.push(IcoFrame::as_png(icon.as_raw(), size, size, ExtendedColorType::Rgba8)?);
    }
    IcoEncoder::new(std::fs::File::create(out.join("retirecraft.ico"))?).encode_images(&frames)?;

    // Apple's grid leaves a transparent margin around the tile.
    render_with_margin(1024, APPLE_MARGIN)?.save(out.join("retirecraft-1024.png"))?;
    std::fs::write(out.join("retirecraft.icns"), icns()?)?;

    let launcher = launcher_png()?;
    let launcher_path = out.join("retirecraft-launcher.png");
    std::fs::write(&launcher_path, &launcher)?;
    let side = image::load_from_memory(&launcher)?.width();
    println!("icons: wrote {} ({side} px, {} bytes)", out.display(), launcher.len());
    Ok(())
}

/// A bench target: the package it lives in and its name.
const BENCHES: &[(&str, &str)] = &[("retirecraft-ops", "targets"), ("retirecraft-ui", "what_if")];

/// One measurement a bench printed, in milliseconds.
struct Measurement {
    name: String,
    target_ms: Option<f64>,
    reps: u32,
    min: f64,
    median: f64,
    max: f64,
}

impl Measurement {
    /// Reads a `RESULT` line the benches print (`crates/ops/benches/harness/mod.rs`).
    fn parse(line: &str) -> Option<Self> {
        let mut fields = line.strip_prefix("RESULT\t")?.split('\t');
        let name = fields.next()?.to_owned();
        let target_ms = fields.next()?.parse().ok();
        let reps = fields.next()?.parse().ok()?;
        let mut number = || fields.next()?.parse::<f64>().ok();
        Some(Measurement { name, target_ms, reps, min: number()?, median: number()?, max: number()? })
    }

    /// The spread over the repetitions, as a share of the median.
    fn spread(&self) -> f64 {
        if self.median > 0.0 { (self.max - self.min) / self.median } else { 0.0 }
    }

    /// The median against the target: how many times over it is, if it is over.
    fn miss(&self) -> Option<f64> {
        self.target_ms.filter(|target| self.median > *target).map(|target| self.median / target)
    }
}

/// What `bench` was asked for.
struct BenchArgs {
    json: bool,
    quick: bool,
    threads: Option<u32>,
}

fn bench_args(words: impl Iterator<Item = String>) -> Result<BenchArgs, String> {
    let mut args = BenchArgs { json: false, quick: false, threads: None };
    let mut words = words;
    while let Some(word) = words.next() {
        match word.as_str() {
            "--json" => args.json = true,
            "--quick" => args.quick = true,
            "--threads" => {
                let n = words.next().and_then(|n| n.parse().ok()).filter(|n| *n > 0);
                args.threads = Some(n.ok_or("--threads needs a number above zero")?);
            }
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    Ok(args)
}

/// Runs each bench in release and collects its measurements. Cargo's own output goes to stderr, so `--json` keeps
/// stdout clean.
fn run_benches(args: &BenchArgs) -> Result<Vec<Measurement>, String> {
    let mut all = Vec::new();
    for (package, bench) in BENCHES {
        let mut command = Command::new(env!("CARGO"));
        command.args(["bench", "--locked", "-p", package, "--bench", bench, "--"]);
        if args.quick {
            command.arg("--quick");
        }
        if let Some(threads) = args.threads {
            // The rayon pool the Monte Carlo runs on, set to the reference machine's four cores (docs/07 §16.3).
            command.env("RAYON_NUM_THREADS", threads.to_string());
        }
        eprintln!("$ cargo bench -p {package} --bench {bench}");
        let output = command.stderr(Stdio::inherit()).output().map_err(|e| format!("{bench} could not start: {e}"))?;
        if !output.status.success() {
            return Err(format!("{bench} failed ({})", output.status));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        all.extend(text.lines().filter_map(Measurement::parse));
    }
    Ok(all)
}

/// The plain table: the four targets first, then the lines that explain them.
fn bench_table(results: &[Measurement], threads: usize) -> String {
    use std::fmt::Write as _;
    let mut out = format!(
        "{:<22} {:>9} {:>5} {:>10} {:>10} {:>10} {:>7}  {}\n",
        "measurement", "target", "reps", "min ms", "median ms", "max ms", "spread", "against the target"
    );
    for m in results {
        let target = m.target_ms.map_or_else(|| "-".to_owned(), |t| format!("{t} ms"));
        let verdict = match (m.target_ms, m.miss()) {
            (None, _) => String::new(),
            (Some(_), None) => "within".to_owned(),
            (Some(_), Some(times)) => format!("misses: {times:.1}x the target"),
        };
        let _ = writeln!(
            out,
            "{:<22} {:>9} {:>5} {:>10.3} {:>10.3} {:>10.3} {:>6.0}%  {verdict}",
            m.name,
            target,
            m.reps,
            m.min,
            m.median,
            m.max,
            m.spread() * 100.0
        );
    }
    let _ = write!(out, "{threads} threads for Monte Carlo; the median is compared with the target");
    out
}

/// The same results as JSON, with what a later regression check needs to pick the right stored figure.
fn bench_json(results: &[Measurement], threads: usize) -> String {
    use std::fmt::Write as _;
    let mut out = format!(
        "{{\n  \"os\": \"{}\",\n  \"arch\": \"{}\",\n  \"threads\": {threads},\n  \"results\": [",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    for (i, m) in results.iter().enumerate() {
        let target = m.target_ms.map_or_else(|| "null".to_owned(), |t| t.to_string());
        let _ = write!(
            out,
            "{}\n    {{\"name\": \"{}\", \"target_ms\": {target}, \"reps\": {}, \"min_ms\": {}, \"median_ms\": {}, \"max_ms\": {}, \"spread\": {:.4}}}",
            if i == 0 { "" } else { "," },
            m.name,
            m.reps,
            m.min,
            m.median,
            m.max,
            m.spread()
        );
    }
    out.push_str("\n  ]\n}");
    out
}

/// Measures the four performance targets of docs/07 §14.7: `project` of 60 periods, `what_if` to the redrawn chart,
/// `monte_carlo` of 1,000 paths and `sustainable_spending` at its defaults. It never asserts a timing (rule 28); the
/// regression check against a stored figure is a later, separate change.
fn bench(words: impl Iterator<Item = String>) -> Result<(), String> {
    let args = bench_args(words)?;
    let mut results = run_benches(&args)?;
    // The four targets first, then the lines that explain them; the order within each is the benches'.
    results.sort_by_key(|m| m.target_ms.is_none());
    if results.is_empty() {
        return Err("the benches printed no measurements".to_owned());
    }
    let threads = match args.threads {
        Some(n) => usize::try_from(n).unwrap_or(1),
        None => std::thread::available_parallelism().map_or(1, usize::from),
    };
    println!("{}", if args.json { bench_json(&results, threads) } else { bench_table(&results, threads) });
    Ok(())
}

fn main() -> ExitCode {
    let mut words = std::env::args().skip(1);
    let task = words.next().unwrap_or_default();
    let ok = match task.as_str() {
        "ci" => ci(),
        "strings" => strings::run(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..")),
        "colours" => colours::run(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..")),
        "sizes" => sizes::run(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..")),
        "icons" => match icons() {
            Ok(()) => true,
            Err(e) => {
                eprintln!("error: icons: {e}");
                false
            }
        },
        "bench" => match bench(words) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("error: bench: {e}");
                false
            }
        },
        _ => {
            eprintln!(
                "usage: cargo xtask ci | strings | colours | sizes | icons | bench [--json] [--quick] [--threads N]"
            );
            false
        }
    };
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
