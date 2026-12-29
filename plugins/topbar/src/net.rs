//! What the bar asks the internet, each time for something the user has switched on (weather, lyrics, calendars). Windows' own
//! curl.exe does it, over https only. Call from a worker thread: it waits for the answer.
use crate::json::Json;
use std::{
    io::Write,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};

const LONGEST: usize = 10 << 20; // bytes of an answer

/// curl reads the address from its input, so that a secret one (a calendar's) shows in no list of processes.
fn config(url: &str) -> Option<String> {
    let fine = url.starts_with("https://") && !url.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\'));
    fine.then(|| format!("url = \"{url}\"\n"))
}

pub(crate) fn get(url: &str) -> Option<Vec<u8>> {
    let config = config(url)?;
    let curl = yrust_common::launch::system_program("curl.exe");
    let mut p = Command::new(curl)
        .args(["-q", "-sSLf", "-g", "--proto", "=https", "--proto-redir", "=https", "--max-time", "30", "--max-filesize", &LONGEST.to_string(), "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
        .ok()?;
    p.stdin.take()?.write_all(config.as_bytes()).ok()?;
    let out = p.wait_with_output().ok()?;
    (out.status.success() && out.stdout.len() <= LONGEST).then_some(out.stdout)
}

pub(crate) fn json(url: &str) -> Option<Json> {
    Json::parse(&String::from_utf8_lossy(&get(url)?))
}

/// For a part of an address; a space is "%20", which every service takes.
pub(crate) fn encode(s: &str) -> String {
    yrust_common::store::url_encode(s).replace('+', "%20")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_https_addresses_are_asked() {
        assert_eq!(config("https://a.b/c?d=%20").as_deref(), Some("url = \"https://a.b/c?d=%20\"\n"));
        for bad in ["http://a.b", "file:///c:/x", "https://a.b/\"\noutput=x", "https://a.b/ c", "https://a.b\\c"] {
            assert_eq!(config(bad), None, "{bad}");
        }
        assert_eq!(encode("AC/DC & Me+"), "AC%2FDC%20%26%20Me%2B");
    }
}
