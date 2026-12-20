//! Call only at save barriers (startup, explicit backup, clean shutdown).
//! Never mix files from an in-flight autosave with a SQLite snapshot.
use ring::digest::{Context, SHA256};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const KEEP: usize = 7;
const FORMAT: &str = "obsidian-backup-v1";
const DB: &str = "worlds/practice.sqlite3";
const MANIFEST: &str = "manifest.json";
const MAX_MANIFEST: usize = 32 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: String,
    name: String,
    files: Vec<Entry>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: String,
    bytes: u64,
    sha256: String,
}

fn checksum(mut src: impl Read, mut dst: impl Write) -> io::Result<(u64, String)> {
    let mut hash = Context::new(&SHA256);
    let mut buf = [0; 65536];
    let mut bytes = 0;
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        dst.write_all(&buf[..n])?;
        bytes += n as u64;
    }
    let digest = data_encoding::HEXLOWER.encode(hash.finish().as_ref());
    Ok((bytes, digest))
}

fn plain(path: &Path) -> io::Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() && !meta.is_file() || meta.is_symlink() {
        return Err(io::Error::other(format!(
            "unsupported link or special file: {}",
            path.display()
        )));
    }
    Ok(meta)
}

fn name(path: &Path) -> io::Result<String> {
    let raw = path
        .to_str()
        .ok_or_else(|| io::Error::other("non-UTF8 backup path"))?;
    let normalized = raw.replace(std::path::MAIN_SEPARATOR, "/");
    if normalized.len() > 2048
        || normalized.split('/').any(|s| {
            s.is_empty()
                || s == "."
                || s == ".."
                || s.ends_with(['.', ' '])
                || s.contains([':', '\\'])
                || s.chars().any(char::is_control)
        })
    {
        return Err(io::Error::other("unsafe backup path"));
    }
    Ok(normalized)
}

fn transient(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    lower.ends_with(".tmp")
        || [".db", ".sqlite", ".sqlite3"]
            .iter()
            .any(|ext| lower.ends_with(ext) || lower.contains(&format!("{ext}-")))
}

fn copy_file(src: &Path, stage: &Path, relative: &Path) -> io::Result<Entry> {
    if !plain(src)?.is_file() {
        return Err(io::Error::other("expected regular file"));
    }
    let dst = stage.join(relative);
    let mut f = File::create_new(&dst)?;
    let (bytes, sha256) = checksum(File::open(src)?, &mut f)?;
    f.sync_all()?;
    Ok(Entry {
        path: name(relative)?,
        bytes,
        sha256,
    })
}

// Only traverse paths discovered below the supplied root. Never follow links
// or use paths taken from an untrusted manifest for filesystem operations.
fn visit(
    root: &Path,
    relative: &Path,
    depth: usize,
    f: &mut impl FnMut(&Path, bool) -> io::Result<()>,
) -> io::Result<()> {
    if depth > 64 {
        return Err(io::Error::other("backup directory nesting exceeds 64"));
    }
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let child = relative.join(entry.file_name());
        name(&child)?;
        let dir = plain(&entry.path())?.is_dir();
        f(&child, dir)?;
        if dir {
            visit(root, &child, depth + 1, f)?
        }
    }
    Ok(())
}

fn index(root: &Path) -> io::Result<Vec<Entry>> {
    let mut files = vec![];
    visit(root, Path::new(""), 0, &mut |relative, dir| {
        if !dir && relative != Path::new(MANIFEST) {
            let (bytes, sha256) = checksum(File::open(root.join(relative))?, io::sink())?;
            files.push(Entry {
                path: name(relative)?,
                bytes,
                sha256,
            });
        }
        Ok(())
    })?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn managed(root: &Path, path: &Path) -> io::Result<Manifest> {
    if !plain(path)?.is_dir() || path.canonicalize()?.parent() != Some(root) {
        return Err(io::Error::other("unmanaged directory"));
    }
    let manifest = path.join(MANIFEST);
    let meta = plain(&manifest)?;
    if !meta.is_file() || meta.len() > MAX_MANIFEST as u64 {
        return Err(io::Error::other("invalid manifest"));
    }
    let record: Manifest = serde_json::from_slice(&fs::read(manifest)?)?;
    let valid_id = record
        .name
        .strip_prefix("obsidian-")
        .and_then(|s| s.split_once('-'))
        .is_some_and(|(stamp, nonce)| {
            stamp.len() == 13
                && stamp.bytes().all(|n| n.is_ascii_digit())
                && nonce.len() == 16
                && nonce.bytes().all(|n| n.is_ascii_hexdigit())
        });
    if record.format != FORMAT
        || path.file_name().and_then(|s| s.to_str()) != Some(record.name.as_str())
        || record.files.is_empty()
        || !valid_id
    {
        return Err(io::Error::other("unmanaged backup"));
    }
    Ok(record)
}

fn rotate(root: &Path, current: &Path) -> io::Result<()> {
    let mut candidates = vec![];
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if path != current && managed(root, &path).is_ok() {
            candidates.push(path)
        }
    }
    candidates.sort();
    let count = candidates.len().saturating_sub(KEEP - 1);
    for path in candidates.into_iter().take(count) {
        // A modified archive may contain operator data. Leave it untouched.
        let meta = managed(root, &path)?;
        if index(&path)? == meta.files {
            fs::remove_dir_all(&path)?;
        }
    }
    Ok(())
}

