//! IDEAS 的检索表单使用 POST。本地页面固定不变，检索词只通过 URL 片段传入。
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use url::Url;

const PAGE: &str = r#"<!doctype html>
<html lang="zh-CN">
<meta charset="utf-8">
<meta name="referrer" content="no-referrer">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; base-uri 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; form-action https://ideas.repec.org/cgi-bin/htsearch2">
<title>检索 IDEAS / RePEc</title>
<style>
:root { color-scheme: light dark; font: 16px "Segoe UI","Microsoft YaHei",sans-serif }
main { max-width: 38rem; margin: 12vh auto; padding: 1.5rem }
h1 { font-size: 1.4rem }
input, button { box-sizing: border-box; font: inherit; border-radius: .55rem; padding: .6rem .9rem }
input { display: block; width: 100%; margin: .5rem 0 1rem; border: 1px solid #888 }
button { background: #1261bc; color: white; border: 0; cursor: pointer }
</style>
<main>
<h1>检索 IDEAS / RePEc</h1>
<p>如果没有自动跳转，请核对检索词后点击下方按钮。</p>
<form id="search" action="https://ideas.repec.org/cgi-bin/htsearch2" method="post" accept-charset="UTF-8" autocomplete="off" rel="noreferrer">
<label for="query">检索词</label>
<input id="query" name="q" type="search" required spellcheck="false">
<button type="submit">在 IDEAS 中检索</button>
</form>
</main>
<script>
const term = decodeURIComponent(location.hash.slice(1));
if (term) {
    document.getElementById('query').value = term;
    document.getElementById('search').submit();
}
</script>
</html>"#;

fn page_url(path: &Path, term: &str) -> io::Result<Url> {
    let mut url = Url::from_file_path(path)
        .map_err(|_| io::Error::other("无法将便携数据目录转换为文件网址"))?;
    // webbrowser 在 Windows 上重写 UNC 网址时会丢失片段。
    if url.has_host() {
        return Err(io::Error::other("IDEAS 检索页需要本地磁盘上的应用数据目录"));
    }
    url.set_fragment(Some(
        &utf8_percent_encode(term.trim(), NON_ALPHANUMERIC).to_string(),
    ));
    Ok(url)
}

pub(super) fn url(term: &str) -> io::Result<String> {
    let path = citemate::portable::data_dir()?.join("ideas-search-v1.html");
    let url = page_url(&path, term)?;
    fs::create_dir_all(path.parent().unwrap())?;
    match File::create_new(&path) {
        Ok(mut file) => file.write_all(PAGE.as_bytes())?,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            if fs::read(&path)? != PAGE.as_bytes() {
                return Err(io::Error::other(format!(
                    "检索页内容已变化，已停止打开。请核对 {}",
                    path.display()
                )));
            }
        }
        Err(e) => return Err(e),
    }
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_fragment_carries_the_term_to_the_fixed_form() {
        let path = std::env::temp_dir()
            .join("测试 #1")
            .join("ideas-search-v1.html");
        let term = r#"</script><b>金融</b> A & B + #?% "C""#;
        let url = page_url(&path, term).unwrap();
        let reopened = Url::parse(url.as_str()).unwrap();
        assert_eq!(reopened.to_file_path().unwrap(), path);
        assert!(reopened.query().is_none());
        assert!(!PAGE.contains(term));
        assert!(
            PAGE.contains(r#"action="https://ideas.repec.org/cgi-bin/htsearch2" method="post""#)
        );
        assert!(PAGE.contains(r#"name="referrer" content="no-referrer""#));
        assert!(PAGE.contains(r#"<button type="submit">"#));
        assert!(PAGE.contains(r#"name="q""#));
        let script = PAGE
            .split_once("<script>")
            .unwrap()
            .1
            .split_once("</script>")
            .unwrap()
            .0;
        let runtime = rquickjs::Runtime::new().unwrap();
        let context = rquickjs::Context::full(&runtime).unwrap();
        context.with(|ctx| {
            ctx.globals()
                .set("hash", format!("#{}", reopened.fragment().unwrap()))
                .unwrap();
            let harness = r#"
                const location = {hash};
                const query = {value: ''};
                const search = {submit() { result = query.value; }};
                const document = {getElementById(id) { return {query, search}[id]; }};
                let result;
            "#;
            let submitted = ctx
                .eval::<String, _>(format!("{harness}\n{script}\nresult"))
                .unwrap();
            assert_eq!(submitted, term);
        });
    }

    #[test]
    #[cfg(windows)]
    fn refuses_a_network_path_before_writing() {
        assert!(page_url(Path::new(r"\\example.test\share\ideas.html"), "finance").is_err());
    }
}
