//! Small command-line front end, roughly libgsm's `toast` / `untoast`.
//!
//! ```text
//! gsmcli encode <in.wav|in.raw> <out.gsm|out.wav>   # out.wav = WAVE_FORMAT_GSM610
//! gsmcli decode <in.gsm|in.wav> <out.wav|out.raw>
//! ```
//!
//! Input audio must be 16-bit mono PCM at 8 kHz (`.wav`, or headerless
//! `.raw` in little endian). `.gsm` files are raw 33-byte libgsm frames, the
//! same format `toast` writes. A `.wav` output from `encode` uses the
//! Microsoft GSM 6.10 packing (WAV49) that most players understand.

use std::error::Error;
use std::fs;
use std::path::Path;

use gsm610::{Decoder, Encoder, FRAME_BYTES, FRAME_SAMPLES, WAV49_BYTES, WAV49_SAMPLES};

type Res<T> = Result<T, Box<dyn Error>>;

const FMT_PCM: u16 = 1;
const FMT_GSM610: u16 = 0x31;

fn ext(p: &str) -> String {
    Path::new(p)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

struct Wav<'a> {
    format: u16,
    channels: u16,
    rate: u32,
    bits: u16,
    data: &'a [u8],
}

fn parse_wav(b: &[u8]) -> Res<Wav<'_>> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file".into());
    }
    let (mut fmt, mut data) = (None, None);
    let mut pos = 12;
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let len = u32::from_le_bytes(b[pos + 4..pos + 8].try_into()?) as usize;
        let body = &b[pos + 8..(pos + 8 + len).min(b.len())];
        match id {
            b"fmt " if body.len() >= 16 => fmt = Some(body),
            b"data" => data = Some(body),
            _ => {}
        }
        pos += 8 + len + (len & 1);
    }
    let fmt = fmt.ok_or("missing fmt chunk")?;
    let u16le = |o: usize| u16::from_le_bytes([fmt[o], fmt[o + 1]]);
    Ok(Wav {
        format: u16le(0),
        channels: u16le(2),
        rate: u32::from_le_bytes(fmt[4..8].try_into()?),
        bits: u16le(14),
        data: data.ok_or("missing data chunk")?,
    })
}

fn riff(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut body = b"WAVE".to_vec();
    for (id, c) in chunks {
        body.extend_from_slice(*id);
        body.extend_from_slice(&(c.len() as u32).to_le_bytes());
        body.extend_from_slice(c);
        if c.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

fn pcm_wav(samples: &[i16]) -> Vec<u8> {
    let mut fmt = Vec::new();
    fmt.extend_from_slice(&FMT_PCM.to_le_bytes());
    fmt.extend_from_slice(&1u16.to_le_bytes());
    fmt.extend_from_slice(&8000u32.to_le_bytes());
    fmt.extend_from_slice(&16000u32.to_le_bytes());
    fmt.extend_from_slice(&2u16.to_le_bytes());
    fmt.extend_from_slice(&16u16.to_le_bytes());
    let data = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    riff(&[(b"fmt ", fmt), (b"data", data)])
}

fn gsm610_wav(blocks: &[u8], n_samples: u32) -> Vec<u8> {
    let mut fmt = Vec::new();
    fmt.extend_from_slice(&FMT_GSM610.to_le_bytes());
    fmt.extend_from_slice(&1u16.to_le_bytes()); // channels
    fmt.extend_from_slice(&8000u32.to_le_bytes()); // sample rate
    fmt.extend_from_slice(&1625u32.to_le_bytes()); // avg bytes/s
    fmt.extend_from_slice(&(WAV49_BYTES as u16).to_le_bytes()); // block align
    fmt.extend_from_slice(&0u16.to_le_bytes()); // bits per sample
    fmt.extend_from_slice(&2u16.to_le_bytes()); // cbSize
    fmt.extend_from_slice(&(WAV49_SAMPLES as u16).to_le_bytes()); // samples per block
    riff(&[
        (b"fmt ", fmt),
        (b"fact", n_samples.to_le_bytes().to_vec()),
        (b"data", blocks.to_vec()),
    ])
}

fn read_pcm(path: &str) -> Res<Vec<i16>> {
    let bytes = fs::read(path)?;
    let raw: &[u8] = if ext(path) == "wav" {
        let w = parse_wav(&bytes)?;
        if w.format != FMT_PCM || w.channels != 1 || w.bits != 16 || w.rate != 8000 {
            return Err(format!(
                "{path}: need 16-bit mono PCM at 8000 Hz (got format {}, {} ch, {} bit, {} Hz)",
                w.format, w.channels, w.bits, w.rate
            )
            .into());
        }
        w.data
    } else {
        &bytes
    };
    Ok(raw
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]))
        .collect())
}

fn encode(input: &str, output: &str) -> Res<()> {
    let mut pcm = read_pcm(input)?;
    let n = pcm.len();
    let mut enc = Encoder::new();
    if ext(output) == "wav" {
        pcm.resize(n.div_ceil(WAV49_SAMPLES) * WAV49_SAMPLES, 0);
        let mut out = Vec::new();
        for block in pcm.chunks_exact(WAV49_SAMPLES) {
            out.extend_from_slice(&enc.encode_wav49(block.try_into()?));
        }
        fs::write(output, gsm610_wav(&out, n as u32))?;
    } else {
        pcm.resize(n.div_ceil(FRAME_SAMPLES) * FRAME_SAMPLES, 0);
        let mut out = Vec::new();
        for frame in pcm.chunks_exact(FRAME_SAMPLES) {
            out.extend_from_slice(&enc.encode(frame.try_into()?));
        }
        fs::write(output, out)?;
    }
    eprintln!("encoded {n} samples ({:.2} s)", n as f64 / 8000.0);
    Ok(())
}

fn decode(input: &str, output: &str) -> Res<()> {
    let bytes = fs::read(input)?;
    let mut dec = Decoder::new();
    let mut pcm = Vec::new();
    if ext(input) == "wav" {
        let w = parse_wav(&bytes)?;
        if w.format != FMT_GSM610 || w.channels != 1 {
            return Err(format!("{input}: not a mono GSM 6.10 WAV (format {})", w.format).into());
        }
        let mut buf = [0i16; WAV49_SAMPLES];
        for block in w.data.chunks_exact(WAV49_BYTES) {
            dec.decode_wav49(block.try_into()?, &mut buf);
            pcm.extend_from_slice(&buf);
        }
    } else {
        let mut buf = [0i16; FRAME_SAMPLES];
        for (i, frame) in bytes.chunks_exact(FRAME_BYTES).enumerate() {
            dec.decode(frame.try_into()?, &mut buf)
                .map_err(|e| format!("frame {i}: {e}"))?;
            pcm.extend_from_slice(&buf);
        }
    }
    if ext(output) == "wav" {
        fs::write(output, pcm_wav(&pcm))?;
    } else {
        fs::write(
            output,
            pcm.iter()
                .flat_map(|s| s.to_le_bytes())
                .collect::<Vec<u8>>(),
        )?;
    }
    eprintln!(
        "decoded {} samples ({:.2} s)",
        pcm.len(),
        pcm.len() as f64 / 8000.0
    );
    Ok(())
}

fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1..).unwrap_or_default() {
        [cmd, i, o] if cmd == "encode" => encode(i, o),
        [cmd, i, o] if cmd == "decode" => decode(i, o),
        _ => {
            eprintln!("usage: gsmcli encode <in.wav|in.raw> <out.gsm|out.wav>");
            eprintln!("       gsmcli decode <in.gsm|in.wav> <out.wav|out.raw>");
            std::process::exit(2);
        }
    }
}
