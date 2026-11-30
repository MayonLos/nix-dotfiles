use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const USAGE: &str = "\
mayon-nix - read-only NixOS generations, store and flake overview

Usage: mayon-nix [OPTIONS]

Options:
  --json                   machine-readable report (one JSON object, no TUI)
  --system-profiles DIR    system generation links (default: /nix/var/nix/profiles)
  --home-profiles DIR      Home Manager generation links
                           (default: ~/.local/state/nix/profiles)
  --home-current PATH      Home Manager environment link used when this host has
                           no home-manager generation links
                           (default: ~/.local/state/home-manager/gcroots/current-home)
  --gcroots DIR            GC roots (default: /nix/var/nix/gcroots)
  --efivars DIR            EFI variable directory used to read the boot default
                           generation (default: /sys/firmware/efi/efivars)
  --current-system PATH    running system link (default: /run/current-system)
  --booted-system PATH     booted system link (default: /run/booted-system)
  --flake-lock PATH        flake.lock to display (default: nearest one walking up
                           from the current directory)
  -h, --help               print this help
  -V, --version            print the version

Without --json the tool opens an interactive read-only TUI. The path options
exist so tests and fixtures can run off temporary directories; they default to
the real host paths. The tool never writes anything and only executes
`nix path-info` to read closure sizes.

Exit status: 0 report written / TUI left cleanly, 64 invalid arguments or no
interactive terminal, 74 output error.
";

/// Fully resolved run options. The `Default` implementation fills in the real
/// host paths, `HOME` included; tests override every field they care about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub json: bool,
    pub system_profiles: PathBuf,
    pub home_profiles: PathBuf,
    pub home_current: PathBuf,
    pub gcroots: PathBuf,
    pub efivars: PathBuf,
    pub current_system: PathBuf,
    pub booted_system: PathBuf,
    pub flake_lock: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        let home = home_dir();
        Self {
            json: false,
            system_profiles: PathBuf::from("/nix/var/nix/profiles"),
            home_profiles: home.join(".local/state/nix/profiles"),
            home_current: home.join(".local/state/home-manager/gcroots/current-home"),
            gcroots: PathBuf::from("/nix/var/nix/gcroots"),
            efivars: PathBuf::from("/sys/firmware/efi/efivars"),
            current_system: PathBuf::from("/run/current-system"),
            booted_system: PathBuf::from("/run/booted-system"),
            flake_lock: None,
        }
    }
}

impl Options {
    /// The lock file to show: an explicit `--flake-lock`, otherwise the nearest
    /// `flake.lock` walking up from the working directory. `None` means the
    /// report simply has no flake section.
    pub fn flake_lock_path(&self) -> Option<PathBuf> {
        if let Some(path) = &self.flake_lock {
            return Some(path.clone());
        }
        let mut directory = std::env::current_dir().ok()?;
        loop {
            let candidate = directory.join("flake.lock");
            if candidate.is_file() {
                return Some(candidate);
            }
            if !directory.pop() {
                return None;
            }
        }
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invocation {
    Run(Options),
    Help,
    Version,
}

pub fn parse_args<I>(arguments: I) -> Result<Invocation, String>
where
    I: IntoIterator<Item = String>,
{
    let mut options = Options::default();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "-h" | "--help" => return Ok(Invocation::Help),
            "-V" | "--version" => return Ok(Invocation::Version),
            "--json" => options.json = true,
            "--system-profiles" => {
                options.system_profiles = next_path(&mut arguments, "--system-profiles")?;
            }
            "--home-profiles" => {
                options.home_profiles = next_path(&mut arguments, "--home-profiles")?;
            }
            "--home-current" => {
                options.home_current = next_path(&mut arguments, "--home-current")?;
            }
            "--gcroots" => options.gcroots = next_path(&mut arguments, "--gcroots")?,
            "--efivars" => options.efivars = next_path(&mut arguments, "--efivars")?,
            "--current-system" => {
                options.current_system = next_path(&mut arguments, "--current-system")?;
            }
            "--booted-system" => {
                options.booted_system = next_path(&mut arguments, "--booted-system")?;
            }
            "--flake-lock" => {
                options.flake_lock = Some(next_path(&mut arguments, "--flake-lock")?);
            }
            other => {
                if let Some((option, value)) = other.split_once('=') {
                    match option {
                        "--system-profiles" => options.system_profiles = PathBuf::from(value),
                        "--home-profiles" => options.home_profiles = PathBuf::from(value),
                        "--home-current" => options.home_current = PathBuf::from(value),
                        "--gcroots" => options.gcroots = PathBuf::from(value),
                        "--efivars" => options.efivars = PathBuf::from(value),
                        "--current-system" => options.current_system = PathBuf::from(value),
                        "--booted-system" => options.booted_system = PathBuf::from(value),
                        "--flake-lock" => options.flake_lock = Some(PathBuf::from(value)),
                        _ => return Err(unknown(other)),
                    }
                } else if other.starts_with('-') && other != "-" {
                    return Err(unknown(other));
                } else {
                    return Err(format!("unexpected argument: {other}"));
                }
            }
        }
    }
    Ok(Invocation::Run(options))
}

