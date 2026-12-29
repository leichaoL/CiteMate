//! 只访问 Zotero 桌面端的个人库。请求不带文稿内容，也不使用响应里的链接。
use super::Item;
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

#[derive(Deserialize)]
struct Record {
    key: String,
    data: Item,
}

struct Page {
    total: usize,
    version: u64,
    records: Vec<Record>,
}

fn parse(bytes: &[u8]) -> Result<Page> {
    let split = bytes
        .windows(4)
        .position(|b| b == b"\r\n\r\n")
        .context("Zotero 响应头不完整")?;
    let head = std::str::from_utf8(&bytes[..split])?;
    let status = head
        .split_whitespace()
        .nth(1)
        .context("缺少 Zotero 响应状态")?;
    let header = |key: &str| {
        head.lines()
            .filter_map(|s| s.split_once(':'))
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    };
    // 客户端号只用于诊断。库版本用于核对分页快照，实际兼容性由 API 决定。
    let client = || match header("X-Zotero-Version") {
        Some(v) => format!("Zotero {v}"),
        None => "本机 Zotero".into(),
    };
    match status {
        "200" => {}
        "403" => bail!("请在 Zotero 的「设置 → 高级」中开启本地 API，勾选「允许此计算机上的其他应用程序与 Zotero 通讯」后重试。"),
        "404" => bail!(
            "{} 未提供个人库接口（HTTP 404）。请使用支持本地 API v3 的 Zotero 7 或更高版本。",
            client()
        ),
        "501" => bail!(
            "{} 不支持本次本地 API v3 请求（HTTP 501）。请检查客户端版本。",
            client()
        ),
        _ => bail!("{} 返回 HTTP {status}，请检查客户端后重试。", client()),
    }
    match header("Zotero-API-Version") {
        Some("3") => {}
        Some(v) => bail!("{} 返回 API v{v}，核验需要本地 API v3。", client()),
        None => bail!(
            "{} 未返回本地 API 版本。请确认端口 23119 由支持 API v3 的 Zotero 使用。",
            client()
        ),
    }
    let required = |key: &str| header(key).with_context(|| format!("Zotero 未返回 {key}"));
    Ok(Page {
        total: required("Total-Results")?.parse()?,
        version: required("Last-Modified-Version")?.parse()?,
        records: serde_json::from_slice(&bytes[split + 4..])
            .context("无法读取 Zotero 条目，请检查客户端版本")?,
    })
}

const LIMIT: usize = 100;

fn request(start: usize) -> Result<Page> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 23119));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).context(
        "无法连接本机 Zotero（端口 23119）。请启动 Zotero，并确认已在「设置 → 高级」中开启本地 API 后重试。",
    )?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    // 本地 API 返回 HTTP/1.0，以连接关闭作为分页结束标记。
    write!(stream, "GET /api/users/0/items/top?start={start}&limit={LIMIT}&sort=dateAdded&direction=asc HTTP/1.0\r\nHost: 127.0.0.1:23119\r\nZotero-API-Version: 3\r\nConnection: close\r\n\r\n")?;
    let mut buf = Vec::new();
    const PAGE_BYTES: u64 = 32 * 1024 * 1024;
    stream
        .take(PAGE_BYTES + 1)
        .read_to_end(&mut buf)
        .context("读取 Zotero 超时或连接中断，请重试。")?;
    ensure!(
        buf.len() as u64 <= PAGE_BYTES,
        "单页 Zotero 数据超过 32 MB。"
    );
    parse(&buf)
}

fn collect_while(
    active: impl Fn() -> bool,
    mut request: impl FnMut(usize) -> Result<Page>,
) -> Result<(u64, Vec<Item>)> {
    let mut fetch = |start| {
        ensure!(active(), "已停止核验");
        request(start)
    };
    let mut page = fetch(0)?;
    let (total, version) = (page.total, page.version);
    let mut keys = HashSet::new();
    let mut items = Vec::new();
    loop {
        ensure!(
            (page.total, page.version) == (total, version),
            "核验期间 Zotero 文献库已变化，请重新核验。"
        );
        ensure!(
            page.records.len() == LIMIT.min(total - keys.len()),
            "Zotero 返回的条目不完整，请重新核验。"
        );
        for record in page.records {
            ensure!(
                !record.key.is_empty() && keys.insert(record.key.clone()),
                "Zotero 条目重复或缺少标识，请重新核验。"
            );
            if !matches!(
                record.data.kind.as_str(),
                "note" | "attachment" | "annotation"
            ) {
                items.push(Item {
                    key: record.key,
                    ..record.data
                });
            }
        }
        if keys.len() == total {
            break;
        }
        page = fetch(keys.len())?;
    }
    Ok((version, items))
}

