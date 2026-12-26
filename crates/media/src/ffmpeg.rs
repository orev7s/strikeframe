//! Optional codecs. Feed one video frame at a time on stdin. A temporary
//! raw PCM input avoids the need for OS-specific pipe handles or a shell.
use crate::{Spec, describe, matte, pcm};
use std::{
    env,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    process::{Child, Command, Stdio},
};
use tempfile::{NamedTempFile, TempPath, tempfile};

pub(crate) struct Ffmpeg {
    child: Child,
    errors: File,
    _audio: Option<TempPath>,
    rgb: Option<Vec<u8>>,
}

impl Ffmpeg {
    pub(crate) fn new(
        path: &Path,
        ext: &str,
        spec: Spec,
        samples: &[[f32; 2]],
    ) -> Result<Self, String> {
        if spec.fps > i32::MAX as u32 || (ext == "webm" && spec.fps > 1000) {
            return Err(format!("frame rate {} exceeds {ext} timebase", spec.fps));
        }
        let opaque = ext == "mp4";
        let program = env::var_os("FX_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let mut cmd = Command::new(&program);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            if opaque { "rgb24" } else { "rgba" },
            "-s",
            &format!("{}x{}", spec.w, spec.h),
            "-framerate",
            &spec.fps.to_string(),
            "-i",
            "pipe:0",
        ]);

        let count = spec.samples();
        let audio = if !samples.is_empty() && count > 0 {
            let mut track = NamedTempFile::new().map_err(describe)?;
            let n = (samples.len() as u64).min(count) as usize;
            pcm::write_pcm::<3>(track.as_file_mut(), &samples[..n]).map_err(describe)?;
            let track = track.into_temp_path();
            cmd.args(["-f", "s24le", "-ar", "48000", "-ac", "2", "-i"])
                .arg(&track)
                .args(["-map", "0:v:0", "-map", "1:a:0"]);
            if (n as u64) < count {
                cmd.args(["-af", &format!("apad=whole_len={count}")]);
            }
            match ext {
                "mp4" => cmd.args(["-c:a", "aac", "-b:a", "192k"]),
                "webm" => cmd.args(["-c:a", "libopus", "-b:a", "160k"]),
                _ => cmd.args(["-c:a", "pcm_s24le"]),
            };
            Some(track)
        } else {
            cmd.arg("-an");
            None
        };
        match ext {
            "mp4" => {
                let format = if spec.w.is_multiple_of(2) && spec.h.is_multiple_of(2) {
                    "yuv420p"
                } else {
                    "yuv444p"
                };
                cmd.args([
                    "-c:v",
                    "libx264",
                    "-preset",
                    "fast",
                    "-crf",
                    "16",
                    "-pix_fmt",
                    format,
                    "-movflags",
                    "+faststart",
                ]);
            }
            "webm" => {
                cmd.args([
                    "-c:v",
                    "libvpx-vp9",
                    "-crf",
                    "16",
                    "-b:v",
                    "0",
                    "-pix_fmt",
                    "yuva420p",
                    "-cpu-used",
                    "3",
                    "-row-mt",
                    "1",
                    "-auto-alt-ref",
                    "0",
                ]);
            }
            "mov" => {
                cmd.args(["-c:v", "png", "-pix_fmt", "rgba", "-compression_level", "3"]);
            }
            _ => unreachable!(),
        }
        // Capture diagnostics without filling a stderr pipe while Rust writes
        // stdin. Read only the last few KiB if the encoder exits unsuccessfully.
        let errors = tempfile().map_err(describe)?;
        let child = cmd.args(["-threads", "4", "-fps_mode", "passthrough", "-f", ext]).arg(path)
            .stdin(Stdio::piped()).stdout(Stdio::null())
            .stderr(errors.try_clone().map_err(describe)?)
            .spawn().map_err(|err| format!(
                "could not start FFmpeg ({}) for {ext}: {err}. Set FX_FFMPEG to the executable or choose AVI, APNG or GIF",
                program.to_string_lossy()
            ))?;
        Ok(Self {
            child,
            errors,
            _audio: audio,
            rgb: opaque.then(Vec::new),
        })
    }

    pub(crate) fn push(&mut self, rgba: &[u8]) -> Result<(), String> {
        let data = if let Some(rgb) = &mut self.rgb {
            matte(rgb, rgba);
            rgb.as_slice()
        } else {
            rgba
        };
        let input = self.child.stdin.as_mut().ok_or("FFmpeg input closed")?;
        if let Err(e) = input.write_all(data) {
            self.close()?;
            return Err(format!("writing video frame to FFmpeg: {e}"));
        }
        Ok(())
    }

    fn close(&mut self) -> Result<(), String> {
        drop(self.child.stdin.take());
        let status = self.child.wait().map_err(describe)?;
        if status.success() {
            return Ok(());
        }
        let mut tail = Vec::new();
        if let Ok(len) = self.errors.metadata().map(|meta| meta.len()) {
            let _ = self.errors.seek(SeekFrom::Start(len.saturating_sub(4096)));
            let _ = Read::by_ref(&mut self.errors)
                .take(4096)
                .read_to_end(&mut tail);
        }
        Err(format!(
            "FFmpeg failed ({status}): {}",
            String::from_utf8_lossy(&tail).trim()
        ))
    }

    pub(crate) fn finish(mut self) -> Result<(), String> {
        self.close()
    }
}

impl Drop for Ffmpeg {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
