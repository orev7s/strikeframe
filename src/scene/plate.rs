//! One explicit file or a finite, contiguous range of fx sequence frames.
use super::{Result, Row, Track, uint};
use std::path::{Path, PathBuf};

pub const MAX_PLATE_BYTES: u64 = 4 << 30;
pub const MAX_PNG_BYTES: u64 = 64 << 20;
pub const MAX_PLATE_FRAMES: u32 = 4096;

#[derive(Debug, Clone)]
pub struct Plate {
    pub id: String,
    pub path: String,
    pub frames: Option<u32>,
    pub first: u32,
    pub fps: u32,
    pub x: Track,
    pub y: Track,
    pub scale: Track,
}

impl Plate {
    pub(super) fn parse(row: &Row, fps: u32) -> Result<Self> {
        row.keys(&["path", "frames", "first", "fps", "x", "y", "scale"])?;
        let path = row.value("path").ok_or("plate needs path=FILE.png or path=DIR frames=N")?;
        if path.trim().is_empty() || path.len() > 4096 {
            return Err("plate path must contain 1..4096 bytes".into());
        }
        let frames = row.value("frames")
            .map(|v| uint("frames", v, 1, MAX_PLATE_FRAMES))
            .transpose()?;
        if frames.is_none() && (row.value("first").is_some() || row.value("fps").is_some()) {
            return Err("plate first and fps need a directory and frames=N".into());
        }
        let first = uint("first", row.arg("first", "0"), 0, 100_000 - frames.unwrap_or(1))?;
        Ok(Self {
            id: row.id.clone(),
            path: path.into(),
            frames,
            first,
            fps: row.value("fps").map(|v| uint("fps", v, 1, 240)).transpose()?.unwrap_or(fps),
            x: Track::from(row, "x", 0.5, -2., 3.)?,
            y: Track::from(row, "y", 0.5, -2., 3.)?,
            scale: Track::from(row, "scale", 1., 0.05, 8.)?,
        })
    }

    pub fn indices(&self) -> std::ops::Range<u32> {
        self.first..self.first + self.frames.unwrap_or(1)
    }

    fn file(&self, root: &Path, index: u32) -> PathBuf {
        let path = root.join(&self.path);
        if self.frames.is_some() {
            path.join(format!("{index:05}.png"))
        } else {
            path
        }
    }

    pub fn files<'a>(&'a self, root: &'a Path) -> impl Iterator<Item = PathBuf> + 'a {
        self.indices().map(move |i| self.file(root, i))
    }

    pub(crate) fn at(&self, root: &Path, time: f32) -> PathBuf {
        // Compare in the same precision as frame times. floor(time * fps)
        // alone can select the previous picture at an exact frame boundary.
        let fps = self.fps as f32;
        let n = (time * fps).round() as u32;
        let index = n - u32::from(time < n as f32 / fps);
        self.file(root, self.first + index.min(self.frames.unwrap_or(1) - 1))
    }

    pub fn preflight(&self, base: &Path) -> Result<()> {
        let mut bytes = 0;
        for path in self.files(base) {
            bytes += Self::file_size(&path)?;
            if bytes > MAX_PLATE_BYTES {
                return Err(format!("{}: plate exceeds 4 GiB. Trim the frame range", self.id));
            }
        }
        Ok(())
    }

    pub(crate) fn file_size(path: &Path) -> Result<u64> {
        let meta = path.metadata().map_err(|e| format!("plate {}: {e}", path.display()))?;
        if !meta.is_file() || meta.len() > MAX_PNG_BYTES {
            return Err(format!("plate {}: expected a regular PNG up to 64 MiB. Use frames=N with a directory", path.display()));
        }
        Ok(meta.len())
    }
}
