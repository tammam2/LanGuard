use super::controls::upsert_transfer;
use super::helpers::text_preview;
use super::protocol::{
    read_bounded_line, DropAck, DropHeader, ACK_TIMEOUT, CONNECT_TIMEOUT, FILE_DROP_PORT,
    MAX_HEADER_LINE_BYTES,
};
use crate::models::{AppSettings, FileTransferProgress};
use crate::state::AppState;
use anyhow::{anyhow, Result};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use uuid::Uuid;

pub(super) enum DropConnection {
    Plain(TcpStream),
    Tls(tokio_rustls::client::TlsStream<TcpStream>),
}

pub(super) async fn connect_drop_peer(
    state: &AppState,
    peer_ip: &str,
    settings: &AppSettings,
) -> Result<DropConnection> {
    let peer_tls = {
        let s = state.inner.read().await;
        s.peers
            .values()
            .find(|p| p.ip == peer_ip)
            .map(|p| (p.peer_id.clone(), p.tls_port, p.cert_fingerprint.clone()))
    };

    if let Some((peer_id, Some(tls_port), beacon_fp)) = peer_tls {
        let trusted_fp = settings.trusted_peer_certs.get(&peer_id).cloned();
        if trusted_fp.is_none() && !settings.allow_legacy_plaintext {
            return Err(anyhow!(
                "Pair device first or enable legacy plaintext peers"
            ));
        }
        let expected_fp = trusted_fp.or(beacon_fp);
        let client_cfg = crate::lan_tls::build_client_config(expected_fp.as_deref())?;
        let server_name = rustls::pki_types::ServerName::try_from("languard.local".to_string())
            .map_err(|_| anyhow!("Invalid TLS server name"))?;
        let tcp = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((peer_ip, tls_port)))
            .await
            .map_err(|_| anyhow!("Connection timed out"))??;
        let _ = tcp.set_nodelay(true);
        let connector = tokio_rustls::TlsConnector::from(client_cfg);
        let tls = tokio::time::timeout(CONNECT_TIMEOUT, connector.connect(server_name, tcp))
            .await
            .map_err(|_| anyhow!("TLS handshake timed out"))??;
        return Ok(DropConnection::Tls(tls));
    }

    if !settings.allow_legacy_plaintext {
        return Err(anyhow!(
            "Pair device first or enable legacy plaintext peers"
        ));
    }
    let tcp = tokio::time::timeout(
        CONNECT_TIMEOUT,
        TcpStream::connect((peer_ip, FILE_DROP_PORT)),
    )
    .await
    .map_err(|_| anyhow!("Connection timed out"))??;
    let _ = tcp.set_nodelay(true);
    Ok(DropConnection::Plain(tcp))
}

pub async fn send_text_to_peer(
    state: AppState,
    peer_ip: String,
    peer_name: String,
    text: String,
) -> Result<()> {
    let (sender_name, settings) = {
        let s = state.inner.read().await;
        (s.username.clone(), s.settings.clone())
    };
    let transfer_id = Uuid::new_v4().to_string();
    let bytes = text.as_bytes().to_vec();

    let mut progress = FileTransferProgress {
        transfer_id: transfer_id.clone(),
        batch_id: None,
        batch_total: None,
        filename: text_preview(&text),
        is_folder: false,
        is_text: true,
        text_content: Some(text),
        files_transferred: 0,
        total_files: 1,
        peer_name,
        peer_ip: peer_ip.clone(),
        direction: "sending".to_string(),
        bytes_transferred: 0,
        total_bytes: bytes.len() as u64,
        speed_bps: 0,
        eta_secs: None,
        status: "sending".to_string(),
        saved_path: None,
        paused: false,
        peer_paused: false,
        can_retry: false,
        source_paths: Vec::new(),
        sha256_verified: None,
    };
    upsert_transfer(&state, progress.clone()).await;

    let conn = match connect_drop_peer(&state, &peer_ip, &settings).await {
        Ok(c) => c,
        Err(e) => {
            progress.status = format!("failed: {}", e);
            upsert_transfer(&state, progress).await;
            return Err(e);
        }
    };
    let header = DropHeader {
        transfer_id,
        batch_id: None,
        batch_total: None,
        kind: "text".to_string(),
        filename: "text.txt".to_string(),
        size: bytes.len() as u64,
        file_count: 1,
        sender_name,
        require_ack: true,
        sha256: None,
        is_retry: false,
        folder_manifest: Vec::new(),
        compression: None,
    };
    match conn {
        DropConnection::Plain(stream) => {
            let (r, w) = stream.into_split();
            send_text_over(&state, r, w, header, &bytes, progress).await
        }
        DropConnection::Tls(stream) => {
            let (r, w) = tokio::io::split(stream);
            send_text_over(&state, r, w, header, &bytes, progress).await
        }
    }
}

async fn send_text_over<R, W>(
    state: &AppState,
    read_half: R,
    mut write_half: W,
    header: DropHeader,
    bytes: &[u8],
    mut progress: FileTransferProgress,
) -> Result<()>
where
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send,
{
    let mut reader = BufReader::new(read_half);
    let line = format!("{}\n", serde_json::to_string(&header)?);
    write_half.write_all(line.as_bytes()).await?;
    write_half.flush().await?;

    let ack_line = read_bounded_line(&mut reader, MAX_HEADER_LINE_BYTES, ACK_TIMEOUT)
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    let ack: DropAck = serde_json::from_str(ack_line.trim()).unwrap_or(DropAck {
        accepted: false,
        resume_offset: 0,
        skip_files: Vec::new(),
        compression: None,
    });
    if !ack.accepted {
        progress.status = "rejected".to_string();
        upsert_transfer(state, progress).await;
        return Ok(());
    }

    write_half.write_all(bytes).await?;
    write_half.flush().await?;
    progress.bytes_transferred = bytes.len() as u64;
    progress.files_transferred = 1;
    progress.status = "completed".to_string();
    upsert_transfer(state, progress).await;
    Ok(())
}
