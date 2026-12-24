//! Writes a portable library export (`kinema_core::library_export`) to a
//! user-chosen file. Blocking: call only from a background executor.
//!
//! The document is staged in a temporary file in the destination directory,
//! synced, then renamed over the destination, so a failed or interrupted
//! export never leaves a truncated file at the chosen path. Errors and logs
//! carry categories and counts only, never the path or the document.
use kinema_core::library_export::LibraryExport;
use std::io::Write;
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ExportWriteError {
    Encode,
    Location,
    Io,
}
impl std::fmt::Display for ExportWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Encode => "The library could not be encoded for export.",
            Self::Location => "The chosen location can't be written to.",
            Self::Io => "The export file could not be written.",
        })
    }
}

impl std::error::Error for ExportWriteError {}

pub(crate) fn write(path: &Path, document: &LibraryExport) -> Result<(), ExportWriteError> {
    let bytes = document.to_json().map_err(|_| ExportWriteError::Encode)?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or(ExportWriteError::Location)?;
    if path.file_name().is_none() || path.is_dir() {
        return Err(ExportWriteError::Location);
    }
    let io = |category: ExportWriteError| {
        move |error: std::io::Error| {
            tracing::warn!(io_kind = ?error.kind(), "Library export I/O failed");
            category
        }
    };
    let mut staged = tempfile::Builder::new()
        .prefix(".kinema-library-")
        .suffix(".tmp")
        .tempfile_in(parent)
        .map_err(io(ExportWriteError::Location))?;
    staged.write_all(&bytes).map_err(io(ExportWriteError::Io))?;
    staged
        .as_file()
        .sync_all()
        .map_err(io(ExportWriteError::Io))?;
    // On failure the staged file is removed when `persist` hands it back and drops.
    staged
        .persist(path)
        .map_err(|error| io(ExportWriteError::Io)(error.error))?;
    if let Err(error) = sync_parent(parent) {
        // The file is complete and in place; only directory durability is unknown.
        tracing::warn!(io_kind = ?error.kind(), "Library export durability uncertain");
    }
    let summary = document.summary();
    tracing::info!(
        titles = summary.titles,
        episodes = summary.episodes,
        skipped_titles = summary.skipped.titles,
        skipped_episodes = summary.skipped.episodes,
        "Library exported"
    );
    Ok(())
}

#[cfg(unix)]
fn sync_parent(parent: &Path) -> std::io::Result<()> {
    std::fs::File::open(parent)?.sync_all()
}

// Opening directories as files is not portable to Windows.
#[cfg(not(unix))]
fn sync_parent(_parent: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_core::MediaKind;
    use kinema_core::catalog_normalized::ExternalIdentifier;
    use kinema_core::library_export::{ExportCollectionRef, ExportMembership, ExportSource};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn document() -> LibraryExport {
        LibraryExport::build(
            7,
            Vec::new(),
            [ExportSource {
                kind: MediaKind::Movie,
                identifiers: vec![ExternalIdentifier {
                    namespace: "imdb".into(),
                    external_id: "tt0133093".into(),
                }],
                collections: vec![ExportMembership {
                    collection: ExportCollectionRef::Watchlist,
                    added_at: 1,
                }],
                hidden_at: None,
                dismissed_at: None,
                watched: None,
                progress: None,
                episodes: Vec::new(),
            }],
        )
    }
    fn entries(dir: &Path) -> std::io::Result<Vec<String>> {
        let mut names = std::fs::read_dir(dir)?
            .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect::<Result<Vec<_>, _>>()?;
        names.sort();
        Ok(names)
    }

    #[test]
    fn writes_a_readable_document_and_leaves_no_staging_file() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("library.json");
        write(&path, &document())?;
        assert_eq!(
            LibraryExport::from_json(&std::fs::read(&path)?)?,
            document()
        );
        assert_eq!(entries(dir.path())?, vec!["library.json".to_owned()]);
        Ok(())
    }

    #[test]
    fn replaces_an_existing_file_completely() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("library.json");
        std::fs::write(&path, vec![b'x'; 64 * 1024])?;
        write(&path, &document())?;
        assert_eq!(std::fs::read(&path)?, document().to_json()?);
        Ok(())
    }

    #[test]
    fn missing_directory_or_directory_target_fails_without_writing() -> TestResult {
        let dir = tempfile::tempdir()?;
        assert_eq!(
            write(&dir.path().join("absent").join("library.json"), &document()),
            Err(ExportWriteError::Location)
        );
        assert_eq!(
            write(dir.path(), &document()),
            Err(ExportWriteError::Location)
        );
        assert_eq!(
            write(Path::new("library.json"), &document()),
            Err(ExportWriteError::Location)
        );
        assert!(entries(dir.path())?.is_empty());
        Ok(())
    }
}
