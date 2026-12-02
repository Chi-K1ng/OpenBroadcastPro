//! Encoders: turn the air signal into MP3, AAC, Ogg Vorbis (or WAVE) and send it to a streaming server or a file.
use crate::config::*;
use crate::core::C;
use base64::Engine as _;
use mp3lame_encoder as lame;
use parking_lot::Mutex;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct Enc {
    pub cfg: Mutex<EncCfg>,
    pub status: Mutex<String>,
    pub detail: Mutex<String>,
    pub running: AtomicBool,
    pub online: AtomicBool,
    pub bytes: AtomicU64,
    pub since: Mutex<Option<Instant>>,
    /// A new song for an Ogg stream (artist, title).
    pub retitle: Mutex<Option<(String, String)>>,
    stop: AtomicBool,
}
impl Enc {
    pub fn new(c: EncCfg) -> Arc<Enc> {
        Arc::new(Enc {
            cfg: Mutex::new(c),
            status: Mutex::new("Idle".into()),
            detail: Mutex::new(String::new()),
            running: AtomicBool::new(false),
            online: AtomicBool::new(false),
            bytes: AtomicU64::new(0),
            since: Mutex::new(None),
            retitle: Mutex::new(None),
            stop: AtomicBool::new(false),
        })
    }
    pub fn stop(&self) {
        self.stop.store(true, Relaxed);
    }
    pub fn start(self: &Arc<Self>, c: &C) {
        if self.running.swap(true, AcqRel) {
            return;
        }
        self.stop.store(false, Relaxed);
        let (e, c) = (self.clone(), c.clone());
        std::thread::spawn(move || {
            let mut wait = 0;
            while !e.stop.load(Relaxed) && !c.quit.load(Relaxed) {
                if wait > 0 {
                    wait -= 1;
                    *e.status.lock() = format!("Retry {}s", wait / 10 + 1);
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                let r = e.session(&c);
                e.online.store(false, Relaxed);
                *e.since.lock() = None;
                if let Err(m) = r {
                    *e.detail.lock() = m.clone();
                    c.say("Encoder", "error", &m);
                    wait = 100; // ten seconds
                } else {
                    break;
                }
            }
            *e.status.lock() = "Stopped".into();
            e.running.store(false, Release);
        });
    }
    fn session(&self, c: &C) -> Result<(), String> {
        let cfg = self.cfg.lock().clone();
        *self.status.lock() = "Connecting".into();
        let mut sink: Box<dyn Write + Send> = match cfg.server {
            Server::File => {
                let dir = if cfg.folder.is_empty() { c.dir.join("archive") } else { cfg.folder.clone().into() };
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let ext = match cfg.kind {
                    EncKind::Mp3 => "mp3",
                    EncKind::Ogg => "ogg",
                    EncKind::Aac => "aac",
                    EncKind::Wav => "wav",
                };
                let p = dir.join(format!("Show {}.{ext}", chrono::Local::now().format("%Y-%m-%d %H-%M-%S")));
                let f = std::fs::File::create(&p).map_err(|e| e.to_string())?;
                *self.detail.lock() = p.to_string_lossy().into();
                if cfg.kind == EncKind::Wav {
                    Box::new(WavFile::new(f).map_err(|e| e.to_string())?)
                } else {
                    Box::new(f)
                }
            }
            _ => Box::new(connect(&cfg)?),
        };
        let now = c.on_air().map(|s| (s.artist.clone(), s.title.clone()));
        *self.retitle.lock() = None;
        let mut enc = match cfg.kind {
            EncKind::Wav if cfg.server == Server::File => Codec::Wav,
            EncKind::Ogg => Codec::Ogg(crate::ogg::Ogg::new(&cfg, now)?),
            EncKind::Aac => Codec::Aac(crate::aac::Aac::new(&cfg)?),
            _ => Codec::Mp3(Mp3::new(&cfg)?),
        };
        let (tx, rx) = sync_channel(1000);
        c.eng.st.lock().taps.push((cfg.id, tx));
        *self.status.lock() = "Encoding".into();
        self.online.store(true, Relaxed);
        self.bytes.store(0, Relaxed);
        *self.since.lock() = Some(Instant::now());
        c.say("Encoder", "info", &format!("{} on {}", cfg.format(), cfg.describe()));
        let m = cfg.clone();
        let c2 = c.clone();
        if cfg.server != Server::File && cfg.titles && cfg.kind != EncKind::Ogg {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(2));
                if let Some(s) = c2.on_air() {
                    let _ = send_title(&m, &caption(&m.caption, &s));
                }
            });
        }
        let r = self.pump(rx, &mut enc, &mut sink, c);
        let b = match &mut enc {
            Codec::Mp3(e) => e.finish(),
            Codec::Ogg(e) => e.finish(),
            Codec::Aac(e) => e.finish(),
            Codec::Wav => vec![],
        };
        let _ = sink.write_all(&b);
        let _ = sink.flush();
        r
    }
    fn pump(&self, rx: Receiver<Arc<Vec<i16>>>, enc: &mut Codec, sink: &mut Box<dyn Write + Send>, c: &C) -> Result<(), String> {
        while !self.stop.load(Relaxed) && !c.quit.load(Relaxed) {
            let b = match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(b) => b,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => return Err("sound engine stopped".into()),
            };
            let out = match enc {
                Codec::Ogg(e) => {
                    let t = self.retitle.lock().take();
                    let mut o = match t {
                        Some((a, t)) => e.retitle(a, t)?,
                        None => vec![],
                    };
                    o.extend(e.encode(&b)?);
                    o
                }
                Codec::Mp3(e) => e.encode(&b)?,
                Codec::Aac(e) => e.encode(&b)?,
                Codec::Wav => b.iter().flat_map(|s| s.to_le_bytes()).collect(),
            };
            if !out.is_empty() {
                sink.write_all(&out).map_err(|e| format!("connection lost ({e})"))?;
                self.bytes.fetch_add(out.len() as u64, Relaxed);
            }
        }
        Ok(())
    }
}

