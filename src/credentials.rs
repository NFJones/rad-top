//! User-managed local credentials. Never discover a key from the server or its launcher.
use reqwest::Url;
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const LOCAL_URL: &str = "http://127.0.0.1:8000";
const MAX_BYTES: usize = 4096;

pub fn validate(raw: &str) -> Result<&str, String> {
    let key = raw.trim_end_matches(['\r', '\n']);
    if raw.len() > MAX_BYTES || key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Expected a single nonempty API key".into());
    }
    Ok(key)
}

fn is_local(base: &Url) -> bool {
    base.as_str().strip_suffix('/') == Some(LOCAL_URL)
}

fn directory() -> Option<PathBuf> {
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    absolute("XDG_CONFIG_HOME")
        .or_else(|| absolute("HOME").map(|p| p.join(".config")))
        .map(|p| p.join("rad-top"))
}

fn read_file(path: &Path, optional: bool) -> Result<Option<String>, String> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use rustix::fs::OFlags;
        use std::os::unix::fs::OpenOptionsExt;
        let mut flags = OFlags::NONBLOCK;
        if optional {
            flags |= OFlags::NOFOLLOW;
        }
        options.custom_flags(flags.bits() as i32);
    }
    let file = match options.open(path) {
        Ok(file) => file,
        Err(e) if optional && e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Cannot open key file".into()),
    };
    let meta = file.metadata().map_err(|_| "Cannot inspect key file")?;
    if !meta.is_file() {
        return Err("Key file must be a regular file".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.mode() & 0o077 != 0 {
            return Err("Key file must be private (chmod 600)".into());
        }
        if optional && meta.uid() != rustix::process::geteuid().as_raw() {
            return Err("Saved key must belong to the current user".into());
        }
    }
    let mut key = String::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_string(&mut key)
        .map_err(|_| "Cannot read key file")?;
    Ok(Some(key))
}

pub fn resolve(base: &Url, explicit: Option<&Path>) -> Result<Option<String>, String> {
    if let Some(path) = explicit {
        return read_file(path, false);
    }
    if let Some(value) = env::var_os("RADIANCE_API_KEY") {
        return value
            .into_string()
            .map(Some)
            .map_err(|_| "Invalid key encoding".into());
    }
    if is_local(base)
        && let Some(dir) = directory()
    {
        return saved(&dir);
    }
    Ok(None)
}

#[cfg(unix)]
fn private_dir(dir: &Path, create: bool) -> Result<bool, String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    if create {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|_| "Cannot create rad-top configuration directory")?;
    }
    let meta = match dir.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err("Cannot inspect rad-top configuration directory".into()),
    };
    if !meta.is_dir()
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o077 != 0
    {
        return Err(
            "Use an owned, private rad-top configuration directory (chmod 700), not a symlink"
                .into(),
        );
    }
    Ok(true)
}

#[cfg(unix)]
fn saved(dir: &Path) -> Result<Option<String>, String> {
    if !private_dir(dir, false)? {
        return Ok(None);
    }
    read_file(&dir.join("radiance.key"), true)
}

#[cfg(unix)]
pub fn manage(input: &str, save: bool) -> Result<(), String> {
    if !Url::parse(input).is_ok_and(|base| is_local(&base)) {
        return Err(format!(
            "Saved keys are only for {LOCAL_URL}; use --key-file for other servers"
        ));
    }
    let dir = directory().ok_or("Set an absolute XDG_CONFIG_HOME or HOME")?;
    let path = dir.join("radiance.key");
    if !save {
        if private_dir(&dir, false)? {
            match fs::remove_file(path) {
                Ok(()) => (),
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(_) => return Err("Cannot remove saved key".into()),
            }
        }
        println!("No local key saved. Server credentials and environment overrides are unchanged.");
        return Ok(());
    }
    let raw = rpassword::prompt_password(format!("Radiance API key for {LOCAL_URL} (hidden): "))
        .map_err(|_| "Key entry cancelled or no interactive terminal available")?;
    let key = validate(&raw)?;
    if !private_dir(&dir, true)? {
        return Err("Missing configuration directory".into());
    }
    // A same-directory rename leaves the old key intact if validation or writing fails.
    let mut tmp =
        tempfile::NamedTempFile::new_in(&dir).map_err(|_| "Cannot create private key file")?;
    tmp.write_all(key.as_bytes())
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|_| "Cannot write key file")?;
    tmp.persist(&path).map_err(|_| "Cannot replace saved key")?;
    println!(
        "Saved local key in {}. Run rad-top to connect.",
        path.display()
    );
    if env::var_os("RADIANCE_API_KEY").is_some() {
        eprintln!("RADIANCE_API_KEY overrides the saved key until unset.");
    }
    Ok(())
}

#[cfg(not(unix))]
fn saved(_: &Path) -> Result<Option<String>, String> {
    Ok(None)
}
#[cfg(not(unix))]
pub fn manage(_: &str, _: bool) -> Result<(), String> {
    Err("Private key storage requires Unix; use RADIANCE_API_KEY".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_default_local_origin_and_path_are_eligible() {
        assert!(is_local(&Url::parse(LOCAL_URL).unwrap()));
        for url in [
            "http://127.0.0.1:18000",
            "http://127.0.0.1:8000/proxy/",
            "https://example.org",
            "http://localhost:8000",
            "http://127.0.0.1:8000/?a",
        ] {
            assert!(!is_local(&Url::parse(url).unwrap()));
        }
    }

    #[test]
    fn validate_before_replacing() {
        assert_eq!(validate("example\r\n").unwrap(), "example");
        for raw in ["", "\n", "a b", "a\nb", "a\tb", &"x".repeat(MAX_BYTES + 1)] {
            assert!(validate(raw).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn saved_lookup_requires_private_owned_regular_files() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("rad-top");
        assert!(saved(&dir).unwrap().is_none());
        assert!(private_dir(&dir, true).unwrap());
        let path = dir.join("radiance.key");
        let fixture = tempfile::NamedTempFile::new_in(&dir).unwrap();
        fs::write(fixture.path(), "fixture-only").unwrap();
        symlink(fixture.path(), &path).unwrap();
        assert!(saved(&dir).is_err());
        fs::remove_file(&path).unwrap();
        fixture.persist(&path).unwrap();
        assert_eq!(saved(&dir).unwrap().as_deref(), Some("fixture-only"));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(saved(&dir).is_err());
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(private_dir(&dir, false).is_err());
    }
}
