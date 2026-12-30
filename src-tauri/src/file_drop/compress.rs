use anyhow::Result;
use flate2::write::{ZlibDecoder, ZlibEncoder};
use flate2::Compression;
use std::io::Write;
use std::path::Path;

pub(super) const MAX_FOLDER_ENTRY_COMPRESS_BYTES: u64 = 8 * 1024 * 1024;
pub(super) const MAX_COMPRESSED_ENTRY_READ_BYTES: u64 = 32 * 1024 * 1024;

/// Returns false for already-compressed media, archive, and package extensions.
pub(super) fn should_compress_filename(name: &str) -> bool {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    !matches!(
        ext.as_str(),
        "mp4"
            | "mkv"
            | "avi"
            | "mov"
            | "webm"
            | "zip"
            | "7z"
            | "rar"
            | "apk"
            | "apks"
            | "xapk"
            | "jpg"
            | "jpeg"
            | "png"
            | "webp"
            | "gif"
            | "mp3"
            | "ogg"
            | "flac"
            | "aac"
            | "gz"
            | "bz2"
            | "xz"
            | "zst"
            | "pak"
    )
}

pub(super) fn new_zlib_encoder() -> ZlibEncoder<Vec<u8>> {
    ZlibEncoder::new(Vec::new(), Compression::fast())
}

pub(super) fn new_zlib_decoder() -> ZlibDecoder<Vec<u8>> {
    ZlibDecoder::new(Vec::new())
}

pub(super) fn compress_bytes_zlib(data: &[u8]) -> Result<Vec<u8>> {
    let mut enc = new_zlib_encoder();
    enc.write_all(data)?;
    Ok(enc.finish()?)
}

pub(super) fn decompress_bytes_zlib(data: &[u8]) -> Result<Vec<u8>> {
    let mut dec = new_zlib_decoder();
    dec.write_all(data)?;
    Ok(dec.finish()?)
}
