//! Stream wrappers. Every encoder is explicitly finished to propagate late errors.
use adaptive_engine::{Format, Plan};
use anyhow::{Result, bail};
use lz4_flex::frame::{FrameDecoder, FrameEncoder, FrameInfo};
use lzma_rust2::{XzOptions, XzReader, XzWriter};
use std::io::{BufReader, Read, Write};
pub fn encode(
    plan: Plan,
    w: impl Write,
    write: impl FnOnce(&mut dyn Write) -> Result<()>,
) -> Result<()> {
    match plan.format {
        Format::Gzip => {
            let mut enc = flate2::write::GzEncoder::new(w, flate2::Compression::new(plan.level));
            write(&mut enc)?;
            enc.finish()?;
        }
        Format::Lz4 => {
            let mut enc = FrameEncoder::with_frame_info(FrameInfo::new().content_checksum(true), w);
            write(&mut enc)?;
            enc.finish()?;
        }
        Format::Xz => {
            let mut opt = XzOptions::with_preset(plan.level);
            opt.lzma_options.dict_size = plan.dictionary;
            let mut enc = XzWriter::new(w, opt)?;
            write(&mut enc)?;
            enc.finish()?;
        }
        Format::TarZst => {
            let mut enc = zstd::Encoder::new(w, plan.level as i32)?;
            if plan.workers > 1 {
                enc.multithread(plan.workers as u32)?;
            }
            enc.include_checksum(true)?;
            write(&mut enc)?;
            enc.finish()?;
        }
        _ => bail!("Expected a compressed stream"),
    }
    Ok(())
}
// FrameDecoder can treat EOF at a block boundary as success. A valid frame
// must have an end marker. Translate early EOF and reject extra frames.
struct RequireData<R>(R);
impl<R: Read> Read for RequireData<R> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(b)?;
        if n == 0 && !b.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Truncated LZ4 frame",
            ));
        }
        Ok(n)
    }
}
struct SingleFrame<R: Read>(FrameDecoder<RequireData<R>>);
impl<R: Read> Read for SingleFrame<R> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(b)?;
        if n == 0 && !b.is_empty() && self.0.get_mut().0.read(&mut [0])? != 0 {
            return Err(std::io::Error::other("Extra data after LZ4 frame"));
        }
        Ok(n)
    }
}
pub fn decode<R: Read + 'static>(format: Format, source: R, mb: u64) -> Result<Box<dyn Read>> {
    let r = BufReader::with_capacity(128 * 1024, source);
    Ok(match format {
        Format::Gzip => Box::new(flate2::read::MultiGzDecoder::new(r)),
        Format::Lz4 => Box::new(SingleFrame(FrameDecoder::new(RequireData(r)))),
        Format::Xz => Box::new(XzReader::new_mem_limit(r, true, (mb * 512) as u32)),
        Format::TarZst => {
            let mut decoder = zstd::Decoder::with_buffer(r)?;
            decoder.window_log_max((mb << 18).ilog2())?;
            Box::new(decoder)
        }
        Format::Tar => Box::new(r),
        _ => bail!("Expected a stream"),
    })
}
