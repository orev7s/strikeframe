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
    // Populated only for a single direct export. Sessions keep seeking live files.
    pub(crate) checksums: Vec<u32>,
}

impl Plate {
    pub(super) fn parse(row: &Row, fps: u32) -> Result<Self> {
        row.keys(&["path", "frames", "first", "fps", "x", "y", "scale"])?;
        let path = row
            .value("path")
            .ok_or("plate needs path=FILE.png or path=DIR frames=N")?;
        if path.trim().is_empty() || path.len() > 4096 {
            return Err("plate path must contain 1..4096 bytes".into());
        }
        let frames = row
            .value("frames")
            .map(|v| uint("frames", v, 1, MAX_PLATE_FRAMES))
            .transpose()?;
        if frames.is_none() && (row.value("first").is_some() || row.value("fps").is_some()) {
            return Err("plate first and fps need a directory and frames=N".into());
        }
        let first = uint(
            "first",
            row.arg("first", "0"),
            0,
            100_000 - frames.unwrap_or(1),
        )?;
        Ok(Self {
            id: row.id.clone(),
            path: path.into(),
            frames,
            first,
            fps: row
                .value("fps")
                .map(|v| uint("fps", v, 1, 240))
                .transpose()?
                .unwrap_or(fps),
            x: Track::from(row, "x", 0.5, -2., 3.)?,
            y: Track::from(row, "y", 0.5, -2., 3.)?,
            scale: Track::from(row, "scale", 1., 0.05, 8.)?,
            checksums: Vec::new(),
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

    fn offset(&self, time: f32) -> u32 {
        // Compare in the same precision as frame times. floor(time * fps)
        // alone can select the previous picture at an exact frame boundary.
        let fps = self.fps as f32;
        let n = (time * fps).round() as u32;
        let index = n - u32::from(time < n as f32 / fps);
        index.min(self.frames.unwrap_or(1) - 1)
    }

    pub(crate) fn at(&self, root: &Path, time: f32) -> (PathBuf, Option<u32>) {
        let offset = self.offset(time);
        (
            self.file(root, self.first + offset),
            self.checksums.get(offset as usize).copied(),
        )
    }

    pub fn preflight(&self, base: &Path) -> Result<()> {
        let mut bytes = 0;
        for path in self.files(base) {
            bytes += Self::file_size(&path)?;
            if bytes > MAX_PLATE_BYTES {
                return Err(format!(
                    "{}: plate exceeds 4 GiB. Trim the frame range",
                    self.id
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn file_size(path: &Path) -> Result<u64> {
        let meta = path
            .metadata()
            .map_err(|e| format!("plate {}: {e}", path.display()))?;
        if !meta.is_file() || meta.len() > MAX_PNG_BYTES {
            return Err(format!(
                "plate {}: expected a regular PNG up to 64 MiB. Use frames=N with a directory",
                path.display()
            ));
        }
        Ok(meta.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Document, Scene};

    fn compile(body: &str) -> Result<Scene> {
        let doc = Document::parse(&format!("scene test fps=60 dur=60s\n{body}"))?;
        Scene::compile(&doc, Path::new("."))
    }

    #[test]
    fn exact_and_mixed_frame_clocks() {
        let mut plate = compile("plate back path=dir frames=4096 first=23")
            .unwrap()
            .plate
            .unwrap();
        assert_eq!(plate.fps, 60);
        for fps in [1, 23, 24, 25, 29, 30, 48, 60, 119, 240] {
            plate.fps = fps;
            for n in 1..4096 {
                let t = n as f32 / fps as f32;
                assert_eq!(plate.offset(t), n);
                assert_eq!(plate.offset(t.next_down()), n - 1);
            }
            for output_fps in [23, 24, 25, 30, 48, 60, 120, 240] {
                for i in 0..60 * output_fps {
                    assert_eq!(
                        plate.offset(i as f32 / output_fps as f32),
                        (i * fps / output_fps).min(4095)
                    );
                }
            }
        }
    }

    #[test]
    fn reject_ambiguous_or_unbounded_inputs() {
        for options in [
            "",
            "path=dir frames=0",
            "path=dir frames=4097",
            "path=dir frames=2 first=99999",
            "path=dir frames=1 fps=0",
            "path=dir frames=1 fps=241",
            "path=x first=4",
            "path=x fps=24",
            "path=x scale=0",
            "path=x x=3.01",
            "path=x y=NaN",
            "path=x scale=1,9",
            "path=x x=0:1,0:.5",
            "path=x at=1s",
            "path=x\nplate other path=y",
        ] {
            assert!(
                compile(&format!("plate bg {options}")).is_err(),
                "{options}"
            );
        }
        for src in [
            "scene test bg=plate",
            "scene test bg=stage\nplate bg path=file.png",
        ] {
            assert!(Scene::compile(&Document::parse(src).unwrap(), Path::new(".")).is_err());
        }
    }
}
