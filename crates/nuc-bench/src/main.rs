//! `nuc-bench`: the harnesses' scenarios replayed in-process against the engine, timed by phase and
//! checked against what their frames should be. docs/internals/BENCH.md says how to run it and what each
//! number means; `scripts/nuc-bench` is the one command around it.
//!
//! ```text
//! nuc-bench [quick|full] [--json out.json] [--filter text] [--reps n] [--phases first|all|none]
//! nuc-bench verify                    the replay gives every frame bit-equal to the export's
//! nuc-bench compare base.json new.json
//! nuc-bench demangle                  Rust symbol names on stdin, one per line, readable on stdout
//! ```

mod compare;
mod explain;
mod fixture;
mod replay;
mod report;
mod run;
mod stats;
mod trace;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::{Deserialize, Serialize};

use crate::run::{Options, Outcome};

/// The fixture groups, in report order.
const GROUPS: [&str; 4] = ["cards", "chrome", "m1", "tailwind"];

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FixtureInfo {
    pub group: String,
    pub repository: String,
    pub dirty: bool,
    pub nitro_ui: String,
    pub chrome: String,
    pub date: String,
}

/// One run's identity and results: what `--json` writes and `compare` reads.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RunFile {
    pub format: u32,
    pub mode: String,
    pub reps: usize,
    pub trace: bool,
    pub repository: String,
    pub dirty: bool,
    pub nitro_ui: String,
    pub rustc: String,
    pub machine: String,
    pub date: String,
    /// The measurement lock (`NUC_BENCH_LOCK`) existed when the run started: numbers taken while
    /// another job may have loaded the machine.
    pub lock_seen: bool,
    /// The machine's 1-minute load average when the run started and ended.
    #[serde(default)]
    pub load: [f64; 2],
    /// What one traced span cost in this process (traced runs), ns.
    #[serde(default)]
    pub span_ns: Option<f64>,
    pub fixtures: Vec<FixtureInfo>,
    pub scenarios: Vec<Outcome>,
}

/// Asks the scheduler to treat the calling thread as an app's UI thread (QoS user-interactive),
/// which on Apple silicon keeps it on the performance cores: a fresh thread of default QoS on a
/// busy machine may start on an efficiency core, and scenarios that live a fraction of a
/// millisecond then take two or three times as long from run to run.
fn interactive() {
    #[cfg(target_os = "macos")]
    {
        // <pthread/qos.h>: QOS_CLASS_USER_INTERACTIVE.
        const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
        }
        // SAFETY: a plain call on the calling thread.
        let _ = unsafe { pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0) };
    }
}

