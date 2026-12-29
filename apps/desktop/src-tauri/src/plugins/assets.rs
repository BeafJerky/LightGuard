use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct AssetServer {
    port: u16,
    targets: Arc<Mutex<HashMap<String, PathBuf>>>,
}

pub const ASSET_PORTS: [u16; 3] = [27420, 27421, 27422];

impl AssetServer {
    pub fn start() -> Result<Self, String> {
        let mut listener = None;
        let mut last_error = String::new();
        for port in ASSET_PORTS {
            match TcpListener::bind(("127.0.0.1", port)) {
                Ok(found) => {
                    listener = Some(found);
                    break;
                }
                Err(error) => last_error = format!("127.0.0.1:{port} {error}"),
            }
        }
        let listener = listener
            .ok_or_else(|| format!("启动插件资源服务失败：{last_error}"))?;
        let port = listener
            .local_addr()
            .map_err(|error| format!("读取插件资源服务端口失败：{error}"))?
            .port();
        let targets: Arc<Mutex<HashMap<String, PathBuf>>> = Arc::new(Mutex::new(HashMap::new()));
        let shared = targets.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let targets = shared.clone();
                std::thread::spawn(move || {
                    let _ = handle_connection(stream, &targets, port);
                });
            }
        });
        Ok(Self { port, targets })
    }

    pub fn register(&self, token: &str, assets_dir: PathBuf) {
        if let Ok(mut targets) = self.targets.lock() {
            targets.insert(token.to_string(), assets_dir);
        }
    }

    pub fn unregister(&self, token: &str) {
        if let Ok(mut targets) = self.targets.lock() {
            targets.remove(token);
        }
    }

    pub fn url_for(&self, token: &str, entry: &str) -> String {
        format!("http://127.0.0.1:{}/plugin/{token}/{entry}", self.port)
    }
}

fn handle_connection(
    mut stream: TcpStream,
    targets: &Arc<Mutex<HashMap<String, PathBuf>>>,
    port: u16,
) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let mut request = Vec::with_capacity(1024);
    let mut buffer = [0u8; 1024];
    loop {
        if request.len() > 16 * 1024 {
            return respond(&mut stream, 431, "text/plain; charset=utf-8", b"header too large", port);
        }
        let read = stream.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        request.extend_from_slice(&buffer[..read]);
        if request.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    let head = String::from_utf8_lossy(&request);
    let request_line = head.lines().next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if method == "OPTIONS" {
        return respond_options(&mut stream);
    }
    if method != "GET" && method != "HEAD" {
        return respond(&mut stream, 405, "text/plain; charset=utf-8", b"method not allowed", port);
    }
    let path = target.split('?').next().unwrap_or("");
    let Some(rest) = path.strip_prefix("/plugin/") else {
        return respond(&mut stream, 404, "text/plain; charset=utf-8", b"not found", port);
    };
    let (token, asset_path) = match rest.split_once('/') {
        Some((token, asset)) => (token, asset),
        None => (rest, ""),
    };
    let Some(root) = targets
        .lock()
        .ok()
        .and_then(|targets| targets.get(token).cloned())
    else {
        return respond(&mut stream, 404, "text/plain; charset=utf-8", b"plugin not open", port);
    };
    let Some(decoded) = percent_decode(asset_path) else {
        return respond(&mut stream, 400, "text/plain; charset=utf-8", b"bad path", port);
    };
    let relative = if decoded.is_empty() {
        "index.html"
    } else {
        decoded.as_str()
    };
    let mut file_path = root.clone();
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) => file_path.push(part),
            Component::CurDir => {}
            _ => return respond(&mut stream, 400, "text/plain; charset=utf-8", b"bad path", port),
        }
    }
    let metadata = match std::fs::metadata(&file_path) {
        Ok(metadata) if metadata.is_file() => metadata,
        _ => return respond(&mut stream, 404, "text/plain; charset=utf-8", b"not found", port),
    };
    let _ = metadata;
    let bytes = match std::fs::read(&file_path) {
        Ok(bytes) => bytes,
        Err(_) => return respond(&mut stream, 404, "text/plain; charset=utf-8", b"not found", port),
    };
    let mime = mime_of(&file_path);
    let is_html = file_path
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html"));
    let csp = format!(
        "default-src http://127.0.0.1:{port}; script-src http://127.0.0.1:{port}; style-src http://127.0.0.1:{port} 'unsafe-inline'; img-src http://127.0.0.1:{port} data:; font-src http://127.0.0.1:{port} data:; connect-src 'none'; media-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-src 'none'"
    );
    let mut headers = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nCross-Origin-Resource-Policy: cross-origin\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        bytes.len()
    );
    if is_html {
        headers.push_str(&format!("Content-Security-Policy: {csp}\r\n"));
    }
    headers.push_str("\r\n");
    stream.write_all(headers.as_bytes())?;
    if method != "HEAD" {
        stream.write_all(&bytes)?;
    }
    stream.flush()
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    _port: u16,
) -> std::io::Result<()> {
    let reason = match status {
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        431 => "Request Header Fields Too Large",
        _ => "OK",
    };
    let headers = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(headers.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn respond_options(stream: &mut TcpStream) -> std::io::Result<()> {
    let headers = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n";
    stream.write_all(headers.as_bytes())?;
    stream.flush()
}

fn mime_of(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

fn percent_decode(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok()?;
            let value = u8::from_str_radix(hex, 16).ok()?;
            if value == 0 {
                return None;
            }
            out.push(value);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn fetch(port: u16, path: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        stream.flush().unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    #[test]
    fn serves_registered_plugin_assets_and_revokes_tokens() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("assets")).unwrap();
        std::fs::write(dir.path().join("index.html"), "<!doctype html><div id=\"app\"></div>").unwrap();
        std::fs::write(dir.path().join("assets/app.js"), "console.log('ok')").unwrap();
        let server = AssetServer::start().unwrap();
        server.register("tok1", dir.path().to_path_buf());

        let page = fetch(server.port, "/plugin/tok1/index.html");
        assert!(page.starts_with("HTTP/1.1 200 OK"));
        assert!(page.contains("Content-Security-Policy: default-src http://127.0.0.1:"));
        assert!(page.contains("Access-Control-Allow-Origin: *"));
        assert!(page.ends_with("<!doctype html><div id=\"app\"></div>"));

        let script = fetch(server.port, "/plugin/tok1/assets/app.js");
        assert!(script.contains("text/javascript"));
        assert!(script.ends_with("console.log('ok')"));

        let traversal = fetch(server.port, "/plugin/tok1/%2e%2e/secret.txt");
        assert!(traversal.starts_with("HTTP/1.1 400"));
        let missing_token = fetch(server.port, "/plugin/nope/index.html");
        assert!(missing_token.starts_with("HTTP/1.1 404"));

        server.unregister("tok1");
        let revoked = fetch(server.port, "/plugin/tok1/index.html");
        assert!(revoked.starts_with("HTTP/1.1 404"));
    }
}
