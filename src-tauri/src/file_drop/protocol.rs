use serde::{Deserialize, Serialize};

pub const FILE_DROP_PORT: u16 = 45457;
pub(super) const CHUNK_SIZE: usize = 256 * 1024; // 256 KB chunks for high-speed game folder transfers

#[derive(Debug, Serialize, Deserialize)]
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
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct DropAck {
    pub(super) accepted: bool,
    #[serde(default)]
    pub(super) resume_offset: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct FolderEntryHeader {
    pub(super) rel_path: String,
    pub(super) size: u64,
}

fn default_kind() -> String {
    "file".to_string()
}

fn default_one() -> u64 {
    1
}
