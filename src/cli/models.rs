#[derive(Debug, Clone, Default)]
pub struct PackageIdentifiers {
    pub npm: Option<String>,
    pub pypi: Option<String>,
    pub github_repo: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ToolDefinition {
    pub custom: bool,
    pub id: String,
    pub name: String,
    pub homepage: String,
    pub binaries: Vec<String>,
    pub version_args: Vec<String>,
    pub packages: PackageIdentifiers,
    pub self_update_cmd: Option<Vec<String>>,
    pub extra_win_paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DetectedTool {
    pub definition: ToolDefinition,
    pub installed: bool,
    pub binary_path: Option<String>,
    pub source: String,
    pub current_version: Option<String>,
    pub latest_version: Option<String>,
    pub status: String, // "up-to-date" | "outdated" | "unknown" | "not-installed"
    pub update_command: Option<Vec<String>>,
}
