use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt};

pub const FILE_DROP_PORT: u16 = 45457;
pub(super) const CHUNK_SIZE: usize = 256 * 1024; // 256 KB chunks for high-speed transfers
pub(super) const MAX_HEADER_LINE_BYTES: usize = 16_384; // 16 KB cap against memory DoS
pub(super) const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);
pub(super) const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub(super) const APPROVAL_TIMEOUT: Duration = Duration::from_secs(90);
pub(super) const ACK_TIMEOUT: Duration = Duration::from_secs(95);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct FolderManifestEntry {
    pub(super) rel_path: String,
    pub(super) size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct DropHeader {
    pub(super) transfer_id: String,
    #[serde(default)]
    pub(super) batch_id: Option<String>,
    #[serde(default)]
    pub(super) batch_total: Option<u64>,
    #[serde(default = "default_kind")]
    pub(super) kind: String, // "file" | "folder" | "text"
    pub(super) filename: String,
    pub(super) size: u64,
    #[serde(default = "default_one")]
    pub(super) file_count: u64,
    pub(super) sender_name: String,
    #[serde(default)]
    pub(super) require_ack: bool,
    #[serde(default)]
    pub(super) sha256: Option<String>,
    #[serde(default)]
    pub(super) is_retry: bool,
    #[serde(default)]
    pub(super) folder_manifest: Vec<FolderManifestEntry>,
    #[serde(default)]
    pub(super) compression: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct DropAck {
    pub(super) accepted: bool,
    #[serde(default)]
    pub(super) resume_offset: u64,
    #[serde(default)]
    pub(super) skip_files: Vec<String>,
    #[serde(default)]
    pub(super) compression: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct FolderEntryHeader {
    pub(super) rel_path: String,
    pub(super) size: u64,
    #[serde(default)]
    pub(super) compressed_size: Option<u64>,
}

fn default_kind() -> String {
    "file".to_string()
}

fn default_one() -> u64 {
    1
}

/// Read a single UTF-8 newline-terminated line with strict byte and timeout bounds.
/// Returns `Ok(None)` on clean EOF before any bytes are read.
pub(super) async fn read_bounded_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
    timeout: Duration,
) -> Result<Option<String>> {
    let mut out = Vec::new();
    let res = tokio::time::timeout(timeout, async {
        loop {
            let chunk = reader.fill_buf().await?;
            if chunk.is_empty() {
                if out.is_empty() {
                    return Ok::<Option<Vec<u8>>, anyhow::Error>(None);
                }
                return Ok(Some(out));
            }
            if let Some(pos) = chunk.iter().position(|&b| b == b'\n') {
                let take = pos + 1;
                if out.len() + take > max_bytes {
                    return Err(anyhow!("Header line exceeded {} bytes", max_bytes));
                }
                out.extend_from_slice(&chunk[..take]);
                reader.consume(take);
                return Ok(Some(out));
            }
            let len = chunk.len();
            if out.len() + len > max_bytes {
                return Err(anyhow!("Header line exceeded {} bytes", max_bytes));
            }
            out.extend_from_slice(chunk);
            reader.consume(len);
        }
    })
    .await;

    match res {
        Ok(Ok(Some(bytes))) => {
            let s = String::from_utf8(bytes)
                .map_err(|e| anyhow!("Invalid UTF-8 in protocol line: {}", e))?;
            Ok(Some(s))
        }
        Ok(Ok(None)) => Ok(None),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(anyhow!("Timed out reading protocol line")),
    }
}
