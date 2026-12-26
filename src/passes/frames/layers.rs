//! One checkpoint covers all three EXRs. Slot is progress in request order,
//! index is the actual filename number (possibly a nonzero range start).
use super::{Job, Result, Spool, Step, disk};
use crate::cli::layers::{Export, Frame, PLANES};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, io, path::PathBuf};
use strikeframe::render::HdrRenderer;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Triplet {
    stamp: u32,
    slot: u32,
    index: u32,
    time_bits: u32,
    peak_bits: u32,
    crc: [u32; 3],
}

impl Triplet {
    fn checksum(&self) -> Result<u32> {
        Ok(crc32fast::hash(&serde_json::to_vec(self)?))
    }
}

impl Spool {
    fn marker(&self, slot: u32) -> PathBuf {
        self.dir.join(format!("{slot:05}.crc"))
    }

    fn triplet(&self, slot: u32) -> Result<Triplet> {
        let path = self.marker(slot);
        let file = disk::file(&path)?;
        if file.metadata()?.len() > 256 {
            return Err("oversized HDR frame marker".into());
        }
        let (record, checksum): (Triplet, u32) = serde_json::from_reader(io::BufReader::new(file))?;
        if record.stamp != self.stamp || record.slot != slot || record.checksum()? != checksum {
            return Err(format!("{}: wrong HDR frame marker", path.display()).into());
        }
        Ok(record)
    }

    pub(super) fn saved_triplet(&self, slot: u32) -> bool {
        self.triplet(slot).is_ok()
    }

    fn layers(
        &self,
        slot: u32,
        frame: &Frame,
        renderer: &mut HdrRenderer<'_>,
    ) -> Result<(f32, bool)> {
        // Keep spool data and markers in the same directory for one sync.
        let paths = PLANES.map(|plane| self.dir.join(format!("{slot:05}.{plane}.exr")));
        let saved = self.triplet(slot).ok().filter(|m| {
            m.index == frame.index
                && m.time_bits == frame.time.to_bits()
                && f32::from_bits(m.peak_bits).is_finite()
                && paths
                    .iter()
                    .zip(m.crc)
                    .all(|(p, crc)| disk::verify(p, crc).is_ok())
        });
        let reused = saved.is_some();
        let peak = if let Some(m) = saved {
            f32::from_bits(m.peak_bits)
        } else {
            // Only replace a spool entry by rename. It could have other hard
            // links, even if damaged. Never open it for truncation.
            let peak = frame.render(renderer)?;
            let mut crc = [0; 3];
            for ((src, dest), hash) in frame.paths.iter().zip(&paths).zip(&mut crc) {
                disk::file(src)?.sync_all()?;
                *hash = disk::checksum(src)?;
                fs::rename(src, dest)?;
            }
            let record = Triplet {
                stamp: self.stamp,
                slot,
                index: frame.index,
                time_bits: frame.time.to_bits(),
                peak_bits: peak.to_bits(),
                crc,
            };
            disk::write_json(&self.marker(slot), &(&record, record.checksum()?))?;
            peak
        };
        // The command directory stays private until receipt publication.
        for (src, dest) in paths.iter().zip(&frame.paths) {
            if fs::hard_link(src, dest).is_err() {
                io::copy(&mut disk::file(src)?, &mut fs::File::create_new(dest)?)?;
            }
        }
        Ok((peak, reused))
    }
}

impl Job {
    pub(in crate::passes) fn export_layers(
        &mut self,
        step: &Step,
        export: Export,
    ) -> Result<Option<Value>> {
        let count = export.count();
        let spool = Spool::open(self, &export.scene, step)?;
        let mut renderer = export.begin()?;
        let mut peaks = Vec::with_capacity(count as usize);
        let stats = self.checkpoint(&spool, count, |slot| {
            let (peak, reused) = spool.layers(slot, &export.frame(slot), &mut renderer)?;
            peaks.push(peak);
            Ok(reused)
        })?;
        let Some(stats) = stats else { return Ok(None) };
        drop(renderer);
        Ok(Some(stats.report(export.finish(&peaks)?)))
    }
}
