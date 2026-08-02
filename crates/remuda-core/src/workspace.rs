use crate::ValidationError;
use std::fmt;
use std::path::Path;

/// A closed, bounded relative path suitable for a future host-workspace operation.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct WorkspacePath(String);

/// A validated absolute host path selected as the root of one session's workspace.
///
/// This type intentionally does not resolve symlinks. The daemon opens and traverses this
/// root with descriptor-relative, no-follow operations before using it.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct WorkspaceRoot(String);

impl WorkspaceRoot {
    /// Parses a bounded, absolute host workspace root without resolving it.
    ///
    /// # Errors
    ///
    /// Returns an error for empty, relative, oversized, or NUL-containing roots.
    pub fn parse(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        if value.is_empty()
            || value.len() > 4096
            || value.contains('\0')
            || !Path::new(&value).is_absolute()
        {
            return Err(ValidationError::InvalidWorkspaceRoot);
        }
        Ok(Self(value))
    }

    /// Returns the unmodified root path for descriptor-safe opening by the daemon.
    #[must_use]
    pub fn as_path(&self) -> &Path {
        Path::new(&self.0)
    }

    /// Returns the original root representation at the persistence boundary.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for WorkspaceRoot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl WorkspacePath {
    /// Parses a relative workspace path without normalizing or resolving it.
    ///
    /// # Errors
    ///
    /// Returns an error for empty, absolute, oversized, NUL-containing, or traversal paths.
    pub fn parse(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        if value.is_empty()
            || value.len() > 1024
            || value.contains('\0')
            || Path::new(&value).is_absolute()
        {
            return Err(ValidationError::InvalidWorkspacePath);
        }
        let components = value.split('/').collect::<Vec<_>>();
        if components.len() > 64
            || components
                .iter()
                .any(|component| component.is_empty() || matches!(*component, "." | ".."))
        {
            return Err(ValidationError::InvalidWorkspacePath);
        }
        Ok(Self(value))
    }

    /// Returns the original, validated relative path.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for WorkspacePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_normal_components_remain_unmodified() {
        let path = WorkspacePath::parse("artifacts/build/output.txt").expect("valid path");

        assert_eq!(path.as_str(), "artifacts/build/output.txt");
    }

    #[test]
    fn traversal_and_ambiguous_forms_are_rejected_before_resolution() {
        for path in [
            "",
            "/private/workspace",
            "./artifact",
            "artifact/./output",
            "artifact/../output",
            "artifact//output",
            "artifact/\0output",
        ] {
            assert_eq!(
                WorkspacePath::parse(path),
                Err(ValidationError::InvalidWorkspacePath),
                "unsafe path {path:?} must fail closed"
            );
        }
    }

    #[test]
    fn workspace_root_is_absolute_but_remains_unresolved() {
        let root = WorkspaceRoot::parse("/private/workspace/../workspace").expect("absolute root");

        assert_eq!(root.as_str(), "/private/workspace/../workspace");
        for root in ["", "relative/workspace", "/workspace\0unsafe"] {
            assert_eq!(
                WorkspaceRoot::parse(root),
                Err(ValidationError::InvalidWorkspaceRoot),
                "unsafe root {root:?} must fail closed"
            );
        }
    }
}
