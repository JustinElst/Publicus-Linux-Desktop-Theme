//! Publicus: one program that installs the Publicus desktop theme and its icons.
//! Run without arguments it opens a window; the same actions are available
//! as commands.

mod config;
mod credits;
mod ctx;
mod desktop;
mod firefox;
mod follow;
mod font;
mod gui;
mod icons;
mod install;
mod remove;
mod sass;
mod state;
mod status;
mod terminal;
mod theme;
mod update;
mod util;
mod wallpaper;

use anyhow::Result;
use clap::{Parser, Subcommand};
use config::Config;
use ctx::{Ctx, Level};
use install::Part;
use std::path::PathBuf;
use std::sync::Arc;

/// The app's version. release-please writes it to `version.txt` when it
/// prepares a release.
pub fn version() -> &'static str {
    include_str!("../../version.txt").trim()
}

#[derive(Parser)]
#[command(
    name = "publicus",
    version = version(),
    about = "Installs the Publicus desktop theme for Linux, its icons and the matching desktop settings.",
    after_help = "Run without a command to open the window.\n\
                  The theme and icons are the work of others: see `publicus credits`."
)]
struct Cli {
    /// Show what would be done without changing anything
    #[arg(long, global = true)]
    dry_run: bool,
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Open the window (the default)
    Gui,
    /// Build the theme, install the icons and switch the desktop to them
    Install {
        /// Do only these parts
        #[arg(long, value_enum, value_delimiter = ',')]
        only: Vec<Part>,
        /// Leave these parts out
        #[arg(long, value_enum, value_delimiter = ',')]
        skip: Vec<Part>,
        /// Copy the icons again even if they look up to date
        #[arg(long)]
        force_icons: bool,
    },
    /// Build the theme into a folder without installing it
    Build {
        #[arg(long, default_value = "build")]
        dest: PathBuf,
    },
    /// Bring in newer icon sources (needs the git checkout)
    Update {
        /// Only report what is new
        #[arg(long)]
        check: bool,
        /// Do not reinstall afterwards
        #[arg(long)]
        no_install: bool,
    },
    /// Take the look off again and put the desktop back as it was
    Remove,
    /// Show what is configured and what is installed
    Status,
    /// Who made the theme and the icons
    Credits,
}

fn terminal_sink() -> ctx::Sink {
    Arc::new(|level, msg| match level {
        Level::Step => println!("\n==> {msg}"),
        Level::Info => println!("    {msg}"),
        Level::Warn => eprintln!("    warning: {msg}"),
    })
}

fn main() {
    if sass::invoked_as_sassc() {
        std::process::exit(sass::sassc_main());
    }
    let cli = Cli::parse();
    if let Err(err) = run(cli) {
        eprintln!("\nerror: {err:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    if let Some(Cmd::Credits) = cli.command {
        print!("{}\n{}", credits::CREDITS, credits::APP_CREDITS);
        return Ok(());
    }
    let ctx = Ctx::detect(cli.dry_run, terminal_sink())?;
    match cli.command.unwrap_or(Cmd::Gui) {
        Cmd::Gui => gui::run(ctx),
        Cmd::Install { only, skip, force_icons } => {
            let (mut cfg, _) = Config::load(&ctx)?;
            desktop::adopt_mode(&ctx, &mut cfg);
            let parts: Vec<Part> = install::ALL
                .into_iter()
                .filter(|p| (only.is_empty() || only.contains(p)) && !skip.contains(p))
                .collect();
            install::run(&ctx, &cfg, &parts, force_icons)
        }
        Cmd::Build { dest } => {
            let (cfg, _) = Config::load(&ctx)?;
            let dest = std::path::absolute(dest)?;
            ctx.step(&format!("Building the theme into {}", dest.display()));
            let names = theme::build(&ctx, &cfg, &dest)?;
            ctx.info(&format!("built {}", names.join(", ")));
            Ok(())
        }
        Cmd::Remove => {
            let (cfg, _) = Config::load(&ctx)?;
            remove::run(&ctx, &cfg)
        }
        Cmd::Update { check, no_install } => {
            let (mut cfg, _) = Config::load(&ctx)?;
            desktop::adopt_mode(&ctx, &mut cfg);
            let outcome = update::run(&ctx, check)?;
            if !check && !no_install && outcome.changed {
                install::run(&ctx, &cfg, &install::ALL, false)?;
            }
            if check && outcome.changed {
                println!("\nRun `publicus update` to bring these in.");
            }
            Ok(())
        }
        Cmd::Status => {
            let (mut cfg, path) = Config::load(&ctx)?;
            desktop::adopt_mode(&ctx, &mut cfg);
            for line in status::collect(&ctx, &cfg, &path) {
                let mark = match line.ok {
                    Some(true) => "ok",
                    Some(false) => "!!",
                    None => "  ",
                };
                println!("{mark} {:<16} {}", line.label, line.value);
            }
            Ok(())
        }
        Cmd::Credits => unreachable!(),
    }
}
