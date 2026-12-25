use crate::prelude::*;
use crate::*;

pub(crate) fn api_failure(error: AppError) -> ApiFailure {
    (error.http_status(), error.code, error.message)
}

pub(crate) fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| format!("session token failed: {error}"))?;
    Ok(hex(&bytes))
}

pub(crate) fn token_matches(expected: &str, supplied: &str) -> bool {
    if expected.len() != supplied.len() {
        return false;
    }
    expected
        .bytes()
        .zip(supplied.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

pub(crate) fn api_error(failure: &ApiFailure) -> String {
    let (status, code, message) = failure;
    let status_text = match *status {
        400 => "400 Bad Request",
        401 => "401 Unauthorized",
        403 => "403 Forbidden",
        404 => "404 Not Found",
        405 => "405 Method Not Allowed",
        408 => "408 Request Timeout",
        409 => "409 Conflict",
        413 => "413 Payload Too Large",
        503 => "503 Service Unavailable",
        _ => "500 Internal Server Error",
    };
    let envelope = ErrorEnvelope {
        error: ErrorBody { code, message },
    };
    respond(
        status_text,
        "application/json; charset=utf-8",
        &serde_json::to_string(&envelope).unwrap_or_default(),
    )
}

pub(crate) fn io_failure(action: &str, error: std::io::Error) -> ApiFailure {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        (
            403,
            "DENIED",
            format!("{action}: local data directory is not writable"),
        )
    } else {
        (500, "IO_ERROR", format!("{action}: {error}"))
    }
}

pub(crate) fn recheck_write_permission(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
) -> Result<(), ApiFailure> {
    if !token_matches(&state.token, token) {
        return Err((
            401,
            "UNAUTHORIZED",
            "missing or invalid session token".to_string(),
        ));
    }
    let Some(origin) = origin else {
        return Err((
            403,
            "INVALID_ORIGIN",
            "write requires same-origin".to_string(),
        ));
    };
    if !state
        .allowed_origins
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(origin))
    {
        return Err((
            403,
            "INVALID_ORIGIN",
            "origin must match local server".to_string(),
        ));
    }
    let metadata = std::fs::metadata(&state.data_dir)
        .map_err(|error| io_failure("check data directory", error))?;
    if !metadata.is_dir() {
        return Err((403, "DENIED", "data dir is not a directory".to_string()));
    }
    Ok(())
}

pub(crate) fn projection_json(value: &serde_json::Value) -> String {
    respond(
        "200 OK",
        "application/json; charset=utf-8",
        &value.to_string(),
    )
}

pub(crate) async fn async_db<T, F>(operation: F) -> Result<T, ApiFailure>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, ApiFailure> + Send + 'static,
{
    tokio::task::spawn_blocking(operation)
        .await
        .map_err(|error| (500, "IO_ERROR", error.to_string()))?
}

pub(crate) fn respond(status: &str, content_type: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

pub(crate) fn header_value<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers.split("\r\n").skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

pub(crate) async fn finish_http_response(stream: &mut TcpStream, response: &str) {
    if stream.write_all(response.as_bytes()).await.is_err() {
        return;
    }
    let _ = stream.shutdown().await;
    // Drain unread request bytes so platforms that reset TCP segments on close
    // with unread input (Windows) still deliver the complete response.
    let mut sink = [0u8; 1024];
    let _ = tokio::time::timeout(HTTP_CLOSE_DRAIN_TIMEOUT, async {
        loop {
            match stream.read(&mut sink).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    })
    .await;
}

pub(crate) async fn read_http_request(stream: &mut TcpStream) -> Result<(Vec<u8>, bool), ()> {
    let mut request = Vec::new();
    let mut buf = [0u8; 1024];
    let mut expected_total: Option<usize> = None;
    let mut too_large = false;
    loop {
        match stream.read(&mut buf).await {
            Ok(0) | Err(_) => return Err(()),
            Ok(n) => {
                request.extend_from_slice(&buf[..n]);
                if expected_total.is_none() {
                    if let Some(pos) = request.windows(4).position(|window| window == b"\r\n\r\n") {
                        let head_end = pos + 4;
                        if head_end > MAX_HEADERS {
                            too_large = true;
                            break;
                        }
                        let head = String::from_utf8_lossy(&request[..head_end]);
                        match header_value(&head, "content-length") {
                            Some(value) => match value.parse::<usize>() {
                                Ok(length) if length <= MAX_BODY => {
                                    expected_total = Some(head_end + length);
                                }
                                Ok(_) => {
                                    too_large = true;
                                    break;
                                }
                                Err(_) => return Err(()),
                            },
                            None => expected_total = Some(head_end),
                        }
                    }
                    if head_too_large(&request) {
                        too_large = true;
                        break;
                    }
                }
                if expected_total.is_some_and(|total| request.len() >= total) {
                    break;
                }
                if request.len() > MAX_BODY + MAX_HEADERS {
                    too_large = true;
                    break;
                }
            }
        }
    }
    Ok((request, too_large))
}

pub(crate) fn head_too_large(request: &[u8]) -> bool {
    let Some(pos) = request.windows(4).position(|window| window == b"\r\n\r\n") else {
        return false;
    };
    pos + 4 > MAX_HEADERS
}
