//! Everything on the network apart from encoders: web requests, listener counts, web pages, FTP.
use crate::config::*;
use crate::core::C;
use crate::encoder::{caption, pct};
use crate::library::*;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::atomic::Ordering::*;
use std::time::Duration;

#[derive(Clone, Default)]
pub struct RelayStat {
    pub online: bool,
    pub listeners: u32,
    pub peak: u32,
    pub max: u32,
    pub server: String,
    pub format: String,
    pub detail: String,
}
pub const TEMPLATE: &str = "<!doctype html>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"refresh\" content=\"30\">\n<title>$station$</title>\n<style>body{background:#050b14;color:#cfe9ff;font:18px Segoe UI,sans-serif;text-align:center;padding:60px}h1{color:#27e0ff}small{color:#7d93ab}</style>\n<h1>$station$</h1>\n<p>Now playing</p>\n<h2>$artist$</h2>\n<h2>$title$</h2>\n<p><small>$album$ &middot; $duration$</small></p>\n<p><small>Listeners: $listeners$ &middot; Updated $time$</small></p>\n<h3>Recently played</h3>\n$history$\n<h3>Coming up</h3>\n$queue$\n";

pub fn get(url: &str) -> Result<String, String> {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(8)).build().get(url).set("User-Agent", "Mozilla/5.0 (studio)").call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn start(c: &C) {
    let c1 = c.clone();
    std::thread::spawn(move || relays(&c1));
    let c2 = c.clone();
    std::thread::spawn(move || web(&c2));
    let c3 = c.clone();
    std::thread::spawn(move || ftp_worker(&c3));
}

