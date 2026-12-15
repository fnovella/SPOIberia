pub mod graph;
pub mod spo;
pub mod spo_copy;
pub mod spo_folders;
pub mod spo_homepage;
pub mod spo_info;
pub mod spo_views;

use anyhow::{anyhow, Result};
use reqwest::{redirect::Policy, RequestBuilder, Response, StatusCode};
use std::time::Duration;
use url::Url;

const SHAREPOINT_HOST_SUFFIXES: &[&str] = &[
    ".sharepoint.com",
    ".sharepoint.us",
    ".sharepoint.cn",
    ".sharepoint.de",
    ".sharepoint-mil.us",
];

/// Build an HTTP client with strict HTTPS same-host redirect policy and timeout.
pub fn build_safe_http_client() -> Result<reqwest::Client> {
    let policy = Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.stop();
        }
        let next = attempt.url();
        if next.scheme() != "https" || next.port().is_some() {
            return attempt.stop();
        }
        let prev_host = attempt.previous().last().and_then(|u| u.host_str());
        let next_host = next.host_str();
        match (prev_host, next_host) {
            (Some(p), Some(n)) if p.eq_ignore_ascii_case(n) => attempt.follow(),
            _ => attempt.stop(),
        }
    });
    Ok(reqwest::Client::builder()
        .user_agent(concat!("spoiberia/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(45))
        .redirect(policy)
        .build()?)
}

/// Validate a SharePoint Online site URL (HTTPS, no port/userinfo/query/fragment, allowlisted SPO host).
pub fn validate_sharepoint_site_url(site_url: &str) -> Result<Url> {
    let parsed = Url::parse(site_url.trim())
        .map_err(|e| anyhow!("URL de sitio SharePoint inválida '{}': {}", site_url, e))?;
    if parsed.scheme() != "https" {
        return Err(anyhow!("La URL del sitio debe usar HTTPS: '{}'", site_url));
    }
    if parsed.port().is_some() {
        return Err(anyhow!(
            "La URL del sitio no puede especificar puerto personalizado: '{}'",
            site_url
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(anyhow!(
            "La URL del sitio no puede incluir credenciales: '{}'",
            site_url
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(anyhow!(
            "La URL del sitio no puede incluir query string ni fragmento: '{}'",
            site_url
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow!("URL sin host: '{}'", site_url))?
        .to_ascii_lowercase();
    let is_spo_host = SHAREPOINT_HOST_SUFFIXES.iter().any(|suffix| {
        host.len() > suffix.len() && host.ends_with(suffix) && !host.ends_with(&format!(".{}", suffix))
    });
    if !is_spo_host {
        return Err(anyhow!(
            "Host no permitido para SharePoint Online: '{}'",
            host
        ));
    }
    Ok(parsed)
}

/// Validate a SharePoint server-relative URL (must start with `/`, no NUL bytes or `..` traversal).
pub fn validate_server_relative_url(path: &str) -> Result<()> {
    let trimmed = path.trim();
    if trimmed.is_empty() || !trimmed.starts_with('/') {
        return Err(anyhow!(
            "Ruta relativa al servidor inválida (debe empezar por '/'): '{}'",
            path
        ));
    }
    if trimmed.contains('\0') {
        return Err(anyhow!("Ruta relativa al servidor inválida (contiene byte NUL)"));
    }
    for seg in trimmed.split(['/', '\\']) {
        if seg == ".." {
            return Err(anyhow!(
                "Ruta relativa al servidor inválida (no se permite '..'): '{}'",
                path
            ));
        }
    }
    Ok(())
}

/// Escape single quotes for OData string literals and percent-encode for URL query/path segments.
pub(crate) fn encode_odata_str(s: &str) -> String {
    let escaped = s.replace('\'', "''");
    urlencoding::encode(&escaped).into_owned()
}

/// Parse a JSON value that may be an integer or a stringified integer into `Option<u64>`.
pub(crate) fn json_val_to_u64_opt(v: &serde_json::Value) -> Option<u64> {
    match v {
        serde_json::Value::Number(n) => n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0) as u64)),
        serde_json::Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

/// Parse a JSON value that may be an integer or a stringified integer into `u64`.
pub(crate) fn json_val_to_u64(v: Option<&serde_json::Value>) -> u64 {
    v.and_then(json_val_to_u64_opt).unwrap_or(0)
}

/// Truncate raw HTTP error bodies to avoid leaking full payloads in logs/errors.
pub(crate) fn truncate_error_body(body: &str) -> String {
    const MAX_LEN: usize = 512;
    let trimmed = body.trim();
    let mut chars = trimmed.chars();
    let head: String = chars.by_ref().take(MAX_LEN).collect();
    if chars.next().is_some() {
        format!("{}...", head)
    } else {
        head
    }
}

/// Validate that an OData `@odata.nextLink` URL uses HTTPS and points to the same host and port as `expected_origin`.
pub fn validate_next_link(expected_origin: &str, next_link: &str) -> Result<()> {
    let expected = Url::parse(expected_origin)
        .map_err(|e| anyhow!("Origen esperado inválido '{}': {}", expected_origin, e))?;
    let next = Url::parse(next_link)
        .map_err(|e| anyhow!("URL de paginación nextLink inválida '{}': {}", next_link, e))?;
    if next.scheme() != "https" {
        return Err(anyhow!("nextLink debe usar HTTPS: '{}'", next_link));
    }
    if !next.username().is_empty() || next.password().is_some() {
        return Err(anyhow!("nextLink no puede incluir credenciales: '{}'", next_link));
    }
    let exp_host = expected
        .host_str()
        .ok_or_else(|| anyhow!("Origen esperado sin host: '{}'", expected_origin))?;
    let next_host = next
        .host_str()
        .ok_or_else(|| anyhow!("nextLink sin host: '{}'", next_link))?;
    if !next_host.eq_ignore_ascii_case(exp_host)
        || next.port_or_known_default() != expected.port_or_known_default()
    {
        return Err(anyhow!(
            "nextLink apunta a un host distinto ('{}' != '{}')",
            next_host,
            exp_host
        ));
    }
    Ok(())
}

/// Validate that `id` is a valid GUID (32 hex digits or 8-4-4-4-12 hyphenated, optional `{}`) to prevent OData injection.
pub fn validate_guid(id: &str) -> Result<&str> {
    let trimmed = id.trim().trim_start_matches('{').trim_end_matches('}');
    let valid_hyphenated = trimmed.len() == 36
        && trimmed.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        });
    let valid_compact = trimmed.len() == 32 && trimmed.bytes().all(|b| b.is_ascii_hexdigit());
    if !valid_hyphenated && !valid_compact {
        return Err(anyhow!("GUID inválido: '{}'", id));
    }
    Ok(trimmed)
}

/// Reject relative folder paths containing traversal (`..`) segments or NUL bytes.
pub fn validate_relative_folder_path(path: &str) -> Result<()> {
    if path.contains('\0') {
        return Err(anyhow!("Ruta de carpeta inválida (contiene byte NUL)"));
    }
    for seg in path.split(['/', '\\']) {
        if seg == ".." {
            return Err(anyhow!(
                "Ruta de carpeta inválida (no se permite '..'): '{}'",
                path
            ));
        }
    }
    Ok(())
}

/// Execute a request builder closure with automatic retry on 429 Too Many Requests / 503 Service Unavailable.
pub async fn send_with_retry<F>(mut build_req: F) -> Result<Response>
where
    F: FnMut() -> RequestBuilder,
{
    let mut attempts = 0usize;
    loop {
        attempts += 1;
        let resp = build_req().send().await?;
        let status = resp.status();
        if (status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE)
            && attempts <= 4
        {
            let wait_secs = resp
                .headers()
                .get("Retry-After")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(2u64.pow(attempts as u32));
            tokio::time::sleep(Duration::from_secs(wait_secs.min(30))).await;
            continue;
        }
        return Ok(resp);
    }
}

pub async fn check_json_response<T: serde::de::DeserializeOwned>(
    resp: Response,
    context_msg: &str,
) -> Result<T> {
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!(
            "{} (HTTP {}): {}",
            context_msg,
            status,
            truncate_error_body(&body)
        ));
    }
    let text = resp.text().await?;
    serde_json::from_str::<T>(&text).map_err(|e| {
        let snippet: String = text.trim().chars().take(200).collect();
        anyhow!("{}: error parseando JSON ({}): {}", context_msg, e, snippet)
    })
}

/// Write `contents` to `path`, creating parent directories if needed and restricting
/// permissions to `0o600` on Unix so sensitive exports are never world-readable.
pub fn write_private_file(path: &std::path::Path, contents: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(contents)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, contents)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_next_link() {
        assert!(validate_next_link(
            "https://graph.microsoft.com/v1.0/groups",
            "https://graph.microsoft.com/v1.0/groups?$skiptoken=abc"
        )
        .is_ok());
        assert!(validate_next_link(
            "https://graph.microsoft.com/v1.0/groups",
            "https://evil.example.com/v1.0/groups"
        )
        .is_err());
        assert!(validate_next_link(
            "https://graph.microsoft.com/v1.0/groups",
            "http://graph.microsoft.com/v1.0/groups"
        )
        .is_err());
    }

    #[test]
    fn test_validate_guid() {
        assert!(validate_guid("12345678-1234-1234-1234-1234567890ab").is_ok());
        assert!(validate_guid("{12345678-1234-1234-1234-1234567890AB}").is_ok());
        assert!(validate_guid("not-a-guid' or 1 eq 1").is_err());
    }

    #[test]
    fn test_validate_relative_folder_path() {
        assert!(validate_relative_folder_path("Area1/Sub").is_ok());
        assert!(validate_relative_folder_path("../secret").is_err());
        assert!(validate_relative_folder_path("Area1/../secret").is_err());
        assert!(validate_relative_folder_path(r"Area1\..\secret").is_err());
        assert!(validate_relative_folder_path("Area1/sub\0").is_err());
    }

    #[test]
    fn test_validate_sharepoint_site_url() {
        assert!(validate_sharepoint_site_url("https://contoso.sharepoint.com/sites/Obra1").is_ok());
        assert!(validate_sharepoint_site_url("https://contoso-admin.sharepoint.com").is_ok());
        assert!(validate_sharepoint_site_url("http://contoso.sharepoint.com/sites/Obra1").is_err());
        assert!(validate_sharepoint_site_url("https://contoso.sharepoint.com:8443/sites/Obra1").is_err());
        assert!(validate_sharepoint_site_url("https://user:pass@contoso.sharepoint.com/sites/Obra1").is_err());
        assert!(validate_sharepoint_site_url("https://contoso.sharepoint.com/sites/Obra1?a=1").is_err());
        assert!(validate_sharepoint_site_url("https://evil.example.com/sites/Obra1").is_err());
        assert!(validate_sharepoint_site_url("https://sharepoint.com/sites/Obra1").is_err());
    }

    #[test]
    fn test_validate_server_relative_url() {
        assert!(validate_server_relative_url("/sites/Obra1/Shared Documents/Sub").is_ok());
        assert!(validate_server_relative_url("sites/Obra1").is_err());
        assert!(validate_server_relative_url("/sites/Obra1/../Other").is_err());
        assert!(validate_server_relative_url("/sites/Obra1/a\0b").is_err());
    }

    #[test]
    fn test_encode_odata_str_and_truncate_error() {
        assert_eq!(encode_odata_str("a'b/c"), "a%27%27b%2Fc");
        let long = "x".repeat(600);
        let trunc = truncate_error_body(&long);
        assert_eq!(trunc.len(), 515);
        assert!(trunc.ends_with("..."));
        assert!(validate_next_link(
            "https://graph.microsoft.com/v1.0/groups",
            "https://user:pass@graph.microsoft.com/v1.0/groups"
        )
        .is_err());
    }

    #[tokio::test]
    async fn test_send_with_retry_handles_429_and_503_then_succeeds() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let responses = [
                "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                "HTTP/1.1 503 Service Unavailable\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}",
            ];
            for resp in responses {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf).await;
                stream.write_all(resp.as_bytes()).await.unwrap();
                stream.flush().await.unwrap();
            }
        });

        let client = reqwest::Client::new();
        let url = format!("http://{}/test", addr);
        let resp = send_with_retry(|| client.get(&url)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = resp.text().await.unwrap();
        assert_eq!(body, "{\"ok\":true}");
        server.await.unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn test_write_private_file_sets_0600_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("spo_priv_file_{}", std::process::id()));
        let file_path = dir.join("nested").join("secret.json");
        write_private_file(&file_path, b"{\"secret\":true}").unwrap();
        assert_eq!(
            std::fs::read_to_string(&file_path).unwrap(),
            "{\"secret\":true}"
        );
        let mode = std::fs::metadata(&file_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
