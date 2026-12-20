use super::*;
use serde_json::{Value, json};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

#[derive(Default)]
struct Recovery {
    running: bool,
    scanning: bool,
    refreshed: Option<Instant>,
    status: String,
    list: Vec<Value>,
}
static STATE: LazyLock<Mutex<Recovery>> = LazyLock::new(Default::default);

fn scan() -> io::Result<Vec<Value>> {
    let path = Path::new("backups");
    plain(path)?;
    let root = path.canonicalize()?;
    let mut list = Vec::new();
    for entry in fs::read_dir(&root)?.flatten().take(128) {
        let Ok(m) = managed(&root, &entry.path()) else {
            continue;
        };
        let Some(bytes) = m
            .files
            .iter()
            .try_fold(0u64, |acc, f| acc.checked_add(f.bytes))
        else {
            continue;
        };
        list.push(json!({"name":m.name,"files":m.files.len(),"bytes":bytes}));
    }
    list.sort_by(|a, b| b["name"].as_str().cmp(&a["name"].as_str()));
    Ok(list)
}

pub(in crate::arena) fn catalog() -> (Vec<Value>, String) {
    let mut s = STATE.lock().unwrap();
    if !s.scanning && s.refreshed.is_none_or(|t| t.elapsed().as_secs() >= 5) {
        s.scanning = true;
        if std::thread::Builder::new()
            .name("backup-catalog".into())
            .spawn(|| {
                let list = scan().unwrap_or_default();
                let mut s = STATE.lock().unwrap();
                s.list = list;
                s.scanning = false;
                s.refreshed = Some(Instant::now());
            })
            .is_err()
        {
            s.scanning = false;
        }
    }
    (s.list.clone(), s.status.clone())
}

pub(super) fn restore(base: &Path, chosen: &str) -> io::Result<PathBuf> {
    if !chosen.starts_with("obsidian-")
        || chosen.len() != 39
        || !chosen
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err(io::Error::other("invalid backup name"));
    }
    let backups = base.join("backups");
    plain(&backups)?;
    let root = backups.canonicalize()?;
    let src = root.join(chosen);
    let manifest = managed(&root, &src)?;
    let dest = base.join("restores");
    if let Err(e) = fs::create_dir(&dest)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    if !plain(&dest)?.is_dir() {
        return Err(io::Error::other("invalid restores folder"));
    }
    let dest = dest.canonicalize()?;
    let nonce = rand::random::<u64>();
    let stage = dest.join(format!(".partial-{nonce:016x}"));
    fs::create_dir(&stage)?;
    // Only directory entries observed beneath the backup can determine an
    // output path. Never join arbitrary strings supplied by a manifest.
    let mut copied = vec![];
    visit(&src, Path::new(""), 0, &mut |relative, dir| {
        if dir {
            fs::create_dir(stage.join(relative))?
        } else if relative != Path::new(MANIFEST) {
            copied.push(copy_file(&src.join(relative), &stage, relative)?);
        }
        Ok(())
    })?;
    copied.sort_by(|a, b| a.path.cmp(&b.path));
    if copied != manifest.files || index(&stage)? != manifest.files {
        return Err(io::Error::other("backup integrity check failed"));
    }
    let folder = format!("{chosen}-{nonce:016x}");
    fs::rename(&stage, dest.join(&folder))?;
    Ok(Path::new("restores").join(folder))
}

pub(in crate::arena) fn recover(name: &str) -> Result<String, String> {
    let mut s = STATE.lock().unwrap();
    if s.running {
        return Err("Eine Wiederherstellung läuft bereits.".into());
    }
    if !s.list.iter().any(|entry| entry["name"] == name) {
        return Err("Backup nicht verfügbar.".into());
    }
    let selected = name.to_owned();
    std::thread::Builder::new()
        .name("backup-restore".into())
        .spawn(move || {
            let status = match restore(Path::new("."), &selected) {
                Ok(p) => format!("Geprüfte Kopie: {}", p.display()),
                Err(e) => format!("Wiederherstellung fehlgeschlagen: {e}"),
            };
            crate::console::log("RESTORE", &status);
            let mut s = STATE.lock().unwrap();
            s.status = status;
            s.running = false;
        })
        .map_err(|e| e.to_string())?;
    s.running = true;
    s.status = format!("Prüfe und kopiere {name} …");
    Ok(s.status.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_path_is_rejected_before_io() {
        for s in ["..", "../worlds", "D:/backups", "obsidian-../malicious"] {
            assert!(restore(Path::new("."), s).is_err());
        }
    }
}