pub enum Codec {
    Mp3(Mp3),
    Ogg(crate::ogg::Ogg),
    Aac(crate::aac::Aac),
    Wav,
}
pub struct Mp3 {
    e: lame::Encoder,
    mono: bool,
    rs: crate::track::Resampler,
    buf: Vec<i16>,
}
impl Mp3 {
    fn new(c: &EncCfg) -> Result<Mp3, String> {
        use lame::Bitrate::*;
        let br = match c.bitrate {
            8 => Kbps8,
            16 => Kbps16,
            24 => Kbps24,
            32 => Kbps32,
            40 => Kbps40,
            48 => Kbps48,
            64 => Kbps64,
            80 => Kbps80,
            96 => Kbps96,
            112 => Kbps112,
            128 => Kbps128,
            160 => Kbps160,
            192 => Kbps192,
            224 => Kbps224,
            256 => Kbps256,
            _ => Kbps320,
        };
        let err = |e: lame::BuildError| format!("encoder settings: {e}");
        let mut b = lame::Builder::new().ok_or("could not start the MP3 encoder")?;
        b.set_num_channels(if c.mono { 1 } else { 2 }).map_err(err)?;
        b.set_sample_rate(c.samplerate).map_err(err)?;
        b.set_output_sample_rate(std::num::NonZeroU32::new(c.samplerate)).map_err(err)?;
        b.set_brate(br).map_err(err)?;
        b.set_mode(if c.mono {
            lame::Mode::Mono
        } else if c.joint {
            lame::Mode::JointStereo
        } else {
            lame::Mode::Stereo
        })
        .map_err(err)?;
        b.set_quality(lame::Quality::Good).map_err(err)?;
        b.set_to_write_vbr_tag(false).map_err(err)?;
        Ok(Mp3 { e: b.build().map_err(err)?, mono: c.mono, rs: crate::track::Resampler::new(crate::track::SR, c.samplerate), buf: vec![] })
    }
    fn encode(&mut self, b: &[i16]) -> Result<Vec<u8>, String> {
        let buf = &mut self.buf;
        for f in b.chunks_exact(2) {
            self.rs.push(f[0] as f32, f[1] as f32, |l, r| {
                buf.push(l.clamp(-32768.0, 32767.0) as i16);
                buf.push(r.clamp(-32768.0, 32767.0) as i16);
            });
        }
        if self.buf.len() < 2304 {
            return Ok(vec![]);
        }
        let n = self.buf.len() / 2;
        let mut out = Vec::with_capacity(lame::max_required_buffer_size(n));
        let r = if self.mono {
            let m: Vec<i16> = self.buf.chunks_exact(2).map(|f| ((f[0] as i32 + f[1] as i32) / 2) as i16).collect();
            self.e.encode_to_vec(lame::MonoPcm(&m), &mut out)
        } else {
            self.e.encode_to_vec(lame::InterleavedPcm(&self.buf), &mut out)
        };
        self.buf.clear();
        r.map_err(|e| format!("encoding failed ({e})"))?;
        Ok(out)
    }
    fn finish(&mut self) -> Vec<u8> {
        let mut out = Vec::with_capacity(7200);
        let _ = self.e.flush_to_vec::<lame::FlushNoGap>(&mut out);
        out
    }
}

