//! Classic RIFF AVI. One independent JPEG per video chunk followed by the
//! corresponding stereo sample interval. idx1 offsets start at "movi" itself.
use crate::{
    Spec, matte,
    pcm::{self, RATE, boundary},
};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use std::{
    fs::File,
    io::{self, BufWriter, Read, Seek, Write},
};
use tempfile::{SpooledTempFile, spooled_tempfile};

const LIMIT: &str = "AVI exceeds the classic RIFF 4 GiB limit";
const FRAME_BYTES: u32 = 4; // two signed 16-bit channels
const MJPG: u32 = u32::from_le_bytes(*b"MJPG");

pub(crate) struct Avi {
    spec: Spec,
    sink: Sink,
    audio: Option<SpooledTempFile>,
    audio_len: u32,
    rgb: Vec<u8>,
    jpeg: Vec<u8>,
    peak: u32,
}

struct Sink {
    file: BufWriter<File>,
    index: SpooledTempFile,
    movi_size: u32,
    index_size: u32,
}

impl Sink {
    fn packet(&mut self, id: &[u8; 4], data: impl Read, size: u32) -> io::Result<()> {
        let padded = u64::from(size) + u64::from(size & 1);
        let movi = u64::from(self.movi_size) + 8 + padded;
        let index = u64::from(self.index_size) + 16;
        if movi + index > u64::from(u32::MAX) {
            return Err(io::Error::other(LIMIT));
        }

        self.index.write_all(id)?;
        self.index.write_all(&0x10_u32.to_le_bytes())?; // independently seekable
        self.index.write_all(&self.movi_size.to_le_bytes())?;
        self.index.write_all(&size.to_le_bytes())?;
        self.file.write_all(id)?;
        self.file.write_all(&size.to_le_bytes())?;
        if io::copy(&mut data.take(u64::from(size)), &mut self.file)? != u64::from(size) {
            return Err(io::Error::other("incomplete AVI packet"));
        }
        if size & 1 != 0 {
            self.file.write_all(&[0])?;
        }
        self.movi_size = movi as u32;
        self.index_size = index as u32;
        Ok(())
    }
}

impl Avi {
    pub(crate) fn new(file: File, spec: Spec, audio: &[[f32; 2]]) -> io::Result<Self> {
        if spec.w.max(spec.h) > i16::MAX as u32 {
            return Err(io::Error::other("AVI width and height must be <= 32767"));
        }
        let count = if audio.is_empty() { 0 } else { spec.samples() };
        if count * u64::from(FRAME_BYTES) + u64::from(spec.frames) * 24 > u64::from(u32::MAX) {
            return Err(io::Error::other(LIMIT));
        }
        let track = if count > 0 {
            // Spool longer soundtracks and indexes to disk. Never allocate a
            // silence buffer for a short input or retain caller-owned frames.
            let mut track = spooled_tempfile(1024 * 1024);
            pcm::write_pcm::<2>(&mut track, &audio[..audio.len().min(count as usize)])?;
            track.rewind()?;
            Some(track)
        } else {
            None
        };
        let mut avi = Self {
            spec,
            sink: Sink {
                file: BufWriter::new(file),
                index: spooled_tempfile(64 * 1024),
                movi_size: 4,
                index_size: 0,
            },
            audio: track,
            audio_len: count as u32,
            rgb: Vec::new(),
            jpeg: Vec::new(),
            peak: 0,
        };
        avi.sink.file.write_all(&avi.header()?)?;
        Ok(avi)
    }

    pub(crate) fn push(&mut self, frame: u32, rgba: &[u8]) -> io::Result<()> {
        matte(&mut self.rgb, rgba);
        self.jpeg.clear();
        let mut encoder = Encoder::new(&mut self.jpeg, 95);
        encoder.set_sampling_factor(SamplingFactor::F_1_1);
        encoder
            .encode(
                &self.rgb,
                self.spec.w as u16,
                self.spec.h as u16,
                ColorType::Rgb,
            )
            .map_err(io::Error::other)?;
        let size = u32::try_from(self.jpeg.len()).map_err(|_| io::Error::other(LIMIT))?;
        self.peak = self.peak.max(size);
        self.sink.packet(b"00dc", &self.jpeg[..], size)?;
        if let Some(audio) = &mut self.audio {
            let at = |i| boundary(i, RATE, self.spec.fps);
            let len = (at(frame + 1) - at(frame)) as u32 * FRAME_BYTES;
            if len != 0 {
                self.sink.packet(b"01wb", audio.chain(io::repeat(0)), len)?;
            }
        }
        Ok(())
    }

