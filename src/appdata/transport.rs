//! Un seul échange HTTP/1.1 sur la liaison privée avec Caddy.
//! L'appelant fixe les délais et ferme la connexion après chaque réponse.
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};

const MAX_HEADER: usize = 8192;
const MAX_BODY: usize = 2048;

pub(super) struct Message {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

fn read_error(error: io::Error) -> u16 {
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => 408,
        _ => 400,
    }
}

fn read_header(input: &mut impl BufRead) -> Result<String, u16> {
    let mut bytes = Vec::new();
    let mut bounded = input.take((MAX_HEADER + 1) as u64);
    loop {
        let n = bounded.read_until(b'\n', &mut bytes).map_err(read_error)?;
        if bytes.len() > MAX_HEADER {
            return Err(431);
        }
        if n < 2 || !bytes.ends_with(b"\r\n") {
            return Err(400);
        }
        if n == 2 {
            break;
        }
    }
    if !bytes.ends_with(b"\r\n\r\n") {
        return Err(400);
    }
    bytes.truncate(bytes.len() - 4);
    String::from_utf8(bytes).map_err(|_| 400)
}

fn token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_\x60|~".contains(&c))
}

fn start_line(line: &str) -> Result<(&str, &str), u16> {
    let (method, rest) = line.split_once(' ').ok_or(400u16)?;
    let path = rest.strip_suffix(" HTTP/1.1").ok_or(400u16)?;
    if !token(method)
        || !path.starts_with('/')
        || path.starts_with("//")
        || path.contains(['#', '\\'])
        || !path.bytes().all(|c| c.is_ascii_graphic())
    {
        return Err(400);
    }
    Ok((method, path))
}

fn body_length(value: &str) -> Result<usize, u16> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(400);
    }
    value.parse().ok().filter(|n| *n <= MAX_BODY).ok_or(413)
}

pub(super) fn receive(input: impl Read) -> Result<Message, u16> {
    let mut input = BufReader::with_capacity(MAX_HEADER, input);
    let header = read_header(&mut input)?;
    let mut lines = header.split("\r\n");
    let (method, path) = start_line(lines.next().ok_or(400u16)?)?;
    let mut headers = Vec::new();
    let mut host = false;
    let mut connection = false;
    let mut length = None;
    for line in lines {
        let (name, raw) = line.split_once(':').ok_or(400u16)?;
        if !token(name)
            || !raw
                .bytes()
                .all(|c| c.is_ascii_graphic() || matches!(c, b' ' | b'\t'))
        {
            return Err(400);
        }
        let value = raw.trim_ascii();
        match name.to_ascii_lowercase().as_str() {
            "host" => {
                if host
                    || value.is_empty()
                    || !value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b".-_:[]".contains(&b))
                {
                    return Err(400);
                }
                host = true;
            }
            "content-length" if length.is_some() => return Err(400),
            "content-length" => length = Some(body_length(value)?),
            "transfer-encoding" | "trailer" | "upgrade" => return Err(400),
            "connection" => {
                if connection
                    || !(value.eq_ignore_ascii_case("close")
                        || value.eq_ignore_ascii_case("keep-alive"))
                {
                    return Err(400);
                }
                connection = true;
            }
            "expect" => return Err(417),
            _ => {}
        }
        // L'API contrôle elle-même les doublons des champs d'authentification.
        headers.push((name.to_owned(), value.to_owned()));
    }
    if !host {
        return Err(400);
    }
    if length.is_none() && matches!(method, "POST" | "PATCH") {
        return Err(411);
    }
    let mut body = vec![0; length.unwrap_or_default()];
    input.read_exact(&mut body).map_err(read_error)?;
    // Refuser tout excédent déjà reçu, sans attendre la fermeture du client.
    if !input.buffer().is_empty() {
        return Err(400);
    }
    Ok(Message {
        method: method.to_owned(),
        path: path.to_owned(),
        headers,
        body,
    })
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        411 => "Length Required",
        412 => "Precondition Failed",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        417 => "Expectation Failed",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "",
    }
}

pub(super) struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
    pub mime: &'static str,
    pub cookie: Option<String>,
    pub retry: Option<u64>,
    pub grid: Option<String>,
    pub decor: Option<String>,
}

impl Answer {
    pub fn empty(status: u16) -> Self {
        Self {
            status,
            body: vec![],
            mime: "application/json",
            cookie: None,
            retry: None,
            grid: None,
            decor: None,
        }
    }
}

