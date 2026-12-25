//! Rendered speech audio: 24 kHz mono 16-bit little-endian PCM, cached as Ogg Opus and served
//! as that or as WAV, with a duration and 64 waveform peaks computed the same way for every
//! render.

use std::io::Cursor;

use anyhow::{Context as _, ensure};
use ogg::{PacketReader, PacketWriteEndInfo, PacketWriter};

/// Sample rate of rendered speech (what Deepgram's Voice Agent returns for `linear16`).
pub const SAMPLE_RATE: u32 = 24_000;
/// Bytes per sample (16-bit mono).
const BYTES_PER_SAMPLE: u32 = 2;
/// Length of the canonical WAV header.
pub const WAV_HEADER_BYTES: usize = 44;
/// How many peaks describe one rendering's waveform.
pub const PEAK_COUNT: usize = 64;

/// A canonical PCM WAV file around raw 16-bit mono PCM. An odd trailing byte (half a
/// sample) is dropped.
#[must_use]
pub fn wav_from_pcm(pcm: &[u8]) -> Vec<u8> {
    let data = &pcm[..pcm.len() - pcm.len() % 2];
    let mut wav = Vec::with_capacity(WAV_HEADER_BYTES + data.len());
    wav.extend_from_slice(&wav_header(data.len()));
    wav.extend_from_slice(data);
    wav
}

/// [`wav_from_pcm`] that reuses the PCM's own buffer: the header is written in front of the
/// samples instead of copying them, so a long rendering is held in memory once, not twice.
#[must_use]
pub fn wav_from_pcm_buffer(mut pcm: Vec<u8>) -> Vec<u8> {
    pcm.truncate(pcm.len() - pcm.len() % 2);
    let header = wav_header(pcm.len());
    pcm.splice(0..0, header);
    pcm
}

fn wav_header(data_bytes: usize) -> [u8; WAV_HEADER_BYTES] {
    let data_length = u32::try_from(data_bytes).unwrap_or(u32::MAX - 36);
    let mut wav = Vec::with_capacity(WAV_HEADER_BYTES);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_length).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1_u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * BYTES_PER_SAMPLE).to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16_u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_length.to_le_bytes());
    let mut header = [0; WAV_HEADER_BYTES];
    header.copy_from_slice(&wav);
    header
}

/// Opus bits per second: speech at this rate is hard to tell from its PCM (384 kbit/s).
const OPUS_BITRATE: i32 = 32_000;
/// Samples in one 20 ms Opus frame.
const OPUS_FRAME: usize = 480;
/// Ogg Opus counts time at 48 kHz whatever the audio's own rate is (RFC 7845).
const GRANULES_PER_SAMPLE: u64 = 2;
/// A page a second, so a player starts and seeks without reading far.
const FRAMES_PER_PAGE: usize = 50;

/// Raw 16-bit mono PCM as an Ogg Opus file (RFC 7845).
///
/// # Errors
/// Encoder failures, and PCM without a single sample.
pub fn opus_from_pcm(pcm: &[u8]) -> anyhow::Result<Vec<u8>> {
    let samples: Vec<i16> = pcm
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
        .collect();
    ensure!(!samples.is_empty(), "there is no audio to encode");
    let mut encoder =
        opus::Encoder::new(SAMPLE_RATE, opus::Channels::Mono, opus::Application::Audio)?;
    encoder.set_bitrate(opus::Bitrate::Bits(OPUS_BITRATE))?;
    // The encoder's delay: a decoder drops this many samples, so as many follow the last one.
    let delay = usize::try_from(encoder.get_lookahead()?)?;
    let skip = u16::try_from(delay)? * u16::try_from(GRANULES_PER_SAMPLE)?;

    let mut head = b"OpusHead\x01\x01".to_vec(); // version 1, one channel
    head.extend_from_slice(&skip.to_le_bytes());
    head.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    head.extend_from_slice(&[0, 0, 0]); // no gain, mono mapping
    let mut tags = b"OpusTags".to_vec();
    tags.extend_from_slice(&2_u32.to_le_bytes());
    tags.extend_from_slice(b"dm");
    tags.extend_from_slice(&0_u32.to_le_bytes());

    let mut file = Vec::new();
    let mut writer = PacketWriter::new(&mut file);
    writer.write_packet(head, 1, PacketWriteEndInfo::EndPage, 0)?;
    writer.write_packet(tags, 1, PacketWriteEndInfo::EndPage, 0)?;
    let end = samples.len() + delay;
    let frames = end.div_ceil(OPUS_FRAME);
    let mut frame = [0_i16; OPUS_FRAME];
    for index in 0..frames {
        let start = index * OPUS_FRAME;
        let audio = samples.get(start..).unwrap_or_default();
        let filled = audio.len().min(OPUS_FRAME);
        frame[..filled].copy_from_slice(&audio[..filled]);
        frame[filled..].fill(0);
        let place = if index + 1 == frames {
            PacketWriteEndInfo::EndStream
        } else if (index + 1) % FRAMES_PER_PAGE == 0 {
            PacketWriteEndInfo::EndPage
        } else {
            PacketWriteEndInfo::NormalPacket
        };
        // The last position says where the audio ends inside the last frame.
        let position = u64::try_from((start + OPUS_FRAME).min(end))? * GRANULES_PER_SAMPLE;
        writer.write_packet(encoder.encode_vec(&frame, 4_000)?, 1, place, position)?;
    }
    drop(writer);
    Ok(file)
}

