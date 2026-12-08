#![forbid(unsafe_code)]
//! SigmaOS-build — build-system CLI.
//!
//! Commands (state at --file PATH or $XDG_DATA_HOME/sigmaos/builds.json):
//!   configure <name> [--src DIR] [--out DIR] [--type debug|release|profile]
//!        [--dep D]... [--feature F]...
//!   start <id> | finish <id> ok|fail | remove <id>
//!   list | status <id> | validate <name>

use sigmaos_build::{BuildConfig, BuildStatus, BuildSystem, BuildType};
use std::path::PathBuf;
use std::process::ExitCode;

fn state_path() -> PathBuf {
    std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share")
        })
        .join("sigmaos/builds.json")
}

fn load(path: &PathBuf) -> BuildSystem {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|_| BuildSystem::load_from(path).ok())
        .unwrap_or_default()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut path = state_path();
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--file" && i + 1 < args.len() {
            path = PathBuf::from(&args[i + 1]);
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    if rest.is_empty() {
        eprintln!(
            "usage: build [--file PATH] configure|start|finish|remove|list|status|validate ..."
        );
        return ExitCode::from(2);
    }
    let fail = |e: String| {
        eprintln!("error: {e}");
        ExitCode::FAILURE
    };
    let mut sys = load(&path);
    let persist = |s: &BuildSystem| -> Result<(), String> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        s.save_to(&path).map_err(|e| e.to_string())
    };
    let status_str = |s: &BuildStatus| -> &'static str {
        match s {
            BuildStatus::Pending => "pending",
            BuildStatus::Building => "building",
            BuildStatus::Success => "success",
            BuildStatus::Failed => "failed",
        }
    };
    let cmd = rest[0].as_str();
    let code = match cmd {
        "configure" => {
            let Some(name) = rest.get(1) else {
                return ExitCode::from(2);
            };
            let mut cfg = BuildConfig::new(name);
            let mut j = 2;
            while j < rest.len() {
                match rest[j].as_str() {
                    "--src" => {
                        if let Some(d) = rest.get(j + 1) {
                            cfg = cfg.with_source_dir(d);
                        }
                        j += 2;
                    }
                    "--out" => {
                        if let Some(d) = rest.get(j + 1) {
                            cfg = cfg.with_output_dir(d);
                        }
                        j += 2;
                    }
                    "--type" => {
                        if let Some(t) = rest.get(j + 1).and_then(|s| match s.as_str() {
                            "debug" => Some(BuildType::Debug),
                            "release" => Some(BuildType::Release),
                            "profile" => Some(BuildType::Profile),
                            _ => None,
                        }) {
                            cfg = cfg.with_build_type(t);
                        }
                        j += 2;
                    }
                    "--dep" => {
                        if let Some(d) = rest.get(j + 1) {
                            cfg = cfg.with_dependency(d);
                        }
                        j += 2;
                    }
                    "--feature" => {
                        if let Some(f) = rest.get(j + 1) {
                            cfg = cfg.with_feature(f);
                        }
                        j += 2;
                    }
                    _ => j += 1,
                }
            }
            if let Err(e) = cfg.validate() {
                return fail(e.to_string());
            }
            match sys.configure(cfg) {
                Ok(id) => match persist(&sys) {
                    Ok(()) => {
                        println!("configured build {id}");
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(e),
                },
                Err(e) => fail(e.to_string()),
            }
        }
        "start" | "finish" | "remove" => {
            let Some(id) = rest.get(1) else {
                return ExitCode::from(2);
            };
            let r = match cmd {
                "start" => sys.start_build(id),
                "finish" => {
                    let ok = rest
                        .get(2)
                        .map(|s| s == "ok" || s == "success")
                        .unwrap_or(true);
                    sys.finish_build(id, ok)
                }
                _ => sys.remove_build(id),
            };
            match r {
                Ok(()) => match persist(&sys) {
                    Ok(()) => {
                        println!("{cmd} {id} ok");
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(e),
                },
                Err(e) => fail(e.to_string()),
            }
        }
        "list" => {
            for b in sys.list_builds() {
                println!(
                    "{:<4} {:<20} {:<10} {} deps={:?} feats={:?}",
                    b.id,
                    b.config.name,
                    status_str(&b.status),
                    b.config.build_type.as_str(),
                    b.config.dependencies,
                    b.config.features
                );
            }
            ExitCode::SUCCESS
        }
        "status" => {
            let Some(id) = rest.get(1) else {
                return ExitCode::from(2);
            };
            match sys.get_build(id) {
                Some(b) => {
                    println!(
                        "{}: {} status={} started={} finished={:?} out={:?}",
                        b.id,
                        b.config.name,
                        status_str(&b.status),
                        b.started_at,
                        b.finished_at,
                        b.output_path
                    );
                    ExitCode::SUCCESS
                }
                None => fail(format!("build '{id}' not found")),
            }
        }
        "validate" => {
            let Some(name) = rest.get(1) else {
                return ExitCode::from(2);
            };
            let cfg = BuildConfig::new(name);
            match cfg.validate() {
                Ok(()) => {
                    println!("config valid");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e.to_string()),
            }
        }
        _ => {
            eprintln!("unknown command: {cmd}");
            ExitCode::from(2)
        }
    };
    code
}