// ---- Listener statistics --------------------------------------------------------------
fn relays(c: &C) {
    let mut first = true;
    loop {
        let list = c.cfg.lock().relays.clone();
        for (i, r) in list.iter().enumerate() {
            let s = poll(r);
            let mut st = c.relays.lock();
            while st.len() < list.len() {
                st.push(RelayStat::default());
            }
            st.truncate(list.len());
            if let Some(x) = st.get_mut(i) {
                let peak = x.peak;
                *x = s;
                x.peak = x.peak.max(peak).max(x.listeners);
            }
        }
        if list.is_empty() {
            c.relays.lock().clear();
        }
        for _ in 0..if first { 10 } else { 300 } {
            if c.quit.load(Relaxed) {
                return;
            }
            if c.cfg.lock().relays.len() != list.len() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        first = false;
    }
}
fn poll(r: &RelayCfg) -> RelayStat {
    let base = format!("http://{}:{}", r.host, r.port);
    let mut s = RelayStat::default();
    let n = |v: &serde_json::Value| v.as_u64().or_else(|| v.as_str().and_then(|x| x.parse().ok())).unwrap_or(0) as u32;
    let res: Result<(), String> = (|| {
        match r.kind {
            RelayKind::Shoutcast1 => {
                s.server = "SHOUTcast v1".into();
                let t = get(&format!("{base}/7.html"))?;
                let t = t.split("<body>").nth(1).unwrap_or(&t).split("</body>").next().unwrap_or("").to_string();
                let f: Vec<&str> = t.splitn(7, ',').collect();
                if f.len() < 7 {
                    return Err("unexpected answer".into());
                }
                let k = |i: usize| f[i].trim().parse::<u32>().unwrap_or(0);
                s.listeners = k(0);
                s.online = k(1) == 1;
                s.peak = k(2);
                s.max = k(3);
                s.format = format!("MP3 {} kb/s", f[5].trim());
                s.detail = f[6].trim().into();
            }
            RelayKind::Shoutcast2 => {
                s.server = "SHOUTcast v2".into();
                let v: serde_json::Value = serde_json::from_str(&get(&format!("{base}/stats?sid={}&json=1", r.sid.max(1)))?).map_err(|e| e.to_string())?;
                s.listeners = n(&v["currentlisteners"]);
                s.peak = n(&v["peaklisteners"]);
                s.max = n(&v["maxlisteners"]);
                s.online = n(&v["streamstatus"]) == 1;
                s.format = format!("{} {} kb/s", v["content"].as_str().unwrap_or("").replace("audio/", ""), v["bitrate"].as_str().unwrap_or(""));
                s.detail = v["songtitle"].as_str().unwrap_or("").into();
            }
            RelayKind::Icecast => {
                s.server = "IceCast".into();
                let v: serde_json::Value = serde_json::from_str(&get(&format!("{base}/status-json.xsl"))?).map_err(|e| e.to_string())?;
                let src = &v["icestats"]["source"];
                let all: Vec<&serde_json::Value> = match src {
                    serde_json::Value::Array(a) => a.iter().collect(),
                    serde_json::Value::Object(_) => vec![src],
                    _ => vec![],
                };
                let m = all.iter().find(|x| x["listenurl"].as_str().map(|u| u.ends_with(&r.mount)).unwrap_or(false)).ok_or("the mount is not on the server")?;
                s.online = true;
                s.listeners = n(&m["listeners"]);
                s.peak = n(&m["listener_peak"]);
                s.format = format!("{} {} kb/s", m["server_type"].as_str().unwrap_or("").replace("audio/", ""), n(&m["bitrate"]));
                s.detail = m["title"].as_str().unwrap_or("").into();
            }
        }
        Ok(())
    })();
    if let Err(e) = res {
        s.online = false;
        s.detail = e;
    } else if !s.online {
        s.detail = "Server up, no stream".into();
    }
    s
}

// ---- Web requests ----------------------------------------------------------------------
fn query(u: &str, k: &str) -> String {
    let q = u.split_once('?').map(|x| x.1).unwrap_or("");
    for p in q.split('&') {
        let (a, b) = p.split_once('=').unwrap_or((p, ""));
        if a.eq_ignore_ascii_case(k) {
            let mut o = vec![];
            let b = b.as_bytes();
            let mut i = 0;
            while i < b.len() {
                if b[i] == b'%' && i + 2 < b.len() {
                    if let Ok(v) = u8::from_str_radix(&String::from_utf8_lossy(&b[i + 1..i + 3]), 16) {
                        o.push(v);
                        i += 3;
                        continue;
                    }
                }
                o.push(if b[i] == b'+' { b' ' } else { b[i] });
                i += 1;
            }
            return String::from_utf8_lossy(&o).into();
        }
    }
    String::new()
}
fn web(c: &C) {
    let (port, net) = {
        let r = &c.cfg.lock().req;
        (r.port, r.network)
    };
    let host = if net { "0.0.0.0" } else { "127.0.0.1" };
    let s = match tiny_http::Server::http((host, port)) {
        Ok(s) => s,
        Err(e) => {
            *c.http.lock() = format!("Request port {port} is in use");
            c.say("Requests", "warning", &format!("Request port {port} could not be opened ({e})"));
            return;
        }
    };
    *c.http.lock() = format!("Listening on port {port}");
    while !c.quit.load(Relaxed) {
        let rq = match s.recv_timeout(Duration::from_millis(300)) {
            Ok(Some(r)) => r,
            _ => continue,
        };
        let u = rq.url().to_string();
        let peer = rq.remote_addr().map(|a| a.ip().to_string()).unwrap_or_default();
        let path = u.split('?').next().unwrap_or("").trim_end_matches('/').to_string();
        let (body, kind) = match path.as_str() {
            "/req" => {
                let id: Id = query(&u, "songID").parse().unwrap_or(0);
                // Only this computer may speak for somebody else's address.
                let h = query(&u, "host");
                let h = if peer == "127.0.0.1" && !h.is_empty() { h } else { peer };
                let (rr, rules) = {
                    let g = c.cfg.lock();
                    (g.req.clone(), g.rules.clone())
                };
                let code = c.lib.lock().request(id, &h, &query(&u, "name"), &query(&u, "msg"), &rr, &rules);
                let t = request_text(code, &rr);
                let rid = c.lib.lock().requests.last().map(|r| r.id).unwrap_or(0);
                c.say("Requests", if code == 200 { "info" } else { "warning" }, &format!("{h}: {t}"));
                if query(&u, "page") == "1" {
                    (page(c, &format!("<p class=m>{}</p>", esc(&t))), "text/html; charset=utf-8")
                } else {
                    (format!("<?xml version=\"1.0\"?>\n<REQUEST><status><code>{code}</code><message>{}</message><requestID>{rid}</requestID></status></REQUEST>", esc(&t)), "text/xml; charset=utf-8")
                }
            }
            "/now" => {
                let s = c.on_air().unwrap_or_default();
                (serde_json::json!({"artist": s.artist, "title": s.title, "album": s.album, "duration": s.dur, "listeners": c.viewers().0}).to_string(), "application/json")
            }
            _ => {
                let q = query(&u, "q");
                let mut rows = String::new();
                if !q.is_empty() {
                    let l = c.lib.lock();
                    for s in l.search(&q, "All").iter().filter_map(|i| l.song(*i)).filter(|s| s.kind == 'S').take(60) {
                        rows += &format!("<li>{} <a href=\"/req/?songID={}&page=1\">Request</a></li>", esc(&s.combine()), s.id);
                    }
                    if rows.is_empty() {
                        rows = "<li>Nothing found</li>".into();
                    }
                }
                (page(c, &format!("<ul>{rows}</ul>")), "text/html; charset=utf-8")
            }
        };
        let h = tiny_http::Header::from_bytes(&b"Content-Type"[..], kind.as_bytes()).expect("header");
        let _ = rq.respond(tiny_http::Response::from_string(body).with_header(h));
    }
}
fn page(c: &C, inner: &str) -> String {
    let n = c.cfg.lock().station.name.clone();
    let s = c.on_air().map(|s| s.combine()).unwrap_or("Off air".into());
    format!("<!doctype html><meta charset=utf-8><title>{0}</title><style>body{{background:#050b14;color:#cfe9ff;font:17px Segoe UI,sans-serif;max-width:640px;margin:40px auto;padding:0 20px}}h1,a{{color:#27e0ff}}input{{background:#0b1726;color:#fff;border:1px solid #27e0ff;padding:8px;width:70%}}li{{margin:8px 0}}.m{{color:#ff4fd8}}</style><h1>{0}</h1><p>Now playing: <b>{1}</b></p><form><input name=q placeholder=\"Find a song to request\"> <button>Search</button></form>{2}", esc(&n), esc(&s), inner)
}

// ---- Song change ------------------------------------------------------------------------
pub fn song_change(c: &C, id: Id) {
    let s = match c.lib.lock().song(id).cloned() {
        Some(s) => s,
        None => return,
    };
    let list: Vec<EncCfg> = c.enc.lock().iter().filter(|e| e.online.load(Relaxed)).map(|e| e.cfg.lock().clone()).collect();
    for e in list {
        if e.kind == EncKind::Ogg {
            if e.titles {
                if let Some(x) = c.enc.lock().iter().find(|x| x.cfg.lock().id == e.id) {
                    *x.retitle.lock() = Some((s.artist.clone(), s.title.clone()));
                }
            }
        } else if e.titles && e.server != Server::File {
            if let Err(m) = crate::encoder::send_title(&e, &caption(&e.caption, &s)) {
                c.say("Encoder", "warning", &format!("Title not sent: {m}"));
            }
        }
    }
    let (auto, skip) = {
        let g = c.cfg.lock();
        (g.web.auto, g.web.skip)
    };
    if auto && s.dur >= skip * 1000 {
        generate(c);
    }
}
pub fn fill(c: &C, t: &str) -> String {
    let s = c.on_air().unwrap_or_default();
    let l = c.lib.lock();
    let hist: String = l.history.iter().rev().skip(1).take(5).map(|h| format!("<div>{}</div>", esc(&if h.artist.is_empty() { h.title.clone() } else { format!("{} - {}", h.artist, h.title) }))).collect();
    let q: String = l.queue.iter().take(3).filter_map(|q| l.song(q.song)).map(|s| format!("<div>{}</div>", esc(&s.combine()))).collect();
    drop(l);
    let mut o = t.to_string();
    let st = c.cfg.lock().station.clone();
    for (k, v) in [
        ("station", esc(&st.name)),
        ("artist", esc(&s.artist)),
        ("title", esc(&s.title)),
        ("album", esc(&s.album)),
        ("combine", esc(&s.combine())),
        ("genre", esc(&s.genre)),
        ("year", esc(&s.year)),
        ("duration", mmss(s.dur)),
        ("listeners", c.viewers().0.to_string()),
        ("peak", c.viewers().1.to_string()),
        ("time", crate::core::clock()),
        ("history", hist),
        ("queue", q),
        ("website", esc(&st.website)),
    ] {
        o = o.replace(&format!("${k}$"), &v);
    }
    o
}
pub fn generate(c: &C) {
    let w = c.cfg.lock().web.clone();
    for f in w.files {
        match std::fs::read_to_string(&f.input) {
            Ok(t) => {
                let o = fill(c, &t);
                if let Err(e) = std::fs::write(&f.output, o) {
                    c.say("HTML", "error", &format!("{}: {e}", f.output));
                } else if f.ftp {
                    let n = Path::new(&f.output).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                    c.ftp_queue.lock().push((f.output.into(), n));
                }
            }
            Err(e) => c.say("HTML", "error", &format!("{}: {e}", f.input)),
        }
    }
}

// ---- FTP --------------------------------------------------------------------------------
fn flog(c: &C, s: &str) {
    let mut l = c.ftp_log.lock();
    l.push(format!("{} {s}", crate::core::clock()));
    if l.len() > 500 {
        l.drain(..100);
    }
}
fn ftp_worker(c: &C) {
    while !c.quit.load(Relaxed) {
        let q = c.ftp_queue.lock().first().cloned();
        match q {
            None => std::thread::sleep(Duration::from_millis(400)),
            Some((p, n)) => {
                let w = c.cfg.lock().web.clone();
                if w.ftp_host.is_empty() {
                    flog(c, "No FTP server is set up");
                } else if let Err(e) = upload(c, &w, &p, &n) {
                    flog(c, &format!("Error: {e}"));
                }
                let mut l = c.ftp_queue.lock();
                if !l.is_empty() {
                    l.remove(0);
                }
            }
        }
    }
}
fn upload(c: &C, w: &WebCfg, p: &Path, n: &str) -> Result<(), String> {
    let data = std::fs::read(p).map_err(|e| e.to_string())?;
    let s = TcpStream::connect((w.ftp_host.as_str(), w.ftp_port)).map_err(|e| e.to_string())?;
    let t = Some(Duration::from_secs(15));
    let _ = s.set_read_timeout(t);
    let _ = s.set_write_timeout(t);
    let mut r = BufReader::new(s.try_clone().map_err(|e| e.to_string())?);
    let mut s = s;
    let mut reply = |c: &C| -> Result<(u32, String), String> {
        loop {
            let mut l = String::new();
            if r.read_line(&mut l).map_err(|e| e.to_string())? == 0 {
                return Err("connection closed".into());
            }
            flog(c, l.trim());
            let code = l.get(..3).and_then(|x| x.parse().ok()).unwrap_or(0);
            if l.as_bytes().get(3) == Some(&b' ') {
                return Ok((code, l));
            }
        }
    };
    reply(c)?;
    let mut cmd = |c: &C, x: &str, show: &str| -> Result<(u32, String), String> {
        flog(c, &format!("> {show}"));
        s.write_all(format!("{}\r\n", x.replace(['\r', '\n'], "")).as_bytes()).map_err(|e| e.to_string())?;
        let a = reply(c)?;
        if a.0 >= 400 {
            return Err(a.1.trim().into());
        }
        Ok(a)
    };
    cmd(c, &format!("USER {}", w.ftp_user), "USER")?;
    cmd(c, &format!("PASS {}", w.ftp_pass), "PASS ****")?;
    cmd(c, "TYPE I", "TYPE I")?;
    if !w.ftp_dir.is_empty() {
        cmd(c, &format!("CWD {}", w.ftp_dir), "CWD")?;
    }
    let (_, m) = cmd(c, "PASV", "PASV")?;
    let nums: Vec<u16> = m.split('(').nth(1).unwrap_or("").split(')').next().unwrap_or("").split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if nums.len() != 6 {
        return Err("server did not offer a data port".into());
    }
    let mut d = TcpStream::connect((w.ftp_host.as_str(), nums[4] * 256 + nums[5])).map_err(|e| e.to_string())?;
    cmd(c, &format!("STOR {n}"), &format!("STOR {n}"))?;
    d.write_all(&data).map_err(|e| e.to_string())?;
    drop(d);
    flog(c, &format!("Uploaded {n} ({} bytes)", data.len()));
    let _ = cmd(c, "QUIT", "QUIT");
    Ok(())
}
#[allow(dead_code)]
pub fn link(host: &str, q: &str) -> String {
    format!("http://{host}/?q={}", pct(q))
}