fn snapshot(base: &Path, backup_db: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
    let worlds = base.join("worlds");
    if !plain(&worlds)?.is_dir() {
        return Err(io::Error::other("missing worlds directory"));
    }
    let root = base.join("backups");
    if !root.try_exists()? {
        fs::create_dir(&root)?
    }
    if !plain(&root)?.is_dir() {
        return Err(io::Error::other("invalid backups directory"));
    }
    let root = root.canonicalize()?;
    if root.parent() != Some(base.canonicalize()?.as_path()) {
        return Err(io::Error::other("unexpected backups location"));
    }
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_millis();
    let id = format!("obsidian-{ms:013}-{:016x}", rand::random::<u64>());
    let staging_name = format!(".{id}.partial");
    let stage = root.join(&staging_name);
    let final_path = root.join(&id);
    fs::create_dir(&stage)?;
    let result = (|| -> io::Result<()> {
        fs::create_dir(stage.join("worlds"))?;
        let mut copied = vec![];
        visit(base, Path::new("worlds"), 1, &mut |rel, dir| {
            if dir {
                fs::create_dir(stage.join(rel))
            } else {
                if rel.extension().is_some_and(|s| s == "pending") {
                    return Ok(());
                }
                if !transient(rel.file_name().and_then(|n| n.to_str()).unwrap_or_default()) {
                    copied.push(copy_file(&base.join(rel), &stage, rel)?);
                }
                Ok(())
            }
        })?;
        for config in ["obsidian.toml", "access.toml"] {
            let src = base.join(config);
            if src.try_exists()? {
                copied.push(copy_file(&src, &stage, Path::new(config))?);
            }
        }
        // SQLite receives a regular local path, not a Windows extended path.
        backup_db(&base.join("backups").join(&staging_name).join(DB))?;
        let files = index(&stage)?;
        copied.sort_by(|a, b| a.path.cmp(&b.path));
        if !files
            .iter()
            .filter(|e| e.path != DB && e.path != "worlds/moderation.sqlite3")
            .eq(&copied)
        {
            return Err(io::Error::other("backup copy verification failed"));
        }
        if !files.iter().any(|f| f.path.starts_with("worlds/")) {
            return Err(io::Error::other("no saved world data"));
        }
        let manifest = serde_json::to_vec_pretty(&Manifest {
            format: FORMAT.into(),
            name: id,
            files,
        })?;
        if manifest.len() > MAX_MANIFEST {
            return Err(io::Error::other("backup manifest too large"));
        }
        let mut f = File::create_new(stage.join(MANIFEST))?;
        f.write_all(&manifest)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&stage, &final_path)
    })();
    if let Err(e) = result {
        if stage
            .canonicalize()
            .is_ok_and(|p| p.parent() == Some(root.as_path()))
        {
            let _ = fs::remove_dir_all(&stage);
        }
        return Err(e);
    }
    if let Err(e) = rotate(&root, &final_path) {
        eprintln!("Backup retention warning: {e}")
    }
    Ok(Path::new("backups").join(final_path.file_name().expect("backup id")))
}

pub(super) fn create(db: Option<&super::ratings::Ratings>) -> Result<String, String> {
    let path = snapshot(Path::new("."), |dst| {
        if Path::new("worlds/moderation.sqlite3").is_file() {
            let connection = rusqlite::Connection::open("worlds/moderation.sqlite3")
                .map_err(io::Error::other)?;
            let target = dst.with_file_name("moderation.sqlite3");
            connection
                .execute(
                    "VACUUM INTO ?1",
                    [target
                        .to_str()
                        .ok_or_else(|| io::Error::other("invalid path"))?],
                )
                .map_err(io::Error::other)?;
            File::options().write(true).open(target)?.sync_all()?;
        }
        if let Some(db) = db {
            db.backup(dst).map_err(io::Error::other)?;
            if !plain(dst)?.is_file() || fs::metadata(dst)?.len() == 0 {
                return Err(io::Error::other("missing SQLite backup"));
            }
            File::options().write(true).open(dst)?.sync_all()?;
        }
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rolling_snapshots_are_atomic_and_omit_live_sqlite() -> io::Result<()> {
        let base = std::env::temp_dir().join(format!(
            "obsidian-backup-test-{:016x}",
            rand::random::<u64>()
        ));
        fs::create_dir(&base)?;
        let worlds = base.join("worlds");
        fs::create_dir(&worlds)?;
        fs::write(worlds.join("obsidian.json"), b"{}")?;
        fs::write(worlds.join("practice.sqlite3"), b"live")?;
        fs::write(worlds.join("practice.sqlite3-wal"), b"journal")?;
        fs::write(worlds.join("player.tmp"), b"pending")?;
        fs::write(base.join("obsidian.toml"), b"port=25565")?;
        assert!(snapshot(&base, |_| Err(io::Error::other("failed snapshot"))).is_err());
        let root = base.join("backups").canonicalize()?;
        assert_eq!(fs::read_dir(&root)?.count(), 0);
        fs::create_dir(root.join("unrelated"))?;
        for _ in 0..KEEP + 2 {
            let path = base.join(snapshot(&base, |p| fs::write(p, b"snapshot"))?);
            let m = managed(&root, &path)?;
            assert_eq!(m.files.len(), 3);
            assert_eq!(m.files, index(&path)?);
            assert_eq!(fs::read(path.join(DB))?, b"snapshot");
        }
        assert_eq!(fs::read_dir(&root)?.count(), KEEP + 1);
        assert!(root.join("unrelated").exists());
        assert_eq!(fs::read(worlds.join("practice.sqlite3"))?, b"live");
        assert_eq!(
            base.canonicalize()?.parent(),
            Some(std::env::temp_dir().canonicalize()?.as_path())
        );
        fs::remove_dir_all(base)
    }
}
