use std::fs::OpenOptions;
use std::io::Read;
use std::io::Result;
use std::io::Seek;
use std::io::SeekFrom;
use std::io::Write;

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use codex_utils_absolute_path::AbsolutePathBuf;
use tokio::fs;
use uuid::Uuid;

const INSTALLATION_ID_FILENAME: &str = "installation_id";

fn is_unsupported_file_lock_error(err: &std::io::Error) -> bool {
    if err.kind() == std::io::ErrorKind::Unsupported {
        return true;
    }

    let raw = err.raw_os_error();
    raw == Some(libc::ENOTSUP) || raw == Some(libc::EOPNOTSUPP)
}

fn apply_lock_allowing_unsupported(
    file: &std::fs::File,
    lock: &mut impl FnMut(&std::fs::File) -> std::io::Result<()>,
) -> Result<()> {
    match lock(file) {
        Ok(()) => Ok(()),
        Err(err) if is_unsupported_file_lock_error(&err) => Ok(()),
        Err(err) => Err(err),
    }
}

fn unlock_allowing_unsupported(file: &std::fs::File) -> Result<()> {
    match file.unlock() {
        Ok(()) => Ok(()),
        Err(err) if is_unsupported_file_lock_error(&err) => Ok(()),
        Err(err) => Err(err),
    }
}

fn resolve_installation_id_sync(
    path: &std::path::Path,
    mut lock_shared: impl FnMut(&std::fs::File) -> std::io::Result<()>,
    mut lock_exclusive: impl FnMut(&std::fs::File) -> std::io::Result<()>,
) -> Result<String> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true);

    #[cfg(unix)]
    {
        options.mode(0o644);
    }

    let mut file = options.open(path)?;
    // Readers that find a valid ID must not serialize: take a shared lock first and
    // only escalate to an exclusive lock when the contents are missing or invalid.
    apply_lock_allowing_unsupported(&file, &mut lock_shared)?;
    let mut contents = String::new();
    file.read_to_string(&mut contents)?;
    if Uuid::parse_str(contents.trim()).is_err() {
        // Another process can initialize the ID while we switch locks. Read it again
        // under the exclusive lock before deciding whether to create a new one.
        unlock_allowing_unsupported(&file)?;
        apply_lock_allowing_unsupported(&file, &mut lock_exclusive)?;
        file.seek(SeekFrom::Start(0))?;
        contents.clear();
        file.read_to_string(&mut contents)?;
    }

    #[cfg(unix)]
    {
        let metadata = file.metadata()?;
        let current_mode = metadata.permissions().mode() & 0o777;
        if current_mode != 0o644 {
            let mut permissions = metadata.permissions();
            permissions.set_mode(0o644);
            file.set_permissions(permissions)?;
        }
    }

    let trimmed = contents.trim();
    if !trimmed.is_empty()
        && let Ok(existing) = Uuid::parse_str(trimmed)
    {
        return Ok(existing.to_string());
    }

    let installation_id = Uuid::new_v4().to_string();
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(installation_id.as_bytes())?;
    file.flush()?;
    file.sync_all()?;

    Ok(installation_id)
}

