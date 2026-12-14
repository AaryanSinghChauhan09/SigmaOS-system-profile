//! SigmaOS system profile — declarative whole-system configuration.
//!
//! A `system.toml` profile composes per-component configs into one
//! declarative system definition using the SigmaOS config system design. The profile names which
//! components are enabled and where each component's config lives;
//! `resolve` merges them into a single effective view for validation
//! and generation.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[cfg(unix)]
use std::fs::File;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Errors produced by this component.
#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("toml error: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("profile invalid: {0}")]
    Invalid(String),
    #[error("component not enabled: {0}")]
    NotEnabled(String),
}

/// A single component entry inside a system profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentEntry {
    /// Whether the component is part of this system.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Path to the component's own config file (TOML/JSON).
    #[serde(default)]
    pub config: Option<PathBuf>,
    /// Free-form component options merged over its defaults.
    #[serde(default)]
    pub options: BTreeMap<String, toml::Value>,
}

/// Expand a leading `~/` using the current user's home directory.
/// Other path syntax is left untouched; profile values are never shell-expanded.
fn expand_config_path(path: &Path) -> PathBuf {
    let Some(raw) = path.to_str() else {
        return path.to_path_buf();
    };
    if raw == "~" || raw.starts_with("~/") {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .or_else(|| directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf()));
        if let Some(home) = home {
            let remainder = raw.strip_prefix("~").unwrap_or_default();
            return home.join(remainder.trim_start_matches('/'));
        }
    }
    path.to_path_buf()
}

fn default_true() -> bool {
    true
}

/// The declarative system profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemProfile {
    /// Profile name (e.g. "sigmaos-desktop").
    pub name: String,
    /// Profile version.
    #[serde(default = "default_version")]
    pub version: String,
    /// Global options applied to every component.
    #[serde(default)]
    pub globals: BTreeMap<String, toml::Value>,
    /// Component name -> entry.
    #[serde(default)]
    pub components: BTreeMap<String, ComponentEntry>,
    /// Component name -> ordered list of fallback component names.
    ///
    /// When an enabled component fails `doctor` (missing/unparseable
    /// config), the first fallback whose own config is healthy is used
    /// instead. This implements the stable-fallback stack principle:
    /// e.g. `kernel` may fall back to `kernel-debian`, then
    /// `kernel-ubuntu`, then `kernel-mint`.
    #[serde(default)]
    pub fallbacks: BTreeMap<String, Vec<String>>,
}

fn default_version() -> String {
    "0.1.0".into()
}

/// One resolved component view: entry + its parsed config file.
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedComponent {
    pub name: String,
    pub enabled: bool,
    pub config_path: Option<PathBuf>,
    pub config: Option<toml::Value>,
    pub options: BTreeMap<String, toml::Value>,
}

/// The fully resolved system view.
#[derive(Debug, Clone, Serialize)]
pub struct ResolvedSystem {
    pub name: String,
    pub version: String,
    pub globals: BTreeMap<String, toml::Value>,
    pub components: Vec<ResolvedComponent>,
}

impl SystemProfile {
    /// Load a profile from a TOML file.
    pub fn load(path: &Path) -> Result<Self, ProfileError> {
        let text = std::fs::read_to_string(path)?;
        Ok(toml::from_str(&text)?)
    }

