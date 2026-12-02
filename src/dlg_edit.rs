//! Editors: song information, search, encoder, relay, event, script, equaliser.
use crate::app::*;
use crate::config::*;
use crate::core::*;
use crate::dialogs::*;
use crate::dsp::fader_db;
use crate::library::Id;
use crate::library::*;
use crate::panels::mi;
use crate::theme::*;
use crate::widgets::{list, Col, Row};
use egui::*;
use std::sync::atomic::Ordering::*;

impl Studio {
    pub fn song_info(&mut self, ctx: &Context, mid: Pos2) {
        let mut e = match self.dlg.song.take() {
            Some(e) => e,
            None => return,
        };
        let (mut open, mut save, mut cancel, mut tags) = (true, false, false, false);
        win("Song information", 640.0).id(egui::Id::new("songinfo")).open(&mut open).default_pos(mid).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (i, t) in ["Info", "Picture", "Lyrics", "Comments", "Details", "Reporting fields", "Settings", "Fading"].iter().enumerate() {
                    ui.selectable_value(&mut e.tab, i, *t);
                }
            });
            ui.separator();
            ui.set_min_height(380.0);
            let s = &mut e.s;
            match e.tab {
                0 => {
                    for (t, v) in [("Artist", &mut s.artist), ("Title", &mut s.title), ("Album", &mut s.album), ("Year", &mut s.year), ("Genre", &mut s.genre), ("Label", &mut s.label), ("Composer", &mut s.composer), ("Website", &mut s.website), ("Buy CD", &mut s.buycd), ("Mood", &mut s.mood)] {
                        txt(ui, t, v);
                    }
                    row(ui, "Track#", |ui| num(ui, &mut s.trackno, 0, 999));
                    row(ui, "Rating", |ui| {
                        ui.add(Slider::new(&mut s.rating, 0..=9));
                    });
                    row(ui, "Type", |ui| {
                        let items: Vec<(char, String)> = TYPES.iter().map(|t| (t.0, format!("{} - {}", t.0, t.1))).collect();
                        let r: Vec<(char, &str)> = items.iter().map(|t| (t.0, t.1.as_str())).collect();
                        combo(ui, "stype", &mut s.kind, &r)
                    });
                    row(ui, "Rotation category", |ui| {
                        let b = band(s.weight);
                        ui.add(Slider::new(&mut s.weight, 0.0..=100.0).fixed_decimals(1).text(b));
                    });
                }
                1 => {
                    ui.horizontal(|ui| {
                        if ui.button("Load").clicked() {
                            if let Some(p) = rfd::FileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg"]).pick_file() {
                                let n = format!("{}.{}", s.id, p.extension().and_then(|x| x.to_str()).unwrap_or("png"));
                                if std::fs::copy(&p, self.c.dir.join("pictures").join(&n)).is_ok() {
                                    self.tex.remove(&n);
                                    s.picture = n;
                                }
                            }
                        }
                        if ui.button("Clear").clicked() {
                            s.picture.clear();
                        }
                        if ui.button("FTP upload picture").clicked() && !s.picture.is_empty() {
                            self.c.ftp_queue.lock().push((self.c.dir.join("pictures").join(&s.picture), s.picture.clone()));
                        }
                    });
                    let (r, _) = ui.allocate_exact_size(vec2(260.0, 260.0), Sense::hover());
                    match self.cover(ui.ctx(), &s.picture) {
                        Some(t) => {
                            ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        None => disc(ui.painter(), r, &format!("{}{}", s.artist, s.title), self.spin, 0.0),
                    }
                }
                2 | 3 => {
                    let v = if e.tab == 2 { &mut s.lyrics } else { &mut s.info };
                    ScrollArea::vertical().max_height(360.0).show(ui, |ui| ui.add(TextEdit::multiline(v).desired_width(f32::INFINITY).desired_rows(20)));
                }
                4 => {
                    let d = |t: Option<chrono::NaiveDateTime>| t.map(|t| t.format("%Y-%m-%d %H:%M").to_string()).unwrap_or("never".into());
                    for (k, v) in [
                        ("Date added", d(Some(s.added))),
                        ("Last played", d(s.played)),
                        ("Last requested", d(s.last_req)),
                        ("Play count", s.count.to_string()),
                        ("Request count", s.requested.to_string()),
                        ("Duration", mmss(s.dur)),
                        ("Beats per minute", s.bpm.to_string()),
                        ("Song ID", s.id.to_string()),
                        ("Weight", format!("{:.1}", s.weight)),
                        ("Balance", format!("{:.4}", s.balance)),
                        ("Status", if s.gone { "Missing".into() } else { "Normal".into() }),
                        ("Filename", s.file.clone()),
                    ] {
                        row(ui, k, |ui| {
                            ui.add(Label::new(v).selectable(true));
                        });
                    }
                }
                5 => {
                    for (t, v) in [("Label", &mut s.label), ("Year", &mut s.year), ("P-Line", &mut s.pline), ("ISRC", &mut s.isrc), ("Catalog#", &mut s.catalog), ("Composer", &mut s.composer), ("UPC", &mut s.upc)] {
                        txt(ui, t, v);
                    }
                    row(ui, "Rights", |ui| {
                        for (k, n) in [("royaltyfree", "Royalty free"), ("download", "Download"), ("broadcast", "Broadcast"), ("on-demand", "On-demand")] {
                            let mut on = s.rights.split(',').any(|x| x == k);
                            if ui.checkbox(&mut on, n).changed() {
                                let mut p: Vec<&str> = s.rights.split(',').filter(|x| !x.is_empty() && *x != k).collect();
                                if on {
                                    p.push(k);
                                }
                                s.rights = p.join(",");
                            }
                        }
                    });
                }
                6 => {
                    head(ui, "Special settings");
                    ui.horizontal(|ui| {
                        ui.label("Play track");
                        num(ui, &mut s.limit, 0, 9999);
                        ui.label("times and then");
                        ComboBox::from_id_salt("sla").selected_text(s.limit_action.clone()).show_ui(ui, |ui| {
                            for x in LIMIT_ACTIONS {
                                ui.selectable_value(&mut s.limit_action, x.to_string(), x);
                            }
                        });
                        note(ui, "(0: unlimited)");
                    });
                    ui.checkbox(&mut s.overlay, "Track can be overlayed");
                    ui.checkbox(&mut s.gap, "Gap killer");
                    row(ui, "Gain", |ui| {
                        let t = fader_db(255.0 + s.gain);
                        ui.add(Slider::new(&mut s.gain, -255.0..=255.0).fixed_decimals(0).text(t));
                    });
                    head(ui, "Cue points (seconds)");
                    for (n, v) in [("Start", &mut s.cue_start), ("Intro", &mut s.cue_intro), ("Outro", &mut s.cue_outro), ("Crossfade", &mut s.cue_xfade), ("End", &mut s.cue_end)] {
                        row(ui, n, |ui| {
                            let mut on = v.is_some();
                            ui.checkbox(&mut on, "");
                            let mut x = v.unwrap_or(0) as f64 / 1000.0;
                            ui.add_enabled(on, DragValue::new(&mut x).range(0.0..=86400.0).speed(0.1).fixed_decimals(1));
                            *v = if on { Some((x * 1000.0).round() as u32) } else { None };
                        });
                    }
                    let mut del = None;
                    for (i, (n, at)) in s.cue_extra.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add(TextEdit::singleline(n).desired_width(140.0));
                            let mut x = *at as f64 / 1000.0;
                            ui.add(DragValue::new(&mut x).range(0.0..=86400.0).speed(0.1).fixed_decimals(1));
                            *at = (x * 1000.0).round() as u32;
                            if ui.small_button("remove").clicked() {
                                del = Some(i);
                            }
                        });
                    }
                    if let Some(i) = del {
                        s.cue_extra.remove(i);
                    }
                }
                _ => {
                    if ui.checkbox(&mut e.own_fade, "This track has its own fade settings").changed() {
                        s.fade = if e.own_fade { Some(self.c.cfg.lock().x.clone()) } else { None };
                    }
                    if let Some(x) = &mut s.fade {
                        xfade_ui(ui, "songx", x);
                    }
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                save = ui.button("   OK   ").clicked();
                cancel = ui.button("Cancel").clicked();
                tags = ui.button("Save tags to file").clicked();
            });
        });
        if tags {
            match write_tags(&e.s) {
                Ok(()) => self.toast("Tags written to the file", green()),
                Err(m) => self.toast(&format!("Could not write tags: {m}"), red()),
            }
        }
        if save {
            let mut l = self.c.lib.lock();
            if let Some(s) = l.song_mut(e.s.id) {
                // Counters may have moved on while the dialog was open.
                let keep = (s.count, s.played, s.requested, s.balance, s.artist_played, s.title_played, s.album_played);
                *s = e.s;
                (s.count, s.played, s.requested, s.balance, s.artist_played, s.title_played, s.album_played) = keep;
            }
        } else if open && !cancel {
            self.dlg.song = Some(e);
        }
    }

    pub fn search_win(&mut self, ctx: &Context, mid: Pos2) {
        let mut q = match self.dlg.search.take() {
            Some(q) => q,
            None => return,
        };
        let mut open = true;
        const F: [&str; 5] = ["All", "Artist", "Title", "Album", "Filename"];
        win("Search", 560.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(TextEdit::singleline(&mut q.text).desired_width(300.0).hint_text("Artist, title, album..."));
                if !q.started {
                    q.started = true;
                    r.request_focus();
                }
                let items: Vec<(usize, &str)> = F.iter().enumerate().map(|(i, n)| (i, *n)).collect();
                combo(ui, "sf", &mut q.field, &items);
            });
            let key = format!("{}{}", q.text, q.field);
            if key != q.rev {
                q.rev = key;
                q.hits = if q.text.trim().is_empty() { vec![] } else { self.c.lib.lock().search(q.text.trim(), F[q.field]) };
                q.sel = Default::default();
            }
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().max(520.0), 320.0), Sense::hover());
            let mut want = None;
            let cols: [Col; 3] = [("#", 44.0, true), ("Artist - Title", 0.0, false), ("Duration", 62.0, true)];
            let o = {
                let lib = self.c.lib.lock();
                let hits = q.hits.clone();
                let mk = |i: usize| match lib.song(hits[i]) {
                    Some(s) => Row::new(s.id, s.id, vec![(i + 1).to_string(), s.combine(), mmss(s.dur)]),
                    None => Row::new(hits[i], 0, vec![]),
                };
                list(ui, r, "search", &cols, hits.len(), &mut q.sel, &mk, true, &mut |ui| {
                    for (k, n) in ["Queue Bottom", "Queue Top", "Song Info"].iter().enumerate() {
                        if mi(ui, n, "") {
                            want = Some(k);
                        }
                    }
                })
            };
            ui.horizontal(|ui| {
                for (k, n) in ["Queue Bottom", "Queue Top", "Song Info"].iter().enumerate() {
                    if ui.button(*n).clicked() {
                        want = Some(k);
                    }
                }
                ui.label(RichText::new(format!("{} found", q.hits.len())).color(dim()));
            });
            let sel: Vec<Id> = q.hits.iter().filter(|i| q.sel.sel.contains(i)).cloned().collect();
            match want {
                Some(0) => self.c.deliver(&sel, &Dest::QueueBottom),
                Some(1) => self.c.deliver(&sel, &Dest::QueueTop),
                Some(_) => {
                    if let Some(i) = sel.first() {
                        self.dlg.open_song(&self.c, *i);
                    }
                }
                None => {}
            }
            if let Some(id) = o.dbl {
                self.c.lib.lock().enqueue(id, false, None);
                self.toast("Added to the queue", green());
            }
        });
        if open && !ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.dlg.search = Some(q);
        }
    }

    pub fn encoder_win(&mut self, ctx: &Context, mid: Pos2) {
        let (fresh, mut e) = match self.dlg.encoder.take() {
            Some(e) => e,
            None => return,
        };
        let (mut open, mut ok, mut cancel) = (true, false, false);
        win("Encoder", 520.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
            head(ui, "Format");
            row(ui, "Format", |ui| combo(ui, "ek", &mut e.kind, &[(EncKind::Mp3, "MP3"), (EncKind::Ogg, "Ogg Vorbis"), (EncKind::Aac, "AAC (Windows encoder)"), (EncKind::Wav, "WAVE (archive only)")]));
            if e.kind == EncKind::Wav {
                e.server = Server::File;
            } else {
                let b: Vec<(u32, String)> = BITRATES.iter().filter(|b| if e.kind == EncKind::Aac { crate::aac::BITRATES.contains(b) } else if e.samplerate < 32000 { **b <= 160 } else { **b >= 32 }).map(|b| (*b, b.to_string())).collect();
                let br: Vec<(u32, &str)> = b.iter().map(|x| (x.0, x.1.as_str())).collect();
                if !b.iter().any(|x| x.0 == e.bitrate) {
                    e.bitrate = 128;
                }
                row(ui, "Bitrate", |ui| {
                    combo(ui, "eb", &mut e.bitrate, &br);
                    ui.label("kbps");
                });
                if e.kind == EncKind::Ogg {
                    e.joint = false;
                }
                row(ui, "Mode", |ui| {
                    let mut m = if e.mono { 2 } else if e.joint { 1 } else { 0 };
                    let modes: Vec<(i32, &str)> = [(0, "Stereo"), (1, "Joint stereo"), (2, "Mono")].into_iter().filter(|x| e.kind == EncKind::Mp3 || x.0 != 1).collect();
                    combo(ui, "em", &mut m, &modes);
                    e.mono = m == 2;
                    e.joint = m == 1;
                });
                if e.kind == EncKind::Aac && !crate::aac::RATES.contains(&e.samplerate) {
                    e.samplerate = 44100;
                }
                row(ui, "Sampling rate", |ui| {
                    let all = [(22050, "22050"), (24000, "24000"), (32000, "32000"), (44100, "44100"), (48000, "48000")];
                    let rates: Vec<(u32, &str)> = all.into_iter().filter(|r| e.kind != EncKind::Aac || crate::aac::RATES.contains(&r.0)).collect();
                    combo(ui, "es", &mut e.samplerate, &rates);
                    ui.label("Hz");
                });
            }
            head(ui, "Server details");
            if e.kind == EncKind::Ogg && matches!(e.server, Server::ShoutV1 | Server::ShoutV2) {
                e.server = Server::Icecast;
            }
            let kinds: Vec<(Server, &str)> = SERVERS.iter().cloned().filter(|s| e.kind != EncKind::Ogg || matches!(s.0, Server::Icecast | Server::File)).collect();
            row(ui, "Type", |ui| combo(ui, "et", &mut e.server, &kinds));
            if e.server == Server::File {
                row(ui, "Folder", |ui| {
                    ui.add(TextEdit::singleline(&mut e.folder).desired_width(260.0).hint_text("the studio's archive folder"));
                    if ui.button("...").clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            e.folder = p.to_string_lossy().into();
                        }
                    }
                });
            } else {
                txt(ui, "Server IP", &mut e.host);
                row(ui, "Server Port", |ui| num(ui, &mut e.port, 1, 65534));
                row(ui, "Password", |ui| {
                    ui.add(TextEdit::singleline(&mut e.password).password(true).desired_width(300.0));
                });
                match e.server {
                    Server::Icecast => {
                        txt(ui, "User", &mut e.user);
                        txt(ui, "Mount", &mut e.mount);
                    }
                    Server::ShoutV2 => row(ui, "SID", |ui| num(ui, &mut e.sid, 1, 9999)),
                    _ => {}
                }
                head(ui, "Station details");
                txt(ui, "Station name", &mut e.name);
                txt(ui, "Station description", &mut e.description);
                txt(ui, "Genre", &mut e.genre);
                txt(ui, "Website URL", &mut e.url);
                ui.checkbox(&mut e.public, "List on public station listing (recommended)");
                ui.checkbox(&mut e.titles, "Enable title streaming");
                txt(ui, "Caption template", &mut e.caption);
            }
            ui.checkbox(&mut e.auto_start, "Start with the studio");
            ui.separator();
            ui.horizontal(|ui| {
                ok = ui.button("   OK   ").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if ok {
            if fresh {
                e.id = chrono::Local::now().timestamp_millis() as u64;
                self.c.enc.lock().push(crate::encoder::Enc::new(e));
            } else {
                let l = self.c.enc.lock().clone();
                if let Some(x) = l.iter().find(|x| x.cfg.lock().id == e.id) {
                    *x.cfg.lock() = e;
                    if x.running.load(Relaxed) {
                        self.toast("The new settings apply when the encoder is next started", amber());
                    }
                }
            }
            self.c.mark();
        } else if open && !cancel {
            self.dlg.encoder = Some((fresh, e));
        }
    }
    pub fn relay_win(&mut self, ctx: &Context, mid: Pos2) {
        let (at, mut r) = match self.dlg.relay.take() {
            Some(r) => r,
            None => return,
        };
        let (mut open, mut ok, mut cancel) = (true, false, false);
        win("Statistic relay", 440.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
            row(ui, "Server", |ui| combo(ui, "rk", &mut r.kind, &[(RelayKind::Shoutcast1, "SHOUTcast v1"), (RelayKind::Shoutcast2, "SHOUTcast v2"), (RelayKind::Icecast, "IceCast 2")]));
            txt(ui, "Host", &mut r.host);
            row(ui, "Port", |ui| num(ui, &mut r.port, 1, 65535));
            match r.kind {
                RelayKind::Shoutcast2 => row(ui, "SID", |ui| num(ui, &mut r.sid, 1, 9999)),
                RelayKind::Icecast => txt(ui, "Mount", &mut r.mount),
                _ => {}
            }
            txt(ui, "Alias", &mut r.alias);
            ui.separator();
            ui.horizontal(|ui| {
                ok = ui.button("   OK   ").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if ok {
            let mut c = self.c.cfg.lock();
            match at {
                Some(i) if i < c.relays.len() => c.relays[i] = r,
                _ => c.relays.push(r),
            }
            self.c.mark();
        } else if open && !cancel {
            self.dlg.relay = Some((at, r));
        }
    }
    pub fn event_win(&mut self, ctx: &Context, mid: Pos2) {
        let mut x = match self.dlg.event.take() {
            Some(x) => x,
            None => return,
        };
        let (mut open, mut ok, mut cancel) = (true, false, false);
        win("Schedule event", 600.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
            txt(ui, "Event name", &mut x.e.name);
            head(ui, "Time options");
            ui.horizontal(|ui| {
                ui.checkbox(&mut x.recurring, "Recurring Event");
                if x.recurring {
                    let d: Vec<(usize, &str)> = DAYS.iter().enumerate().map(|(i, n)| (i, *n)).collect();
                    combo(ui, "ed", &mut x.day, &d);
                } else {
                    ui.add(TextEdit::singleline(&mut x.date).desired_width(100.0).hint_text("2026-12-31"));
                }
                ui.add(TextEdit::singleline(&mut x.time).desired_width(80.0).hint_text("14:30:00"));
                let t = EvTime { time: x.time.trim().into(), recurring: x.recurring, day: x.day, date: x.date.trim().into() };
                let good = ["%H:%M:%S", "%H:%M"].iter().any(|k| chrono::NaiveTime::parse_from_str(&t.time, k).is_ok()) && (x.recurring || chrono::NaiveDate::parse_from_str(&t.date, "%Y-%m-%d").is_ok());
                if ui.add_enabled(good, Button::new("Add")).clicked() {
                    x.e.times.push(t);
                }
            });
            let mut del = None;
            for (i, t) in x.e.times.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&t.time).color(acc()));
                    ui.label(if t.recurring { DAYS[t.day.min(10)].to_string() } else { t.date.clone() });
                    if ui.small_button("Remove").clicked() {
                        del = Some(i);
                    }
                });
            }
            if let Some(i) = del {
                x.e.times.remove(i);
            }
            if x.e.times.is_empty() {
                ui.label(RichText::new("Add at least one time").small().color(amber()));
            }
            head(ui, "Action");
            for (i, n) in ["Load Clockwheel", "Add files to Queue", "Execute PAL script", "Start/Stop Encoders"].iter().enumerate() {
                ui.radio_value(&mut x.kind, i, *n);
            }
            ui.add_space(4.0);
            match x.kind {
                1 => wheel(ui, &self.c, &mut x.text[1], true),
                3 => {
                    ui.radio_value(&mut x.enc, true, "Start all Encoders");
                    ui.radio_value(&mut x.enc, false, "Stop all Encoders");
                }
                k => row(ui, if k == 0 { "Clockwheel script" } else { "PAL script" }, |ui| {
                    ui.add(TextEdit::singleline(&mut x.text[k]).desired_width(290.0));
                    if ui.button("...").clicked() {
                        let d = rfd::FileDialog::new().set_directory(self.c.dir.join("scripts"));
                        let d = if k == 0 { d.add_filter("Clockwheel scripts", &["cwf", "txt"]) } else { d.add_filter("PAL scripts", &["pal"]) };
                        if let Some(p) = d.pick_file() {
                            x.text[k] = p.to_string_lossy().into();
                        }
                    }
                }),
            }
            ui.separator();
            ui.horizontal(|ui| {
                ok = ui.add_enabled(!x.e.times.is_empty(), Button::new("   OK   ")).clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if ok {
            x.e.action = match x.kind {
                0 => Action::Clockwheel(x.text[0].clone()),
                1 => Action::Queue(x.text[1].clone()),
                2 => Action::Script(x.text[2].clone()),
                _ => Action::Encoders(x.enc),
            };
            // A time that has already passed today must not fire at once.
            let n = now();
            x.e.last = x.e.times.iter().filter_map(|t| due_time(t, n)).max().map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default();
            let mut c = self.c.cfg.lock();
            match c.events.iter().position(|e| e.id == x.e.id) {
                Some(i) => c.events[i] = x.e,
                None => c.events.push(x.e),
            }
            self.c.mark();
        } else if open && !cancel {
            self.dlg.event = Some(x);
        }
    }
    pub fn script_win(&mut self, ctx: &Context, mid: Pos2) {
        let mut e = match self.dlg.script.take() {
            Some(e) => e,
            None => return,
        };
        let mut open = true;
        let file = e.s.file.lock().clone();
        win("PAL script editor", 720.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    e.msg = match std::fs::write(&file, &e.text) {
                        Ok(()) => "Saved".into(),
                        Err(x) => format!("Could not save: {x}"),
                    };
                }
                if ui.button("Check").clicked() {
                    e.msg = crate::pal::check(&e.text).map(|_| "No mistakes found".into()).unwrap_or_else(|x| x);
                }
                if ui.button("Run").clicked() {
                    let _ = std::fs::write(&file, &e.text);
                    e.s.start(&self.c);
                }
                if ui.button("Stop").clicked() {
                    e.s.stop();
                }
                let st = e.s.status.lock().clone();
                ui.label(RichText::new(st).color(green()));
                ui.label(RichText::new(&e.msg).color(amber()));
            });
            note(ui, &file);
            ScrollArea::vertical().max_height(320.0).id_salt("paltext").show(ui, |ui| {
                ui.add(TextEdit::multiline(&mut e.text).code_editor().desired_width(f32::INFINITY).desired_rows(18));
            });
            head(ui, "Output");
            let o = e.s.out.lock().clone();
            ScrollArea::vertical().max_height(120.0).id_salt("palout").stick_to_bottom(true).show(ui, |ui| {
                ui.set_min_size(vec2(680.0, 90.0));
                for l in o {
                    ui.label(RichText::new(l).monospace().size(12.0));
                }
            });
        });
        if open {
            self.dlg.script = Some(e);
        }
    }
    pub fn eq_win(&mut self, ctx: &Context, mid: Pos2) {
        let i = match self.dlg.eq {
            Some(i) => i,
            None => return,
        };
        let mut open = true;
        let name = match i {
            100 => "Sound FX",
            101 => "Voice FX",
            k => crate::engine::DECK_NAMES[k.min(4)],
        };
        let (mut e, mut g) = {
            let s = self.c.eng.st.lock();
            match i {
                100 => (s.fx_eq.clone(), None),
                101 => (s.mic_eq.clone(), None),
                k => (s.decks[k.min(4)].eq_set.clone(), Some(s.decks[k.min(4)].agc_set.clone())),
            }
        };
        win(&format!("{name} - equaliser"), 480.0).id(egui::Id::new("eqwin")).open(&mut open).default_pos(mid).show(ctx, |ui| {
            if g.is_some() {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.dlg.eq_tab, 0, "Equaliser");
                    ui.selectable_value(&mut self.dlg.eq_tab, 1, "Processing (AGC)");
                });
                ui.separator();
            }
            match (&mut g, self.dlg.eq_tab) {
                (Some(g), 1) => agc_ui(ui, g, "deck"),
                _ => eq_ui(ui, &mut e, "deckeq"),
            }
        });
        {
            let mut s = self.c.eng.st.lock();
            match i {
                100 => s.fx_eq = e,
                101 => s.mic_eq = e,
                k => {
                    s.decks[k.min(4)].eq_set = e;
                    if let Some(g) = g {
                        s.decks[k.min(4)].agc_set = g;
                    }
                }
            }
        }
        if !open {
            self.dlg.eq = None;
            self.c.mark();
        }
    }
}
