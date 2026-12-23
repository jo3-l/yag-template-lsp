//! Resolve formatter options from project configuration files.

use std::collections::HashMap;
use std::error::Error;
use std::io::ErrorKind;
use std::num::{NonZeroU8, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::{fmt, fs};

use serde::Deserialize;

use crate::{DelimiterPadding, FormatOptions, Indent};

/// The filename searched for in template directories and their ancestors.
pub const CONFIG_FILE_NAME: &str = "yagfmt.toml";

/// An error encountered while locating or interpreting a formatter configuration file.
#[derive(Debug)]
pub struct ConfigError {
    path: PathBuf,
    message: String,
}

impl ConfigError {
    fn new(path: impl Into<PathBuf>, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            message: message.into(),
        }
    }

    /// The input or configuration path that caused this error.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

impl Error for ConfigError {}

/// Resolve options for a single template file, without reusing cached results.
/// See [`ConfigResolver::resolve_options_for_file`].
pub fn resolve_options_for_file(path: &Path) -> Result<FormatOptions, ConfigError> {
    ConfigResolver::default().resolve_options_for_file(path)
}

/// Resolves formatter options, caching the result for each directory searched.
///
/// A resolver does not observe filesystem changes to results it has cached, so
/// it should only be only for a single run of the formatter.
#[derive(Default)]
pub struct ConfigResolver {
    options_by_directory: HashMap<PathBuf, FormatOptions>,
}

impl ConfigResolver {
    /// Resolve options for a template file at the given path. (Note that the
    /// file is not required to exist at that path, to support use-cases such as
    /// new files not written yet in editors.)
    ///
    /// The resolver searches for the first configuration file named
    /// [`CONFIG_FILE_NAME`] in the file's parent directory and its parents, in
    /// that order. If no such configuration file exists
    /// [`FormatOptions::default`] is returned. A configuration file that cannot
    /// be read or validated results in an error.
    pub fn resolve_options_for_file(&mut self, path: &Path) -> Result<FormatOptions, ConfigError> {
        let absolute_path = std::path::absolute(path).map_err(|error| ConfigError::new(path, error.to_string()))?;
        let directory = absolute_path
            .parent()
            .ok_or_else(|| ConfigError::new(path, "input path has no parent directory"))?;
        self.resolve_options_for_directory(directory)
    }

    fn resolve_options_for_directory(&mut self, directory: &Path) -> Result<FormatOptions, ConfigError> {
        if let Some(options) = self.options_by_directory.get(directory) {
            return Ok(options.clone());
        }

        let config_path = directory.join(CONFIG_FILE_NAME);
        let options = match fs::read_to_string(&config_path) {
            Ok(source) => parse_options(&config_path, &source)?,
            Err(error) if error.kind() == ErrorKind::NotFound => match directory.parent() {
                Some(parent) => self.resolve_options_for_directory(parent)?,
                None => FormatOptions::default(),
            },
            Err(error) => return Err(ConfigError::new(config_path, error.to_string())),
        };
        self.options_by_directory.insert(directory.to_owned(), options.clone());
        Ok(options)
    }
}

/// Parse the contents of a configuration file, applying it over
/// [`FormatOptions::default`]. `path` is only used to report errors.
pub fn parse_options(path: &Path, source: &str) -> Result<FormatOptions, ConfigError> {
    let file_options =
        toml::from_str::<FileOptions>(source).map_err(|error| ConfigError::new(path, error.to_string()))?;
    Ok(file_options.into())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileOptions {
    max_width: Option<NonZeroUsize>,
    indent: Option<FileIndent>,
    continuation_indent: Option<FileIndent>,
    delimiter_padding: Option<DelimiterPadding>,
}

impl From<FileOptions> for FormatOptions {
    fn from(file: FileOptions) -> Self {
        let defaults = Self::default();
        Self {
            indent: file.indent.map_or(defaults.indent, Indent::from),
            continuation_indent: file
                .continuation_indent
                .map_or(defaults.continuation_indent, Indent::from),
            max_width: file.max_width.map_or(defaults.max_width, NonZeroUsize::get),
            delimiter_padding: file.delimiter_padding.unwrap_or(defaults.delimiter_padding),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(untagged, expecting = "expected \"tabs\" or a number of spaces from 1 to 255")]
enum FileIndent {
    Keyword(IndentKeyword),
    Spaces(NonZeroU8),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum IndentKeyword {
    Tabs,
}

impl From<FileIndent> for Indent {
    fn from(indent: FileIndent) -> Self {
        match indent {
            FileIndent::Keyword(IndentKeyword::Tabs) => Self::Tabs,
            FileIndent::Spaces(width) => Self::Spaces(width.get()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{ConfigResolver, parse_options, resolve_options_for_file};
    use crate::{DelimiterPadding, FormatOptions, Indent};

    static NEXT_TEMP_DIR: AtomicUsize = AtomicUsize::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let unique = NEXT_TEMP_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("yag-template-format-{name}-{}-{unique}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn nearest_config_overlays_defaults_without_merging_ancestors() {
        let root = TempDir::new("nearest-config");
        fs::write(
            root.path().join("yagfmt.toml"),
            "max_width = 40\ndelimiter_padding = \"none\"\n",
        )
        .unwrap();
        let project = root.path().join("project");
        let nested = project.join("templates");
        fs::create_dir_all(&nested).unwrap();
        fs::write(project.join("yagfmt.toml"), "indent = 2\n").unwrap();

        let options = resolve_options_for_file(&nested.join("template.gotmpl")).unwrap();

        assert_eq!(
            options,
            FormatOptions {
                indent: Indent::Spaces(2),
                ..FormatOptions::default()
            }
        );
    }

    #[test]
    fn config_sets_every_option() {
        let source = "max_width = 80\nindent = 2\ncontinuation_indent = 4\ndelimiter_padding = \"none\"\n";

        assert_eq!(
            parse_options(Path::new("yagfmt.toml"), source).unwrap(),
            FormatOptions {
                indent: Indent::Spaces(2),
                continuation_indent: Indent::Spaces(4),
                max_width: 80,
                delimiter_padding: DelimiterPadding::None,
            }
        );
    }

    #[test]
    fn config_accepts_default_values_written_explicitly() {
        let source =
            "max_width = 100\nindent = \"tabs\"\ncontinuation_indent = \"tabs\"\ndelimiter_padding = \"spaces\"\n";

        assert_eq!(
            parse_options(Path::new("yagfmt.toml"), source).unwrap(),
            FormatOptions::default()
        );
    }

    #[test]
    fn missing_config_uses_formatter_defaults() {
        let root = TempDir::new("missing-config");

        assert_eq!(
            resolve_options_for_file(&root.path().join("template.gotmpl")).unwrap(),
            FormatOptions::default()
        );
    }

    #[test]
    fn config_rejects_unknown_and_invalid_values() {
        let invalid_indent = "expected \"tabs\" or a number of spaces from 1 to 255";
        for (source, expected_message) in [
            ("max_wdith = 80", "unknown field `max_wdith`"),
            ("max_width = 0", "expected a nonzero usize"),
            ("indent = 0", invalid_indent),
            ("indent = 256", invalid_indent),
            ("continuation_indent = \"tab\"", invalid_indent),
            ("delimiter_padding = \"space\"", "unknown variant `space`"),
        ] {
            let message = parse_options(Path::new("yagfmt.toml"), source).unwrap_err().to_string();
            assert!(message.contains(expected_message), "{source}: {message}");
            assert!(message.contains("line 1"), "{source}: {message}");
        }
    }

    #[test]
    fn invalid_config_error_names_the_config_file() {
        let root = TempDir::new("invalid-config");
        let config_path = root.path().join("yagfmt.toml");
        fs::write(&config_path, "indent = 0\n").unwrap();

        let error = resolve_options_for_file(&root.path().join("template.gotmpl")).unwrap_err();

        assert_eq!(error.path(), config_path);
    }

    #[test]
    fn resolver_caches_discovered_configs_across_directories() {
        let root = TempDir::new("cached-config");
        let left = root.path().join("left");
        let right = root.path().join("right");
        fs::create_dir_all(&left).unwrap();
        fs::create_dir_all(&right).unwrap();
        let config_path = root.path().join("yagfmt.toml");
        fs::write(&config_path, "delimiter_padding = \"none\"\n").unwrap();

        let mut resolver = ConfigResolver::default();
        assert_eq!(
            resolver
                .resolve_options_for_file(&left.join("template.gotmpl"))
                .unwrap()
                .delimiter_padding,
            DelimiterPadding::None
        );

        fs::write(&config_path, "delimiter_padding = \"spaces\"\n").unwrap();
        assert_eq!(
            resolver
                .resolve_options_for_file(&right.join("template.gotmpl"))
                .unwrap()
                .delimiter_padding,
            DelimiterPadding::None
        );
    }

    #[test]
    fn resolver_caches_missing_configs_by_directory() {
        let root = TempDir::new("cached-missing-config");
        let templates = root.path().join("templates");
        fs::create_dir_all(&templates).unwrap();

        let mut resolver = ConfigResolver::default();
        assert_eq!(
            resolver
                .resolve_options_for_file(&templates.join("first.gotmpl"))
                .unwrap(),
            FormatOptions::default()
        );

        fs::write(templates.join("yagfmt.toml"), "delimiter_padding = \"none\"\n").unwrap();
        assert_eq!(
            resolver
                .resolve_options_for_file(&templates.join("second.gotmpl"))
                .unwrap(),
            FormatOptions::default()
        );
    }
}
