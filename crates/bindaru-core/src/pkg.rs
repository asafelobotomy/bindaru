use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// A pacman sync repository (core, extra, multilib, ...).
    Repo,
    Aur,
}

/// One package as the store shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Package {
    pub name: String,
    pub version: String,
    /// Repository name, or "aur".
    pub repo: String,
    pub source: Source,
    pub description: String,
    pub installed: bool,
    pub url: Option<String>,
    pub licenses: Vec<String>,
    pub depends: Vec<String>,
    /// `name: why it helps`, as pacman prints them (the reason may be missing).
    #[serde(default)]
    pub opt_depends: Vec<String>,
    /// AUR only: what building it needs (pacman doesn't list these for repository packages).
    #[serde(default)]
    pub make_depends: Vec<String>,
    #[serde(default)]
    pub required_by: Vec<String>,
    #[serde(default)]
    pub optional_for: Vec<String>,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    pub download_size: Option<String>,
    pub installed_size: Option<String>,
    /// Installed packages: installed on purpose, not only as another package's dependency.
    #[serde(default = "yes")]
    pub explicit: bool,
    /// AUR: votes and popularity (for sorting), and whether a trust signal warns about it.
    #[serde(default)]
    pub votes: u32,
    #[serde(default)]
    pub popularity: f64,
    #[serde(default)]
    pub risky: bool,
}

fn yes() -> bool {
    true
}

impl Package {
    pub fn new(name: &str, version: &str, repo: &str) -> Self {
        Package {
            name: name.into(),
            version: version.into(),
            repo: repo.into(),
            source: if repo == "aur" {
                Source::Aur
            } else {
                Source::Repo
            },
            description: String::new(),
            installed: false,
            url: None,
            licenses: vec![],
            depends: vec![],
            opt_depends: vec![],
            make_depends: vec![],
            required_by: vec![],
            optional_for: vec![],
            provides: vec![],
            conflicts: vec![],
            download_size: None,
            installed_size: None,
            explicit: true,
            votes: 0,
            popularity: 0.0,
            risky: false,
        }
    }
}