struct WavFile {
    f: std::fs::File,
    n: u32,
}
impl WavFile {
    fn new(mut f: std::fs::File) -> std::io::Result<Self> {
        f.write_all(&wav_header(0))?;
        Ok(WavFile { f, n: 0 })
    }
}
impl Write for WavFile {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let k = self.f.write(b)?;
        self.n = self.n.saturating_add(k as u32);
        Ok(k)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        use std::io::{Seek, SeekFrom};
        self.f.seek(SeekFrom::Start(0))?;
        self.f.write_all(&wav_header(self.n))?;
        self.f.seek(SeekFrom::End(0))?;
        self.f.flush()
    }
}
pub fn wav_header(n: u32) -> Vec<u8> {
    let mut h = b"RIFF".to_vec();
    h.extend((36u32.saturating_add(n)).to_le_bytes());
    h.extend(b"WAVEfmt ");
    h.extend(16u32.to_le_bytes());
    h.extend(1u16.to_le_bytes());
    h.extend(2u16.to_le_bytes());
    h.extend(44100u32.to_le_bytes());
    h.extend(176400u32.to_le_bytes());
    h.extend(4u16.to_le_bytes());
    h.extend(16u16.to_le_bytes());
    h.extend(b"data");
    h.extend(n.to_le_bytes());
    h
}
pub fn write_wav(p: &std::path::Path, s: &[i16]) -> std::io::Result<()> {
    let mut b = wav_header((s.len() * 2) as u32);
    b.extend(s.iter().flat_map(|v| v.to_le_bytes()));
    std::fs::write(p, b)
}