pub(super) fn read(active: impl Fn() -> bool) -> Result<(u64, Vec<Item>)> {
    collect_while(active, request)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(start: usize, total: usize) -> Page {
        let records = (start..total.min(start + LIMIT))
            .map(|i| Record {
                key: i.to_string(),
                data: Item {
                    kind: if i == 1 { "note" } else { "book" }.into(),
                    ..Default::default()
                },
            })
            .collect();
        Page {
            total,
            version: 1,
            records,
        }
    }
    #[test]
    fn cancelled_reads_stop_before_the_first_or_next_request() {
        use std::cell::Cell;
        for allowed in [0, 1] {
            let sent = Cell::new(0);
            let result = collect_while(
                || sent.get() < allowed,
                |n| {
                    sent.set(sent.get() + 1);
                    Ok(page(n, 105))
                },
            );
            assert_eq!(sent.get(), allowed);
            assert_eq!(result.err().unwrap().to_string(), "已停止核验");
        }
    }

    #[test]
    fn checks_snapshot_before_using_a_page() {
        let collect = |fetch: fn(usize) -> Result<Page>| collect_while(|| true, fetch);
        let (_, items) = collect(|n| Ok(page(n, 105))).unwrap();
        assert_eq!(items.len(), 104);
        assert!(collect(|_| Ok(page(0, 0))).unwrap().1.is_empty());
        assert!(collect(|n| Ok(Page {
            version: n as u64,
            ..page(n, 101)
        }))
        .is_err());
        assert!(collect(|n| Ok(page(n, 102 - n))).is_err());
        assert!(collect(|n| {
            let mut p = page(n, 101);
            p.records.pop();
            Ok(p)
        })
        .is_err());
        assert!(collect(|n| {
            let mut p = page(n, 101);
            p.records[0].key = "0".into();
            Ok(p)
        })
        .is_err());
    }
    #[test]
    fn compatibility_uses_the_api_and_distinguishes_library_and_client_versions() {
        for client in [
            "",
            "X-Zotero-Version: 7.0.15\r\n",
            "X-Zotero-Version: 10.0.7\r\n",
        ] {
            let raw = format!("HTTP/1.0 200 OK\r\n{client}zotero-api-version: 3\r\nTotal-Results: 0\r\nLast-Modified-Version: 8765\r\n\r\n[]");
            assert_eq!(parse(raw.as_bytes()).unwrap().version, 8765);
        }
        for (status, api, expected) in [
            (403, "", "本地 API"),
            (404, "", "Zotero 7"),
            (501, "", "API v3"),
            (200, "", "未返回"),
            (200, "Zotero-API-Version: 4\r\n", "API v4"),
        ] {
            let raw = format!("HTTP/1.0 {status} Test\r\nx-zotero-version: 8.0.1\r\n{api}Last-Modified-Version: 8765\r\n\r\n[]");
            let message = parse(raw.as_bytes()).err().unwrap().to_string();
            assert!(message.contains(expected), "{message}");
            assert!(!message.contains("8765"));
            if status != 403 {
                assert!(message.contains("Zotero 8.0.1"), "{message}");
            }
        }
    }
    #[test]
    fn rejects_disabled_redirected_or_malformed_libraries() {
        assert!(parse(b"HTTP/1.0 403 Forbidden\r\n\r\n")
            .err()
            .unwrap()
            .to_string()
            .contains("高级"));
        assert!(parse(b"HTTP/1.0 302 Found\r\nLocation: https://example.org\r\n\r\n").is_err());
        let head="HTTP/1.0 200 OK\r\nTotal-Results: 0\r\nlast-modified-version: 2\r\nZotero-API-Version: 3\r\n\r\n";
        assert!(parse(format!("{head}[").as_bytes()).is_err());
        assert_eq!(parse(format!("{head}[]").as_bytes()).unwrap().version, 2);
    }
}
