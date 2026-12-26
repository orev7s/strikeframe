//! Give the decoder one seekable descriptor and receive only bounded streams.
//! No input path, output path, user filter or command text goes into argv.
use std::{
    env,
    fs::File,
    io::{self, Read, Seek},
    process::{ChildStdout, Command, Stdio},
    thread,
};
use strikeframe::scene::Result;

pub(super) struct Decoder<'a> {
    pub file: File,
    pub ext: &'a str,
}

pub(super) fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(super) fn bounded(reader: &mut impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut data)
        .map_err(error)?;
    if data.len() > limit {
        return Err("FFmpeg output exceeded the expected size".into());
    }
    Ok(data)
}

impl Decoder<'_> {
    pub fn read<T>(
        &mut self,
        args: &[&str],
        read: impl FnOnce(&mut ChildStdout) -> Result<T>,
    ) -> Result<T> {
        let (format, allowed) = match self.ext {
            "mp4" | "mov" => ("mov", "mov,mp4,m4a,3gp,3g2,mj2"),
            "avi" => ("avi", "avi"),
            "webm" => ("matroska", "matroska,webm"),
            _ => return Err("unsupported movie format".into()),
        };
        let mut cmd = Command::new(env::var_os("FX_FFMPEG").unwrap_or_else(|| "ffmpeg".into()));
        // An inherited FFREPORT would write an extra, unbounded log in the cwd.
        cmd.env_remove("FFREPORT");
        cmd.args([
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            "-xerror",
            "-max_alloc",
            "134217728",
            "-threads",
            "2",
            "-filter_threads",
            "2",
            "-copyts",
            "-start_at_zero",
            "-max_pixels",
            "9000000",
            "-max_streams",
            "64",
            "-protocol_whitelist",
            "fd",
            "-format_whitelist",
            allowed,
            "-f",
            format,
        ]);
        if format == "mov" {
            cmd.args(["-enable_drefs", "0", "-use_absolute_path", "0"]);
        }
        self.file.rewind().map_err(error)?;
        let mut child = cmd.args(["-i", "fd:"]).args(args).arg("pipe:1")
            .stdin(self.file.try_clone().map_err(error)?)
            .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
            .map_err(|e| format!("cannot start FFmpeg: {e}. Set FX_FFMPEG to an executable with fd: input or import a PNG or WAV"))?;
        let mut errors = child.stderr.take().unwrap();
        // Drain even after reaching the diagnostic limit so a bad file cannot
        // deadlock a decoder that is writing to both pipes.
        let drain = thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = (&mut errors).take(4096).read_to_end(&mut bytes);
            let _ = io::copy(&mut errors, &mut io::sink());
            bytes
        });
        let result = read(&mut child.stdout.take().unwrap());
        if result.is_err() {
            let _ = child.kill();
        }
        let status = child.wait().map_err(error)?;
        let bytes = drain
            .join()
            .map_err(|_| "reading FFmpeg diagnostics failed")?;
        let value = result?;
        if !status.success() {
            let msg = String::from_utf8_lossy(&bytes);
            return Err(format!(
                "FFmpeg could not decode the selected movie ({status}). Use a self-contained video and a build with fd: input and framecrc. {}",
                msg.trim()
            ));
        }
        Ok(value)
    }
}