fn tcp(host: &str, port: u16) -> Result<TcpStream, String> {
    let a = (host, port).to_socket_addrs().map_err(|e| format!("{host}: {e}"))?.collect::<Vec<_>>();
    let mut last = format!("{host}: not found");
    for x in a {
        match TcpStream::connect_timeout(&x, Duration::from_secs(6)) {
            Ok(s) => {
                let _ = s.set_write_timeout(Some(Duration::from_secs(10)));
                let _ = s.set_read_timeout(Some(Duration::from_secs(8)));
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Err(e) => last = format!("{host}:{port} - {e}"),
        }
    }
    Err(last)
}
fn line(s: &mut TcpStream) -> Result<String, String> {
    let mut o = vec![];
    let mut b = [0u8; 1];
    while o.len() < 1000 {
        match s.read(&mut b) {
            Ok(0) => break,
            Ok(_) if b[0] == b'\n' => break,
            Ok(_) => o.push(b[0]),
            Err(e) => return Err(format!("no answer from server ({e})")),
        }
    }
    Ok(String::from_utf8_lossy(&o).trim().to_string())
}
fn clean(s: &str) -> String {
    s.replace(['\r', '\n'], " ")
}
fn connect(c: &EncCfg) -> Result<TcpStream, String> {
    let p = if c.public { 1 } else { 0 };
    match c.server {
        Server::Icecast => {
            let mut s = tcp(&c.host, c.port)?;
            let auth = base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", c.user, c.password));
            let mount = if c.mount.starts_with('/') { c.mount.clone() } else { format!("/{}", c.mount) };
            let h = format!(
                "SOURCE {} HTTP/1.0\r\nHost: {}:{}\r\nAuthorization: Basic {}\r\nUser-Agent: OpenBroadcastPro/1.0\r\nContent-Type: {}\r\nice-name: {}\r\nice-description: {}\r\nice-url: {}\r\nice-genre: {}\r\nice-public: {}\r\nice-bitrate: {}\r\nice-audio-info: ice-samplerate={};ice-bitrate={};ice-channels={}\r\n\r\n",
                clean(&mount), c.host, c.port, auth, match c.kind { EncKind::Ogg => "application/ogg", EncKind::Aac => "audio/aac", _ => "audio/mpeg" }, clean(&c.name), clean(&c.description), clean(&c.url), clean(&c.genre), p, c.bitrate, c.samplerate, c.bitrate, if c.mono { 1 } else { 2 }
            );
            s.write_all(h.as_bytes()).map_err(|e| e.to_string())?;
            let l = line(&mut s)?;
            if l.contains(" 200") || l.contains(" 100") {
                return Ok(s);
            }
            if l.contains("401") {
                return Err("wrong password (401)".into());
            }
            Err(format!("server answered: {}", if l.is_empty() { "nothing".into() } else { l }))
        }
        _ => {
            // Both SHOUTcast generations accept this source handshake on the port above.
            let mut s = tcp(&c.host, c.port.saturating_add(1))?;
            let pw = if c.server == Server::ShoutV2 { format!("{}:#{}", c.password, c.sid.max(1)) } else { c.password.clone() };
            s.write_all(format!("{}\r\n", clean(&pw)).as_bytes()).map_err(|e| e.to_string())?;
            let l = line(&mut s)?;
            if !l.starts_with("OK") {
                return Err(if l.to_lowercase().contains("invalid") { "invalid server password".into() } else { format!("server answered: {l}") });
            }
            let h = format!(
                "icy-name:{}\r\nicy-genre:{}\r\nicy-url:{}\r\nicy-pub:{}\r\nicy-br:{}\r\ncontent-type:{}\r\n\r\n",
                clean(&c.name), clean(&c.genre), clean(&c.url), p, c.bitrate, if c.kind == EncKind::Aac { "audio/aacp" } else { "audio/mpeg" }
            );
            s.write_all(h.as_bytes()).map_err(|e| e.to_string())?;
            Ok(s)
        }
    }
}
pub fn caption(t: &str, s: &crate::library::Song) -> String {
    let mut o = t.to_string();
    for (k, v) in [("combine", s.combine()), ("artist", s.artist.clone()), ("title", s.title.clone()), ("album", s.album.clone()), ("genre", s.genre.clone()), ("year", s.year.clone())] {
        o = o.replace(&format!("${k}$"), &v).replace(&format!("#{k}#"), &v);
    }
    o
}
pub fn pct(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
pub fn send_title(c: &EncCfg, t: &str) -> Result<(), String> {
    let a = ureq::AgentBuilder::new().timeout(Duration::from_secs(6)).build();
    let base = format!("http://{}:{}", c.host, c.port);
    let r = match c.server {
        Server::Icecast => {
            let auth = base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", c.user, c.password));
            a.get(&format!("{base}/admin/metadata?mode=updinfo&mount={}&song={}&charset=UTF-8", pct(&c.mount), pct(t))).set("Authorization", &format!("Basic {auth}")).call()
        }
        Server::File => return Ok(()),
        _ => {
            let sid = if c.server == Server::ShoutV2 { format!("&sid={}", c.sid.max(1)) } else { String::new() };
            a.get(&format!("{base}/admin.cgi?pass={}&mode=updinfo&song={}{sid}", pct(&c.password), pct(t))).set("User-Agent", "Mozilla (studio)").call()
        }
    };
    r.map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// A stand-in server: returns what the encoder said while logging in.
    fn stand_in(answer_first: &'static str, ice: bool) -> (u16, std::thread::JoinHandle<Vec<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut w = s.try_clone().unwrap();
            let mut r = BufReader::new(s);
            let mut got = vec![];
            let mut first = String::new();
            r.read_line(&mut first).unwrap();
            got.push(first.trim().to_string());
            if ice {
                loop {
                    let mut l = String::new();
                    r.read_line(&mut l).unwrap();
                    if l.trim().is_empty() {
                        break;
                    }
                    got.push(l.trim().to_string());
                }
                w.write_all(answer_first.as_bytes()).unwrap();
            } else {
                w.write_all(answer_first.as_bytes()).unwrap();
                loop {
                    let mut l = String::new();
                    if r.read_line(&mut l).unwrap() == 0 || l.trim().is_empty() {
                        break;
                    }
                    got.push(l.trim().to_string());
                }
            }
            got
        });
        (port, h)
    }
    #[test]
    fn shoutcast_v1_and_v2_login() {
        for (server, pw) in [(Server::ShoutV1, "pw"), (Server::ShoutV2, "pw:#3")] {
            let (port, h) = stand_in("OK2\r\nicy-caps:11\r\n\r\n", false);
            let c = EncCfg { server, host: "127.0.0.1".into(), port: port - 1, password: "pw".into(), sid: 3, kind: EncKind::Aac, bitrate: 128, ..Default::default() };
            let s = connect(&c).unwrap();
            drop(s);
            let got = h.join().unwrap();
            assert_eq!(got[0], pw);
            assert!(got.contains(&"content-type:audio/aacp".to_string()), "{got:?}");
            assert!(got.contains(&"icy-br:128".to_string()), "{got:?}");
        }
        let (port, h) = stand_in("invalid password\r\n", false);
        let c = EncCfg { server: Server::ShoutV1, host: "127.0.0.1".into(), port: port - 1, ..Default::default() };
        assert!(connect(&c).unwrap_err().contains("password"));
        let _ = h.join();
    }
    #[test]
    fn icecast_login_per_format() {
        for (kind, ct) in [(EncKind::Mp3, "audio/mpeg"), (EncKind::Ogg, "application/ogg"), (EncKind::Aac, "audio/aac")] {
            let (port, h) = stand_in("HTTP/1.0 200 OK\r\n\r\n", true);
            let c = EncCfg { server: Server::Icecast, kind, host: "127.0.0.1".into(), port, mount: "/radio".into(), user: "source".into(), password: "hack me".into(), ..Default::default() };
            drop(connect(&c).unwrap());
            let got = h.join().unwrap();
            assert_eq!(got[0], "SOURCE /radio HTTP/1.0");
            assert!(got.contains(&format!("Content-Type: {ct}")), "{got:?}");
            assert!(got.contains(&"Authorization: Basic c291cmNlOmhhY2sgbWU=".to_string()), "{got:?}");
        }
        let (port, h) = stand_in("HTTP/1.0 401 Unauthorized\r\n\r\n", true);
        let c = EncCfg { server: Server::Icecast, host: "127.0.0.1".into(), port, ..Default::default() };
        assert!(connect(&c).unwrap_err().contains("401"));
        let _ = h.join();
    }
}
