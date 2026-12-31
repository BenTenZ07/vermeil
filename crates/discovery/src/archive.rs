use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use md5::{Digest, Md5};
use serde::Serialize;
use serde_json::Value;

const HOST: &str = "https://archive.org";

fn agent(total: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(concat!("Vermeil/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(40)))
        .timeout_global(total)
        .build()
        .into()
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn get_json(url: &str) -> Result<Value> {
    let mut r = agent(Some(Duration::from_secs(60)))
        .get(url)
        .call()
        .map_err(|e| anyhow!("The Internet Archive can't be reached right now ({e})."))?;
    r.body_mut()
        .with_config()
        .limit(64 << 20)
        .read_json()
        .context("The Internet Archive sent an unexpected answer.")
}

/// Fields come as a string or a list, depending on the item.
fn list(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
        Value::String(s) => vec![s.clone()],
        Value::Number(n) => vec![n.to_string()],
        _ => vec![],
    }
}

fn one(v: &Value) -> String {
    list(v).join(", ")
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub id: String,
    pub title: String,
    pub creator: String,
    pub date: String,
    pub image: String,
    /// The archive lists a 24-bit FLAC version.
    pub hires: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundPage {
    pub total: u64,
    pub items: Vec<Found>,
}

fn image(id: &str) -> String {
    format!("{HOST}/services/img/{}", encode(id))
}

/// `section`: `live` for the Live Music Archive, `netlabels` for releases.
/// Only items with real FLAC files that may be downloaded are returned.
pub fn search(section: &str, text: &str, hires: bool, sort: &str, page: u32) -> Result<FoundPage> {
    let collection = if section == "netlabels" { "netlabels" } else { "etree" };
    let mut q = format!(
        "collection:({collection}) AND format:({}) AND NOT collection:(stream_only) AND NOT access-restricted-item:(true)",
        if hires { "\"24bit Flac\"" } else { "Flac" }
    );
    // Strip query syntax: the box takes plain words.
    let words: Vec<_> = text
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|w| !w.is_empty() && !matches!(*w, "AND" | "OR" | "NOT" | "TO"))
        .collect();
    if !words.is_empty() {
        let w = words.join(" AND ");
        q += &format!(" AND (title:({w}) OR creator:({w}) OR subject:({w}))");
    }
    let sort = match sort {
        "newest" => "date desc",
        "added" => "publicdate desc",
        _ => "downloads desc",
    };
    let fields = ["identifier", "title", "creator", "date", "format"]
        .map(|f| format!("&fl[]={f}"))
        .concat();
    let v = get_json(&format!(
        "{HOST}/advancedsearch.php?q={}{fields}&sort[]={}&rows=40&page={}&output=json",
        encode(&q),
        encode(sort),
        page.max(1)
    ))?;
    let r = &v["response"];
    let items = r["docs"]
        .as_array()
        .ok_or_else(|| anyhow!("The Internet Archive couldn't run this search."))?
        .iter()
        .map(|d| {
            let id = one(&d["identifier"]);
            Found {
                title: one(&d["title"]),
                creator: one(&d["creator"]),
                date: one(&d["date"]).chars().take(10).collect(),
                image: image(&id),
                hires: list(&d["format"]).iter().any(|f| f == "24bit Flac"),
                id,
            }
        })
        .collect();
    Ok(FoundPage { total: r["numFound"].as_u64().unwrap_or(0), items })
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteFile {
    /// Path inside the archive item.
    pub name: String,
    pub title: String,
    pub track: Option<u32>,
    pub seconds: Option<f64>,
    pub bytes: u64,
    pub md5: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Format {
    pub name: String,
    pub lossless: bool,
    pub bytes: u64,
    pub files: Vec<RemoteFile>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub title: String,
    pub creator: String,
    pub date: String,
    pub venue: String,
    pub description: String,
    pub license: Option<String>,
    pub image: String,
    pub page: String,
    /// Why downloading isn't offered, if it isn't.
    pub restricted: Option<String>,
    pub formats: Vec<Format>,
}

fn seconds(v: &Value) -> Option<f64> {
    let s = one(v);
    if s.contains(':') {
        s.split(':').try_fold(0.0, |a, p| Some(a * 60.0 + p.parse::<f64>().ok()?))
    } else {
        s.parse().ok()
    }
}

fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut tag = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => {
                inside = true;
                tag.clear();
            }
            '>' if inside => {
                inside = false;
                let t = tag.to_ascii_lowercase();
                if ["br", "/p", "/div", "/li"].iter().any(|x| t.starts_with(x)) {
                    out.push('\n');
                }
            }
            _ if inside => tag.push(c),
            _ => out.push(c),
        }
    }
    for (a, b) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")] {
        out = out.replace(a, b);
    }
    let lines: Vec<_> = out.lines().map(str::trim).collect();
    let mut text = lines.join("\n");
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    text.trim().chars().take(6000).collect()
}

