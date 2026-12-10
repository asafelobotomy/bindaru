//! `bindaru`: the CLI of the pacman and AUR store. Follows the uQ app contract:
//! `config show|set`, `--dry-run --json`, `--ndjson` (one JSON event per line).
mod cfg;
mod checks;
mod exec;
mod foreign_cmd;
mod foreign_sys;
mod helper;
mod icons_cmd;
mod repos_cmd;
mod scan_cmd;
mod sys;
mod uq_fs;

use bindaru_core::{config::Config, plan, review};
use clap::{Parser, Subcommand};
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "bindaru", version, about = "pacman and AUR package store")]
struct Cli {
    /// Print JSON instead of text.
    #[arg(long, global = true)]
    json: bool,
    /// Print one JSON event per line (progress-friendly).
    #[arg(long, global = true)]
    ndjson: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Search the repositories and, unless disabled, the AUR.
    Search {
        query: String,
        #[arg(long)]
        no_aur: bool,
    },
    /// Show one package.
    Info { name: String },
    /// List installed packages.
    Installed,
    /// Icons for packages: name -> theme icon name or cached icon file.
    Icons {
        /// Also try these package names as icon names.
        names: Vec<String>,
    },
    /// Review a PKGBUILD file offline: findings, and a diff when --old is given.
    Review {
        /// A PKGBUILD file; or use --aur.
        pkgbuild: Option<String>,
        #[arg(long)]
        old: Option<String>,
        /// Download this AUR package's recipe and review it; prints the hash for `install --ack`.
        #[arg(long)]
        aur: Option<String>,
    },
    /// Repositories: list, add, remove, and switch the official optional ones.
    Repos {
        #[command(subcommand)]
        action: repos_cmd::ReposCmd,
    },
    /// Scan installed software with oysterAV.
    Scan {
        names: Vec<String>,
        /// Packages from the AUR and other outside sources.
        #[arg(long)]
        aur: bool,
        /// Every installed package.
        #[arg(long)]
        all: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// What a .deb or .rpm file is, what it does as root, and the same app for Arch.
    Open {
        file: String,
        /// Look only in the local package lists (no AUR or Flathub).
        #[arg(long)]
        offline: bool,
    },
    /// Install an app from Flathub for your account (an equivalent `open` found).
    Flatpak { app_id: String },
    /// Apps from other distributions, run in containers (Distrobox).
    Box {
        #[command(subcommand)]
        action: foreign_cmd::BoxCmd,
    },
    /// Root helper (started by pkexec; not for direct use).
    #[command(hide = true)]
    Helper,
    /// Install packages (AUR ones go through the review gate).
    Install {
        names: Vec<String>,
        #[arg(long)]
        aur: bool,
        #[arg(long)]
        dry_run: bool,
        /// Hash printed by `review --aur`: confirms you read exactly that recipe.
        #[arg(long)]
        ack: Option<String>,
    },
    /// Remove packages and their unneeded dependencies.
    Remove {
        names: Vec<String>,
        #[arg(long)]
        dry_run: bool,
        /// Confirms removing a held package (pacman's HoldPkg) by its name; once per package.
        #[arg(long, value_name = "NAME")]
        type_name: Vec<String>,
    },
    /// Show or change settings.
    Config {
        #[command(subcommand)]
        action: ConfigCmd,
    },
}

#[derive(Subcommand)]
enum ConfigCmd {
    Show,
    Set { key: String, value: String },
}

fn emit(v: &impl serde::Serialize) {
    println!("{}", serde_json::to_string(v).expect("serializes"));
}

fn run(cli: Cli) -> Result<(), exec::Failure> {
    let cfg = cfg::load()?;
    match cli.cmd {
        Cmd::Config {
            action: ConfigCmd::Show,
        } => {
            if cli.json {
                emit(&cfg)
            } else {
                print!("{}", cfg.to_toml())
            }
        }
        Cmd::Config {
            action: ConfigCmd::Set { key, value },
        } => {
            let mut c: Config = cfg;
            c.set(&key, &value)?;
            cfg::save(&c)?;
            if cli.json {
                emit(&c)
            } else {
                println!("{key} = {value}")
            }
        }
        Cmd::Search { query, no_aur } => {
            let mut found = sys::search_repo(&query)?;
            if cfg.aur_enabled && !no_aur {
                found.extend(sys::search_aur(&query)?);
            }
            if cli.json || cli.ndjson {
                if cli.ndjson {
                    found.iter().for_each(emit)
                } else {
                    emit(&found)
                }
            } else {
                for p in &found {
                    println!(
                        "{}/{} {}{}\n    {}",
                        p.repo,
                        p.name,
                        p.version,
                        if p.installed { " [installed]" } else { "" },
                        p.description
                    );
                }
            }
        }
        Cmd::Info { name } => {
            let d = sys::details(&name)?;
            if cli.json {
                emit(&d)
            } else {
                let p = &d["package"];
                println!(
                    "{}/{} {}\n{}",
                    p["repo"].as_str().unwrap_or(""),
                    name,
                    p["version"].as_str().unwrap_or(""),
                    p["description"].as_str().unwrap_or("")
                )
            }
        }
        Cmd::Installed => {
            let v = sys::installed()?;
            if cli.json {
                emit(&v)
            } else {
                v.iter().for_each(|p| println!("{} {}", p.name, p.version))
            }
        }
        Cmd::Icons { names } => {
            bindaru_core::names::check_names(&names)?;
            let mut m = icons_cmd::resolve(&names);
            // Asked about some packages (search results): answer about those only, not with
            // every installed package's icon again.
            if !names.is_empty() {
                m.retain(|k, _| names.contains(k));
            }
            if cli.json {
                emit(&m)
            } else {
                m.iter().for_each(|(k, v)| println!("{k} {v}"))
            }
        }
        Cmd::Helper => helper::main()?,
        Cmd::Open { file, offline } => foreign_cmd::open(&file, offline, cli.json)?,
        Cmd::Flatpak { app_id } => foreign_cmd::flatpak(&app_id, cli.ndjson)?,
        Cmd::Box { action } => foreign_cmd::run(action, cli.json, cli.ndjson)?,
        Cmd::Repos { action } => repos_cmd::run(action, cli.json, cli.ndjson)?,
        Cmd::Scan {
            names,
            aur,
            all,
            dry_run,
        } => scan_cmd::run(names, aur, all, dry_run, cli.json, cli.ndjson)?,
        Cmd::Review { pkgbuild, old, aur } => {
            let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
            let (name, new, hash) = match (&pkgbuild, &aur) {
                (Some(f), None) => (f.clone(), read(f)?, None),
                (None, Some(pkg)) => {
                    bindaru_core::names::check_names(std::slice::from_ref(pkg))?;
                    let (hash, text, _) = exec::recipe_hash(&exec::fetch(pkg)?)?;
                    (pkg.clone(), text, Some(hash))
                }
                _ => return Err("give a PKGBUILD file or --aur <package>".to_string().into()),
            };
            let old = old.as_deref().map(read).transpose()?;
            let r = review::review(&name, &new, old.as_deref());
            if cli.json {
                emit(&serde_json::json!({"review": r, "hash": hash}))
            } else {
                if let Some(h) = &hash {
                    println!("Recipe hash (pass to `install --ack`): {h}");
                }
                for f in &r.findings {
                    println!(
                        "{:?} line {}: {}\n    {}",
                        f.severity, f.line, f.text, f.snippet
                    )
                }
                for d in &r.diff {
                    println!("{} {}", d.tag, d.text)
                }
                if r.findings.is_empty() {
                    println!("No findings. You still have to read it.")
                }
            }
        }
        Cmd::Install {
            names,
            aur,
            dry_run,
            ack,
        } => {
            let (repo, aur_names) = if aur {
                (vec![], names)
            } else {
                (names, vec![])
            };
            let p = plan::install(&repo, &aur_names)?;
            do_plan(&cli.json, &cli.ndjson, dry_run, ack, &p)?;
        }
        Cmd::Remove {
            names,
            dry_run,
            type_name,
        } => {
            let p = plan::remove(&names, &type_name)?;
            do_plan(&cli.json, &cli.ndjson, dry_run, None, &p)?;
        }
    }
    Ok(())
}

pub(crate) fn do_plan(
    json: &bool,
    ndjson: &bool,
    dry_run: bool,
    ack: Option<String>,
    p: &plan::Plan,
) -> Result<(), exec::Failure> {
    if !dry_run {
        exec::run(
            p,
            &exec::Opts {
                ndjson: *ndjson,
                ack,
            },
        )?;
        return scan_after_install(p, *json, *ndjson);
    }
    // A preview says up front what running it would refuse.
    let refusal = checks::refusal(p);
    if *ndjson {
        p.steps.iter().for_each(emit);
    } else if *json {
        let mut preview = plan::preview(p);
        if let Some(why) = &refusal {
            preview.would_refuse = true;
            preview.needs_upgrade = why.needs_upgrade;
            preview.reason.clone_from(&why.message);
        }
        emit(&preview);
    } else {
        if let Some(why) = &refusal {
            println!("Would refuse: {}", why.message);
        }
        for s in &p.steps {
            let who = if s.who == plan::Who::Root {
                "root"
            } else {
                "you "
            };
            println!(
                "[{who}] {}{}",
                s.title,
                if s.needs_review {
                    "  (needs your review)"
                } else {
                    ""
                }
            );
        }
    }
    Ok(())
}

/// After an install, scan what was installed with oysterAV when the setting asks for it.
fn scan_after_install(p: &plan::Plan, json: bool, ndjson: bool) -> Result<(), exec::Failure> {
    let setting = cfg::load()?.scan_installs;
    let names: Vec<String> = plan::installed_by(p)
        .into_iter()
        .filter(|(_, aur)| bindaru_core::scan::should_scan(&setting, *aur))
        .map(|(n, _)| n)
        .collect();
    if names.is_empty() || !std::path::Path::new(bindaru_core::scan::OYST_CLI).exists() {
        return Ok(());
    }
    scan_cmd::run(names, false, false, false, json, ndjson)
}

fn main() -> ExitCode {
    bindaru_core::uq_diag::install_panic_hook("bindaru");
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(exec::Failure::ReviewRequired) => ExitCode::from(exec::REVIEW_REQUIRED),
        Err(exec::Failure::Msg(e)) => {
            eprintln!("bindaru: {e}");
            ExitCode::FAILURE
        }
    }
}