pub(super) fn send(output: impl Write, answer: &Answer, head: bool) -> io::Result<()> {
    let (status, mime, body) = (answer.status, answer.mime, &answer.body);
    let cookie = answer.cookie.as_deref();
    if !(200..=599).contains(&status)
        || !matches!(
            mime,
            "application/json"
                | "application/json; charset=utf-8"
                | "image/webp"
                | "font/woff2"
                | "text/html; charset=utf-8"
                | "text/css; charset=utf-8"
                | "text/javascript; charset=utf-8"
        )
        || cookie
            .is_some_and(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_graphic() || b == b' '))
        || answer.decor.as_ref().is_some_and(|name| {
            answer.grid.is_none()
                || (name != "-"
                    && crate::settings::grid::DecorTheme::try_from(name.clone()).is_err())
        })
        || answer.grid.as_ref().is_some_and(|tag| {
            status != 200
                || mime != "application/json"
                || tag.len() != 64
                || !tag
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        })
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut out = BufWriter::new(output);
    write!(out, "HTTP/1.1 {status} {}\r\n", reason(status))?;
    out.write_all(b"Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\n")?;
    if let Some(value) = cookie {
        write!(out, "Set-Cookie: {value}\r\n")?;
    }
    if let Some(seconds) = answer.retry {
        write!(out, "Retry-After: {seconds}\r\n")?;
    }
    if let Some(tag) = &answer.grid {
        write!(out, "X-Portal-Grid: {tag}\r\n")?;
        if let Some(decor) = &answer.decor {
            write!(out, "X-Portal-Decor: {decor}\r\n")?;
        }
    }
    if status != 204 {
        write!(
            out,
            "Content-Type: {mime}\r\nContent-Length: {}\r\n",
            body.len()
        )?;
    }
    out.write_all(b"\r\n")?;
    if !head && status != 204 {
        out.write_all(body)?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = "application/json";
    const CLEAR: &str = "__Host-reglages=; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=0";

    fn packet(headers: &str, body: &str) -> String {
        format!("PATCH /api/reglages HTTP/1.1\r\nHost: portail.invalid\r\n{headers}\r\n{body}")
    }

    fn rejects(raw: &str, status: u16) {
        assert_eq!(receive(raw.as_bytes()).err(), Some(status));
    }

    #[test]
    fn keeps_repeated_fields_and_exact_body_across_fragments() {
        let headers = "Origin: https://portail.invalid\r\nX-Note: a:b \r\nx-note:\tb\r\nContent-Length: 4\r\n";
        let raw = packet(headers, "é{}");
        for split in 0..raw.len() {
            let (left, right) = raw.as_bytes().split_at(split);
            let msg = receive(left.chain(right)).unwrap();
            assert_eq!(msg.method, "PATCH");
            assert_eq!(msg.path, "/api/reglages");
            assert_eq!(msg.body, "é{}".as_bytes());
            assert_eq!(msg.headers.len(), 5);
            assert_eq!(msg.headers[1].1, "https://portail.invalid");
            assert!(msg.headers[2].0.eq_ignore_ascii_case("x-note"));
            assert!(msg.headers[3].0.eq_ignore_ascii_case("x-note"));
            assert_eq!(msg.headers[2].1, "a:b");
            assert_eq!(msg.headers[3].1, "b");
        }
    }

    #[test]
    fn rejects_ambiguous_length_host_and_transfer_framing() {
        for extra in [
            "Content-Length: 2",
            "content-length: 1",
            "Host: portail.invalid",
            "hOST: autre.invalid",
            "Connection: close\r\nconnection: keep-alive",
            "Connection: close\r\nConnection: close",
            "Transfer-Encoding: chunked",
            "transfer-encoding: identity",
            "Trailer: X-Note",
            "Upgrade: websocket",
            "Content-Length : 2",
        ] {
            rejects(
                &packet(&format!("{extra}\r\nContent-Length: 2\r\n"), "{}"),
                400,
            );
        }
        for length in ["", "+2", "-1", "2, 2", "2 0", "0x2"] {
            rejects(&packet(&format!("Content-Length: {length}\r\n"), "{}"), 400);
        }
        rejects(&packet("Transfer-Encoding: chunked\r\n", ""), 400);
        rejects(&packet("Content-Length: 3\r\n", "{}"), 400);
        rejects(&packet("", ""), 411);
        rejects(&packet("", "").replace("PATCH", "POST"), 411);
    }

    #[test]
    fn rejects_malformed_start_lines_fields_and_incomplete_headers() {
        for raw in [
            "GET / HTTP/1.1\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: \r\n\r\n",
            "GET / HTTP/1.1\r\nHost: a,b\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: a b\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: portail.invalid\r\n",
            "GET / HTTP/1.1\nHost: portail.invalid\n\n",
            "GET / HTTP/1.0\r\nHost: portail.invalid\r\n\r\n",
            "GET https://portail.invalid/ HTTP/1.1\r\nHost: portail.invalid\r\n\r\n",
            "GET  / HTTP/1.1\r\nHost: portail.invalid\r\n\r\n",
            "G(ET / HTTP/1.1\r\nHost: portail.invalid\r\n\r\n",
        ] {
            rejects(raw, 400);
        }
        for field in [
            " continuation",
            "NoColon",
            "A B: c",
            ": value",
            "X: a\0b",
            "X: a\rb",
        ] {
            rejects(
                &packet(&format!("{field}\r\nContent-Length: 0\r\n"), ""),
                400,
            );
        }
    }

    #[test]
    fn enforces_header_and_body_byte_limits_inclusively() {
        let base = packet("Content-Length: 2048\r\nX: \r\n", "");
        let padding = "a".repeat(8192 - base.len());
        let header = base.replace("X: ", &format!("X: {padding}"));
        let body = "a".repeat(2048);
        let raw = format!("{header}{body}");
        assert_eq!(receive(raw.as_bytes()).unwrap().body.len(), 2048);
        rejects(&raw.replace("X: ", "X: b"), 431);
        rejects(&"x".repeat(8193), 431);
        rejects(&packet("Content-Length: 2049\r\n", ""), 413);
        rejects(
            &packet("Content-Length: 999999999999999999999999\r\n", ""),
            413,
        );
    }

    #[test]
    fn returns_without_waiting_for_eof_after_one_message() {
        struct NoMore;
        impl Read for NoMore {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                panic!("lecture au-delà de la requête")
            }
        }
        for raw in [
            "GET /api/positions HTTP/1.1\r\nHost: portail.invalid\r\n\r\n".to_owned(),
            packet("Content-Length: 2\r\n", "{}"),
        ] {
            assert!(receive(raw.as_bytes().chain(NoMore)).is_ok());
        }
    }

    #[test]
    fn sends_private_json_and_retry_without_reflecting_input() {
        let mut bytes = Vec::new();
        let response = Answer {
            body: b"{}".to_vec(),
            retry: Some(13),
            ..Answer::empty(429)
        };
        send(&mut bytes, &response, false).unwrap();
        let reply = std::str::from_utf8(&bytes).unwrap();
        assert!(reply.starts_with("HTTP/1.1 429 "));
        for field in [
            "Cache-Control: no-store",
            "Connection: close",
            "X-Content-Type-Options: nosniff",
            "Retry-After: 13",
            "Content-Length: 2",
        ] {
            assert!(reply.lines().any(|line| line == field));
        }
        assert!(reply.contains("\r\nContent-Type: application/json"));
        assert!(!reply.contains("Set-Cookie"));
        assert!(reply.ends_with("\r\n\r\n{}"));
    }

    #[test]
    fn keeps_webp_binary_and_suppresses_head_and_no_content_bodies() {
        let data = b"RIFF\x00\xff";
        for head in [true, false] {
            let mut bytes = Vec::new();
            let response = Answer {
                mime: "image/webp",
                body: data.to_vec(),
                ..Answer::empty(200)
            };
            send(&mut bytes, &response, head).unwrap();
            let end = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
            let fields = std::str::from_utf8(&bytes[..end]).unwrap();
            assert!(fields.contains("Content-Type: image/webp\r\n"));
            assert!(fields.contains("Content-Length: 6\r\n"));
            assert!(fields.contains("Cache-Control: no-store\r\n"));
            assert_eq!(&bytes[end..], if head { &[][..] } else { &data[..] });
        }
        let mut bytes = Vec::new();
        let response = Answer {
            body: b"null".to_vec(),
            cookie: Some(CLEAR.to_owned()),
            ..Answer::empty(204)
        };
        send(&mut bytes, &response, false).unwrap();
        let reply = std::str::from_utf8(&bytes).unwrap();
        assert!(reply.starts_with("HTTP/1.1 204 "));
        assert!(reply.contains(&format!("Set-Cookie: {CLEAR}\r\n")));
        assert!(!reply.contains("Content-Length:"));
        assert!(!reply.contains("Retry-After:"));
        assert!(reply.ends_with("\r\n\r\n"));
    }

    #[test]
    fn invalid_response_fields_write_nothing() {
        for (mime, cookie) in [
            ("text/html", None),
            ("font/woff", None),
            ("application/json\r\nX: b", None),
            (JSON, Some("a=b\r\nX: b")),
            (JSON, Some("a=b\0")),
        ] {
            let mut bytes = Vec::new();
            let response = Answer {
                mime,
                body: b"{}".to_vec(),
                cookie: cookie.map(str::to_owned),
                ..Answer::empty(200)
            };
            assert!(send(&mut bytes, &response, false).is_err());
            assert!(bytes.is_empty());
        }
        for (grid, name) in [
            (None, "nature"),
            (Some("a".repeat(64)), "a\r\nX: b"),
            (Some("a".repeat(64)), "../nature"),
        ] {
            let response = Answer {
                grid,
                decor: Some(name.into()),
                ..Answer::empty(200)
            };
            let mut bytes = Vec::new();
            assert!(send(&mut bytes, &response, false).is_err());
            assert!(bytes.is_empty());
        }
        for (status, mime, grid) in [
            (200, JSON, "a".repeat(63)),
            (200, JSON, "A".repeat(64)),
            (200, JSON, format!("{}\r\n", "a".repeat(62))),
            (200, "image/webp", "a".repeat(64)),
            (409, JSON, "a".repeat(64)),
        ] {
            let mut bytes = Vec::new();
            let response = Answer {
                mime,
                grid: Some(grid),
                ..Answer::empty(status)
            };
            assert!(send(&mut bytes, &response, false).is_err());
            assert!(bytes.is_empty());
        }
    }
}