/// The WAV of an Ogg Opus file made by [`opus_from_pcm`], with exactly as many samples as the
/// PCM it was made from.
///
/// # Errors
/// Anything that is not such a file.
pub fn wav_from_opus(file: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut reader = PacketReader::new(Cursor::new(file));
    let head = reader.read_packet_expected()?.data;
    ensure!(head.starts_with(b"OpusHead"), "not an Ogg Opus file");
    let skip = head.get(10..12).context("the Opus header is cut short")?;
    let delay = usize::from(u16::from_le_bytes([skip[0], skip[1]])) / 2;
    reader.read_packet_expected()?; // the tags
    let mut decoder = opus::Decoder::new(SAMPLE_RATE, opus::Channels::Mono)?;
    let mut frame = [0_i16; OPUS_FRAME];
    let mut pcm = Vec::new();
    let mut end = 0;
    while let Some(packet) = reader.read_packet()? {
        let samples = decoder.decode(&packet.data, &mut frame, false)?;
        for sample in &frame[..samples] {
            pcm.extend_from_slice(&sample.to_le_bytes());
        }
        end = usize::try_from(packet.absgp_page() / GRANULES_PER_SAMPLE)?;
    }
    pcm.truncate(end * 2);
    pcm.drain(..(delay * 2).min(pcm.len()));
    Ok(wav_from_pcm_buffer(pcm))
}

/// Milliseconds of audio in raw PCM, rounded to the nearest millisecond.
#[must_use]
pub fn duration_milliseconds(pcm_bytes: usize) -> u32 {
    let samples = u64::try_from(pcm_bytes / 2).unwrap_or(u64::MAX);
    let milliseconds = (samples * 1_000 + u64::from(SAMPLE_RATE) / 2) / u64::from(SAMPLE_RATE);
    u32::try_from(milliseconds).unwrap_or(u32::MAX)
}

/// 64 values from 0 to 100: the RMS loudness of 64 equal windows of the PCM, relative to
/// the loudest window (silence is all zeros). Shorter audio than 64 samples pads with zeros.
#[must_use]
pub fn peaks(pcm: &[u8]) -> Vec<i16> {
    let samples: Vec<f64> = pcm
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f64::from(i16::from_le_bytes(*pair)))
        .collect();
    let mut rms = vec![0.0_f64; PEAK_COUNT];
    if !samples.is_empty() {
        let window = samples.len().div_ceil(PEAK_COUNT);
        for (index, chunk) in samples.chunks(window).enumerate().take(PEAK_COUNT) {
            let energy: f64 = chunk.iter().map(|sample| sample * sample).sum();
            #[allow(
                clippy::cast_precision_loss,
                reason = "a window holds at most a few million samples"
            )]
            let mean = energy / chunk.len() as f64;
            rms[index] = mean.sqrt();
        }
    }
    let loudest = rms.iter().copied().fold(0.0_f64, f64::max);
    rms.into_iter()
        .map(|value| {
            if loudest < 1.0 {
                0
            } else {
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "the value is clamped to 0..=100 first"
                )]
                let peak = (value / loudest * 100.0).round().clamp(0.0, 100.0) as i16;
                peak
            }
        })
        .collect()
}

