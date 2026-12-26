//! A read-only view of one batch gate. Copy the packed samples themselves,
//! verifying each against the command receipt as it goes into staging.
use super::{Batch, Phase, Result, Shot, store};
use crate::passes;
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{Read, Seek, Write},
    path::{Component, Path, PathBuf},
};

const RATE: u32 = strike_sound::SAMPLE_RATE;
const FRAME: u32 = 6; // 24-bit packed stereo
const GAP: u32 = RATE / 5;
const MAX_FRAMES: u32 = RATE * 3600;
const WAV: &str = "audition.wav";
const INDEX: &str = "index.json";

fn header(frames: u32) -> Vec<u8> {
    let bytes = frames * FRAME;
    let mut h = Vec::with_capacity(44);
    h.extend(b"RIFF");
    h.extend((bytes + 36).to_le_bytes());
    h.extend(b"WAVEfmt ");
    h.extend(16u32.to_le_bytes());
    h.extend(1u16.to_le_bytes()); // PCM
    h.extend(2u16.to_le_bytes());
    h.extend(RATE.to_le_bytes());
    h.extend((RATE * FRAME).to_le_bytes());
    h.extend((FRAME as u16).to_le_bytes());
    h.extend(24u16.to_le_bytes());
    h.extend(b"data");
    h.extend(bytes.to_le_bytes());
    h
}

fn lock(dir: &Path) -> Result<File> {
    store::directory(dir)?;
    let f = store::regular(&dir.join("lock"))?;
    f.try_lock_shared()
        .map_err(|e| format!("{}: need an idle job ({e})", dir.display()))?;
    Ok(f)
}

fn relative(row: &Value, key: &str) -> Result<PathBuf> {
    let path = PathBuf::from(row[key].as_str().ok_or("missing batch path")?);
    if path.as_os_str().is_empty() || !path.components().all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(format!("invalid {key} path in batch report").into());
    }
    Ok(path)
}

// The only supported input is the native fx master, in canonical RIFF form.
// Check the on-disk length before trusting either length field in its header.
fn copy_master(path: &Path, crc: u32, target: &mut File, start: u32) -> Result<u32> {
    let mut source = store::regular(path)?;
    let length = source.metadata()?.len();
    let mut h = [0; 44];
    if !(50..=44 + u64::from(600 * RATE * FRAME)).contains(&length) {
        return Err("empty, truncated or oversized master (maximum 600 s)".into());
    }
    let bytes = length as u32 - 44;
    let frames = bytes / FRAME;
    source.read_exact(&mut h)?;
    if !bytes.is_multiple_of(FRAME) || header(frames) != h {
        return Err("expected an intact 48 kHz stereo 24-bit PCM master".into());
    }
    let end = start + frames;
    if end > MAX_FRAMES {
        return Err("audition exceeds one hour including gaps".into());
    }
    let mut hash = crc32fast::Hasher::new();
    hash.update(&h);
    let mut buf = [0; 65536];
    if start != 0 {
        target.write_all(&buf[..(GAP * FRAME) as usize])?;
    }
    let mut remaining = bytes as usize;
    while remaining > 0 {
        let n = remaining.min(buf.len());
        source.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        target.write_all(&buf[..n])?;
        remaining -= n;
    }
    if source.read(&mut buf[..1])? != 0 || hash.finalize() != crc {
        return Err("master changed. Restore the committed WAV".into());
    }
    Ok(end)
}

fn append(
    root: &Path,
    batch: &Batch,
    shot: &Shot,
    row: &Value,
    target: &mut File,
    start: u32,
) -> Result<(u32, Value, File)> {
    let done = batch.phase == Phase::Done;
    let state = if done { "done" } else { "waiting" };
    let job = shot.dir(root);
    if row["name"] != shot.name
        || row["pass"] != batch.current()
        || row["state"] != state
        || root.join(relative(row, "job")?) != job
    {
        return Err("shot does not match the current board".into());
    }
    let guard = lock(&job)?;
    let source = relative(row, "dir")?.join(relative(row, "mix")?);
    let path = root.join(&source);
    let mut parent = job.clone();
    for part in path
        .parent()
        .ok_or("invalid mix path")?
        .strip_prefix(&job)?
    {
        parent.push(part);
        store::directory(&parent)?;
    }
    let edits = batch
        .decisions
        .iter()
        .enumerate()
        .filter_map(|(i, d)| d.edits.get(&shot.name).map(|v| (i + 1, v)));
    let crc = passes::batch_file_crc(&job, shot.snapshot, edits, batch.current(), done, &path)?;
    let end = copy_master(&path, crc, target, start)?;
    Ok((
        end,
        json!({"name":shot.name,"start":start,"end":end,"source":source,"crc32":crc}),
        guard,
    ))
}