pub fn item(id: &str) -> Result<Item> {
    let v = get_json(&format!("{HOST}/metadata/{}", encode(id)))?;
    if v["metadata"].is_null() {
        bail!("The Internet Archive no longer has this item.");
    }
    Ok(parse_item(id, &v))
}

fn parse_item(id: &str, v: &Value) -> Item {
    let m = &v["metadata"];
    let collections = list(&m["collection"]);
    let restricted = if collections.iter().any(|c| c == "stream_only") {
        Some("The artist allows streaming on archive.org only, not downloads.".to_string())
    } else if one(&m["access-restricted-item"]) == "true" {
        Some("Access to this item is restricted by the Internet Archive.".to_string())
    } else {
        None
    };
    let empty = vec![];
    let files = v["files"].as_array().unwrap_or(&empty);
    // Titles often sit on the MP3 or WAV sibling of a FLAC.
    let stem = |n: &str| n.rsplit_once('.').map_or(n.to_owned(), |x| x.0.to_owned());
    let title_of = |name: &str| {
        files
            .iter()
            .filter(|f| stem(&one(&f["name"])) == stem(name))
            .map(|f| (one(&f["title"]), one(&f["track"])))
            .find(|(t, _)| !t.is_empty())
    };
    let mut formats: Vec<Format> = vec![];
    if restricted.is_none() {
        for (label, name, ext, lossless) in [
            ("24bit Flac", "FLAC 24-bit", "flac", true),
            ("Flac", "FLAC", "flac", true),
            ("VBR MP3", "MP3", "mp3", false),
        ] {
            let mut out: Vec<RemoteFile> = files
                .iter()
                .filter(|f| {
                    let from = one(&f["original"]).to_lowercase();
                    one(&f["format"]) == label
                        && one(&f["private"]) != "true"
                        && one(&f["name"]).to_lowercase().ends_with(ext)
                        // A FLAC made from a lossy upload isn't lossless.
                        && !(lossless && [".mp3", ".ogg", ".m4a", ".aac"].iter().any(|x| from.ends_with(x)))
                })
                .map(|f| {
                    let name = one(&f["name"]);
                    let own = (one(&f["title"]), one(&f["track"]));
                    let (title, track) = if own.0.is_empty() { title_of(&name).unwrap_or(own) } else { own };
                    RemoteFile {
                        title: if title.is_empty() { stem(name.rsplit('/').next().unwrap_or(&name)) } else { title },
                        track: track.split('/').next().and_then(|t| t.trim().parse().ok()),
                        seconds: seconds(&f["length"]),
                        bytes: one(&f["size"]).parse().unwrap_or(0),
                        md5: one(&f["md5"]),
                        name,
                    }
                })
                .collect();
            out.sort_by(|a, b| a.name.cmp(&b.name));
            if !out.is_empty() {
                formats.push(Format {
                    name: name.into(),
                    lossless,
                    bytes: out.iter().map(|f| f.bytes).sum(),
                    files: out,
                });
            }
        }
    }
    let venue = [one(&m["venue"]), one(&m["coverage"])]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    Item {
        id: id.into(),
        title: one(&m["title"]),
        creator: one(&m["creator"]),
        date: one(&m["date"]).chars().take(10).collect(),
        venue,
        description: plain(&list(&m["description"]).join("\n")),
        license: Some(one(&m["licenseurl"])).filter(|s| s.starts_with("http")),
        image: image(id),
        page: format!("{HOST}/details/{}", encode(id)),
        restricted,
        formats,
    }
}

/// Makes a name Windows accepts, and keeps it inside its folder.
pub fn safe_name(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .take(120)
        .collect();
    out = out.trim().trim_end_matches('.').trim().to_string();
    let stem = out.split('.').next().unwrap_or("").to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    if out.is_empty() || device {
        out.insert(0, '_');
    }
    out
}

