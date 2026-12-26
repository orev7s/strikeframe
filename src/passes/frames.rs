//! Keep expensive frames outside the disposable command staging directory.
//! The writer can restart independently, even after rendering has finished.
mod layers;

use super::{Job, Result, disk, plan::Step};
use crate::cli::Frames;
use serde_json::Value;
use std::{
    fs,
    io::{BufWriter, Cursor},
    path::{Path, PathBuf},
};
use strikeframe::{
    render::{Engine, View},
    scene::{self, Scene},
};

// Every frame has a durable marker. Bound the work to read progress between
// full job snapshots independently of the length of the movie.
const SNAPSHOT_FRAMES: u32 = 16;

struct Spool {
    dir: PathBuf,
    stop: PathBuf,
    stamp: u32,
    movie: bool,
    layers: bool,
}

impl Spool {
    fn load(job: &Job, step: &Step) -> Result<Self> {
        let dir = job.spool();
        // The chain includes the plan, input assets and edits accepted so far.
        let key = (job.state.chain, job.state.pass, job.state.step);
        let id = dir.join("render.json");
        disk::directory(&dir)?;
        if disk::read_json::<(u32, usize, usize)>(&id)? != key {
            return Err(format!("{}: wrong render spool", dir.display()).into());
        }
        Ok(Self {
            dir,
            stop: job.root.join("stop"),
            stamp: disk::checksum(&id)?,
            movie: step.verb == "render",
            layers: step.verb == "layers",
        })
    }

    fn open(job: &Job, scene: &Scene, step: &Step) -> Result<Self> {
        let dir = job.spool();
        if !dir.try_exists()? {
            if job.state.total > 0 || job.state.frames > 0 {
                return Err(format!(
                    "{}: missing frame spool. Restore it before resuming",
                    dir.display()
                )
                .into());
            }
            let stage = scene.base.join(".frames");
            fs::create_dir(&stage)?;
            let key = (job.state.chain, job.state.pass, job.state.step);
            disk::write_json(&stage.join("render.json"), &key)?;
            fs::rename(&stage, &dir)?;
            disk::sync(dir.parent().unwrap())?;
        }
        let spool = Self::load(job, step)?;
        // A killed writer may have renamed a marker just before its dir sync.
        disk::sync(&dir)?;
        Ok(spool)
    }

    fn path(&self, i: u32) -> PathBuf {
        self.dir.join(format!("{i:05}.png"))
    }

    fn expected(&self, i: u32) -> Result<u32> {
        let marker = self.path(i).with_extension("crc");
        let parts: Vec<u32> = disk::read_json(&marker)?;
        match parts.as_slice() {
            [index, crc, stamp] if *index == i && *stamp == self.stamp => Ok(*crc),
            // Older movie jobs have only index and checksum.
            [index, crc] if self.movie && *index == i => Ok(*crc),
            _ => Err(format!("{}: wrong frame marker", marker.display()).into()),
        }
    }

    fn verify(&self, i: u32) -> Result<()> {
        disk::verify(&self.path(i), self.expected(i)?)
    }

    // A damaged earlier marker must not hide a later checkpoint. This count
    // is for reporting only. Reuse always verifies every file against its CRC.
    fn progress(&self, saved: u32, total: u32) -> u32 {
        (saved..total.min(saved + SNAPSHOT_FRAMES))
            .rev()
            .find(|&i| {
                if self.layers {
                    self.saved_triplet(i)
                } else {
                    self.expected(i).is_ok()
                }
            })
            .map_or(saved, |i| i + 1)
    }

    fn commit(&self, stage: &Path, i: u32, view: View, rgba: &[u8]) -> Result<()> {
        let path = self.path(i);
        // Flush the file before rename. A crash during encoding leaves only
        // disposable staging data. Publishing the marker syncs both names.
        let temp = tempfile::Builder::new()
            .prefix(".frame-")
            .tempfile_in(stage)?;
        strike_media::write_png(
            BufWriter::new(temp.as_file()),
            view.size.0,
            view.size.1,
            rgba,
        )?;
        temp.as_file().sync_all()?;
        let marker = (i, disk::checksum(temp.path())?, self.stamp);
        temp.persist(&path)?;
        disk::write_json(&path.with_extension("crc"), &marker)?;
        Ok(())
    }

