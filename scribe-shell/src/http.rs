use std::collections::HashMap;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

pub fn parse_http_url(url: &str) -> Result<(String, u16, String), String> {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("http://")
        .ok_or_else(|| format!("Only http:// URLs are supported over Tailscale/LAN: {trimmed}"))?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match host_port.rfind(':') {
        Some(idx) => {
            let p = host_port[idx + 1..]
                .parse::<u16>()
                .map_err(|_| format!("Invalid port in {url}"))?;
            (host_port[..idx].to_string(), p)
        }
        None => (host_port.to_string(), 80),
    };
    Ok((host, port, path.to_string()))
}

pub fn request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout_secs: u64,
) -> Result<HttpResponse, String> {
    let (host, port, path) = parse_http_url(url)?;
    let addr = format!("{host}:{port}")
        .to_socket_addrs()
        .map_err(|e| format!("DNS/resolve failed for {host}:{port}: {e}"))?
        .next()
        .ok_or_else(|| format!("No address resolved for {host}:{port}"))?;

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(timeout_secs.min(8)))
        .map_err(|e| format!("Connect failed ({host}:{port}): {e}"))?;
    let io_timeout = Some(Duration::from_secs(timeout_secs));
    let _ = stream.set_read_timeout(io_timeout);
    let _ = stream.set_write_timeout(io_timeout);

    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(b) = body {
        req.push_str(&format!("Content-Length: {}\r\n", b.len()));
    }
    req.push_str("\r\n");

    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("Write headers failed: {e}"))?;
    if let Some(b) = body {
        stream
            .write_all(b)
            .map_err(|e| format!("Write body failed: {e}"))?;
    }
    let _ = stream.flush();

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .map_err(|e| format!("Read status failed: {e}"))?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("Malformed HTTP status: {status_line}"))?;

    let mut is_chunked = false;
    let mut content_length: Option<usize> = None;
    let mut resp_headers = HashMap::new();
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("Read header failed: {e}"))?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, val)) = line.split_once(':') {
            let lower = name.trim().to_ascii_lowercase();
            let v = val.trim();
            if lower == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked") {
                is_chunked = true;
            } else if lower == "content-length" {
                content_length = v.parse::<usize>().ok();
            }
            resp_headers.insert(lower, v.to_string());
        }
    }

    let mut out = Vec::new();
    if is_chunked {
        loop {
            let mut size_line = String::new();
            if reader.read_line(&mut size_line).map_err(|e| e.to_string())? == 0 {
                break;
            }
            let hex = size_line.split(';').next().unwrap_or("").trim();
            if hex.is_empty() {
                continue;
            }
            let sz = usize::from_str_radix(hex, 16)
                .map_err(|_| format!("Bad chunk size: {hex}"))?;
            if sz == 0 {
                break;
            }
            let mut chunk = vec![0u8; sz];
            reader.read_exact(&mut chunk).map_err(|e| e.to_string())?;
            out.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            let _ = reader.read_exact(&mut crlf);
        }
    } else if let Some(len) = content_length {
        out.resize(len, 0);
        reader.read_exact(&mut out).map_err(|e| e.to_string())?;
    } else {
        reader.read_to_end(&mut out).map_err(|e| e.to_string())?;
    }

    Ok(HttpResponse { status, headers: resp_headers, body: out })
}

fn read_line_cancellable<R: BufRead>(
    reader: &mut R,
    buf: &mut String,
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<usize, String> {
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        if Instant::now() > deadline {
            return Err("Stream timed out".to_string());
        }
        match reader.read_line(buf) {
            Ok(n) => return Ok(n),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                continue;
            }
            Err(e) => return Err(format!("Stream read failed: {e}")),
        }
    }
}

fn read_some_cancellable<R: Read>(
    reader: &mut R,
    buf: &mut [u8],
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<usize, String> {
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        if Instant::now() > deadline {
            return Err("Stream timed out".to_string());
        }
        match reader.read(buf) {
            Ok(n) => return Ok(n),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                continue;
            }
            Err(e) => return Err(format!("Stream read failed: {e}")),
        }
    }
}

