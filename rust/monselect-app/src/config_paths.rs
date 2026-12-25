use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigPaths {
    root: PathBuf,
}

impl ConfigPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn default_paths() -> Self {
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(appdata.join("MonSelect"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn rules(&self) -> PathBuf {
        self.root.join("rules.yaml")
    }

    pub fn borderless(&self) -> PathBuf {
        self.root.join("borderless.json")
    }

    pub fn log_directory(&self) -> PathBuf {
        self.root.join("logs")
    }
}