/// Fetches one file, checks it, and only then gives it its final name.
/// `progress` receives newly read bytes and returns false to cancel.
pub fn download(
    item: &str,
    file: &RemoteFile,
    dir: &Path,
    lossless: bool,
    progress: &mut dyn FnMut(u64) -> bool,
) -> Result<PathBuf> {
    let name = safe_name(file.name.rsplit('/').next().unwrap_or(&file.name));
    let to = dir.join(&name);
    std::fs::create_dir_all(dir)?;
    // A file only gets this name after passing its checksum.
    if to.exists() {
        progress(file.bytes);
        return Ok(to);
    }
    let path: Vec<_> = file.name.split('/').map(encode).collect();
    let url = format!("{HOST}/download/{}/{}", encode(item), path.join("/"));
    let mut resp = agent(None)
        .get(&url)
        .call()
        .map_err(|e| anyhow!("{} couldn't be downloaded ({e}).", file.title))?;
    let part = dir.join(format!("{name}.part"));
    let result = (|| -> Result<()> {
        let mut r = resp.body_mut().with_config().limit(u64::MAX).reader();
        let mut out = File::create(&part)?;
        let mut hash = Md5::new();
        let mut buf = vec![0u8; 1 << 17];
        let mut head = Vec::new();
        loop {
            let n = r.read(&mut buf).map_err(|e| anyhow!("The connection dropped ({e})."))?;
            if n == 0 {
                break;
            }
            if head.len() < 4 {
                head.extend_from_slice(&buf[..n.min(16)]);
            }
            hash.update(&buf[..n]);
            out.write_all(&buf[..n]).context("Writing to disk failed")?;
            if !progress(n as u64) {
                bail!("Cancelled");
            }
        }
        out.sync_all()?;
        let got = format!("{:x}", hash.finalize());
        if !file.md5.is_empty() && got != file.md5 {
            bail!("{} arrived damaged. Try again.", file.title);
        }
        if lossless && !(head.starts_with(b"fLaC") || head.starts_with(b"ID3")) {
            bail!("{} is listed as FLAC but isn't one, so it was discarded.", file.title);
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, &to)?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(collection: Value) -> Value {
        json!({"metadata": {"title": "T", "creator": ["A", "B"], "date": "2017", "collection": collection,
                 "description": "Line<br>two &amp; <b>three</b>"},
               "files": [
                 {"name": "b.flac", "format": "Flac", "size": "10", "md5": "x", "length": "12.5", "original": "b.wav"},
                 {"name": "a.flac", "format": "Flac", "size": "20", "md5": "y", "length": "0:30"},
                 {"name": "a.mp3", "format": "VBR MP3", "size": "5", "title": "Side A", "track": "1"},
                 {"name": "fake.flac", "format": "Flac", "size": "9", "original": "fake.mp3"},
                 {"name": "p.flac", "format": "Flac", "size": "9", "private": "true"}]})
    }

    #[test]
    fn items_list_only_genuine_downloads() {
        let i = parse_item("x", &sample(json!(["etree"])));
        assert_eq!(i.formats.len(), 2);
        assert_eq!((i.formats[0].name.as_str(), i.formats[0].bytes), ("FLAC", 30));
        let f = &i.formats[0].files;
        assert_eq!(f.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a.flac", "b.flac"]);
        assert_eq!((f[0].title.as_str(), f[0].track, f[0].seconds), ("Side A", Some(1), Some(30.0)));
        assert_eq!((i.creator.as_str(), i.description.as_str()), ("A, B", "Line\ntwo & three"));
    }

    #[test]
    fn stream_only_items_offer_nothing() {
        let i = parse_item("x", &sample(json!(["etree", "stream_only"])));
        assert!(i.formats.is_empty() && i.restricted.is_some());
    }

    #[test]
    fn names_are_safe() {
        assert_eq!(safe_name("../../a:b?.flac"), ".._.._a_b_.flac");
        assert_eq!(safe_name("CON.flac"), "_CON.flac");
        assert_eq!(safe_name("  "), "_");
    }

    /// Talks to archive.org: `cargo test -p vermeil-discovery -- --ignored`
    #[test]
    #[ignore = "needs the internet"]
    fn live_round_trip() {
        let p = search("live", "jack johnson bonnaroo", false, "popular", 1).unwrap();
        let hit = p.items.iter().find(|i| i.id == "jj2008-06-14.mk4").expect("known item");
        let i = item(&hit.id).unwrap();
        let f = &i.formats[0].files[0];
        let dir = tempfile::tempdir().unwrap();
        let mut n = 0;
        let to = download(&i.id, f, dir.path(), true, &mut |b| { n += b; true }).unwrap();
        assert_eq!((n, to.metadata().unwrap().len()), (f.bytes, f.bytes));
        let gd = item("gd77-05-08.sbd.hicks.4982.sbeok.shnf").unwrap();
        assert!(gd.restricted.is_some() && gd.formats.is_empty());
        assert!(search("netlabels", "", true, "newest", 1).unwrap().items.iter().all(|i| i.hires));
    }
}