fn push_stream_bytes<F: FnMut(&str)>(line_buf: &mut Vec<u8>, chunk: &[u8], on_line: &mut F) {
    for &b in chunk {
        if b == b'\n' {
            if line_buf.last() == Some(&b'\r') {
                line_buf.pop();
            }
            let s = String::from_utf8_lossy(line_buf).into_owned();
            line_buf.clear();
            if !s.trim().is_empty() {
                on_line(&s);
            }
        } else {
            line_buf.push(b);
        }
    }
}

/// Streams an HTTP/1.1 response line-by-line (supports chunked transfer encoding & plain bodies),
/// checking `cancel` every <=250ms so the user can abort immediately from the e-ink UI.
pub fn request_stream_lines<F>(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout_secs: u64,
    cancel: &AtomicBool,
    mut on_line: F,
) -> Result<u16, String>
where
    F: FnMut(&str),
{
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".to_string());
    }
    let (host, port, path) = parse_http_url(url)?;
    let addr = format!("{host}:{port}")
        .to_socket_addrs()
        .map_err(|e| format!("DNS/resolve failed for {host}:{port}: {e}"))?
        .next()
        .ok_or_else(|| format!("No address resolved for {host}:{port}"))?;

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(timeout_secs.min(8)))
        .map_err(|e| format!("Connect failed ({host}:{port}): {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);

    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(b) = body {
        req.push_str(&format!("Content-Length: {}\r\n", b.len()));
    }
    req.push_str("\r\n");

    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("Write headers failed: {e}"))?;
    if let Some(b) = body {
        stream
            .write_all(b)
            .map_err(|e| format!("Write body failed: {e}"))?;
    }
    let _ = stream.flush();

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    read_line_cancellable(&mut reader, &mut status_line, cancel, deadline)?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("Malformed HTTP status: {status_line}"))?;

    let mut is_chunked = false;
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = read_line_cancellable(&mut reader, &mut line, cancel, deadline)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, val)) = line.split_once(':') {
            let lower = name.trim().to_ascii_lowercase();
            let v = val.trim();
            if lower == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked") {
                is_chunked = true;
            } else if lower == "content-length" {
                content_length = v.parse::<usize>().ok();
            }
        }
    }

    let mut line_buf: Vec<u8> = Vec::with_capacity(512);
    let mut scratch = [0u8; 4096];
    if is_chunked {
        loop {
            let mut size_line = String::new();
            if read_line_cancellable(&mut reader, &mut size_line, cancel, deadline)? == 0 {
                break;
            }
            let hex = size_line.split(';').next().unwrap_or("").trim();
            if hex.is_empty() {
                continue;
            }
            let mut remaining = usize::from_str_radix(hex, 16)
                .map_err(|_| format!("Bad chunk size: {hex}"))?;
            if remaining == 0 {
                break;
            }
            while remaining > 0 {
                let want = remaining.min(scratch.len());
                let n = read_some_cancellable(&mut reader, &mut scratch[..want], cancel, deadline)?;
                if n == 0 {
                    break;
                }
                push_stream_bytes(&mut line_buf, &scratch[..n], &mut on_line);
                remaining -= n;
            }
            let mut crlf = String::new();
            let _ = read_line_cancellable(&mut reader, &mut crlf, cancel, deadline);
        }
    } else if let Some(mut remaining) = content_length {
        while remaining > 0 {
            let want = remaining.min(scratch.len());
            let n = read_some_cancellable(&mut reader, &mut scratch[..want], cancel, deadline)?;
            if n == 0 {
                break;
            }
            push_stream_bytes(&mut line_buf, &scratch[..n], &mut on_line);
            remaining -= n;
        }
    } else {
        loop {
            let n = read_some_cancellable(&mut reader, &mut scratch, cancel, deadline)?;
            if n == 0 {
                break;
            }
            push_stream_bytes(&mut line_buf, &scratch[..n], &mut on_line);
        }
    }

    if !line_buf.is_empty() {
        if line_buf.last() == Some(&b'\r') {
            line_buf.pop();
        }
        let s = String::from_utf8_lossy(&line_buf).into_owned();
        if !s.trim().is_empty() {
            on_line(&s);
        }
    }

    Ok(status)
}
