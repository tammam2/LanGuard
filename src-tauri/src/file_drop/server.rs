use super::controls::upsert_transfer;
use super::helpers::{
    part_file_path, sanitize_leaf_name, sort_category_for_filename, text_preview,
};
use super::protocol::{DropAck, DropHeader, FILE_DROP_PORT};
use super::receive::{receive_folder, receive_single_file, ReceiveTarget};
use crate::models::{FileTransferProgress, PendingIncomingTransfer, UiEvent};
use crate::state::AppState;
use anyhow::Result;
use chrono::Utc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::OwnedReadHalf;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

pub fn spawn_file_drop_server(state: AppState) {
    tokio::spawn(async move {
        let listener = match TcpListener::bind(("0.0.0.0", FILE_DROP_PORT)).await {
            Ok(l) => l,
            Err(_) => return,
        };

        loop {
            let Ok((stream, addr)) = listener.accept().await else {
                continue;
            };
            let st = state.clone();
            tokio::spawn(async move {
                let _ = handle_incoming_drop(st, stream, addr.ip().to_string()).await;
            });
        }
    });
}

async fn handle_incoming_drop(
    state: AppState,
    stream: TcpStream,
    peer_ip: String,
) -> Result<()> {
    let _ = stream.set_nodelay(true);
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);

    let mut header_line = String::new();
    let n = reader.read_line(&mut header_line).await?;
    if n == 0 {
        return Ok(());
    }

    let header: DropHeader = serde_json::from_str(header_line.trim())?;
    let is_folder = header.kind == "folder";
    let is_text = header.kind == "text";
    let safe_name = if is_text {
        "Text Snippet".to_string()
    } else {
        sanitize_leaf_name(
            &header.filename,
            if is_folder { "SharedFolder" } else { "file.bin" },
        )
    };

    // Determine target base folder and check for existing .lgpart resume offset
    let settings = state.inner.read().await.settings.clone();
    let drops_root = state.effective_drops_dir().await;
    let base_dir = if !is_folder && !is_text && settings.auto_sort_subfolders {
        let sub = drops_root.join(sort_category_for_filename(&safe_name));
        let _ = std::fs::create_dir_all(&sub);
        sub
    } else {
        drops_root.clone()
    };

    let part_path = part_file_path(&base_dir, &safe_name, &header.transfer_id);
    let existing_part_len = if !is_folder && !is_text && part_path.exists() {
        let len = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
        if len <= header.size { len } else { 0 }
    } else {
        0
    };

    // Approval logic: auto-accept if retry with existing partial file, text, trusted IP, batch, or auto_all
    let accepted = if should_auto_accept(
        &state,
        &header,
        &peer_ip,
        is_text,
        &settings.receive_policy,
        existing_part_len,
    )
    .await
    {
        true
    } else {
        request_user_approval(&state, &header, &safe_name, is_folder, &peer_ip).await
    };

    let resume_offset = if accepted && !is_folder && !is_text {
        existing_part_len
    } else {
        0
    };

    if header.require_ack {
        let ack = DropAck {
            accepted,
            resume_offset,
        };
        let ack_line = format!("{}\n", serde_json::to_string(&ack)?);
        let _ = write_half.write_all(ack_line.as_bytes()).await;
        let _ = write_half.flush().await;
    }

    if !accepted {
        return Ok(());
    }

    if is_text {
        return receive_text_snippet(&state, &mut reader, &header, &peer_ip).await;
    }

    let target = ReceiveTarget {
        base_dir,
        drops_root,
        part_path,
        safe_name,
        duplicate_policy: settings.duplicate_policy,
        resume_offset,
    };

    if !is_folder {
        receive_single_file(state, reader, header, peer_ip, target).await
    } else {
        receive_folder(state, reader, header, peer_ip, target).await
    }
}

async fn should_auto_accept(
    state: &AppState,
    header: &DropHeader,
    peer_ip: &str,
    is_text: bool,
    receive_policy: &str,
    existing_part_len: u64,
) -> bool {
    if !header.require_ack || is_text || receive_policy == "auto_all" {
        return true;
    }
    if header.is_retry && existing_part_len > 0 {
        return true;
    }
    let now = Utc::now().timestamp();
    let auto_trusted_ip = {
        let map = state.auto_accept_ips.lock().await;
        map.get(peer_ip).map(|&exp| exp > now).unwrap_or(false)
    };
    if auto_trusted_ip {
        return true;
    }
    if let Some(ref bid) = header.batch_id {
        let map = state.accepted_batches.lock().await;
        map.get(bid).map(|&exp| exp > now).unwrap_or(false)
    } else {
        false
    }
}

async fn request_user_approval(
    state: &AppState,
    header: &DropHeader,
    safe_name: &str,
    is_folder: bool,
    peer_ip: &str,
) -> bool {
    let pending = PendingIncomingTransfer {
        transfer_id: header.transfer_id.clone(),
        batch_id: header.batch_id.clone(),
        batch_total: header.batch_total,
        filename: safe_name.to_string(),
        is_folder,
        total_bytes: header.size,
        file_count: header.file_count,
        sender_name: header.sender_name.clone(),
        sender_ip: peer_ip.to_string(),
    };

    let (tx, rx) = oneshot::channel();
    state
        .pending_approvals
        .lock()
        .await
        .insert(header.transfer_id.clone(), tx);
    {
        let mut s = state.inner.write().await;
        s.pending_incoming.push(pending.clone());
    }
    state.emit_ui(UiEvent::IncomingTransfer(pending));

    let decision = tokio::time::timeout(Duration::from_secs(90), rx)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false);

    state.pending_approvals.lock().await.remove(&header.transfer_id);
    let remaining_empty = {
        let mut s = state.inner.write().await;
        s.pending_incoming
            .retain(|p| p.transfer_id != header.transfer_id);
        s.pending_incoming.is_empty()
    };
    if remaining_empty {
        state.emit_ui(UiEvent::PendingCleared);
    } else {
        state.emit_ui(UiEvent::StateChanged);
    }
    decision
}

async fn receive_text_snippet(
    state: &AppState,
    reader: &mut BufReader<OwnedReadHalf>,
    header: &DropHeader,
    peer_ip: &str,
) -> Result<()> {
    let max_len = (header.size as usize).min(2 * 1024 * 1024);
    let mut buf = vec![0u8; max_len];
    reader.read_exact(&mut buf).await?;
    let text = String::from_utf8_lossy(&buf).to_string();
    let progress = FileTransferProgress {
        transfer_id: header.transfer_id.clone(),
        batch_id: header.batch_id.clone(),
        batch_total: header.batch_total,
        filename: text_preview(&text),
        is_folder: false,
        is_text: true,
        text_content: Some(text),
        files_transferred: 1,
        total_files: 1,
        peer_name: header.sender_name.clone(),
        peer_ip: peer_ip.to_string(),
        direction: "receiving".to_string(),
        bytes_transferred: max_len as u64,
        total_bytes: max_len as u64,
        speed_bps: 0,
        eta_secs: Some(0),
        status: "completed".to_string(),
        saved_path: None,
        paused: false,
        peer_paused: false,
        can_retry: false,
        source_paths: Vec::new(),
        sha256_verified: None,
    };
    upsert_transfer(state, progress).await;
    Ok(())
}