    /// Save the profile with an exclusive same-directory temporary file and
    /// atomic rename. On Unix, the new profile file is private.
    pub fn save(&self, path: &Path) -> Result<(), ProfileError> {
        let text =
            toml::to_string_pretty(self).map_err(|e| ProfileError::Invalid(e.to_string()))?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let file_name = path
            .file_name()
            .ok_or_else(|| ProfileError::Invalid("profile path has no file name".into()))?;
        let (tmp, mut file) = loop {
            let sequence = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let mut tmp_name = file_name.to_os_string();
            tmp_name.push(format!(".{}.{}.tmp", std::process::id(), sequence));
            let tmp = parent.join(tmp_name);
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&tmp) {
                Ok(file) => break (tmp, file),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        };

        let result = (|| {
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, path)?;
            #[cfg(unix)]
            File::open(parent)?.sync_all()?;
            Ok::<(), std::io::Error>(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result?;
        Ok(())
    }

    /// Resolve the profile into an effective system view, reading each
    /// enabled component's config file when present.
    pub fn resolve(&self) -> Result<ResolvedSystem, ProfileError> {
        let mut components = Vec::new();
        for (name, entry) in &self.components {
            let config = match &entry.config {
                Some(p) if entry.enabled && expand_config_path(p).exists() => {
                    let path = expand_config_path(p);
                    let text = std::fs::read_to_string(&path)?;
                    Some(toml::from_str::<toml::Value>(&text)?)
                }
                _ => None,
            };
            components.push(ResolvedComponent {
                name: name.clone(),
                enabled: entry.enabled,
                config_path: entry.config.as_deref().map(expand_config_path),
                config,
                options: entry.options.clone(),
            });
        }
        Ok(ResolvedSystem {
            name: self.name.clone(),
            version: self.version.clone(),
            globals: self.globals.clone(),
            components,
        })
    }

    /// Validate the profile: name required, component names unique by
    /// map semantics, enabled components with missing config paths are
    /// warnings not errors (config may be optional).
    pub fn validate(&self) -> Result<Vec<String>, ProfileError> {
        let mut warnings = Vec::new();
        if self.name.trim().is_empty() {
            return Err(ProfileError::Invalid("profile name is empty".into()));
        }
        for (name, entry) in &self.components {
            if entry.enabled && entry.config.is_none() {
                warnings.push(format!("{name}: enabled but no config path"));
            }
            if !entry.enabled && entry.options.is_empty() && entry.config.is_some() {
                warnings.push(format!("{name}: disabled but has config path"));
            }
        }
        Ok(warnings)
    }

    /// Health-check enabled components: each declared config path must
    /// exist and parse as TOML. Returns one problem line per failure;
    /// an empty vec means the profile is healthy.
    pub fn doctor(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (name, entry) in &self.components {
            if !entry.enabled {
                continue;
            }
            let Some(path) = entry.config.as_deref().map(expand_config_path) else {
                problems.push(format!("{name}: enabled but no config path"));
                continue;
            };
            match std::fs::read_to_string(&path) {
                Err(e) => problems.push(format!("{name}: cannot read {}: {e}", path.display())),
                Ok(text) => {
                    if let Err(e) = toml::from_str::<toml::Value>(&text) {
                        problems.push(format!("{name}: {} is not valid TOML: {e}", path.display()));
                    }
                }
            }
        }
        problems
    }

    /// Enable or disable a component in place. Returns `NotEnabled`-style
    /// error when the component is not declared in the profile.
    pub fn set_enabled(&mut self, name: &str, enabled: bool) -> Result<(), ProfileError> {
        let entry = self
            .components
            .get_mut(name)
            .ok_or_else(|| ProfileError::Invalid(format!("unknown component: {name}")))?;
        entry.enabled = enabled;
        Ok(())
    }

    /// List enabled component names in stable (sorted) order.
    pub fn enabled_components(&self) -> Vec<String> {
        self.components
            .iter()
            .filter(|(_, e)| e.enabled)
            .map(|(n, _)| n.clone())
            .collect()
    }

    /// Ordered fallback chain for a component (empty when none declared).
    pub fn fallback_chain(&self, component: &str) -> &[String] {
        self.fallbacks
            .get(component)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Pick the first fallback component whose declared config is
    /// readable and valid TOML. Returns `None` when no fallback is
    /// healthy or the component has no declared fallbacks.
    pub fn healthy_fallback(&self, component: &str) -> Option<String> {
        for candidate in self.fallback_chain(component) {
            let Some(entry) = self.components.get(candidate) else {
                continue;
            };
            if !entry.enabled {
                continue;
            }
            let healthy = match &entry.config {
                None => true,
                Some(path) => std::fs::read_to_string(expand_config_path(path))
                    .ok()
                    .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
                    .is_some(),
            };
            if healthy {
                return Some(candidate.clone());
            }
        }
        None
    }

    /// Resolve the profile, substituting unhealthy enabled components
    /// with their first healthy fallback. The returned system keeps the
    /// original component name but carries `fallback_from` metadata in
    /// options so callers can see the substitution.
    pub fn resolve_with_fallbacks(&self) -> Result<ResolvedSystem, ProfileError> {
        let problems: std::collections::BTreeSet<String> = self
            .doctor()
            .iter()
            .filter_map(|line| line.split(':').next().map(str::to_string))
            .collect();
        let mut components = Vec::new();
        for (name, entry) in &self.components {
            let unhealthy = entry.enabled && problems.contains(name);
            let (resolved_name, resolved_entry) =
                if unhealthy {
                    match self.healthy_fallback(name) {
                        Some(fb) => {
                            let fb_entry = self.components.get(&fb).cloned().unwrap_or_else(|| {
                                ComponentEntry {
                                    enabled: true,
                                    config: None,
                                    options: BTreeMap::new(),
                                }
                            });
                            (fb, fb_entry)
                        }
                        None => (name.clone(), entry.clone()),
                    }
                } else {
                    (name.clone(), entry.clone())
                };
            let config = match &resolved_entry.config {
                Some(p) if resolved_entry.enabled && expand_config_path(p).exists() => {
                    let path = expand_config_path(p);
                    let text = std::fs::read_to_string(&path)?;
                    Some(toml::from_str::<toml::Value>(&text)?)
                }
                _ => None,
            };
            let mut options = resolved_entry.options.clone();
            if unhealthy && resolved_name != *name {
                options.insert(
                    "fallback_from".to_string(),
                    toml::Value::String(name.clone()),
                );
            }
            components.push(ResolvedComponent {
                name: resolved_name,
                enabled: resolved_entry.enabled,
                config_path: resolved_entry.config.as_deref().map(expand_config_path),
                config,
                options,
            });
        }
        Ok(ResolvedSystem {
            name: self.name.clone(),
            version: self.version.clone(),
            globals: self.globals.clone(),
            components,
        })
    }

    /// Default desktop profile used by `sigmaos-system-profile --init`.
    pub fn default_desktop() -> Self {
        let config_dir = directories::ProjectDirs::from("org", "sigmaos", "sigmaos")
            .map(|d| d.config_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".config/sigmaos"));
        let entry = |config: PathBuf| ComponentEntry {
            enabled: true,
            config: Some(config),
            options: BTreeMap::new(),
        };
        Self {
            name: "sigmaos-desktop".into(),
            version: default_version(),
            globals: BTreeMap::from([(
                "locale".to_string(),
                toml::Value::String("en_US.UTF-8".into()),
            )]),
            components: BTreeMap::from([
                ("shell".to_string(), entry(config_dir.join("shell.toml"))),
                (
                    "initramfs".to_string(),
                    entry(config_dir.join("initramfs.toml")),
                ),
            ]),
            fallbacks: BTreeMap::new(),
        }
    }
}

/// Default profile search path under XDG config.
pub fn default_profile_path() -> PathBuf {
    directories::ProjectDirs::from("org", "sigmaos", "sigmaos")
        .map(|d| d.config_dir().join("system.toml"))
        .unwrap_or_else(|| {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
                .unwrap_or_else(|| PathBuf::from("/tmp/.config"))
                .join("sigmaos/system.toml")
        })
}

/// Write the resolved system view as JSON.
pub fn to_json(system: &ResolvedSystem) -> Result<String, ProfileError> {
    Ok(serde_json::to_string_pretty(system)?)
}

// ---------- system profile integration probe ----------

/// Candidate binaries that provide the wrapped application/tool.
pub const PROBE_BINARIES: &[&str] = &["hardinfo"];

/// pkg-config modules to probe (GUI frameworks/libs).
pub const PROBE_PKGCONFIG: &[&str] = &[];

/// .desktop file stems to look for under XDG data dirs.
pub const PROBE_DESKTOP: &[&str] = &[];

fn which(prog: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")
        .and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|d| d.join(prog))
                .find(|p| p.is_file())
        })
        .or_else(|| {
            ["/usr/bin", "/usr/local/bin", "/bin", "/snap/bin"]
                .iter()
                .map(|d| PathBuf::from(d).join(prog))
                .find(|p| p.is_file())
        })
}

