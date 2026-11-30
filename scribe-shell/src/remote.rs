use crate::fb::Canvas;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone)]
pub enum RemoteCmd {
    Tap(i32, i32),
    Refresh,
}

pub struct RemoteState {
    pub last_pixels: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub status_json: String,
    pub auth_key: String,
    pub air_gap: bool,
    pub queue: Vec<RemoteCmd>,
}

impl RemoteState {
    pub fn new(auth_key: String, air_gap: bool) -> Self {
        Self {
            last_pixels: Vec::new(),
            width: 0,
            height: 0,
            status_json: r#"{"ok":true,"screen":"starting"}"#.to_string(),
            auth_key,
            air_gap,
            queue: Vec::new(),
        }
    }
}

pub fn ct_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() || ab.is_empty() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Authenticated remote inspection & QA server (`x-diary-remote-key` required).
/// Refuses all traffic with HTTP 503 whenever Air-Gap mode is enabled.
pub fn spawn_remote_server(port: u16, shared: Arc<Mutex<RemoteState>>) {
    thread::spawn(move || {
        let Ok(listener) = TcpListener::bind(("0.0.0.0", port)) else {
            eprintln!("hermes-shell: remote debug port {port} unavailable");
            return;
        };
        eprintln!("hermes-shell: authenticated remote inspection listening on :{port}");
        for stream in listener.incoming().flatten() {
            let shared = Arc::clone(&shared);
            thread::spawn(move || {
                let mut reader = BufReader::new(&stream);
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).is_err() {
                    return;
                }
                let mut supplied_key = String::new();
                loop {
                    let mut hline = String::new();
                    if reader.read_line(&mut hline).unwrap_or(0) == 0 || hline == "\r\n" || hline == "\n" {
                        break;
                    }
                    if let Some((name, val)) = hline.split_once(':') {
                        if name.trim().eq_ignore_ascii_case("x-diary-remote-key") {
                            supplied_key = val.trim().to_string();
                        }
                    }
                }

                let parts: Vec<&str> = req_line.split_whitespace().collect();
                if parts.len() < 2 {
                    return;
                }
                let method = parts[0];
                let target = parts[1];
                let mut out = stream;

                let (air_gap, expected_key) = shared
                    .lock()
                    .map(|s| (s.air_gap, s.auth_key.clone()))
                    .unwrap_or((true, String::new()));

                if air_gap {
                    let body = r#"{"ok":false,"error":"air-gapped"}"#;
                    let hdr = format!(
                        "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = out.write_all(hdr.as_bytes());
                    let _ = out.write_all(body.as_bytes());
                    return;
                }

                // Fail closed: require a non-empty configured remote_key matching header
                if expected_key.is_empty() || !ct_eq(&supplied_key, &expected_key) {
                    let body = r#"{"ok":false,"error":"unauthorized"}"#;
                    let hdr = format!(
                        "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = out.write_all(hdr.as_bytes());
                    let _ = out.write_all(body.as_bytes());
                    return;
                }

                if method == "GET" && target.starts_with("/screenshot.png") {
                    // Encode PNG lazily ONLY on HTTP request (keeps main UI thread 100% lag-free!)
                    let snap = shared
                        .lock()
                        .ok()
                        .filter(|s| s.width > 0 && s.height > 0 && s.last_pixels.len() == s.width * s.height)
                        .map(|s| Canvas {
                            width: s.width,
                            height: s.height,
                            pixels: s.last_pixels.clone(),
                        });
                    let png = snap.and_then(|c| c.encode_png().ok()).unwrap_or_default();
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        png.len()
                    );
                    let _ = out.write_all(hdr.as_bytes());
                    let _ = out.write_all(&png);
                    return;
                }

                if method == "GET" && target.starts_with("/status") {
                    let body = shared.lock().map(|s| s.status_json.clone()).unwrap_or_default();
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = out.write_all(hdr.as_bytes());
                    let _ = out.write_all(body.as_bytes());
                    return;
                }

                if target.starts_with("/tap") {
                    let (mut x, mut y) = (-1, -1);
                    if let Some((_, qs)) = target.split_once('?') {
                        for pair in qs.split('&') {
                            if let Some((k, v)) = pair.split_once('=') {
                                if k == "x" {
                                    x = v.parse().unwrap_or(-1);
                                } else if k == "y" {
                                    y = v.parse().unwrap_or(-1);
                                }
                            }
                        }
                    }
                    if x >= 0 && y >= 0 {
                        if let Ok(mut s) = shared.lock() {
                            s.queue.push(RemoteCmd::Tap(x, y));
                        }
                        let body = r#"{"ok":true}"#;
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = out.write_all(hdr.as_bytes());
                        let _ = out.write_all(body.as_bytes());
                        return;
                    }
                }

                if target.starts_with("/refresh") {
                    if let Ok(mut s) = shared.lock() {
                        s.queue.push(RemoteCmd::Refresh);
                    }
                    let body = r#"{"ok":true}"#;
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = out.write_all(hdr.as_bytes());
                    let _ = out.write_all(body.as_bytes());
                    return;
                }

                let _ = out.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found");
            });
        }
    });
}