    fn decode(&self, i: u32, size: (u32, u32)) -> Result<Vec<u8>> {
        let path = self.path(i);
        let bytes = fs::read(&path)?;
        if crc32fast::hash(&bytes) != self.expected(i)? {
            return Err(format!("damaged frame {}", path.display()).into());
        }
        let mut decoder = png::Decoder::new(Cursor::new(bytes)).read_info()?;
        let mut rgba = vec![0; (size.0 * size.1 * 4) as usize];
        let info = decoder.next_frame(&mut rgba)?;
        if (info.width, info.height) != size
            || info.color_type != png::ColorType::Rgba
            || info.bit_depth != png::BitDepth::Eight
        {
            return Err(format!("unexpected frame format {}", path.display()).into());
        }
        Ok(rgba)
    }
}

impl Frames for Spool {
    fn stopped(&self) -> scene::Result<bool> {
        self.stop.try_exists().map_err(|e| e.to_string())
    }

    fn rgba(&mut self, _: &Scene, view: View, i: u32) -> scene::Result<Vec<u8>> {
        self.decode(i, view.size).map_err(|e| e.to_string())
    }

    fn png(&mut self, _: &Scene, _: View, i: u32, path: &Path) -> scene::Result<()> {
        // Sequences already have the exact output bytes. Avoid recompression
        // and duplicate storage where the filesystem supports hard links.
        self.verify(i).map_err(|e| e.to_string())?;
        let src = self.path(i);
        fs::hard_link(&src, path)
            .or_else(|_| fs::copy(&src, path).map(|_| ()))
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[derive(Default)]
struct Stats {
    reused: u32,
    repaired: u32,
}

impl Stats {
    fn report(self, mut value: Value) -> Value {
        value["reused_frames"] = self.reused.into();
        value["repaired_frames"] = self.repaired.into();
        value
    }
}

impl Job {
    pub(super) fn frame_progress(&self, step: &Step) -> u32 {
        let saved = self.state.frames;
        if saved < self.state.total
            && let Ok(spool) = Spool::load(self, step)
        {
            return spool.progress(saved, self.state.total);
        }
        saved
    }

    pub(super) fn export(
        &mut self,
        engine: &mut Engine,
        scene: &Scene,
        step: &Step,
        path: &Path,
    ) -> Result<Option<Value>> {
        let export = step.export(scene, path)?;
        let mut spool = Spool::open(self, scene, step)?;
        let stats = self.checkpoint(&spool, scene.frame_count(), |i| {
            if spool.verify(i).is_ok() {
                return Ok(true);
            }
            let rgba = engine.rgba(scene, export.view, i)?;
            spool.commit(&scene.base, i, export.view, &rgba)?;
            Ok(false)
        })?;
        let Some(stats) = stats else { return Ok(None) };
        Ok(export.write(&mut spool, scene)?.map(|v| stats.report(v)))
    }

    // Save one durable marker per frame and a bounded number of full cursor
    // updates. The callback returns true only for a verified, reused frame.
    fn checkpoint(
        &mut self,
        spool: &Spool,
        frames: u32,
        mut frame: impl FnMut(u32) -> Result<bool>,
    ) -> Result<Option<Stats>> {
        let previous = spool.progress(self.state.frames, self.state.total);
        self.state.total = frames;
        self.save()?;
        let mut stats = Stats::default();
        for i in 0..frames {
            if self.stop_requested()? {
                self.save()?;
                return Ok(None);
            }
            if frame(i)? {
                stats.reused += 1;
            } else if i < previous {
                stats.repaired += 1;
            }
            if i >= self.state.frames {
                self.state.frames = i + 1;
                if i == 0 || i + 1 == frames || (i + 1).is_multiple_of(SNAPSHOT_FRAMES) {
                    self.save()?;
                }
            }
        }
        if self.stop_requested()? {
            return Ok(None);
        }
        Ok(Some(stats))
    }
}
