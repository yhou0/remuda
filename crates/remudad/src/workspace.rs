use remuda_core::WorkspacePath;
use rustix::fd::OwnedFd;
use rustix::fs::{Dir, FileType, Mode, OFlags, fstat, open, openat};
use std::fmt;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Maximum bytes a single workspace read may return before protocol framing.
pub const MAX_WORKSPACE_READ_BYTES: u64 = 1024 * 1024;
/// Maximum entries returned by one workspace directory listing.
pub const MAX_WORKSPACE_LIST_ENTRIES: usize = 1000;

/// A descriptor-anchored, read-only host workspace root.
pub struct WorkspaceReader {
    root: OwnedFd,
}

/// Failure while opening or reading a declared workspace.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkspaceError {
    /// The root did not resolve to a non-symlink directory.
    InvalidRoot,
    /// A path did not resolve below the root without a symlink.
    UnsafePath,
    /// A requested target was not a regular file.
    NotRegularFile,
    /// A requested target was not a directory.
    NotDirectory,
    /// The requested read bound was zero or exceeded the configured limit.
    InvalidReadLimit,
    /// The requested list bound was zero or exceeded the configured limit.
    InvalidListLimit,
    /// A directory entry could not be represented as a UTF-8 workspace name.
    InvalidEntryName,
    /// A descriptor operation failed without exposing path details.
    Unavailable,
}

impl fmt::Display for WorkspaceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRoot => {
                formatter.write_str("workspace root must be a non-symlink directory")
            }
            Self::UnsafePath => formatter.write_str("workspace path could not be resolved safely"),
            Self::NotRegularFile => formatter.write_str("workspace path is not a regular file"),
            Self::NotDirectory => formatter.write_str("workspace path is not a directory"),
            Self::InvalidReadLimit => {
                formatter.write_str("workspace read limit is outside the allowed bound")
            }
            Self::InvalidListLimit => {
                formatter.write_str("workspace list limit is outside the allowed bound")
            }
            Self::InvalidEntryName => {
                formatter.write_str("workspace directory contains a non-UTF-8 name")
            }
            Self::Unavailable => formatter.write_str("workspace descriptor operation failed"),
        }
    }
}

impl std::error::Error for WorkspaceError {}

/// Safe metadata about one descriptor-resolved workspace object.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorkspaceMetadata {
    /// Kind of the resolved object.
    pub kind: WorkspaceEntryKind,
    /// Byte size reported by the opened descriptor.
    pub size_bytes: u64,
}

/// Object kind surfaced by workspace metadata and directory listings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkspaceEntryKind {
    /// A regular file.
    File,
    /// A directory.
    Directory,
    /// A non-regular, non-directory filesystem object.
    Other,
}

/// One bounded entry returned from a descriptor-resolved directory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspaceEntry {
    /// UTF-8 base name, without a parent path.
    pub name: String,
    /// Metadata captured from the entry descriptor.
    pub metadata: WorkspaceMetadata,
}

impl WorkspaceReader {
    /// Opens an existing non-symlink directory as the immutable workspace authority.
    ///
    /// # Errors
    ///
    /// Returns an error when the path cannot be opened without following a symlink or is not a
    /// directory.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, WorkspaceError> {
        let root = open(
            root.as_ref(),
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .map_err(|_| WorkspaceError::InvalidRoot)?;
        if file_type(&root)? != FileType::Directory {
            return Err(WorkspaceError::InvalidRoot);
        }
        Ok(Self { root })
    }

    /// Reads at most the requested bound from a regular file below the declared root.
    ///
    /// # Errors
    ///
    /// Returns an error for an unsafe path, non-regular target, failed descriptor operation, or
    /// invalid read bound.
    pub fn read(
        &self,
        path: &WorkspacePath,
        offset: u64,
        byte_limit: u64,
    ) -> Result<Vec<u8>, WorkspaceError> {
        if byte_limit == 0 || byte_limit > MAX_WORKSPACE_READ_BYTES {
            return Err(WorkspaceError::InvalidReadLimit);
        }
        let (file, metadata) = self.open_workspace_object(path)?;
        if metadata.kind != WorkspaceEntryKind::File {
            return Err(WorkspaceError::NotRegularFile);
        }
        let mut file = File::from(file);
        file.seek(SeekFrom::Start(offset))
            .map_err(|_| WorkspaceError::Unavailable)?;
        let capacity = usize::try_from(byte_limit).map_err(|_| WorkspaceError::InvalidReadLimit)?;
        let mut bytes = Vec::with_capacity(capacity);
        file.take(byte_limit)
            .read_to_end(&mut bytes)
            .map_err(|_| WorkspaceError::Unavailable)?;
        Ok(bytes)
    }

    /// Returns metadata obtained from a descriptor resolved below the root.
    ///
    /// # Errors
    ///
    /// Returns an error when the path cannot be resolved without following a symlink.
    pub fn stat(&self, path: &WorkspacePath) -> Result<WorkspaceMetadata, WorkspaceError> {
        let (_, metadata) = self.open_workspace_object(path)?;
        Ok(metadata)
    }

