//! Everything the studio remembers between runs.
use crate::dsp::{AgcSet, Curve, EqSet};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub enum DjMode {
    Auto,
    Queue,
    Manual,
}
impl DjMode {
    pub fn label(self) -> &'static str {
        match self {
            DjMode::Auto => "Auto DJ",
            DjMode::Queue => "Play only Queue",
            DjMode::Manual => "Manual DJ",
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct FadeCfg {
    pub on: bool,
    pub ms: u32,
    pub level: f32,
    pub curve: Curve,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub enum XMode {
    Disabled,
    Fixed,
    Auto,
}
pub const XMODES: [(XMode, &str); 3] = [
    (XMode::Disabled, "Disable crossfading"),
    (XMode::Fixed, "Fixed point"),
    (XMode::Auto, "Auto detect (dB level)"),
];
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct XFadeCfg {
    pub fade_in: FadeCfg,
    pub fade_out: FadeCfg,
    pub mode: XMode,
    pub fixed_ms: u32,
    pub trigger_db: f32,
    pub min_ms: u32,
    pub max_ms: u32,
    pub skip_short: bool,
    pub short_secs: u32,
}
impl Default for XFadeCfg {
    fn default() -> Self {
        XFadeCfg {
            fade_in: FadeCfg { on: true, ms: 500, level: 80.0, curve: Curve::SCurve },
            fade_out: FadeCfg { on: true, ms: 5000, level: 90.0, curve: Curve::SCurve },
            mode: XMode::Auto,
            fixed_ms: 5000,
            trigger_db: -7.0,
            min_ms: 100,
            max_ms: 6000,
            skip_short: true,
            short_secs: 65,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GapCfg {
    pub on: bool,
    pub front: bool,
    pub back: bool,
    pub front_db: f32,
    pub back_db: f32,
    pub blips: bool,
    pub blip_ms: u32,
    pub max_gap_on: bool,
    pub max_gap: u32,
}
impl Default for GapCfg {
    fn default() -> Self {
        GapCfg { on: true, front: true, back: true, front_db: -20.0, back_db: -24.0, blips: true, blip_ms: 10, max_gap_on: false, max_gap: 15 }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub artist: u32,
    pub title: u32,
    pub track: u32,
    pub album: u32,
    pub min_queue: u32,
}
impl Default for Rules {
    fn default() -> Self {
        Rules { artist: 120, title: 240, track: 240, album: 60, min_queue: 0 }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ReqRules {
    pub on: bool,
    pub limit: u32,
    pub interval: u32,
    pub daily: u32,
    pub delay: u32,
    pub insert: u8, // 0 leave, 1 bottom, 2 top
    pub title: bool,
    pub artist: bool,
    pub album: bool,
    pub track: bool,
    pub allow: Vec<String>,
    pub port: u16,
    pub network: bool,
}
impl Default for ReqRules {
    fn default() -> Self {
        ReqRules {
            on: true,
            limit: 2,
            interval: 60,
            daily: 10,
            delay: 0,
            insert: 1,
            title: true,
            artist: true,
            album: true,
            track: true,
            allow: vec![],
            port: 1221,
            network: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub enum Logic {
    Clockwheel,
    Weighted,
    QueueOnly,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Station {
    pub name: String,
    pub short: String,
    pub description: String,
    pub genre: [String; 3],
    pub email: String,
    pub website: String,
}
impl Default for Station {
    fn default() -> Self {
        Station {
            name: "My Station".into(),
            short: String::new(),
            description: "My station description".into(),
            genre: ["Various".into(), String::new(), String::new()],
            email: String::new(),
            website: String::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub enum EncKind {
    Mp3,
    Ogg,
    Aac,
    Wav,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub enum Server {
    ShoutV1,
    ShoutV2,
    Icecast,
    File,
}
pub const SERVERS: [(Server, &str); 4] = [
    (Server::ShoutV1, "SHOUTcast v1"),
    (Server::ShoutV2, "SHOUTcast v2"),
    (Server::Icecast, "IceCast 2"),
    (Server::File, "Archive to file"),
];
pub const BITRATES: [u32; 16] = [8, 16, 24, 32, 40, 48, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EncCfg {
    pub id: u64,
    pub kind: EncKind,
    pub server: Server,
    pub host: String,
    pub port: u16,
    pub password: String,
    pub user: String,
    pub sid: u32,
    pub mount: String,
    pub bitrate: u32,
    pub mono: bool,
    pub joint: bool,
    pub samplerate: u32,
    pub name: String,
    pub description: String,
    pub genre: String,
    pub url: String,
    pub public: bool,
    pub titles: bool,
    pub caption: String,
    pub folder: String,
    pub auto_start: bool,
}
impl Default for EncCfg {
    fn default() -> Self {
        EncCfg {
            id: 0,
            kind: EncKind::Mp3,
            server: Server::ShoutV2,
            host: "localhost".into(),
            port: 8000,
            password: "changeme".into(),
            user: "source".into(),
            sid: 1,
            mount: "/live".into(),
            bitrate: 128,
            mono: false,
            joint: true,
            samplerate: 44100,
            name: "My Station name".into(),
            description: "My station description".into(),
            genre: "Various".into(),
            url: String::new(),
            public: true,
            titles: true,
            caption: "$combine$".into(),
            folder: String::new(),
            auto_start: false,
        }
    }
}
impl EncCfg {
    pub fn format(&self) -> String {
        match self.kind {
            EncKind::Mp3 => format!("MP3 {} kb/s, {:.1} kHz, {}", self.bitrate, self.samplerate as f32 / 1000.0, if self.mono { "Mono" } else if self.joint { "Joint stereo" } else { "Stereo" }),
            EncKind::Ogg => format!("Ogg Vorbis {} kb/s, {:.1} kHz, {}", self.bitrate, self.samplerate as f32 / 1000.0, if self.mono { "Mono" } else { "Stereo" }),
            EncKind::Aac => format!("AAC {} kb/s, {:.1} kHz, {}", self.bitrate, self.samplerate as f32 / 1000.0, if self.mono { "Mono" } else { "Stereo" }),
            EncKind::Wav => "WAVE 44.1 kHz, Stereo".into(),
        }
    }
    pub fn describe(&self) -> String {
        match self.server {
            Server::File => format!("Archive: {}", if self.folder.is_empty() { "data folder" } else { &self.folder }),
            Server::Icecast => format!("{}:{}{}", self.host, self.port, self.mount),
            Server::ShoutV2 => format!("{}:{} (SID {})", self.host, self.port, self.sid),
            Server::ShoutV1 => format!("{}:{}", self.host, self.port),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub enum RelayKind {
    Shoutcast1,
    Shoutcast2,
    Icecast,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct RelayCfg {
    pub kind: RelayKind,
    pub host: String,
    pub port: u16,
    pub sid: u32,
    pub mount: String,
    pub alias: String,
    pub graph: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub enum Action {
    Clockwheel(String),
    Queue(String),
    Script(String),
    Encoders(bool),
}
impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Action::Clockwheel(_) => "Clockwheel",
            Action::Queue(_) => "Queue",
            Action::Script(_) => "PAL",
            Action::Encoders(_) => "Encoders",
        }
    }
}
pub const DAYS: [&str; 11] = ["Day", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday", "Mon-Fri", "Sat-Sun", "Fri-Sun"];
#[derive(Clone, Serialize, Deserialize)]
pub struct EvTime {
    pub time: String, // HH:MM:SS
    pub recurring: bool,
    pub day: usize,
    pub date: String, // YYYY-MM-DD
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Event {
    pub id: u64,
    pub name: String,
    pub times: Vec<EvTime>,
    pub action: Action,
    #[serde(default)]
    pub last: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ScriptCfg {
    pub file: String,
    pub auto: bool,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HtmlFile {
    pub input: String,
    pub output: String,
    pub ftp: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WebCfg {
    pub auto: bool,
    pub skip: u32,
    pub files: Vec<HtmlFile>,
    pub ftp_host: String,
    pub ftp_port: u16,
    pub ftp_user: String,
    pub ftp_pass: String,
    pub ftp_dir: String,
}
impl Default for WebCfg {
    fn default() -> Self {
        WebCfg {
            auto: true,
            skip: 45,
            files: vec![],
            ftp_host: String::new(),
            ftp_port: 21,
            ftp_user: String::new(),
            ftp_pass: String::new(),
            ftp_dir: String::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FmCfg {
    pub power: bool,
    pub rds: bool,
    pub ta: bool,
    pub freq: f32,
    pub text: String,
    pub auto: bool,
}
impl Default for FmCfg {
    fn default() -> Self {
        FmCfg { power: false, rds: true, ta: false, freq: 98.0, text: String::new(), auto: true }
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DeckCfg {
    pub vol: f32,
    pub air: bool,
    pub cue: bool,
    pub eq: EqSet,
    pub agc: AgcSet,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Debug)]
pub enum P {
    DeckA,
    DeckB,
    Aux1,
    Aux2,
    Aux3,
    Queue,
    Playlist,
    History,
    Requests,
    SoundFx,
    VoiceFx,
    VoiceTrack,
    Crossfade,
    Graph,
    Relays,
    Encoders,
    Scheduler,
    Pal,
    Ftp,
    Fm,
    Volume,
    Clock,
    EventLog,
}
pub const PANELS: [(P, &str); 23] = [
    (P::DeckA, "Deck A"),
    (P::DeckB, "Deck B"),
    (P::Aux1, "Aux 1"),
    (P::Aux2, "Aux 2"),
    (P::Aux3, "Aux 3"),
    (P::SoundFx, "Sound FX"),
    (P::VoiceFx, "Voice FX"),
    (P::VoiceTrack, "Voice Tracking"),
    (P::Queue, "Queue"),
    (P::History, "History"),
    (P::Requests, "Requests"),
    (P::Playlist, "Playlist"),
    (P::Crossfade, "Crossfade"),
    (P::Volume, "Volume"),
    (P::Clock, "Clock"),
    (P::Encoders, "Encoders"),
    (P::Relays, "Statistic Relays"),
    (P::Graph, "Listener Graph"),
    (P::Scheduler, "Event Scheduler"),
    (P::Pal, "PAL Scripts"),
    (P::Ftp, "FTP"),
    (P::Fm, "FM Transmitter"),
    (P::EventLog, "Event Log"),
];
pub fn panel_name(p: P) -> &'static str {
    PANELS.iter().find(|x| x.0 == p).map(|x| x.1).unwrap_or("")
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Win {
    pub p: P,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub z: u32,
}
pub type Desk = Vec<Win>;

fn w(p: P, x: i32, y: i32, w: i32, h: i32) -> Win {
    Win { p, x: x as f32, y: y as f32, w: w as f32, h: h as f32, z: 0 }
}
/// The three layout sizes; positions come from the original's layout files (MECHANICS.md).
pub fn layout(size: usize) -> (f32, f32, [Desk; 3]) {
    use P::*;
    match size {
        0 => (
            792.0,
            546.0,
            [
                vec![w(DeckA, 0, 28, 398, 208), w(DeckB, 400, 28, 392, 208), w(Queue, 400, 238, 392, 308), w(Playlist, 0, 238, 398, 308)],
                vec![w(Graph, 400, 28, 392, 174), w(Relays, 0, 28, 398, 174), w(Encoders, 0, 203, 398, 167), w(Scheduler, 400, 203, 392, 167), w(Pal, 0, 371, 398, 175), w(EventLog, 400, 371, 392, 175)],
                vec![w(VoiceTrack, 0, 28, 398, 211), w(SoundFx, 400, 28, 392, 211), w(VoiceFx, 0, 240, 398, 211), w(Crossfade, 400, 240, 392, 211)],
            ],
        ),
        1 => (
            1016.0,
            666.0,
            [
                vec![w(DeckA, 2, 30, 402, 211), w(DeckB, 405, 30, 402, 211), w(Clock, 808, 30, 206, 211), w(Queue, 337, 242, 334, 211), w(Playlist, 2, 242, 334, 423), w(History, 337, 454, 334, 211), w(SoundFx, 672, 454, 342, 211), w(VoiceFx, 672, 242, 342, 211)],
                vec![w(Graph, 508, 30, 506, 268), w(Relays, 2, 30, 505, 181), w(Encoders, 2, 212, 505, 150), w(Scheduler, 2, 363, 505, 150), w(Pal, 2, 514, 505, 150), w(Ftp, 851, 299, 163, 211), w(Fm, 508, 299, 342, 211), w(EventLog, 508, 511, 506, 154)],
                vec![w(Aux1, 613, 30, 402, 211), w(Queue, 323, 242, 349, 211), w(Playlist, 2, 30, 320, 634), w(History, 323, 30, 289, 211), w(Requests, 323, 454, 349, 210), w(VoiceTrack, 673, 242, 342, 211), w(Graph, 673, 454, 342, 210)],
            ],
        ),
        _ => (
            1272.0,
            880.0,
            [
                vec![
                    w(DeckA, 2, 30, 402, 211),
                    w(DeckB, 2, 242, 402, 211),
                    w(Aux1, 2, 454, 402, 211),
                    w(Graph, 2, 666, 246, 211),
                    w(Volume, 249, 666, 155, 211),
                    w(Crossfade, 405, 30, 342, 211),
                    w(SoundFx, 405, 242, 342, 211),
                    w(VoiceFx, 405, 454, 342, 211),
                    w(VoiceTrack, 405, 666, 342, 211),
                    w(Queue, 748, 30, 523, 211),
                    w(History, 748, 242, 523, 211),
                    w(Playlist, 748, 454, 523, 423),
                ],
                vec![
                    w(Relays, 2, 30, 505, 181),
                    w(Graph, 508, 30, 763, 332),
                    w(Encoders, 2, 212, 505, 150),
                    w(Scheduler, 2, 363, 505, 150),
                    w(Pal, 2, 514, 505, 150),
                    w(Ftp, 508, 363, 763, 301),
                    w(EventLog, 2, 665, 826, 212),
                    w(Fm, 829, 665, 442, 212),
                ],
                vec![
                    w(Playlist, 2, 30, 515, 635),
                    w(Queue, 518, 30, 350, 211),
                    w(History, 518, 242, 350, 211),
                    w(Requests, 518, 454, 350, 211),
                    w(DeckA, 869, 30, 402, 211),
                    w(DeckB, 869, 242, 402, 211),
                    w(Aux1, 869, 454, 402, 211),
                    w(Clock, 2, 666, 240, 211),
                    w(SoundFx, 243, 666, 342, 211),
                    w(VoiceFx, 586, 666, 342, 211),
                    w(VoiceTrack, 929, 666, 342, 211),
                ],
            ],
        ),
    }
}
pub const SIZES: [&str; 3] = ["800 x 600", "1024 x 720", "1280 x 934"];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub dj: DjMode,
    pub recovery: bool,
    pub max_idle: u32,
    pub max_wait: u32,
    pub desktop: usize,
    pub size: usize,
    pub fit: bool,
    pub desks: [Desk; 3],
    pub base: (f32, f32),
    pub saved_layouts: BTreeMap<String, ([Desk; 3], (f32, f32))>,
    pub x: XFadeCfg,
    pub gap: GapCfg,
    pub rules: Rules,
    pub req: ReqRules,
    pub logic: Logic,
    pub clockwheel: String,
    pub play_dec: f32,
    pub req_inc: f32,
    pub min_weight: f32,
    pub def_weight: f32,
    pub enforce: bool,
    pub station: Station,
    pub encoders: Vec<EncCfg>,
    pub relays: Vec<RelayCfg>,
    pub events: Vec<Event>,
    pub scripts: Vec<ScriptCfg>,
    pub web: WebCfg,
    pub fm: FmCfg,
    pub out_dev: String,
    pub cue_dev: String,
    pub mic_dev: String,
    pub decks: Vec<DeckCfg>,
    pub out_eq: EqSet,
    pub out_agc: AgcSet,
    pub main_vol: f32,
    pub cue_vol: f32,
    pub fx_vol: f32,
    pub fx_eq: EqSet,
    pub mic_vol: f32,
    pub music_vol: f32,
    pub mic_eq: EqSet,
    pub auto_fade: bool,
    pub voice_mode: u8,
    pub talk_out: FadeCfg,
    pub talk_in: FadeCfg,
    pub time_mode: usize,
    pub theme: usize,
    pub motion: bool,
    pub first_run: bool,
    /// Set once the old automatic switch to "Play only Queue" has been undone.
    #[serde(default)]
    pub dj_checked: bool,
    pub win: Option<(f32, f32)>,
}
impl Default for Config {
    fn default() -> Self {
        let (bw, bh, desks) = layout(2);
        Config {
            dj: DjMode::Auto,
            recovery: true,
            max_idle: 5,
            max_wait: 5,
            desktop: 0,
            size: 2,
            fit: true,
            desks,
            base: (bw, bh),
            saved_layouts: BTreeMap::new(),
            x: XFadeCfg::default(),
            gap: GapCfg::default(),
            rules: Rules::default(),
            req: ReqRules::default(),
            logic: Logic::Clockwheel,
            clockwheel: DEFAULT_WHEEL.into(),
            play_dec: 0.5,
            req_inc: 5.0,
            min_weight: 10.0,
            def_weight: 50.0,
            enforce: true,
            station: Station::default(),
            encoders: vec![],
            relays: vec![],
            events: vec![],
            scripts: vec![],
            web: WebCfg::default(),
            fm: FmCfg::default(),
            out_dev: String::new(),
            cue_dev: String::new(),
            mic_dev: String::new(),
            decks: (0..5)
                .map(|_| DeckCfg { vol: 255.0, air: true, cue: false, eq: EqSet::default(), agc: AgcSet { on: false, ..Default::default() } })
                .collect(),
            out_eq: EqSet::default(),
            out_agc: AgcSet::default(),
            main_vol: 200.0,
            cue_vol: 200.0,
            fx_vol: 255.0,
            fx_eq: EqSet::default(),
            mic_vol: 255.0,
            music_vol: 255.0,
            mic_eq: EqSet::default(),
            auto_fade: true,
            voice_mode: 1,
            talk_out: FadeCfg { on: true, ms: 1000, level: 80.0, curve: Curve::SCurve },
            talk_in: FadeCfg { on: true, ms: 1000, level: 80.0, curve: Curve::SCurve },
            time_mode: 1,
            theme: 0,
            motion: true,
            first_run: true,
            dj_checked: true,
            win: None,
        }
    }
}
pub const DEFAULT_WHEEL: &str = "Cat['Tracks'].QueueBottom(smLemmingLogic, EnforceRules);\nCat['Music (All)'].QueueBottom(smLRPA, EnforceRules);\nCat['Music (All)'].QueueBottom(smWeighted, EnforceRules);\n";