pub(super) fn run(dir: &Path, out: &Path) -> Result<Value> {
    let root = dir.canonicalize()?;
    let _guard = lock(&root)?;
    let batch = store::read(&root)?;
    if !matches!(batch.phase, Phase::Waiting | Phase::Done) {
        return Err("need a completed pass at waiting or done. Check fx batch status DIR".into());
    }
    let status = store::observe(&root, false)?;
    let report = PathBuf::from(status["report"].as_str().ok_or("missing batch report")?);
    let preview = PathBuf::from(status["preview"].as_str().ok_or("missing batch board")?);
    for file in [&report, &preview] {
        if file.parent() != Some(&root)
            || store::regular(file)?.metadata()?.len() > 32 * 1024 * 1024
        {
            return Err("invalid batch report or board".into());
        }
    }
    batch
        .last
        .as_ref()
        .ok_or("missing batch review")?
        .verify(&root)?;
    let data: Value = serde_json::from_reader(std::io::BufReader::new(store::regular(&report)?))?;
    let rows = data["shots"].as_array().ok_or("missing shots in report")?;
    let shots = batch.active();
    if rows.is_empty() || rows.len() != shots.len() || data["pass"] != batch.current() {
        return Err("report does not match current selection".into());
    }
    let missing: Vec<_> = rows
        .iter()
        .zip(&shots)
        .filter(|(row, _)| row["mix"].is_null())
        .map(|(_, s)| s.name.as_str())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "no mix for {} in pass '{}'. Visual-only proofs have no WAV. \
             Use an audio pass or inspect with sound for every shot",
            missing.join(", "),
            batch.current()
        )
        .into());
    }
    // Resolve the existing parent first. Even staging must stay out of the job.
    let absolute = std::path::absolute(out)?;
    let parent = absolute
        .parent()
        .ok_or("expected a new directory")?
        .canonicalize()
        .map_err(|e| format!("use an existing output parent outside the batch ({e})"))?;
    if parent.starts_with(&root) {
        return Err("choose a fresh output directory outside the batch".into());
    }
    let (temp, dest) = store::stage(out)?;
    let mut wav = File::create_new(temp.path().join(WAV))?;
    wav.write_all(&header(0))?;
    let mut clips = Vec::with_capacity(rows.len());
    let mut guards = Vec::with_capacity(rows.len());
    let mut frames = 0;
    for (shot, row) in shots.iter().zip(rows) {
        let start = if frames == 0 { 0 } else { frames + GAP };
        let (end, clip, guard) = append(&root, &batch, shot, row, &mut wav, start)
            .map_err(|e| format!("shot '{}': {e}", shot.name))?;
        guards.push(guard);
        clips.push(clip);
        frames = end;
    }
    wav.rewind()?;
    wav.write_all(&header(frames))?;
    wav.sync_all()?;
    drop(wav);
    let index = json!({"wav":WAV,"report":report,"pass":batch.current(),"sample_rate":RATE,
        "channels":2,"bits_per_sample":24,"gap_frames":GAP,"frames":frames,"clips":clips});
    store::publish(&temp.path().join(INDEX), &serde_json::to_vec(&index)?)?;
    if dest.symlink_metadata().is_ok() {
        return Err("use a fresh audition directory".into());
    }
    fs::rename(temp.path(), &dest)?;
    store::sync(&parent)?;
    Ok(
        json!({"pass":batch.current(),"frames":frames,"duration_s":f64::from(frames)/f64::from(RATE),
        "clips":clips.len(),"wav":dest.join(WAV),"index":dest.join(INDEX)}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_hour_including_gaps_is_a_hard_limit_before_writing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("single.wav");
        let mut bytes = header(1);
        bytes.extend([0x80, 0x42, 0x11, 0xff, 0xfe, 0xff]);
        let crc = crc32fast::hash(&bytes);
        fs::write(&path, bytes).unwrap();
        let mut output = tempfile::tempfile().unwrap();
        assert!(copy_master(&path, crc, &mut output, MAX_FRAMES).is_err());
        assert_eq!(output.metadata().unwrap().len(), 0);
        assert_eq!(
            copy_master(&path, crc, &mut output, MAX_FRAMES - 1).unwrap(),
            MAX_FRAMES
        );
        assert_eq!(
            output.metadata().unwrap().len(),
            u64::from((GAP + 1) * FRAME)
        );
    }
}