/// Whether `bytes` start like a canonical WAV of rendered speech (what DM stores).
#[must_use]
pub fn is_wav(bytes: &[u8]) -> bool {
    bytes.len() >= WAV_HEADER_BYTES && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE"
}

#[cfg(test)]
mod tests {
    use super::{
        PEAK_COUNT, duration_milliseconds, is_wav, opus_from_pcm, peaks, wav_from_opus,
        wav_from_pcm, wav_from_pcm_buffer,
    };

    #[test]
    fn opus_is_a_tenth_of_the_wav_and_decodes_to_the_same_length_and_sound() -> anyhow::Result<()> {
        // 3 s and a bit of a 220 Hz tone, so the last frame is only partly audio.
        let samples: Vec<i16> = (0..72_345)
            .map(|index| {
                let phase = f64::from(index) * 220.0 * std::f64::consts::TAU / 24_000.0;
                #[allow(clippy::cast_possible_truncation, reason = "at most 8,000")]
                let sample = (phase.sin() * 8_000.0) as i16;
                sample
            })
            .collect();
        let pcm: Vec<u8> = samples.iter().flat_map(|one| one.to_le_bytes()).collect();
        let opus = opus_from_pcm(&pcm)?;
        assert!(opus.starts_with(b"OggS"));
        assert!(
            opus.len() * 10 < pcm.len(),
            "{} of {}",
            opus.len(),
            pcm.len()
        );
        let wav = wav_from_opus(&opus)?;
        assert_eq!(wav.len(), 44 + pcm.len());
        // In step with the original: the encoder's delay is really taken off.
        let (mut error, mut power) = (0.0, 0.0);
        for (was, now) in samples.iter().zip(wav[44..].as_chunks::<2>().0) {
            let (was, now) = (f64::from(*was), f64::from(i16::from_le_bytes(*now)));
            error += (was - now).powi(2);
            power += was.powi(2);
        }
        assert!(error < power / 20.0, "error {error} of {power}");
        assert!(opus_from_pcm(&[]).is_err());
        assert!(wav_from_opus(&wav).is_err());
        Ok(())
    }

    fn tone(samples: usize, amplitude: i16) -> Vec<u8> {
        (0..samples)
            .flat_map(|index| {
                let value = if index % 2 == 0 {
                    amplitude
                } else {
                    -amplitude
                };
                value.to_le_bytes()
            })
            .collect()
    }

    #[test]
    fn wav_headers_describe_24khz_mono_16_bit_pcm() {
        let pcm = tone(24_000, 1_000);
        let wav = wav_from_pcm(&pcm);
        assert!(is_wav(&wav));
        assert_eq!(wav.len(), 44 + pcm.len());
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(
            u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]),
            24_000
        );
        assert_eq!(
            u32::from_le_bytes([wav[28], wav[29], wav[30], wav[31]]),
            48_000
        );
        assert_eq!(u16::from_le_bytes([wav[34], wav[35]]), 16);
        assert_eq!(
            u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]),
            u32::try_from(pcm.len()).unwrap_or_default()
        );
        assert_eq!(
            wav_from_pcm_buffer(pcm.clone()),
            wav,
            "the same file, built in the PCM's own buffer"
        );
        assert_eq!(wav_from_pcm_buffer(vec![1, 2, 3]).len(), 46);
        assert_eq!(
            wav_from_pcm(&[1, 2, 3]).len(),
            46,
            "half a sample is dropped"
        );
    }

    #[test]
    fn durations_come_from_the_sample_count() {
        assert_eq!(duration_milliseconds(48_000), 1_000);
        assert_eq!(duration_milliseconds(218_880), 4_560);
        assert_eq!(duration_milliseconds(0), 0);
        assert_eq!(duration_milliseconds(1), 0);
    }

    #[test]
    fn peaks_are_64_relative_rms_values() {
        let mut pcm = tone(6_400, 100);
        pcm.extend(tone(6_400, 10_000));
        let values = peaks(&pcm);
        assert_eq!(values.len(), PEAK_COUNT);
        assert_eq!(values[63], 100, "the loudest window is 100");
        assert_eq!(values[0], 1, "a quiet window is small");
        assert!(values.iter().all(|value| (0..=100).contains(value)));
        assert_eq!(peaks(&[]), vec![0; 64]);
        assert_eq!(peaks(&tone(10, 0)), vec![0; 64], "silence is all zeros");
        assert_eq!(peaks(&tone(3, 500)).len(), 64);
    }
}