/// First probe binary found on the system.
pub fn detected_binary() -> Option<(&'static str, PathBuf)> {
    PROBE_BINARIES
        .iter()
        .find_map(|b| which(b).map(|p| (*b, p)))
}

/// Whether any pkg-config module resolves.
pub fn detected_pkgconfig() -> Vec<&'static str> {
    PROBE_PKGCONFIG
        .iter()
        .filter(|m| {
            std::process::Command::new("pkg-config")
                .args(["--exists", m])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        })
        .copied()
        .collect()
}

/// .desktop files matching probe stems.
pub fn detected_desktop() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join(".local/share/applications"));
    }
    let mut out = Vec::new();
    for root in roots {
        let Ok(rd) = std::fs::read_dir(&root) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let stem = p
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if PROBE_DESKTOP
                .iter()
                .any(|d| stem == *d || stem.starts_with(&format!("{d}-")))
            {
                out.push(p);
            }
        }
    }
    out
}

/// Run `<bin> --version` with a hard timeout; return first line.
pub fn detect_version() -> Option<String> {
    let (_, path) = detected_binary()?;
    let out = std::process::Command::new("timeout")
        .args(["2", path.to_str()?, "--version"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .next()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
}

/// Human-readable integration status.
pub fn status_report() -> String {
    let bin = detected_binary().map(|(n, _)| n.to_string());
    let pkgs = detected_pkgconfig();
    let desks = detected_desktop();
    let mut parts = Vec::new();
    parts.push(match &bin {
        Some(b) => format!("binary: {b}"),
        None => "binary: not found".to_string(),
    });
    if !pkgs.is_empty() {
        parts.push(format!("pkg-config: {}", pkgs.join(", ")));
    }
    if !desks.is_empty() {
        parts.push(format!("desktop entries: {}", desks.len()));
    }
    if let Some(v) = detect_version() {
        parts.push(format!("version: {v}"));
    }
    parts.join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_minimal_profile() {
        let text = r#"
name = "test"
[components.shell]
enabled = true
config = "/tmp/shell.toml"
"#;
        let p: SystemProfile = toml::from_str(text).unwrap();
        assert_eq!(p.name, "test");
        assert!(p.components["shell"].enabled);
        assert_eq!(p.enabled_components(), vec!["shell"]);
    }

    #[test]
    fn validate_warns_on_missing_config() {
        let p = SystemProfile {
            name: "t".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([(
                "x".to_string(),
                ComponentEntry {
                    enabled: true,
                    config: None,
                    options: BTreeMap::new(),
                },
            )]),
            fallbacks: BTreeMap::new(),
        };
        let w = p.validate().unwrap();
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn doctor_flags_missing_and_malformed_configs() {
        let dir = std::env::temp_dir().join("sigmaos-profile-doctor");
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.toml");
        std::fs::write(&bad, "not [valid toml\n").unwrap();
        let good = dir.join("good.toml");
        std::fs::write(&good, "key = 1\n").unwrap();
        let p = SystemProfile {
            name: "t".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([
                (
                    "ok".to_string(),
                    ComponentEntry {
                        enabled: true,
                        config: Some(good),
                        options: BTreeMap::new(),
                    },
                ),
                (
                    "broken".to_string(),
                    ComponentEntry {
                        enabled: true,
                        config: Some(bad),
                        options: BTreeMap::new(),
                    },
                ),
                (
                    "gone".to_string(),
                    ComponentEntry {
                        enabled: true,
                        config: Some(dir.join("missing.toml")),
                        options: BTreeMap::new(),
                    },
                ),
                (
                    "off".to_string(),
                    ComponentEntry {
                        enabled: false,
                        config: Some(dir.join("missing.toml")),
                        options: BTreeMap::new(),
                    },
                ),
            ]),
            fallbacks: BTreeMap::new(),
        };
        let problems = p.doctor();
        assert_eq!(problems.len(), 2);
        assert!(problems.iter().any(|p| p.contains("broken")));
        assert!(problems.iter().any(|p| p.contains("gone")));
    }

    #[test]
    fn resolve_reads_component_config() {
        let dir = std::env::temp_dir().join("sigmaos-profile-test");
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("c.toml");
        std::fs::write(&cfg, "key = \"value\"\n").unwrap();
        let p = SystemProfile {
            name: "t".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([(
                "comp".to_string(),
                ComponentEntry {
                    enabled: true,
                    config: Some(cfg),
                    options: BTreeMap::new(),
                },
            )]),
            fallbacks: BTreeMap::new(),
        };
        let r = p.resolve().unwrap();
        assert!(r.components[0].config.is_some());
    }

    #[test]
    fn set_enabled_toggles_and_rejects_unknown() {
        let mut p = SystemProfile::default_desktop();
        p.set_enabled("shell", false).unwrap();
        assert_eq!(p.enabled_components(), vec!["initramfs"]);
        p.set_enabled("shell", true).unwrap();
        assert!(p.enabled_components().contains(&"shell".to_string()));
        assert!(p.set_enabled("ghost", true).is_err());
    }

    #[test]
    fn default_desktop_profile_validates() {
        let p = SystemProfile::default_desktop();
        assert_eq!(p.name, "sigmaos-desktop");
        assert!(p.validate().unwrap().is_empty());
        assert_eq!(p.enabled_components(), vec!["initramfs", "shell"]);
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join("sigmaos-profile-roundtrip");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("profile.toml");
        let p = SystemProfile::default_desktop();
        p.save(&path).unwrap();
        let loaded = SystemProfile::load(&path).unwrap();
        assert_eq!(loaded.name, p.name);
        assert_eq!(loaded.components.len(), p.components.len());
    }

    #[test]
    fn load_missing_file_fails() {
        let path = std::env::temp_dir().join("nonexistent-profile.toml");
        assert!(SystemProfile::load(&path).is_err());
    }

    #[test]
    fn load_invalid_toml_fails() {
        let dir = std::env::temp_dir().join("sigmaos-profile-invalid");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad.toml");
        std::fs::write(&path, "not [valid toml\n").unwrap();
        assert!(SystemProfile::load(&path).is_err());
    }

    #[test]
    fn to_json_serializes_resolved_system() {
        let p = SystemProfile::default_desktop();
        let resolved = p.resolve().unwrap();
        let json = to_json(&resolved).unwrap();
        assert!(json.contains("sigmaos-desktop"));
        assert!(json.contains("components"));
    }

    #[test]
    fn validate_empty_name_fails() {
        let mut p = SystemProfile::default_desktop();
        p.name = "".into();
        assert!(matches!(p.validate(), Err(ProfileError::Invalid(_))));
        p.name = "   ".into();
        assert!(matches!(p.validate(), Err(ProfileError::Invalid(_))));
    }

    #[test]
    fn validate_enabled_no_config_warns() {
        let mut p = SystemProfile::default_desktop();
        // Add component with no config path
        p.components.insert(
            "noconfig".to_string(),
            ComponentEntry {
                enabled: true,
                config: None,
                options: BTreeMap::new(),
            },
        );
        let warnings = p.validate().unwrap();
        assert!(warnings.iter().any(|w| w.contains("noconfig")));
        assert!(warnings.iter().any(|w| w.contains("no config path")));
    }

    #[test]
    fn validate_disabled_with_config_warns() {
        let mut p = SystemProfile::default_desktop();
        // Add disabled component with config path
        p.components.insert(
            "disabled".to_string(),
            ComponentEntry {
                enabled: false,
                config: Some(PathBuf::from("/tmp/config.toml")),
                options: BTreeMap::new(),
            },
        );
        let warnings = p.validate().unwrap();
        assert!(warnings.iter().any(|w| w.contains("disabled")));
        assert!(warnings
            .iter()
            .any(|w| w.contains("disabled but has config")));
    }

    #[test]
    fn resolve_disabled_component_no_config_read() {
        let dir = std::env::temp_dir().join("sigmaos-profile-disabled");
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("config.toml");
        std::fs::write(&cfg, "key = \"value\"\n").unwrap();
        let p = SystemProfile {
            name: "test".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([(
                "disabled".to_string(),
                ComponentEntry {
                    enabled: false,
                    config: Some(cfg),
                    options: BTreeMap::new(),
                },
            )]),
            fallbacks: BTreeMap::new(),
        };
        let r = p.resolve().unwrap();
        // Disabled component should not read config
        assert!(r.components[0].config.is_none());
        assert!(!r.components[0].enabled);
    }

    #[test]
    fn resolve_enabled_missing_config_file() {
        let p = SystemProfile {
            name: "test".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([(
                "missing".to_string(),
                ComponentEntry {
                    enabled: true,
                    config: Some(PathBuf::from("/nonexistent/config.toml")),
                    options: BTreeMap::new(),
                },
            )]),
            fallbacks: BTreeMap::new(),
        };
        let r = p.resolve().unwrap();
        // Missing config file should result in None config
        assert!(r.components[0].config.is_none());
        assert!(r.components[0].enabled);
    }

    #[test]
    fn doctor_detects_missing_config() {
        let p = SystemProfile {
            name: "test".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([(
                "missing".to_string(),
                ComponentEntry {
                    enabled: true,
                    config: Some(PathBuf::from("/nonexistent/config.toml")),
                    options: BTreeMap::new(),
                },
            )]),
            fallbacks: BTreeMap::new(),
        };
        let problems = p.doctor();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("cannot read"));
    }

    #[test]
    fn doctor_detects_invalid_toml() {
        let dir = std::env::temp_dir().join("sigmaos-profile-bad-toml");
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("bad.toml");
        std::fs::write(&cfg, "not [valid toml\n").unwrap();
        let p = SystemProfile {
            name: "test".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([(
                "bad".to_string(),
                ComponentEntry {
                    enabled: true,
                    config: Some(cfg),
                    options: BTreeMap::new(),
                },
            )]),
            fallbacks: BTreeMap::new(),
        };
        let problems = p.doctor();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("not valid TOML"));
    }

    #[test]
    fn doctor_ignores_disabled_components() {
        let p = SystemProfile {
            name: "test".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([(
                "disabled".to_string(),
                ComponentEntry {
                    enabled: false,
                    config: Some(PathBuf::from("/nonexistent/config.toml")),
                    options: BTreeMap::new(),
                },
            )]),
            fallbacks: BTreeMap::new(),
        };
        let problems = p.doctor();
        assert!(problems.is_empty());
    }

    #[test]
    fn globals_preserved_in_resolve() {
        let p = SystemProfile {
            name: "test".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::from([(
                "locale".to_string(),
                toml::Value::String("en_US.UTF-8".into()),
            )]),
            components: BTreeMap::new(),
            fallbacks: BTreeMap::new(),
        };
        let r = p.resolve().unwrap();
        assert_eq!(r.globals.len(), 1);
        assert_eq!(
            r.globals["locale"],
            toml::Value::String("en_US.UTF-8".into())
        );
    }

    #[test]
    fn component_options_preserved() {
        let p = SystemProfile {
            name: "test".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([(
                "comp".to_string(),
                ComponentEntry {
                    enabled: true,
                    config: None,
                    options: BTreeMap::from([("debug".to_string(), toml::Value::Boolean(true))]),
                },
            )]),
            fallbacks: BTreeMap::new(),
        };
        let r = p.resolve().unwrap();
        assert_eq!(r.components[0].options.len(), 1);
        assert_eq!(r.components[0].options["debug"], toml::Value::Boolean(true));
    }

    #[test]
    fn multiple_components_sorted() {
        let mut p = SystemProfile::default_desktop();
        // Add components in non-alphabetical order
        p.components.insert(
            "zebra".to_string(),
            ComponentEntry {
                enabled: true,
                config: None,
                options: BTreeMap::new(),
            },
        );
        p.components.insert(
            "alpha".to_string(),
            ComponentEntry {
                enabled: true,
                config: None,
                options: BTreeMap::new(),
            },
        );
        let enabled = p.enabled_components();
        // Should be sorted alphabetically
        assert!(enabled.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn default_version_used_when_missing() {
        // Create profile without version field
        let toml_str = r#"
name = "test"
[components]
"#;
        let p: SystemProfile = toml::from_str(toml_str).unwrap();
        assert_eq!(p.version, "0.1.0");
    }

    #[test]
    fn fallback_chain_returns_declared_order() {
        // Arrange
        let mut p = SystemProfile::default_desktop();
        p.fallbacks.insert(
            "kernel".to_string(),
            vec!["kernel-debian".to_string(), "kernel-ubuntu".to_string()],
        );
        // Act
        let chain = p.fallback_chain("kernel");
        // Assert
        assert_eq!(chain, &["kernel-debian", "kernel-ubuntu"]);
        assert!(p.fallback_chain("nonexistent").is_empty());
    }

    #[test]
    fn healthy_fallback_skips_missing_and_disabled() {
        // Arrange
        let dir = std::env::temp_dir().join("sigmaos-fallback-test");
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.toml");
        std::fs::write(&good, "key = 1\n").unwrap();
        let mut p = SystemProfile {
            name: "t".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([
                (
                    "primary".to_string(),
                    ComponentEntry {
                        enabled: true,
                        config: Some(dir.join("missing.toml")),
                        options: BTreeMap::new(),
                    },
                ),
                (
                    "fb-bad".to_string(),
                    ComponentEntry {
                        enabled: true,
                        config: Some(dir.join("missing2.toml")),
                        options: BTreeMap::new(),
                    },
                ),
                (
                    "fb-off".to_string(),
                    ComponentEntry {
                        enabled: false,
                        config: Some(good.clone()),
                        options: BTreeMap::new(),
                    },
                ),
                (
                    "fb-good".to_string(),
                    ComponentEntry {
                        enabled: true,
                        config: Some(good),
                        options: BTreeMap::new(),
                    },
                ),
            ]),
            fallbacks: BTreeMap::from([(
                "primary".to_string(),
                vec![
                    "fb-bad".to_string(),
                    "fb-off".to_string(),
                    "fb-good".to_string(),
                ],
            )]),
        };
        // Act
        let chosen = p.healthy_fallback("primary");
        // Assert
        assert_eq!(chosen.as_deref(), Some("fb-good"));
        // Disabled/undeclared candidates never chosen
        assert_ne!(chosen.as_deref(), Some("fb-off"));
        p.fallbacks.clear();
        assert!(p.healthy_fallback("primary").is_none());
    }

    #[test]
    fn resolve_with_fallbacks_substitutes_unhealthy_component() {
        // Arrange
        let dir = std::env::temp_dir().join("sigmaos-fallback-resolve");
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.toml");
        std::fs::write(&good, "key = \"stable\"\n").unwrap();
        let p = SystemProfile {
            name: "t".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([
                (
                    "kernel".to_string(),
                    ComponentEntry {
                        enabled: true,
                        config: Some(dir.join("missing.toml")),
                        options: BTreeMap::new(),
                    },
                ),
                (
                    "kernel-debian".to_string(),
                    ComponentEntry {
                        enabled: true,
                        config: Some(good),
                        options: BTreeMap::new(),
                    },
                ),
            ]),
            fallbacks: BTreeMap::from([("kernel".to_string(), vec!["kernel-debian".to_string()])]),
        };
        // Act
        let resolved = p.resolve_with_fallbacks().unwrap();
        // Assert: kernel resolves to kernel-debian with fallback_from marker
        let kernel = resolved
            .components
            .iter()
            .find(|c| c.name == "kernel-debian")
            .expect("fallback component present");
        assert_eq!(
            kernel.options.get("fallback_from"),
            Some(&toml::Value::String("kernel".into()))
        );
        assert!(kernel.config.is_some());
    }

    #[test]
    fn resolve_with_fallbacks_keeps_healthy_primary() {
        // Arrange
        let dir = std::env::temp_dir().join("sigmaos-fallback-healthy");
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.toml");
        std::fs::write(&good, "key = 1\n").unwrap();
        let p = SystemProfile {
            name: "t".into(),
            version: "0.1.0".into(),
            globals: BTreeMap::new(),
            components: BTreeMap::from([
                (
                    "kernel".to_string(),
                    ComponentEntry {
                        enabled: true,
                        config: Some(good.clone()),
                        options: BTreeMap::new(),
                    },
                ),
                (
                    "kernel-debian".to_string(),
                    ComponentEntry {
                        enabled: true,
                        config: Some(good),
                        options: BTreeMap::new(),
                    },
                ),
            ]),
            fallbacks: BTreeMap::from([("kernel".to_string(), vec!["kernel-debian".to_string()])]),
        };
        // Act
        let resolved = p.resolve_with_fallbacks().unwrap();
        // Assert: primary stays; no fallback_from marker on it
        let kernel = resolved
            .components
            .iter()
            .find(|c| c.name == "kernel")
            .unwrap();
        assert!(!kernel.options.contains_key("fallback_from"));
        assert!(kernel.config.is_some());
    }

    #[test]
    fn fallbacks_field_parses_from_toml() {
        // Arrange & Act
        let text = r#"
name = "t"
[fallbacks]
kernel = ["kernel-debian", "kernel-mint"]
[components.kernel]
enabled = true
"#;
        let p: SystemProfile = toml::from_str(text).unwrap();
        // Assert
        assert_eq!(p.fallback_chain("kernel").len(), 2);
        assert_eq!(p.fallback_chain("kernel")[0], "kernel-debian");
    }
}
