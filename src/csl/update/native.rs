//! 仅用户检查更新时发出请求，保留系统代理和证书校验。
use super::network::{Endpoint, Request};
use anyhow::{ensure, Context, Result};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows::{
    core::{w, Error, HRESULT, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::*,
};

#[derive(Debug)]
pub(super) struct NotFound;
impl std::fmt::Display for NotFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("上游未找到此样式（HTTP 404）")
    }
}
impl std::error::Error for NotFound {}

struct Http(*mut c_void);

impl Http {
    fn new(handle: *mut c_void) -> windows::core::Result<Self> {
        if handle.is_null() {
            Err(Error::from_win32())
        } else {
            Ok(Self(handle))
        }
    }

    fn number(&self, header: u32) -> windows::core::Result<u32> {
        let mut value = 0u32;
        let mut size = std::mem::size_of_val(&value) as u32;
        unsafe {
            WinHttpQueryHeaders(
                self.0,
                header | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&raw mut value).cast()),
                &mut size,
                null_mut(),
            )?;
        }
        Ok(value)
    }
}

impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

pub(super) fn get(req: &Request) -> Result<Vec<u8>> {
    fetch(
        req,
        443,
        WINHTTP_FLAG_SECURE,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    )
    .with_context(|| format!("访问 {} 失败", req.host()))
}

fn fetch(
    req: &Request,
    port: u16,
    flags: WINHTTP_OPEN_REQUEST_FLAGS,
    proxy: WINHTTP_ACCESS_TYPE,
) -> Result<Vec<u8>> {
    let host = HSTRING::from(req.host());
    let path = HSTRING::from(req.path.as_str());
    let limit = req.limit;
    let started = Instant::now();
    // 同步请求。按请求、连接、会话的顺序释放句柄，保留系统证书校验。
    unsafe {
        let session = Http::new(WinHttpOpen(
            w!("CiteMate"),
            proxy,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))
        .context("无法初始化样式库下载")?;
        WinHttpSetTimeouts(session.0, 5000, 8000, 10000, 15000)?;
        let connection = Http::new(WinHttpConnect(session.0, &host, port, 0))
            .context("无法连接样式库更新站点")?;
        let request = Http::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &path,
            PCWSTR::null(),
            PCWSTR::null(),
            null(),
            flags,
        ))
        .context("无法创建样式库下载请求")?;
        let disabled =
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&disabled.to_le_bytes()),
        )?;
        // 无附加请求头时必须传空指针。
        let headers = (req.endpoint == Endpoint::Contents).then(|| {
            "Accept: application/vnd.github.raw+json\r\n"
                .encode_utf16()
                .collect::<Vec<_>>()
        });
        WinHttpSendRequest(request.0, headers.as_deref(), None, 0, 0, 0)
            .context("无法访问样式库，请检查网络连接")?;
        WinHttpReceiveResponse(request.0, null_mut()).context("未收到样式库更新响应")?;
        let status = request.number(WINHTTP_QUERY_STATUS_CODE)?;
        if status == 404 {
            return Err(NotFound.into());
        }
        ensure!(status == 200, "样式库下载失败，服务器返回 HTTP {status}");
        let length = match request.number(WINHTTP_QUERY_CONTENT_LENGTH) {
            Ok(n) => Some(n as usize),
            Err(e) if e.code() == HRESULT::from_win32(ERROR_WINHTTP_HEADER_NOT_FOUND) => None,
            Err(e) => return Err(e).context("无法读取样式库下载大小"),
        };
        read_body(length, limit, |buffer| {
            ensure!(
                started.elapsed() < Duration::from_secs(60),
                "样式库下载超时，请重试"
            );
            let mut count = 0;
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut count,
            )
            .context("样式库下载中断，请重试")?;
            Ok(count as usize)
        })
    }
}

fn read_body(
    length: Option<usize>,
    limit: usize,
    mut read: impl FnMut(&mut [u8]) -> Result<usize>,
) -> Result<Vec<u8>> {
    ensure!(length.is_none_or(|n| n <= limit), "样式库下载大小超出限制");
    let mut bytes = Vec::new();
    let mut buffer = [0; 16384];
    loop {
        let n = read(&mut buffer)?;
        if n == 0 {
            break;
        }
        ensure!(n <= limit - bytes.len(), "样式库下载大小超出限制");
        bytes.extend_from_slice(&buffer[..n]);
    }
    ensure!(
        length.is_none_or(|n| n == bytes.len()),
        "样式库文件下载不完整，请重试"
    );
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn size_limits_and_incomplete_reads_are_checked_without_network() {
        let read = |length, limit| {
            let mut source = &b"abcdef"[..];
            read_body(length, limit, |buf| Ok(source.read(&mut buf[..2])?))
        };
        assert_eq!(read(None, 6).unwrap(), b"abcdef");
        assert_eq!(read(Some(6), 6).unwrap(), b"abcdef");
        assert!(read(None, 5).is_err());
        assert!(read(Some(7), 7).is_err());
        assert!(read_body(Some(7), 6, |_| unreachable!()).is_err());
        assert!(read_body(None, 6, |_| anyhow::bail!("连接中断")).is_err());
    }

    fn mock(response: &'static str) -> Result<Vec<u8>> {
        let server = TcpListener::bind(("127.0.0.1", 0))?;
        let port = server.local_addr()?.port();
        let responder = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut lines = BufReader::new(&stream).lines();
            assert_eq!(
                lines.next().unwrap().unwrap(),
                "GET /styles/sample.csl HTTP/1.1"
            );
            for line in lines {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            stream.write_all(response.as_bytes()).unwrap();
        });
        let result = fetch(
            &Request {
                endpoint: Endpoint::Local,
                path: "/styles/sample.csl".into(),
                limit: 4,
            },
            port,
            WINHTTP_OPEN_REQUEST_FLAGS(0),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
        );
        responder.join().unwrap();
        result
    }

    #[test]
    fn winhttp_get_accepts_only_complete_bounded_responses_without_redirects() {
        assert_eq!(
            mock("HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\ntest").unwrap(),
            b"test"
        );
        assert_eq!(
            mock("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\ntest\r\n0\r\n\r\n")
                .unwrap(),
            b"test"
        );
        for (response, message) in [
            (
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n",
                "HTTP 404",
            ),
            (
                "HTTP/1.1 302 Found\r\nLocation: /other\r\nContent-Length: 0\r\n\r\n",
                "HTTP 302",
            ),
            (
                "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n12345",
                "大小超出限制",
            ),
            (
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n12345\r\n0\r\n\r\n",
                "大小超出限制",
            ),
        ] {
            let error = mock(response).unwrap_err();
            assert!(error.to_string().contains(message), "{error:#}");
        }
        let err = mock("HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nabc").unwrap_err();
        let message = err.to_string();
        assert!(
            message.contains("中断") || message.contains("不完整"),
            "{err:#}"
        );
    }
}
