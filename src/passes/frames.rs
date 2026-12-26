//! Keep expensive frames outside the disposable command staging directory.
//! The writer can restart independently, even after rendering has finished.
use super::{Job, Result, disk, plan::Step};
use crate::cli::Frames;
use serde_json::Value;
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};
use strikeframe::{
    render::{Engine, View},
    scene::{self, Scene},
};

struct Spool {
    dir: PathBuf,
    stop: PathBuf,
    stamp: u32,
    movie: bool,
}

impl Spool {
    fn open(job: &Job, scene: &Scene, step: &Step) -> Result<Self> {
        let dir = job.spool();
        // The chain includes the plan, input assets and edits accepted so far.
        let key = (job.state.chain, job.state.pass, job.state.step);
        let id = dir.join("render.json");
        if dir.try_exists()? {
            disk::directory(&dir)?;
            if disk::read_json::<(u32, usize, usize)>(&id)? != key {
                return Err(format!("{}: wrong render spool", dir.display()).into());
            }
        } else {
            if job.state.frames > 0 {
                return Err(format!(
                    "{}: missing frame spool. Restore it before resuming",
                    dir.display()
                )
                .into());
            }
            let stage = scene.base.join(".frames");
            fs::create_dir(&stage)?;
            disk::write_json(&stage.join("render.json"), &key)?;
            fs::rename(&stage, &dir)?;
            disk::sync(dir.parent().unwrap())?;
        }
        Ok(Self {
            dir,
            stop: job.root.join("stop"),
            stamp: disk::checksum(&id)?,
            movie: step.verb == "render",
        })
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

    fn commit(&self, i: u32, view: View, rgba: &[u8]) -> Result<()> {
        let path = self.path(i);
        strike_media::png(&path, view.size.0, view.size.1, rgba)?;
        disk::file(&path)?.sync_all()?;
        let marker = (i, disk::checksum(&path)?, self.stamp);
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

impl Job {
    pub(super) fn export(
        &mut self,
        engine: &mut Engine,
        scene: &Scene,
        step: &Step,
        path: &Path,
    ) -> Result<Option<Value>> {
        let export = step.export(scene, path)?;
        let mut spool = Spool::open(self, scene, step)?;
        let frames = scene.frame_count();
        self.state.total = frames;
        self.save()?;
        let mut reused = 0;
        let mut repaired = 0;
        for i in 0..frames {
            if self.stop_requested()? {
                return Ok(None);
            }
            if spool.verify(i).is_ok() {
                reused += 1;
            } else {
                if i < self.state.frames {
                    repaired += 1;
                }
                let rgba = engine.rgba(scene, export.view, i)?;
                spool.commit(i, export.view, &rgba)?;
            }
            if i >= self.state.frames {
                self.state.frames = i + 1;
                self.save()?;
            }
        }
        if self.stop_requested()? {
            return Ok(None);
        }
        let mut result = export.write(&mut spool, scene)?;
        if let Some(report) = &mut result {
            report["reused_frames"] = reused.into();
            report["repaired_frames"] = repaired.into();
        }
        Ok(result)
    }
}