    /// Lists up to the requested number of entries in a descriptor-resolved directory.
    ///
    /// # Errors
    ///
    /// Returns an error for an unsafe path, an invalid bound, or a non-directory target.
    pub fn list(
        &self,
        path: &WorkspacePath,
        maximum_entries: usize,
    ) -> Result<Vec<WorkspaceEntry>, WorkspaceError> {
        if maximum_entries == 0 || maximum_entries > MAX_WORKSPACE_LIST_ENTRIES {
            return Err(WorkspaceError::InvalidListLimit);
        }
        let (directory, metadata) = self.open_workspace_object(path)?;
        if metadata.kind != WorkspaceEntryKind::Directory {
            return Err(WorkspaceError::NotDirectory);
        }
        let entry_parent = openat(
            &directory,
            ".",
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .map_err(|_| WorkspaceError::Unavailable)?;
        let mut directory = Dir::read_from(&directory).map_err(|_| WorkspaceError::Unavailable)?;
        let mut entries = Vec::new();
        for entry in &mut directory {
            let entry = entry.map_err(|_| WorkspaceError::Unavailable)?;
            let name = entry
                .file_name()
                .to_str()
                .map_err(|_| WorkspaceError::InvalidEntryName)?;
            if matches!(name, "." | "..") {
                continue;
            }
            let entry_fd = openat(
                &entry_parent,
                entry.file_name(),
                OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
                Mode::empty(),
            )
            .map_err(|_| WorkspaceError::UnsafePath)?;
            entries.push(WorkspaceEntry {
                name: name.into(),
                metadata: metadata_for(&entry_fd)?,
            });
            if entries.len() == maximum_entries {
                break;
            }
        }
        Ok(entries)
    }

    fn open_workspace_object(
        &self,
        path: &WorkspacePath,
    ) -> Result<(OwnedFd, WorkspaceMetadata), WorkspaceError> {
        let components = path.as_str().split('/').collect::<Vec<_>>();
        let final_component = components.last().ok_or(WorkspaceError::UnsafePath)?;
        let mut directory = openat(
            &self.root,
            ".",
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .map_err(|_| WorkspaceError::Unavailable)?;
        for component in &components[..components.len() - 1] {
            directory = openat(
                &directory,
                *component,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
                Mode::empty(),
            )
            .map_err(|_| WorkspaceError::UnsafePath)?;
        }
        let file = openat(
            &directory,
            *final_component,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .map_err(|_| WorkspaceError::UnsafePath)?;
        let metadata = metadata_for(&file)?;
        Ok((file, metadata))
    }
}

fn file_type(fd: &OwnedFd) -> Result<FileType, WorkspaceError> {
    let metadata = fstat(fd).map_err(|_| WorkspaceError::Unavailable)?;
    Ok(FileType::from_raw_mode(metadata.st_mode))
}

fn metadata_for(fd: &OwnedFd) -> Result<WorkspaceMetadata, WorkspaceError> {
    let metadata = fstat(fd).map_err(|_| WorkspaceError::Unavailable)?;
    let kind = match FileType::from_raw_mode(metadata.st_mode) {
        FileType::RegularFile => WorkspaceEntryKind::File,
        FileType::Directory => WorkspaceEntryKind::Directory,
        _ => WorkspaceEntryKind::Other,
    };
    let size_bytes = u64::try_from(metadata.st_size).map_err(|_| WorkspaceError::Unavailable)?;
    Ok(WorkspaceMetadata { kind, size_bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    fn test_directory(label: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "remuda-workspace-{label}-{}",
            remuda_core::SessionId::new()
        ));
        fs::create_dir(&path).expect("create workspace test directory");
        path
    }

    #[test]
    fn reads_a_bounded_offset_from_a_regular_file_below_the_root() {
        let root = test_directory("read");
        fs::create_dir(root.join("artifacts")).expect("create nested directory");
        fs::write(root.join("artifacts").join("output.txt"), b"abcdef").expect("write fixture");
        fs::create_dir(root.join("artifacts").join("reports")).expect("create report directory");
        let reader = WorkspaceReader::open(&root).expect("open workspace");

        let bytes = reader
            .read(
                &WorkspacePath::parse("artifacts/output.txt").expect("valid path"),
                2,
                3,
            )
            .expect("read bounded file");

        assert_eq!(bytes, b"cde");
        assert_eq!(
            reader
                .stat(&WorkspacePath::parse("artifacts/output.txt").expect("valid path"))
                .expect("stat regular file"),
            WorkspaceMetadata {
                kind: WorkspaceEntryKind::File,
                size_bytes: 6,
            }
        );
        let mut entries = reader
            .list(&WorkspacePath::parse("artifacts").expect("valid path"), 10)
            .expect("list descriptor-anchored directory");
        entries.sort_by(|left, right| left.name.cmp(&right.name));
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "output.txt");
        assert_eq!(entries[0].metadata.kind, WorkspaceEntryKind::File);
        assert_eq!(entries[0].metadata.size_bytes, 6);
        assert_eq!(entries[1].name, "reports");
        assert_eq!(entries[1].metadata.kind, WorkspaceEntryKind::Directory);
        fs::remove_dir_all(root).expect("remove workspace test directory");
    }

    #[test]
    fn rejects_symlink_components_and_non_regular_targets() {
        let root = test_directory("symlink");
        let outside = test_directory("outside");
        fs::write(outside.join("secret.txt"), b"outside").expect("write outside fixture");
        symlink(&outside, root.join("escape")).expect("create escape symlink");
        fs::create_dir(root.join("directory")).expect("create directory fixture");
        let reader = WorkspaceReader::open(&root).expect("open workspace");

        assert_eq!(
            reader.read(
                &WorkspacePath::parse("escape/secret.txt").expect("valid relative path"),
                0,
                64,
            ),
            Err(WorkspaceError::UnsafePath)
        );
        assert_eq!(
            reader.read(
                &WorkspacePath::parse("directory").expect("valid relative path"),
                0,
                64,
            ),
            Err(WorkspaceError::NotRegularFile)
        );

        fs::remove_dir_all(root).expect("remove workspace test directory");
        fs::remove_dir_all(outside).expect("remove outside test directory");
    }
}