pub async fn resolve_installation_id(codex_home: &AbsolutePathBuf) -> Result<String> {
    let path = codex_home.join(INSTALLATION_ID_FILENAME);
    fs::create_dir_all(codex_home).await?;
    tokio::task::spawn_blocking(move || {
        resolve_installation_id_sync(&path, std::fs::File::lock_shared, std::fs::File::lock)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::INSTALLATION_ID_FILENAME;
    use super::is_unsupported_file_lock_error;
    use super::resolve_installation_id;
    use super::resolve_installation_id_sync;
    use codex_utils_absolute_path::AbsolutePathBuf;
    use pretty_assertions::assert_eq;
    use tempfile::TempDir;
    use uuid::Uuid;

    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    async fn resolve_installation_id_generates_and_persists_uuid() {
        let codex_home = TempDir::new().expect("create temp dir");
        let codex_home_abs = AbsolutePathBuf::from_absolute_path(codex_home.path())
            .expect("absolute temporary directory");
        let persisted_path = codex_home.path().join(INSTALLATION_ID_FILENAME);

        let installation_id = resolve_installation_id(&codex_home_abs)
            .await
            .expect("resolve installation id");

        assert_eq!(
            std::fs::read_to_string(&persisted_path).expect("read persisted installation id"),
            installation_id
        );
        assert!(Uuid::parse_str(&installation_id).is_ok());

        #[cfg(unix)]
        {
            let mode = std::fs::metadata(&persisted_path)
                .expect("read installation id metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o644);
        }
    }

    #[tokio::test]
    async fn resolve_installation_id_reuses_existing_uuid() {
        let codex_home = TempDir::new().expect("create temp dir");
        let codex_home_abs = AbsolutePathBuf::from_absolute_path(codex_home.path())
            .expect("absolute temporary directory");
        let existing = Uuid::new_v4().to_string().to_uppercase();
        std::fs::write(
            codex_home.path().join(INSTALLATION_ID_FILENAME),
            existing.clone(),
        )
        .expect("write installation id");

        #[cfg(unix)]
        let reader = {
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(codex_home.path().join(INSTALLATION_ID_FILENAME))
                .expect("open existing ID");
            file.set_permissions(std::fs::Permissions::from_mode(0o600))
                .expect("set existing permissions");
            file.lock_shared().expect("share existing ID");
            file
        };
        let resolved = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            resolve_installation_id(&codex_home_abs),
        )
        .await
        .expect("valid ID readers must not serialize")
        .expect("resolve installation id");

        assert_eq!(
            resolved,
            Uuid::parse_str(existing.as_str())
                .expect("parse existing installation id")
                .to_string()
        );
        #[cfg(unix)]
        assert_eq!(
            reader
                .metadata()
                .expect("read installation id metadata")
                .permissions()
                .mode()
                & 0o777,
            0o644
        );
    }

    #[tokio::test]
    async fn resolve_installation_id_rewrites_invalid_file_contents() {
        let codex_home = TempDir::new().expect("create temp dir");
        let codex_home_abs = AbsolutePathBuf::from_absolute_path(codex_home.path())
            .expect("absolute temporary directory");
        std::fs::write(
            codex_home.path().join(INSTALLATION_ID_FILENAME),
            "not-a-uuid",
        )
        .expect("write invalid installation id");

        let resolved = resolve_installation_id(&codex_home_abs)
            .await
            .expect("resolve installation id");

        assert!(Uuid::parse_str(&resolved).is_ok());
        assert_eq!(
            std::fs::read_to_string(codex_home.path().join(INSTALLATION_ID_FILENAME))
                .expect("read rewritten installation id"),
            resolved
        );
    }

    #[test]
    fn resolve_installation_id_tolerates_unsupported_file_lock() {
        let codex_home = TempDir::new().expect("create temp dir");
        let persisted_path = codex_home.path().join(INSTALLATION_ID_FILENAME);

        let installation_id = resolve_installation_id_sync(
            &persisted_path,
            |_file| {
                Err(std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "lock_shared() not supported",
                ))
            },
            |_file| {
                Err(std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "lock() not supported",
                ))
            },
        )
        .expect("resolve installation id with unsupported locks");

        assert_eq!(
            std::fs::read_to_string(&persisted_path).expect("read persisted installation id"),
            installation_id
        );
        assert!(Uuid::parse_str(&installation_id).is_ok());
    }

    #[test]
    fn unsupported_shared_lock_falls_back_and_still_resolves() {
        let codex_home = TempDir::new().expect("create temp dir");
        let persisted_path = codex_home.path().join(INSTALLATION_ID_FILENAME);

        let installation_id = resolve_installation_id_sync(
            &persisted_path,
            |_file| {
                Err(std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "lock_shared() not supported",
                ))
            },
            std::fs::File::lock,
        )
        .expect("resolve with unsupported shared lock");

        assert!(Uuid::parse_str(&installation_id).is_ok());
        assert_eq!(
            std::fs::read_to_string(&persisted_path).expect("read persisted installation id"),
            installation_id
        );
    }

    #[test]
    fn unsupported_exclusive_lock_falls_back_and_still_resolves() {
        let codex_home = TempDir::new().expect("create temp dir");
        let persisted_path = codex_home.path().join(INSTALLATION_ID_FILENAME);
        std::fs::write(&persisted_path, "not-a-uuid").expect("write invalid installation id");

        let installation_id =
            resolve_installation_id_sync(&persisted_path, std::fs::File::lock_shared, |_file| {
                Err(std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "lock() not supported",
                ))
            })
            .expect("resolve with unsupported exclusive lock");

        assert!(Uuid::parse_str(&installation_id).is_ok());
        assert_eq!(
            std::fs::read_to_string(&persisted_path).expect("read persisted installation id"),
            installation_id
        );
    }

    #[test]
    fn permission_denied_on_shared_lock_is_fatal() {
        let codex_home = TempDir::new().expect("create temp dir");
        let persisted_path = codex_home.path().join(INSTALLATION_ID_FILENAME);

        let error = resolve_installation_id_sync(
            &persisted_path,
            |_file| {
                Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "denied",
                ))
            },
            std::fs::File::lock,
        )
        .expect_err("a non-unsupported shared lock error must be fatal");

        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn valid_id_never_requests_the_exclusive_lock() {
        let codex_home = TempDir::new().expect("create temp dir");
        let persisted_path = codex_home.path().join(INSTALLATION_ID_FILENAME);
        let existing = Uuid::new_v4().to_string();
        std::fs::write(&persisted_path, &existing).expect("write existing installation id");

        let resolved =
            resolve_installation_id_sync(&persisted_path, std::fs::File::lock_shared, |_file| {
                Err(std::io::Error::other(
                    "a valid ID must be resolved under the shared lock only",
                ))
            })
            .expect("resolve valid installation id");

        assert_eq!(resolved, existing);
    }

    #[test]
    fn unsupported_lock_classifier_accepts_unsupported_kind() {
        let err = std::io::Error::new(std::io::ErrorKind::Unsupported, "unsupported");
        assert!(is_unsupported_file_lock_error(&err));
    }
}
