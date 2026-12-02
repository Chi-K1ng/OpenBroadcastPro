//! Reports, small prompts, maintenance jobs, help and about.
use crate::app::*;
use crate::core::*;
use crate::dialogs::*;
use crate::library::Id;
use crate::library::*;
use crate::theme::*;
use crate::widgets::{dropped, list, Col, Row};
use egui::*;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

impl Studio {
    pub fn reports_win(&mut self, ctx: &Context, mid: Pos2) {
        let (mut kind, mut span) = match self.dlg.reports {
            Some(r) => r,
            None => return,
        };
        let mut open = true;
        let mut out: Option<bool> = None;
        let cut = match span {
            0 => now() - chrono::Duration::days(1),
            1 => now() - chrono::Duration::days(7),
            2 => now() - chrono::Duration::days(31),
            _ => chrono::NaiveDateTime::MIN,
        };
        let (heads, rows): (Vec<&'static str>, Vec<Vec<String>>) = {
            let l = self.c.lib.lock();
            let h: Vec<&Hist> = l.history.iter().filter(|h| h.at >= cut).collect();
            match kind {
                0 => {
                    let v = h.iter().rev().take(5000).map(|h| vec![h.at.format("%Y-%m-%d %H:%M:%S").to_string(), h.artist.clone(), h.title.clone(), h.album.clone(), h.label.clone(), h.isrc.clone(), mmss(h.dur), h.listeners.to_string()]);
                    (vec!["Played at", "Artist", "Title", "Album", "Label", "ISRC", "Duration", "Listeners"], v.collect())
                }
                1 | 2 => {
                    let mut m: std::collections::HashMap<String, u32> = Default::default();
                    for x in &h {
                        *m.entry(if kind == 1 { format!("{} - {}", x.artist, x.title) } else { x.artist.clone() }).or_default() += 1;
                    }
                    let mut v: Vec<(String, u32)> = m.into_iter().collect();
                    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
                    (vec![if kind == 1 { "Song" } else { "Artist" }, "Plays"], v.into_iter().take(1000).map(|x| vec![x.0, x.1.to_string()]).collect())
                }
                _ => {
                    let v = l.requests.iter().rev().filter(|r| r.at >= cut).take(2000).map(|r| vec![r.at.format("%Y-%m-%d %H:%M:%S").to_string(), l.song(r.song).map(|s| s.combine()).unwrap_or_default(), r.host.clone(), if r.code == 200 { r.status.clone() } else { format!("refused ({})", r.code) }]);
                    (vec!["When", "Song", "From", "Result"], v.collect())
                }
            }
        };
        win("Reports", 800.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
            ui.horizontal(|ui| {
                combo(ui, "rpk", &mut kind, &[(0, "Play history"), (1, "Top songs"), (2, "Top artists"), (3, "Requests")]);
                combo(ui, "rps", &mut span, &[(0, "Last day"), (1, "Last week"), (2, "Last month"), (3, "Everything")]);
                for (t, v) in [("Export CSV", true), ("Export HTML", false)] {
                    if ui.button(t).clicked() {
                        out = Some(v);
                    }
                }
            });
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().max(740.0), 400.0), Sense::hover());
            let cols: Vec<Col> = heads.iter().map(|h| (*h, match *h { "Played at" | "When" => 140.0, "Duration" | "Listeners" | "Plays" => 70.0, "ISRC" => 90.0, _ => 0.0 }, false)).collect();
            let mk = |i: usize| Row::new(i as Id + 1, 0, rows[i].clone());
            list(ui, r, "report", &cols, rows.len(), &mut Default::default(), &mk, false, &mut |_| {});
        });
        if let Some(csv) = out {
            let ext = if csv { "csv" } else { "html" };
            if let Some(p) = rfd::FileDialog::new().set_file_name(format!("Report.{ext}")).add_filter(ext, &[ext]).save_file() {
                let e = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;");
                let t = if csv {
                    let q = |v: Vec<String>| v.iter().map(|s| format!("\"{}\"", s.replace('"', "\"\""))).collect::<Vec<_>>().join(",");
                    let mut o = vec![q(heads.iter().map(|s| s.to_string()).collect())];
                    o.extend(rows.into_iter().map(q));
                    o.join("\r\n")
                } else {
                    let hs: String = heads.iter().map(|h| format!("<th>{h}</th>")).collect();
                    let body: String = rows.iter().map(|r| format!("<tr>{}</tr>", r.iter().map(|c| format!("<td>{}</td>", e(c))).collect::<String>())).collect();
                    format!("<!doctype html><meta charset=utf-8><title>Report</title><style>body{{font:14px Segoe UI}}td,th{{padding:4px 10px;border-bottom:1px solid #ccc;text-align:left}}</style><h1>Report</h1><table><tr>{hs}</tr>{body}</table>")
                };
                match std::fs::write(&p, t) {
                    Ok(()) => self.toast("Report saved", green()),
                    Err(x) => self.toast(&format!("Could not save: {x}"), red()),
                }
            }
        }
        self.dlg.reports = if open { Some((kind, span)) } else { None };
    }

    pub fn small_wins(&mut self, ctx: &Context, mid: Pos2) {
        if let Some((mut u, d)) = self.dlg.url.take() {
            let (mut open, mut ok) = (true, false);
            win("Add URL", 440.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
                ui.label("Address of a stream or file");
                let r = ui.add(TextEdit::singleline(&mut u).desired_width(410.0).hint_text("http://"));
                ok = ui.button("   OK   ").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
            });
            let good = u.trim().starts_with("http://") || u.trim().starts_with("https://");
            if ok && good {
                let id = self.c.add_url(u.trim());
                self.c.deliver(&[id], &d);
            } else if open {
                if ok {
                    self.toast("The address must start with http:// or https://", amber());
                }
                self.dlg.url = Some((u, d));
            }
        }
        if let Some((mut h, mut m, mut s)) = self.dlg.mic {
            let (mut open, mut ok) = (true, false);
            win("Add Mic / Linein", 340.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (t, v, hi) in [("Hour", &mut h, 23), ("Min", &mut m, 59), ("Sec", &mut s, 59)] {
                        ui.label(t);
                        num(ui, v, 0, hi);
                    }
                });
                ok = ui.button("   OK   ").clicked();
            });
            if ok {
                self.c.lib.lock().enqueue_mic((h * 3600 + m * 60 + s).max(1));
            }
            self.dlg.mic = if open && !ok { Some((h, m, s)) } else { None };
        }
        if let Some((t, d)) = self.dlg.confirm.clone() {
            let (mut yes, mut no) = (false, false);
            win("Please confirm", 380.0).default_pos(mid).show(ctx, |ui| {
                ui.label(&t);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    yes = ui.button("   Yes   ").clicked();
                    no = ui.button("   No   ").clicked();
                });
            });
            if yes || no {
                self.dlg.confirm = None;
            }
            if yes {
                self.perform(d);
            }
        }
        if let Some((t, mut v, k)) = self.dlg.ask.take() {
            let (mut open, mut ok) = (true, false);
            win(&t, 320.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
                ui.add(TextEdit::singleline(&mut v).desired_width(280.0));
                ok = ui.button("   OK   ").clicked();
            });
            if ok && !v.trim().is_empty() {
                let Ask::SaveLayout = k;
                let mut c = self.c.cfg.lock();
                let l = (c.desks.clone(), c.base);
                c.saved_layouts.insert(v.trim().into(), l);
                self.c.mark();
            } else if open {
                self.dlg.ask = Some((t, v, k));
            }
        }
        if let Some(m) = self.dlg.message.clone() {
            let (mut open, mut ok) = (true, false);
            win("Open Broadcast Pro", 400.0).id(egui::Id::new("msg")).open(&mut open).default_pos(mid).show(ctx, |ui| {
                ui.label(m);
                ui.add_space(8.0);
                ok = ui.button("   OK   ").clicked();
            });
            if !open || ok {
                self.dlg.message = None;
            }
        }
        let rec = self.c.auto.lock().recover_at;
        if let Some(t) = rec {
            let left = t.saturating_duration_since(Instant::now()).as_secs_f32().ceil();
            let mut k = 0;
            win("Automated recovery", 380.0).default_pos(mid).show(ctx, |ui| {
                ui.label("Players in idle state for too long.");
                ui.label("Auto recovery will attempt to start the players again in ...");
                ui.label(RichText::new(format!("{left:.0} seconds")).size(24.0).color(amber()));
                ui.horizontal(|ui| {
                    if ui.button("Recover now").clicked() {
                        k = 1;
                    }
                    if ui.button("Cancel").clicked() {
                        k = 2;
                    }
                });
            });
            if k == 1 {
                self.c.auto.lock().recover_at = Some(Instant::now());
            } else if k == 2 {
                {
                    let mut g = self.c.auto.lock();
                    g.recover_at = None;
                    g.idle_since = Some(Instant::now() + Duration::from_secs(3600));
                }
                self.c.say("Virtual DJ", "info", "Auto recovery was aborted");
            }
        }
        let pr = self.c.progress.lock().as_ref().map(|p| (p.title.clone(), p.file.clone(), p.found, p.added, p.total));
        if let Some((t, file, found, added, total)) = pr {
            let mut stop = false;
            win(&t, 440.0).id(egui::Id::new("prog")).default_pos(mid).show(ctx, |ui| {
                ui.add(ProgressBar::new(found as f32 / total.max(1) as f32).desired_width(410.0).text(format!("{found} of {total}")));
                ui.add(Label::new(RichText::new(file).small().color(dim())).truncate());
                ui.label(format!("Files done: {added}"));
                stop = ui.button("Stop").clicked();
            });
            if stop {
                if let Some(p) = self.c.progress.lock().as_mut() {
                    p.done = true;
                }
            }
        }
        self.apply_win(ctx, mid);
        if self.dlg.float_tree {
            let mut open = true;
            win("Categories", 260.0).open(&mut open).default_pos(mid).default_height(420.0).show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.tree_body(ui));
            });
            self.dlg.float_tree = open;
        }
        if self.dlg.target {
            let mut open = true;
            win("Drop target", 300.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
                note(ui, "Drag songs onto a box");
                let mut l: Vec<(String, u8, Id)> = vec![("Queue top".into(), 0, 0), ("Queue bottom".into(), 1, 0)];
                l.extend(self.c.lib.lock().cats.iter().map(|c| (c.name.clone(), 2, c.id)));
                for (n, k, id) in l {
                    let (r, _) = ui.allocate_exact_size(vec2(270.0, 34.0), Sense::hover());
                    ui.painter().rect_filled(r, 5.0, raised());
                    ui.painter().rect_stroke(r, 5.0, Stroke::new(1.0_f32, if k < 2 { acc2() } else { line_c() }), StrokeKind::Inside);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, &n, f(13.5), text_c());
                    if let Some(d) = dropped(ui, r) {
                        self.c.deliver(&d.songs, &match k {
                            0 => Dest::QueueTop,
                            1 => Dest::QueueBottom,
                            _ => Dest::Cat(id),
                        });
                        self.toast(&format!("{} song(s) to {n}", d.songs.len()), green());
                    }
                }
            });
            self.dlg.target = open;
        }
    }
    fn apply_win(&mut self, ctx: &Context, mid: Pos2) {
        let mut x = match self.dlg.apply.take() {
            Some(x) => x,
            None => return,
        };
        let (mut open, mut ok) = (true, false);
        win("Change selected songs", 420.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
            ui.label(format!("{} song(s)", x.ids.len()));
            let opt = |ui: &mut Ui, t: &str, on: bool| -> bool {
                let mut v = on;
                ui.checkbox(&mut v, t);
                v
            };
            ui.horizontal(|ui| {
                x.kind = if opt(ui, "Type", x.kind.is_some()) { x.kind.or(Some('S')) } else { None };
                if let Some(k) = &mut x.kind {
                    combo(ui, "apk", k, &TYPES);
                }
            });
            ui.horizontal(|ui| {
                x.weight = if opt(ui, "Weight", x.weight.is_some()) { x.weight.or(Some(50.0)) } else { None };
                if let Some(k) = &mut x.weight {
                    let b = band(*k);
                    ui.add(Slider::new(k, 0.0..=100.0).text(b));
                }
            });
            ui.horizontal(|ui| {
                x.genre = if opt(ui, "Genre", x.genre.is_some()) { x.genre.take().or(Some(String::new())) } else { None };
                if let Some(k) = &mut x.genre {
                    ui.text_edit_singleline(k);
                }
            });
            ui.horizontal(|ui| {
                x.overlay = if opt(ui, "Overlay", x.overlay.is_some()) { x.overlay.or(Some(true)) } else { None };
                if let Some(k) = &mut x.overlay {
                    ui.checkbox(k, "Can be overlayed");
                }
            });
            ui.horizontal(|ui| {
                let cats: Vec<(Id, String)> = self.c.lib.lock().cats.iter().map(|c| (c.id, c.name.clone())).collect();
                x.cat = if opt(ui, "Add to category", x.cat.is_some()) { x.cat.or(cats.first().map(|c| c.0)) } else { None };
                if let Some(k) = &mut x.cat {
                    let r: Vec<(Id, &str)> = cats.iter().map(|c| (c.0, c.1.as_str())).collect();
                    combo(ui, "apc", k, &r);
                }
            });
            ok = ui.button("   Apply   ").clicked();
        });
        if ok {
            let mut l = self.c.lib.lock();
            for i in &x.ids {
                if let Some(s) = l.song_mut(*i) {
                    s.kind = x.kind.unwrap_or(s.kind);
                    s.weight = x.weight.unwrap_or(s.weight);
                    s.overlay = x.overlay.unwrap_or(s.overlay);
                    if let Some(g) = &x.genre {
                        s.genre = g.clone();
                    }
                }
            }
            if let Some(c) = x.cat {
                l.put(c, &x.ids);
            }
        } else if open {
            self.dlg.apply = Some(x);
        }
    }
    fn perform(&mut self, d: Do) {
        match d {
            Do::ResetBalance => {
                self.c.lib.lock().reset_balance();
                self.toast("Weight balance reset", green());
            }
            Do::ClearHistory => {
                let mut l = self.c.lib.lock();
                l.history.clear();
                l.touch();
            }
            Do::Verify => {
                let bad: Vec<Id> = self.c.lib.lock().songs.iter().filter(|s| !s.file.contains("://") && !Path::new(&s.file).exists()).map(|s| s.id).collect();
                self.c.lib.lock().remove_everywhere(&bad);
                let t = if bad.is_empty() { "No invalid tracks found".to_string() } else { format!("{} track(s) were removed because they no longer exist", bad.len()) };
                self.toast(&t, acc());
            }
            Do::LoadTags | Do::SaveTags => {
                let load = matches!(d, Do::LoadTags);
                let c = self.c.clone();
                let all: Vec<Song> = c.lib.lock().songs.iter().filter(|s| !s.file.contains("://")).cloned().collect();
                *c.progress.lock() = Some(Progress { title: if load { "Reading tags" } else { "Writing tags" }.into(), file: String::new(), found: 0, added: 0, total: all.len(), done: false });
                std::thread::spawn(move || {
                    for (i, s) in all.iter().enumerate() {
                        let mut halt = false;
                        if let Some(p) = c.progress.lock().as_mut() {
                            p.found = i + 1;
                            p.file = s.file.clone();
                            halt = p.done;
                        }
                        if halt {
                            break;
                        }
                        let ok = if load {
                            let n = read_tags(&PathBuf::from(&s.file), s.kind, s.weight);
                            if let Some(n) = &n {
                                if let Some(x) = c.lib.lock().song_mut(s.id) {
                                    (x.artist, x.title, x.album, x.genre, x.year) = (n.artist.clone(), n.title.clone(), n.album.clone(), n.genre.clone(), n.year.clone());
                                    x.dur = if n.dur > 0 { n.dur } else { x.dur };
                                }
                            }
                            n.is_some()
                        } else {
                            write_tags(s).is_ok()
                        };
                        if ok {
                            if let Some(p) = c.progress.lock().as_mut() {
                                p.added += 1;
                            }
                        }
                    }
                    *c.progress.lock() = None;
                });
            }
            Do::Delete(ids, file) => {
                let mut failed = 0;
                if file {
                    let files: Vec<String> = {
                        let l = self.c.lib.lock();
                        ids.iter().filter_map(|i| l.song(*i)).map(|s| s.file.clone()).filter(|f| !f.contains("://")).collect()
                    };
                    failed = files.iter().filter(|f| std::fs::remove_file(f).is_err()).count();
                }
                self.c.lib.lock().remove_everywhere(&ids);
                if failed > 0 {
                    self.toast(&format!("{failed} file(s) could not be deleted"), red());
                } else {
                    self.toast(&format!("{} song(s) deleted", ids.len()), acc());
                }
            }
            Do::DeleteCat(id) => {
                self.c.lib.lock().delete_cat(id);
                if self.view == View::Cat(id) {
                    self.view = View::AllType('S');
                }
            }
        }
    }

    pub fn help_win(&mut self, ctx: &Context, mid: Pos2) {
        if let Some(mut t) = self.dlg.help {
            let mut open = true;
            win("Help", 620.0).open(&mut open).default_pos(mid).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (i, n) in ["Getting started", "Web pages", "Scripts"].iter().enumerate() {
                        ui.selectable_value(&mut t, i, *n);
                    }
                });
                ui.separator();
                ScrollArea::vertical().max_height(440.0).show(ui, |ui| {
                    ui.set_min_width(580.0);
                    for l in HELP[t].lines() {
                        if let Some(h) = l.strip_prefix("# ") {
                            head(ui, h);
                        } else if let Some(m) = l.strip_prefix("> ") {
                            ui.label(RichText::new(m).monospace().size(12.5).color(green()));
                        } else {
                            ui.label(l);
                        }
                    }
                });
            });
            self.dlg.help = if open { Some(t) } else { None };
        }
        if self.dlg.about {
            let mut open = true;
            win("About", 380.0).open(&mut open).default_pos(mid).resizable(false).show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(120.0, 120.0), Sense::hover());
                    disc(ui.painter(), r, "Open Broadcast Pro", self.spin, 0.8);
                    ui.label(RichText::new("Open Broadcast Pro").size(22.0).color(acc()));
                    ui.label("Version 1.0 for Windows 11");
                    ui.label(RichText::new("Radio automation, live mixing and streaming").color(dim()));
                    ui.add_space(6.0);
                    note(ui, "MP3 encoding by LAME (LGPL). Sound decoding by Symphonia. Built with Rust and egui.");
                });
            });
            self.dlg.about = open;
        }
    }
}
const HELP: [&str; 3] = [
    "# Add music\nIn the Playlist window press + and pick files or a folder, or drag files from Explorer onto the studio.\n# Go on air\nPress Play on Deck A (F1). In Auto DJ mode the studio keeps choosing songs by your rotation rules and crossfades between the decks.\nDrag songs from the Playlist onto the Queue or straight onto a deck.\n# Talk over the music\nIn Voice FX hold \"Press to talk\", or use \"Lock talk\". With Auto on, the music dips while you speak.\n# Stream\nOn Desktop B press + in Encoders, enter your server's address and password, then press Start. Choose \"Archive to file\" to record the show.\n# Requests\nListeners use the request page (Help menu). The rules are in Config, Request Policy.\n# Windows\nDrag a window by its title, resize it by its lower right corner. Save your own arrangement with Layout, Save.\n# Keys\nF1 Play, F2 Pause, F3 Stop, F4 Next. With Shift they fade. F5, F6, F7 change desktop. F12 mutes. Ctrl+1, 2, 3 change DJ mode. Ctrl+H hides the studio next to the clock.",
    "# Templates\nA template is an ordinary web page with words between dollar signs. The studio fills them in on every song change and can upload the result by FTP.\n# Words\n> $station$  $artist$  $title$  $album$  $combine$\n> $genre$  $year$  $duration$  $website$\n> $listeners$  $peak$  $time$\n> $history$   the last songs played\n> $queue$     the next songs\n# Where\nConfig, Web Output lists the templates, the files they create and the FTP server. Tools, HTML Output, Generate makes them now.\n# Request address\n> http://your-address:1221/req/?songID=12&host=1.2.3.4\nThe answer is a small XML page with a code and a message. 200 means the request was accepted.",
    "# What scripts do\nScripts automate the station. Open the PAL Scripts window on Desktop B, choose a script and press Edit.\n# Queue songs\n> Cat['Tracks'].QueueBottom(smLRP, EnforceRules);\n> Cat['Music (All)'].QueueTop(smWeighted, NoRules);\n> Dir['C:\\Music'].QueueBottom(smRandom, EnforceRules);\n> Queue.AddFile('C:\\news.mp3', ipTop);\n# Wait\n> PAL.WaitForPlayCount(2);\n> PAL.WaitForQueue(1);\n> PAL.WaitForTime(T['14:00:00']);\n> PAL.WaitForTime(T['NextHour']);\n> PAL.Loop := True;\n# Players\n> DeckA.FadeToNext;  Aux1.Volume := 200;\n> ActivePlayer.GetSongInfo['title']\n# Choices\n> smWeighted smPriority smRandom smMRP smLRP smMRPA smLRPA smLemmingLogic\n# Your own procedures\n> function Twice(x : Integer) : Integer;\n> begin\n>   Result := x * 2;\n> end;\n# Reading the library\n> Q := Query('SELECT * FROM songlist WHERE artist = :a', ['Neon Harbor'], True);\n> while not Q.EOF do begin WriteLn(Q['title']); Q.Next; end;\nTables: songlist, historylist, queuelist, requestlist, category, categorylist. Only reading is possible.\n# Language\nvar, if then else, while do, repeat until, for to do, begin end, WriteLn, IntToStr, TimeToStr, Now, DayOfWeek, Random, Copy, Pos and more.",
];
