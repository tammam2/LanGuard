use super::approval::resolve_incoming_approval;
use super::compress::should_compress_filename;
use super::controls::upsert_transfer;
use super::helpers::{
    collect_existing_skip_files, part_file_path, resolve_dest_path, sanitize_leaf_name,
    sort_category_for_filename, text_preview,
};
use super::protocol::{
    read_bounded_line, DropAck, DropHeader, CONNECT_TIMEOUT, FILE_DROP_PORT, HEADER_READ_TIMEOUT,
    MAX_HEADER_LINE_BYTES,
};
use super::receive::{receive_single_file, ReceiveTarget};
use super::receive_folder::receive_folder;
use crate::models::FileTransferProgress;
use crate::state::AppState;
use anyhow::{anyhow, Result};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

pub fn spawn_file_drop_server(state: AppState) {
    let plain_state = state.clone();
    tokio::spawn(async move {
        let listener = match TcpListener::bind(("0.0.0.0", FILE_DROP_PORT)).await {
            Ok(l) => l,
            Err(_) => return,
        };
        loop {
            let Ok((stream, addr)) = listener.accept().await else {
                continue;
            };
            let st = plain_state.clone();
            tokio::spawn(async move {
                let allow_plain = st.inner.read().await.settings.allow_legacy_plaintext;
                if !allow_plain {
                    return;
                }
                let _ = stream.set_nodelay(true);
                let (read_half, write_half) = stream.into_split();
                let _ =
                    handle_incoming_drop(st, read_half, write_half, addr.ip().to_string()).await;
            });
        }
    });

    if let Some(ref id) = state.tls_identity {
        if let Ok(cfg) = crate::lan_tls::build_server_config(id) {
            let acceptor = tokio_rustls::TlsAcceptor::from(cfg);
            let tls_state = state;
            tokio::spawn(async move {
                let listener =
                    match TcpListener::bind(("0.0.0.0", crate::lan_tls::TLS_DROP_PORT)).await {
                        Ok(l) => l,
                        Err(_) => return,
                    };
                loop {
                    let Ok((stream, addr)) = listener.accept().await else {
                        continue;
                    };
                    let _ = stream.set_nodelay(true);
                    let st = tls_state.clone();
                    let acc = acceptor.clone();
                    tokio::spawn(async move {
                        let Ok(Ok(tls_stream)) =
                            tokio::time::timeout(CONNECT_TIMEOUT, acc.accept(stream)).await
                        else {
                            return;
                        };
                        let (read_half, write_half) = tokio::io::split(tls_stream);
                        let _ =
                            handle_incoming_drop(st, read_half, write_half, addr.ip().to_string())
                                .await;
                    });
                }
            });
        }
    }
}

async fn send_ack<W: AsyncWrite + Unpin>(write_half: &mut W, ack: &DropAck) -> Result<()> {
    let ack_line = format!("{}\n", serde_json::to_string(ack)?);
    let _ = write_half.write_all(ack_line.as_bytes()).await;
    let _ = write_half.flush().await;
    Ok(())
}

async fn handle_incoming_drop<R, W>(
    state: AppState,
    read_half: R,
    mut write_half: W,
    peer_ip: String,
) -> Result<()>
where
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send,
{
    let mut reader = BufReader::new(read_half);
    let Some(header_line) =
        read_bounded_line(&mut reader, MAX_HEADER_LINE_BYTES, HEADER_READ_TIMEOUT).await?
    else {
        return Ok(());
    };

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

    let accepted = resolve_incoming_approval(
        &state,
        &header,
        &safe_name,
        is_folder,
        is_text,
        &peer_ip,
        &settings.receive_policy,
        existing_part_len,
    )
    .await;

    if !accepted {
        if header.require_ack {
            send_ack(
                &mut write_half,
                &DropAck {
                    accepted: false,
                    resume_offset: 0,
                    skip_files: Vec::new(),
                    compression: None,
                },
            )
            .await?;
        }
        return Ok(());
    }

    let resume_offset = if !is_folder && !is_text {
        existing_part_len
    } else {
        0
    };
    let folder_dest = if is_folder {
        if header.is_retry && drops_root.join(&safe_name).exists() {
            drops_root.join(&safe_name)
        } else {
            resolve_dest_path(&drops_root, &safe_name, &settings.duplicate_policy)
        }
    } else {
        drops_root.clone()
    };
    let skip_files = if is_folder && !header.folder_manifest.is_empty() {
        collect_existing_skip_files(&folder_dest, &header.folder_manifest)
    } else {
        Vec::new()
    };
    let use_deflate = !is_text
        && header.compression.as_deref() == Some("deflate")
        && settings.compression_mode == "auto"
        && (is_folder
            || (!header.is_retry
                && existing_part_len == 0
                && should_compress_filename(&safe_name)));

    if header.require_ack {
        send_ack(
            &mut write_half,
            &DropAck {
                accepted: true,
                resume_offset,
                skip_files: skip_files.clone(),
                compression: use_deflate.then(|| "deflate".to_string()),
            },
        )
        .await?;
    }

    if is_text {
        return receive_text_snippet(&state, &mut reader, &header, &peer_ip).await;
    }

    let target = ReceiveTarget {
        base_dir,
        folder_dest,
        part_path,
        safe_name,
        duplicate_policy: settings.duplicate_policy,
        resume_offset,
        skip_files,
        use_deflate,
        max_transfer_mbps: settings.max_transfer_mbps,
    };

    if !is_folder {
        receive_single_file(state, reader, header, peer_ip, target).await
    } else {
        receive_folder(state, reader, header, peer_ip, target).await
    }
}

async fn receive_text_snippet<R: AsyncRead + Unpin + Send>(
    state: &AppState,
    reader: &mut BufReader<R>,
    header: &DropHeader,
    peer_ip: &str,
) -> Result<()> {
    let max_len = (header.size as usize).min(2 * 1024 * 1024);
    let mut buf = vec![0u8; max_len];
    tokio::time::timeout(HEADER_READ_TIMEOUT, reader.read_exact(&mut buf))
        .await
        .map_err(|_| anyhow!("Timed out reading text snippet"))??;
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
