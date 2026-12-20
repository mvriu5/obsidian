//! Append-only JSON lines. A truncated final line loses only the last interval.
use super::*;
#[derive(Serialize, Deserialize)]
pub(super) struct Part {
    summary: Summary,
    frames: Vec<Frame>,
    events: Vec<native::Event>,
}
pub(super) fn checkpoint(r: &mut Recording, tx: &SyncSender<Job>) {
    let clip = &r.clip;
    if !clip.summary.ticks.is_multiple_of(native::PERIOD) {
        return;
    }
    let (f, e) = r.written;
    let part = Part {
        summary: clip.summary.clone(),
        frames: clip.frames[f..].to_vec(),
        events: clip.events[e..].to_vec(),
    };
    if tx.try_send(Job::Journal(Box::new(part))).is_ok() {
        r.written = (clip.frames.len(), clip.events.len())
    }
}
pub(super) fn append(root: &Path, part: &Part) -> io::Result<()> {
    fs::create_dir_all(root)?;
    let path = root.join(format!("{}.partial", part.summary.id));
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    let mut line = serde_json::to_vec(part)?;
    line.push(b'\n');
    f.write_all(&line)?;
    f.sync_data()
}
fn restore(id: &str, bytes: &[u8]) -> Option<Clip> {
    let mut frames = vec![];
    let mut events = vec![];
    let mut last = None;
    for line in bytes.split(|b| *b == b'\n') {
        let Ok(part) = serde_json::from_slice::<Part>(line) else {
            break;
        };
        if part.summary.id != id
            || part.summary.ticks > 20000
            || part
                .frames
                .first()
                .is_none_or(|f| f.tick != frames.len() as u64)
            || part
                .frames
                .last()
                .is_none_or(|f| f.tick != part.summary.ticks)
        {
            break;
        }
        frames.extend(part.frames);
        events.extend(part.events);
        last = Some(part.summary);
    }
    let mut summary = last?;
    summary.partial = true;
    Some(Clip {
        summary,
        frames,
        events,
        keyframes: vec![],
    })
}
pub(super) fn recover(root: &Path) {
    let Ok(files) = fs::read_dir(root) else {
        return;
    };
    for f in files.flatten() {
        let path = f.path();
        if path.extension().and_then(|v| v.to_str()) != Some("partial") {
            continue;
        }
        let Some(id) = path
            .file_stem()
            .and_then(|v| v.to_str())
            .filter(|v| valid_id(v))
        else {
            continue;
        };
        if root.join(format!("{id}.json.gz")).is_file() {
            if !root.join(format!("{id}.meta")).is_file()
                && let Some(clip) = load(id)
                && let Ok(data) = serde_json::to_vec(&clip.summary)
            {
                let _ = fs::write(root.join(format!("{id}.meta")), data);
            }
            continue;
        }
        if f.metadata().is_ok_and(|m| m.len() <= LIMIT)
            && let Ok(data) = fs::read(&path)
            && let Some(mut clip) = restore(id, &data)
            && let Err(e) = save(root, &mut clip)
        {
            eprintln!("Replay recovery {id}: {e}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trailing_partial_record_keeps_completed_frames() {
        let clip = super::super::tests::clip();
        let id = clip.summary.id.clone();
        let mut bytes = serde_json::to_vec(&Part {
            summary: clip.summary,
            events: clip.events,
            frames: clip.frames,
        })
        .unwrap();
        bytes.extend_from_slice(b"\n{\"summary\":");
        let restored = restore(&id, &bytes).unwrap();
        assert!(restored.summary.partial);
        assert_eq!(restored.frames.len(), 21);
        assert!(restore("different", &bytes).is_none());
    }
}
