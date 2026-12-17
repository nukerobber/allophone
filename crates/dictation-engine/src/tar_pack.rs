use anyhow::{anyhow, Result};
use serde::Serialize;

#[derive(Debug, Serialize)]
struct ManifestEntry<'a> {
    phrase_id: &'a str,
    audio: String,
    text: &'a str,
}

/// Pack recorded dictation clips `(phrase_id, text, wav_bytes)` and a JSON `manifest.json`
/// into a standard POSIX ustar `.tar` archive readable directly by Python's `tarfile`.
pub fn build_dataset_tar(clips: &[(String, String, Vec<u8>)]) -> Result<Vec<u8>> {
    if clips.is_empty() {
        return Err(anyhow!("Cannot package an empty dictation dataset"));
    }

    let mut manifest = Vec::with_capacity(clips.len());
    for (phrase_id, text, _) in clips {
        manifest.push(ManifestEntry {
            phrase_id,
            audio: format!("clips/{phrase_id}.wav"),
            text,
        });
    }
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;

    let mut archive = Vec::new();
    append_tar_entry(&mut archive, "manifest.json", &manifest_bytes)?;
    for (phrase_id, _, wav_bytes) in clips {
        append_tar_entry(&mut archive, &format!("clips/{phrase_id}.wav"), wav_bytes)?;
    }

    // Standard TAR end-of-archive marker: two 512-byte zero blocks.
    archive.extend_from_slice(&[0_u8; 1024]);
    Ok(archive)
}

fn append_tar_entry(out: &mut Vec<u8>, name: &str, data: &[u8]) -> Result<()> {
    if name.len() > 99 {
        return Err(anyhow!("TAR entry path exceeds 99 characters: {name}"));
    }

    let mut header = [0_u8; 512];
    header[..name.len()].copy_from_slice(name.as_bytes());
    write_octal(&mut header[100..108], 0o644);
    write_octal(&mut header[108..116], 0);
    write_octal(&mut header[116..124], 0);
    write_octal(&mut header[124..136], data.len() as u64);
    write_octal(&mut header[136..148], 0);

    // Fill checksum field with ASCII spaces while computing header checksum.
    header[148..156].fill(b' ');
    header[156] = b'0'; // regular file
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");

    let checksum: u32 = header.iter().map(|&b| b as u32).sum();
    let chk_str = format!("{checksum:06o}\0 ");
    header[148..156].copy_from_slice(chk_str.as_bytes());

    out.extend_from_slice(&header);
    out.extend_from_slice(data);

    let remainder = data.len() % 512;
    if remainder != 0 {
        out.resize(out.len() + (512 - remainder), 0);
    }
    Ok(())
}

fn write_octal(slot: &mut [u8], value: u64) {
    let width = slot.len() - 1;
    let formatted = format!("{value:0width$o}");
    let bytes = formatted.as_bytes();
    let start = bytes.len().saturating_sub(width);
    slot[..width].copy_from_slice(&bytes[start..]);
    slot[width] = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_512_aligned_ustar_archive() {
        let clips = vec![(
            "phr-01".to_string(),
            "Hello world".to_string(),
            vec![1, 2, 3, 4, 5],
        )];
        let tar = build_dataset_tar(&clips).unwrap();
        assert_eq!(tar.len() % 512, 0);
        assert!(tar.starts_with(b"manifest.json\0"));
        assert_eq!(&tar[257..262], b"ustar");
    }
}