fn next_path<I>(arguments: &mut I, option: &str) -> Result<PathBuf, String>
where
    I: Iterator<Item = String>,
{
    let value = arguments
        .next()
        .ok_or_else(|| format!("{option} needs a value"))?;
    Ok(PathBuf::from(value))
}

fn unknown(option: &str) -> String {
    format!("unknown option: {option} (see --help)")
}

/// Whether `path` is inside the Nix store. Used to decide which paths are worth
/// asking `nix path-info` about; fixture paths in tests are skipped.
pub fn is_store_path(path: &Path) -> bool {
    let store = std::env::var("NIX_STORE_DIR").unwrap_or_else(|_| "/nix/store".to_owned());
    let store = store.trim_end_matches('/');
    path.as_os_str()
        .to_string_lossy()
        .starts_with(&format!("{store}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Invocation, String> {
        parse_args(arguments.iter().map(|argument| (*argument).to_string()))
    }

    fn options(arguments: &[&str]) -> Options {
        match parse(arguments) {
            Ok(Invocation::Run(options)) => options,
            other => panic!("expected a run invocation, got {other:?}"),
        }
    }

    #[test]
    fn defaults_target_the_real_host() {
        let options = options(&[]);
        assert!(!options.json);
        assert_eq!(
            options.system_profiles,
            PathBuf::from("/nix/var/nix/profiles")
        );
        assert_eq!(options.gcroots, PathBuf::from("/nix/var/nix/gcroots"));
        assert_eq!(options.current_system, PathBuf::from("/run/current-system"));
        assert_eq!(options.booted_system, PathBuf::from("/run/booted-system"));
        assert!(options.flake_lock.is_none());
        assert!(options.home_profiles.ends_with(".local/state/nix/profiles"));
    }

    #[test]
    fn every_injectable_path_accepts_both_argument_forms() {
        let options = options(&[
            "--json",
            "--system-profiles",
            "/s",
            "--home-profiles=/h",
            "--home-current",
            "/c",
            "--gcroots=/g",
            "--efivars",
            "/e",
            "--current-system=/cs",
            "--booted-system",
            "/bs",
            "--flake-lock=/f/flake.lock",
        ]);
        assert!(options.json);
        assert_eq!(options.system_profiles, PathBuf::from("/s"));
        assert_eq!(options.home_profiles, PathBuf::from("/h"));
        assert_eq!(options.home_current, PathBuf::from("/c"));
        assert_eq!(options.gcroots, PathBuf::from("/g"));
        assert_eq!(options.efivars, PathBuf::from("/e"));
        assert_eq!(options.current_system, PathBuf::from("/cs"));
        assert_eq!(options.booted_system, PathBuf::from("/bs"));
        assert_eq!(options.flake_lock, Some(PathBuf::from("/f/flake.lock")));
    }

    #[test]
    fn help_and_version_short_circuit() {
        assert_eq!(parse(&["--json", "-h"]), Ok(Invocation::Help));
        assert_eq!(parse(&["--help"]), Ok(Invocation::Help));
        assert_eq!(parse(&["-V"]), Ok(Invocation::Version));
        assert_eq!(parse(&["--version"]), Ok(Invocation::Version));
    }

    #[test]
    fn invalid_arguments_are_rejected() {
        assert!(parse(&["--gcroots"]).is_err());
        assert!(parse(&["--wat"]).is_err());
        assert!(parse(&["stray"]).is_err());
    }

    #[test]
    fn store_paths_are_recognised_by_prefix() {
        assert!(is_store_path(Path::new("/nix/store/abc-x")));
        assert!(!is_store_path(Path::new("/tmp/store/abc-x")));
        assert!(!is_store_path(Path::new("/nix/store")));
    }
}