    pub(crate) fn finish(mut self) -> io::Result<()> {
        let header = self.header()?;
        let sink = &mut self.sink;
        sink.index.rewind()?;
        sink.file.write_all(b"idx1")?;
        sink.file.write_all(&sink.index_size.to_le_bytes())?;
        io::copy(&mut sink.index, &mut sink.file)?;
        sink.file.rewind()?;
        sink.file.write_all(&header)?;
        sink.file.flush()
    }

    fn header(&self) -> io::Result<Vec<u8>> {
        let Spec { w, h, fps, frames } = self.spec;
        let mut video = Vec::new();
        let mut streams = Vec::new();
        let have_audio = self.audio.is_some();
        let audio_rate = if have_audio { RATE * FRAME_BYTES } else { 0 };
        let audio_buf = if have_audio {
            RATE.div_ceil(fps) * FRAME_BYTES
        } else {
            0
        };

        // AVIMAINHEADER, then one AVISTREAMHEADER and format per stream.
        fields(
            &mut streams,
            b"avih",
            &[
                boundary(1, 1_000_000, fps).max(1) as u32,
                self.peak.saturating_mul(fps).saturating_add(audio_rate),
                0,
                if have_audio { 0x110 } else { 0x10 },
                frames,
                0,
                1 + u32::from(have_audio),
                self.peak.max(audio_buf),
                w,
                h,
                0,
                0,
                0,
                0,
            ],
        );
        fields(
            &mut video,
            b"strh",
            &[
                u32::from_le_bytes(*b"vids"),
                MJPG,
                0,
                0,
                0,
                1,
                fps,
                0,
                frames,
                self.peak,
                u32::MAX,
                0,
                0,
                w | (h << 16),
            ],
        );
        fields(
            &mut video,
            b"strf",
            &[
                40,
                w,
                h,
                1 | (24 << 16),
                MJPG,
                (3 * w).next_multiple_of(4) * h,
                0,
                0,
                0,
                0,
            ],
        );
        list(&mut streams, b"strl", &video);
        if have_audio {
            let mut track = Vec::new();
            fields(
                &mut track,
                b"strh",
                &[
                    u32::from_le_bytes(*b"auds"),
                    0,
                    0,
                    0,
                    0,
                    FRAME_BYTES,
                    audio_rate,
                    0,
                    self.audio_len,
                    audio_buf,
                    u32::MAX,
                    FRAME_BYTES,
                    0,
                    0,
                ],
            );
            fields(
                &mut track,
                b"strf",
                &[1 | (2 << 16), RATE, audio_rate, FRAME_BYTES | (16 << 16)],
            );
            list(&mut streams, b"strl", &track);
        }
        let mut bytes = b"RIFF\0\0\0\0AVI ".to_vec();
        list(&mut bytes, b"hdrl", &streams);
        bytes.extend(b"LIST");
        bytes.extend(self.sink.movi_size.to_le_bytes());
        // RIFF excludes its first eight bytes. idx1 contributes an eight-byte header.
        let size = (bytes.len() as u32)
            .checked_add(self.sink.movi_size)
            .and_then(|size| size.checked_add(self.sink.index_size))
            .ok_or_else(|| io::Error::other(LIMIT))?;
        bytes[4..8].copy_from_slice(&size.to_le_bytes());
        bytes.extend(b"movi");
        Ok(bytes)
    }
}

fn fields(out: &mut Vec<u8>, id: &[u8; 4], values: &[u32]) {
    out.extend(id);
    out.extend((values.len() as u32 * 4).to_le_bytes());
    for value in values {
        out.extend(value.to_le_bytes());
    }
}

fn list(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend(b"LIST");
    out.extend((4 + data.len() as u32).to_le_bytes());
    out.extend(kind);
    out.extend(data);
}