/// The 1-minute load average (`sysctl vm.loadavg`: `{ 1.23 4.56 7.89 }`).
fn load_average() -> f64 {
    command("sysctl", &["-n", "vm.loadavg"])
        .trim_matches(|c| c == '{' || c == '}' || c == ' ')
        .split_whitespace()
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(f64::NAN)
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn command(program: &str, args: &[&str]) -> String {
    std::process::Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

struct Args {
    mode: String,
    json: Option<PathBuf>,
    filter: Option<String>,
    reps: Option<usize>,
    phases: String,
    /// An untraced run of the same scenarios: its times, beside the traced ones, give tracing's cost.
    untraced: Option<PathBuf>,
    /// Print the phase tables only (the traced half of scripts/nuc-bench).
    phases_only: bool,
    fixtures: PathBuf,
    positional: Vec<String>,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        mode: "quick".into(),
        json: None,
        filter: None,
        reps: None,
        phases: "first".into(),
        untraced: None,
        phases_only: false,
        fixtures: repo_root().join("conformance/bench/fixtures"),
        positional: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match x.as_str() {
            "--json" => a.json = Some(value("--json")?.into()),
            "--filter" => a.filter = Some(value("--filter")?),
            "--reps" => a.reps = Some(value("--reps")?.parse().map_err(|_| "--reps: a number")?),
            "--phases" => a.phases = value("--phases")?,
            "--fixtures" => a.fixtures = value("--fixtures")?.into(),
            "--untraced" => a.untraced = Some(value("--untraced")?.into()),
            "--phases-only" => a.phases_only = true,
            "-h" | "--help" => return Err(String::new()),
            "quick" | "full" | "verify" | "compare" | "demangle" | "explain" if a.positional.is_empty() && a.mode == "quick" => {
                a.mode = x;
            }
            _ if x.starts_with("--") => return Err(format!("unknown option {x}")),
            _ => a.positional.push(x),
        }
    }
    Ok(a)
}

const USAGE: &str = "usage: nuc-bench [quick|full|verify] [--json out.json] [--filter text] [--reps n] [--phases first|all|none] [--untraced run.json]\n       nuc-bench compare base.json new.json\n       nuc-bench explain <scenario name> <node label>   (a build with --features trace)";

fn main() -> ExitCode {
    let args = match parse() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("nuc-bench: {e}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if args.mode == "demangle" {
        use std::io::BufRead;
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            // `{:#}`: without the trailing hash.
            println!("{:#}", rustc_demangle::demangle(&line));
        }
        return ExitCode::SUCCESS;
    }
    if args.mode == "compare" {
        let [base, new] = args.positional.as_slice() else {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        };
        return match compare::run(Path::new(base), Path::new(new)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("nuc-bench compare: {e}");
                ExitCode::from(2)
            }
        };
    }
    if args.mode == "explain" {
        return explain(&args);
    }
    let verify = args.mode == "verify";
    let full = args.mode == "full";
    let reps = args.reps.unwrap_or(if verify { 1 } else if full { 21 } else { 7 });
    // A measurement lock file (a shared machine's), named by the caller: whether it existed.
    let lock_seen = std::env::var_os("NUC_BENCH_LOCK").is_some_and(|l| Path::new(&l).exists());

    let mut fixtures = Vec::new();
    let mut scenarios = Vec::new();
    for group in GROUPS {
        let path = args.fixtures.join(format!("{group}.json"));
        let file = match fixture::load(&path) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("nuc-bench: {e}\n  (bun conformance/bench/export.ts writes the fixtures)");
                return ExitCode::from(2);
            }
        };
        fixtures.push(FixtureInfo {
            group: group.into(),
            repository: file.repository.clone(),
            dirty: file.dirty,
            nitro_ui: file.nitro_ui.clone(),
            chrome: file.chrome.clone(),
            date: file.date.clone(),
        });
        scenarios.extend(
            file.scenarios
                .into_iter()
                .filter(|s| args.filter.as_ref().is_none_or(|f| s.name.contains(f.as_str()))),
        );
    }
    let opts = Options {
        reps,
        operations: !verify,
    };
    interactive();
    let load_start = load_average();
    // Measured on this thread, before the scenarios: a traced span's cost (calibrated again after
    // them, the larger kept: the machine may have got busier meanwhile).
    let span_before = trace::span_cost_ns();
    let started = std::time::Instant::now();
    let mut outcomes = Vec::new();
    for sc in scenarios {
        // A thread of its own: the engine's stylesheet and caches are per thread.
        let opts = Options { ..opts };
        let outcome = std::thread::Builder::new()
            .name(sc.name.clone())
            .stack_size(64 << 20)
            .spawn(move || {
                interactive();
                run::run(&sc, &opts)
            })
            .expect("a thread")
            .join();
        match outcome {
            Ok(o) => outcomes.push(o),
            Err(_) => {
                eprintln!("nuc-bench: a scenario panicked");
                return ExitCode::FAILURE;
            }
        }
    }
    let elapsed = started.elapsed();
    let span_ns = match (span_before, trace::span_cost_ns()) {
        (Some(a), Some(b)) => Some(a.max(b)),
        _ => None,
    };
    let load = [load_start, load_average()];

    let root = repo_root();
    let root_s = root.to_string_lossy();
    let file = RunFile {
        format: 1,
        mode: args.mode.clone(),
        reps,
        trace: trace::ENABLED,
        repository: command("git", &["-C", &root_s, "rev-parse", "HEAD"]),
        dirty: !command("git", &["-C", &root_s, "status", "--porcelain", "--", "crates", "vendor", "Cargo.toml", "Cargo.lock"]).is_empty(),
        nitro_ui: command("git", &["-C", &format!("{root_s}/third_party/nitro-ui"), "rev-parse", "HEAD"]),
        rustc: command("rustc", &["--version"]),
        machine: command("sysctl", &["-n", "hw.model"]),
        date: command("date", &["-u", "+%Y-%m-%dT%H:%M:%SZ"]),
        lock_seen,
        load,
        span_ns,
        fixtures,
        scenarios: outcomes,
    };

    if verify {
        return report::verify(&file);
    }
    let untraced = match args.untraced.as_deref().map(compare::load).transpose() {
        Ok(u) => u,
        Err(e) => {
            eprintln!("nuc-bench: {e}");
            return ExitCode::from(2);
        }
    };
    if args.phases_only {
        report::print_phases(&file, &args.phases, untraced.as_ref());
    } else {
        report::print(&file, &args.phases, elapsed, untraced.as_ref());
    }
    if let Some(path) = &args.json {
        match serde_json::to_string(&file) {
            Ok(j) => {
                if let Err(e) = std::fs::write(path, j) {
                    eprintln!("nuc-bench: {}: {e}", path.display());
                    return ExitCode::from(2);
                }
                eprintln!("nuc-bench: wrote {}", path.display());
            }
            Err(e) => {
                eprintln!("nuc-bench: {e}");
                return ExitCode::from(2);
            }
        }
    }
    if report::failing(&file) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// `explain <scenario> <label>`: the call log of one node's subtree in the scenario's first layout.
fn explain(args: &Args) -> ExitCode {
    let [scenario, label] = args.positional.as_slice() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    for group in GROUPS {
        let file = match fixture::load(&args.fixtures.join(format!("{group}.json"))) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("nuc-bench: {e}");
                return ExitCode::from(2);
            }
        };
        if let Some(sc) = file.scenarios.into_iter().find(|s| &s.name == scenario) {
            let label = label.clone();
            let out = std::thread::Builder::new()
                .stack_size(64 << 20)
                .spawn(move || explain::run(&sc, &label))
                .expect("a thread")
                .join();
            return match out {
                Ok(Ok(text)) => {
                    print!("{text}");
                    ExitCode::SUCCESS
                }
                Ok(Err(e)) => {
                    eprintln!("nuc-bench explain: {e}");
                    ExitCode::from(2)
                }
                Err(_) => ExitCode::FAILURE,
            };
        }
    }
    eprintln!("nuc-bench explain: no scenario named {scenario}");
    ExitCode::from(2)
}
