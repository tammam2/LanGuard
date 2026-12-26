use crate::lan_fixer;
use crate::models::{SelfShareStatus, UiEvent};
use crate::state::AppState;
use anyhow::Result;
use std::path::PathBuf;
use tokio::fs::File;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

pub const SELF_SHARE_PORT: u16 = 45458;

pub async fn start_self_share_server(state: &AppState) -> Result<SelfShareStatus> {
    let _ = stop_self_share_server(state).await;

    // Automatically open Windows Defender Firewall TCP 45458 (Public + Private + Domain)
    // so nearby devices can open the page even when this PC is a client on someone else's network.
    let _ = lan_fixer::set_self_share_firewall_rule(true).await;

    let exe_path = std::env::current_exe()?;
    let exe_name = exe_path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "LanGuard.exe".to_string());
    let exe_size = tokio::fs::metadata(&exe_path)
        .await
        .map(|m| m.len())
        .unwrap_or(0);

    let local_ip = {
        let s = state.inner.read().await;
        if s.local_ip.is_empty() || s.local_ip == "Detecting..." {
            "127.0.0.1".to_string()
        } else {
            s.local_ip.clone()
        }
    };

    let listener = TcpListener::bind(("0.0.0.0", SELF_SHARE_PORT)).await?;
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    *state.self_share_stop.lock().await = Some(stop_tx);

    let url = format!("http://{}:{}", local_ip, SELF_SHARE_PORT);
    let status = SelfShareStatus {
        active: true,
        url: url.clone(),
        port: SELF_SHARE_PORT,
        filename: exe_name.clone(),
    };
    state.inner.write().await.self_share = status.clone();
    state.emit_ui(UiEvent::StateChanged);

    let exe_clone = exe_path.clone();
    let name_clone = exe_name.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut stop_rx => {
                    break;
                }
                accept_res = listener.accept() => {
                    let Ok((stream, _)) = accept_res else { continue };
                    let p = exe_clone.clone();
                    let n = name_clone.clone();
                    tokio::spawn(async move {
                        let _ = handle_http_client(stream, p, n, exe_size).await;
                    });
                }
            }
        }
    });

    Ok(status)
}

pub async fn stop_self_share_server(state: &AppState) -> Result<SelfShareStatus> {
    if let Some(tx) = state.self_share_stop.lock().await.take() {
        let _ = tx.send(());
    }
    let _ = lan_fixer::set_self_share_firewall_rule(false).await;
    let status = SelfShareStatus::default();
    state.inner.write().await.self_share = status.clone();
    state.emit_ui(UiEvent::StateChanged);
    Ok(status)
}

async fn handle_http_client(
    mut stream: TcpStream,
    exe_path: PathBuf,
    exe_name: String,
    exe_size: u64,
) -> Result<()> {
    let mut reader = BufReader::new(&mut stream);
    let mut request_line = String::new();
    let n = reader.read_line(&mut request_line).await?;
    if n == 0 {
        return Ok(());
    }
    loop {
        let mut line = String::new();
        let rn = reader.read_line(&mut line).await?;
        if rn == 0 || line == "\r\n" || line == "\n" {
            break;
        }
    }

    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("/");

    if path.starts_with("/download") {
        let mut file = File::open(&exe_path).await?;
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"{}\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            exe_name, exe_size
        );
        stream.write_all(header.as_bytes()).await?;
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let rn = file.read(&mut buf).await?;
            if rn == 0 {
                break;
            }
            stream.write_all(&buf[..rn]).await?;
        }
        stream.flush().await?;
    } else {
        let size_mb = (exe_size as f64) / (1024.0 * 1024.0);
        let html = format!(
            r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>LanGuard — Local LAN Download</title>
<style>
  body {{ margin:0; font-family: system-ui, -apple-system, sans-serif; background:#090d16; color:#f1f5f9; display:flex; align-items:center; justify-content:center; min-height:100vh; padding:20px; }}
  .card {{ max-width:420px; width:100%; background:#111827; border:1px solid #1f2937; border-radius:18px; padding:28px; text-align:center; box-shadow:0 20px 50px rgba(0,0,0,.45); }}
  .badge {{ display:inline-block; padding:4px 12px; border-radius:999px; background:rgba(16,185,129,.15); color:#34d399; border:1px solid rgba(16,185,129,.35); font-size:12px; font-weight:600; margin-bottom:14px; }}
  h1 {{ margin:0 0 8px; font-size:24px; color:#fff; }}
  p {{ margin:0 0 22px; color:#94a3b8; font-size:14px; line-height:1.5; }}
  a.btn {{ display:block; padding:14px 18px; border-radius:12px; background:#10b981; color:#090d16; text-decoration:none; font-weight:700; font-size:15px; }}
  a.btn:hover {{ background:#34d399; }}
  .meta {{ margin-top:14px; font-size:12px; color:#64748b; }}
  .credit {{ margin-top:20px; font-size:11px; color:#475569; }}
</style>
</head>
<body>
  <div class="card">
    <div class="badge">0 B Internet • Direct LAN Transfer</div>
    <h1>LanGuard v2.0.1</h1>
    <p>Download LanGuard (Pure Rust + GPUI) directly from this PC over your local Wi-Fi / LAN.</p>
    <a class="btn" href="/download/LanGuard.exe">Download {exe_name} ({size_mb:.1} MB)</a>
    <div class="meta">Windows PC App • Ready to run</div>
    <div class="credit">by Tammam Jahjah</div>
  </div>
</body>
</html>"#,
            exe_name = exe_name,
            size_mb = size_mb
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            html.as_bytes().len(),
            html
        );
        stream.write_all(resp.as_bytes()).await?;
        stream.flush().await?;
    }
    Ok(())
}
