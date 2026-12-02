//! Station scripts: a small Pascal-like language with the studio's objects
//! (PAL, Queue, Cat[], Dir[], players, encoders, relays, time masks).
use crate::core::*;
use crate::engine::{After, St};
use crate::library::*;
use chrono::{Duration as CDur, NaiveDateTime, NaiveTime, Timelike};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::Arc;
use std::time::Duration;

pub const SAMPLES: [(&str, &str); 4] = [
    (
        "SimpleClockWheel.pal",
        "// Keeps the queue filled by rotating through the library.\n\nCat['Tracks'].QueueBottom(smLemmingLogic, EnforceRules);\nCat['Music (All)'].QueueBottom(smLRPA, EnforceRules);\nCat['Music (All)'].QueueBottom(smWeighted, EnforceRules);\nCat['Station IDs (All)'].QueueBottom(smWeighted, NoRules);\n\nwhile Queue.Count > 1 do\nbegin\n  PAL.WaitForPlayCount(1);\nend;\n\nPAL.Loop := True;\n",
    ),
    (
        "LoopSongs.pal",
        "// Puts every song that plays back at the end of the queue.\n\nvar Q : TDataSet;\nPAL.Loop := True;\nPAL.WaitForPlayCount(1);\nQ := Query('SELECT filename FROM historylist ORDER BY date_played DESC', [], True);\nif not Q.IsEmpty then\n  Queue.AddFile(Q['filename'], ipBottom);\nQ.Free;\n",
    ),
    (
        "TopOfHour.pal",
        "// Plays a station ID at the top of every hour.\n\nPAL.Loop := True;\nPAL.WaitForTime(T['NextHour']);\nCat['Station IDs (All)'].QueueTop(smLRP, NoRules);\nWriteLn('Station ID queued at ' + TimeToStr(Now));\n",
    ),
    (
        "Example.pal",
        "// A tour of what scripts can do.\n\nvar i : Integer;\n\nWriteLn('Songs in queue: ' + IntToStr(Queue.Count));\nif Queue.IsEmpty then\n  WriteLn('The queue is empty')\nelse\n  WriteLn('The queue has songs');\n\nfor i := 1 to 3 do\n  WriteLn('Loop number ' + IntToStr(i));\n\nWriteLn('Waiting 5 seconds...');\nPAL.WaitForTime(T['+00:00:05']);\nWriteLn('Done at ' + TimeToStr(Now));\n",
    ),
];

// ---- Selection lines ------------------------------------------------------------------
pub struct Pick {
    pub kind: String,
    pub arg: String,
    pub mode: Sel,
    pub enforce: bool,
    pub top: bool,
}
/// Reads a line such as `Cat['Tracks'].QueueBottom(smLRP, EnforceRules);`.
pub fn parse_pick(line: &str) -> Option<Pick> {
    let l = line.trim().trim_end_matches(';');
    let low = l.to_lowercase();
    let kind: String = low.chars().take_while(|c| c.is_alphanumeric() || *c == '.').collect();
    let kind = kind.trim_end_matches('.').to_string();
    let arg = match (l.find('\''), l.rfind('\'')) {
        (Some(a), Some(b)) if b > a => l[a + 1..b].to_string(),
        _ => String::new(),
    };
    let mode = SELS.iter().filter(|s| low.contains(&s.1.to_lowercase())).max_by_key(|s| s.1.len()).map(|s| s.0).unwrap_or(Sel::Weighted);
    let kind = match kind.as_str() {
        "queue.addfile" => "file".to_string(),
        "queue.addurl" => "url".to_string(),
        "queue.addlist" => "list".to_string(),
        k => k.split('.').next().unwrap_or("").to_string(),
    };
    if !["cat", "dir", "subdir", "file", "url", "list", "req", "request"].contains(&kind.as_str()) {
        return None;
    }
    Some(Pick {
        kind,
        arg,
        mode,
        enforce: !low.contains("norules") && !low.contains("false"),
        top: low.contains("queuetop") || low.contains("iptop"),
    })
}

// ---- Language -------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Id(String),
    Str(String),
    Num(f64),
    Op(String),
    End,
}
fn lex(s: &str) -> Result<Vec<(Tok, usize)>, String> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut line, mut o) = (0, 1, vec![]);
    while i < c.len() {
        let ch = c[i];
        match ch {
            '\n' => {
                line += 1;
                i += 1
            }
            _ if ch.is_whitespace() => i += 1,
            '/' if c.get(i + 1) == Some(&'/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1
                }
            }
            '{' => {
                while i < c.len() && c[i] != '}' {
                    if c[i] == '\n' {
                        line += 1
                    }
                    i += 1
                }
                i += 1
            }
            '\'' => {
                let mut t = String::new();
                i += 1;
                loop {
                    match c.get(i) {
                        None | Some('\n') => return Err(format!("line {line}: text is not closed")),
                        Some('\'') if c.get(i + 1) == Some(&'\'') => {
                            t.push('\'');
                            i += 2
                        }
                        Some('\'') => {
                            i += 1;
                            break;
                        }
                        Some(x) => {
                            t.push(*x);
                            i += 1
                        }
                    }
                }
                o.push((Tok::Str(t), line));
            }
            _ if ch.is_ascii_digit() => {
                let a = i;
                while i < c.len() && (c[i].is_ascii_digit() || (c[i] == '.' && c.get(i + 1).map(|x| x.is_ascii_digit()).unwrap_or(false))) {
                    i += 1
                }
                let t: String = c[a..i].iter().collect();
                o.push((Tok::Num(t.parse().map_err(|_| format!("line {line}: bad number"))?), line));
            }
            _ if ch.is_alphabetic() || ch == '_' => {
                let a = i;
                while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                    i += 1
                }
                o.push((Tok::Id(c[a..i].iter().collect::<String>().to_lowercase()), line));
            }
            _ => {
                let two: String = c[i..(i + 2).min(c.len())].iter().collect();
                if [":=", "<=", ">=", "<>"].contains(&two.as_str()) {
                    o.push((Tok::Op(two), line));
                    i += 2
                } else {
                    o.push((Tok::Op(ch.to_string()), line));
                    i += 1
                }
            }
        }
    }
    o.push((Tok::End, line));
    Ok(o)
}
#[derive(Clone, Debug)]
enum Ex {
    Lit(Val),
    Bin(String, Box<Ex>, Box<Ex>),
    Not(Box<Ex>),
    Neg(Box<Ex>),
    List(Vec<Ex>),
    /// A name with members, indexes and calls.
    Path(Vec<Seg>, usize),
}
#[derive(Clone, Debug)]
enum Seg {
    Name(String),
    Index(Ex),
    Call(Vec<Ex>),
}
#[derive(Clone, Debug)]
enum Stm {
    Block(Vec<Stm>),
    Assign(Vec<Seg>, Ex, usize),
    Eval(Ex),
    If(Ex, Box<Stm>, Option<Box<Stm>>),
    While(Ex, Box<Stm>),
    Repeat(Vec<Stm>, Ex),
    For(String, Ex, Ex, i32, Box<Stm>),
    Exit,
    Nop,
}
#[derive(Clone, Debug)]
pub enum Val {
    Nil,
    Num(f64),
    Bool(bool),
    Str(String),
    Time(NaiveDateTime),
    Song(Id),
    List(Vec<Val>),
    Data(Arc<Mutex<crate::sql::DataSet>>),
}
impl Val {
    pub fn s(&self) -> String {
        match self {
            Val::Nil => "nil".into(),
            Val::Num(n) if n.fract() == 0.0 => format!("{}", *n as i64),
            Val::Num(n) => n.to_string(),
            Val::Bool(b) => if *b { "True" } else { "False" }.into(),
            Val::Str(s) => s.clone(),
            Val::Time(t) => t.format("%H:%M:%S").to_string(),
            Val::Song(i) => format!("song {i}"),
            Val::List(l) => l.iter().map(|v| v.s()).collect::<Vec<_>>().join(", "),
            Val::Data(_) => "data set".into(),
        }
    }
    pub fn n(&self) -> f64 {
        match self {
            Val::Num(n) => *n,
            Val::Bool(b) => *b as i32 as f64,
            Val::Str(s) => s.parse().unwrap_or(0.0),
            Val::Time(t) => t.and_utc().timestamp_millis() as f64 / 86_400_000.0,
            _ => 0.0,
        }
    }
    fn b(&self) -> bool {
        match self {
            Val::Bool(b) => *b,
            Val::Num(n) => *n != 0.0,
            Val::Nil => false,
            _ => true,
        }
    }
}
/// A procedure or function written in the script.
#[derive(Clone, Debug)]
struct Func {
    params: Vec<String>,
    locals: Vec<String>,
    body: Vec<Stm>,
}
struct Parser {
    t: Vec<(Tok, usize)>,
    i: usize,
    funcs: HashMap<String, Func>,
}
impl Parser {
    fn p(&self) -> &Tok {
        &self.t[self.i].0
    }
    fn line(&self) -> usize {
        self.t[self.i].1
    }
    fn adv(&mut self) -> Tok {
        let t = self.t[self.i].0.clone();
        if self.i + 1 < self.t.len() {
            self.i += 1
        }
        t
    }
    fn op(&mut self, s: &str) -> bool {
        if *self.p() == Tok::Op(s.into()) {
            self.adv();
            return true;
        }
        false
    }
    fn kw(&mut self, s: &str) -> bool {
        if *self.p() == Tok::Id(s.into()) {
            self.adv();
            return true;
        }
        false
    }
    fn is(&self, s: &str) -> bool {
        *self.p() == Tok::Id(s.into())
    }
    fn need(&mut self, s: &str) -> Result<(), String> {
        if self.op(s) || self.kw(s) {
            return Ok(());
        }
        Err(format!("line {}: expected \"{s}\"", self.line()))
    }
    fn program(&mut self) -> Result<Vec<Stm>, String> {
        let mut v = vec![];
        while *self.p() != Tok::End {
            if self.kw("var") || self.kw("const") {
                v.append(&mut self.decl()?);
                continue;
            }
            if self.kw("procedure") || self.kw("function") {
                self.func()?;
                continue;
            }
            v.push(self.stm()?);
            while self.op(";") || self.op(".") {}
        }
        Ok(v)
    }
    fn func(&mut self) -> Result<(), String> {
        let ln = self.line();
        let name = match self.adv() {
            Tok::Id(n) => n,
            _ => return Err(format!("line {ln}: a procedure needs a name")),
        };
        let mut params = vec![];
        if self.op("(") {
            while !self.op(")") {
                self.kw("var");
                self.kw("const");
                let mut names = vec![];
                loop {
                    match self.adv() {
                        Tok::Id(n) => names.push(n),
                        _ => return Err(format!("line {}: expected a parameter name", self.line())),
                    }
                    if !self.op(",") {
                        break;
                    }
                }
                if self.op(":") {
                    self.adv();
                }
                params.extend(names);
                self.op(";");
                if *self.p() == Tok::End {
                    return Err(format!("line {ln}: \")\" is missing"));
                }
            }
        }
        if self.op(":") {
            self.adv();
        }
        self.op(";");
        if self.kw("forward") {
            self.op(";");
            return Ok(());
        }
        let mut body = vec![];
        let mut locals = vec![];
        while self.kw("var") || self.kw("const") {
            for s in self.decl()? {
                if let Stm::Assign(p, _, _) = &s {
                    if let Some(Seg::Name(n)) = p.first() {
                        locals.push(n.clone());
                    }
                }
                body.push(s);
            }
        }
        if !self.is("begin") {
            return Err(format!("line {}: \"begin\" is missing in {name}", self.line()));
        }
        body.push(self.stm()?);
        self.op(";");
        self.funcs.insert(name, Func { params, locals, body });
        Ok(())
    }
    fn decl(&mut self) -> Result<Vec<Stm>, String> {
        let mut out = vec![];
        loop {
            let mut names = vec![];
            loop {
                match self.adv() {
                    Tok::Id(n) => names.push(n),
                    _ => return Err(format!("line {}: expected a name", self.line())),
                }
                if !self.op(",") {
                    break;
                }
            }
            if self.op(":") {
                while !matches!(self.p(), Tok::Op(o) if o == ";" || o == "=") && *self.p() != Tok::End {
                    self.adv();
                }
            }
            let ln = self.line();
            let e = if self.op("=") { self.expr()? } else { Ex::Lit(Val::Nil) };
            for n in names {
                out.push(Stm::Assign(vec![Seg::Name(n)], e.clone(), ln));
            }
            self.op(";");
            // another declaration line?
            let more = matches!(self.p(), Tok::Id(_)) && matches!(self.t.get(self.i + 1).map(|t| &t.0), Some(Tok::Op(o)) if o == ":" || o == "=" || o == ",");
            if !more {
                return Ok(out);
            }
        }
    }
    fn stm(&mut self) -> Result<Stm, String> {
        if self.op(";") {
            return Ok(Stm::Nop);
        }
        if self.kw("exit") {
            return Ok(Stm::Exit);
        }
        if self.kw("begin") {
            let mut v = vec![];
            while !self.kw("end") {
                if *self.p() == Tok::End {
                    return Err(format!("line {}: \"end\" is missing", self.line()));
                }
                v.push(self.stm()?);
                while self.op(";") {}
            }
            return Ok(Stm::Block(v));
        }
        if self.kw("if") {
            let c = self.expr()?;
            self.need("then")?;
            let a = self.stm()?;
            let b = if self.kw("else") { Some(Box::new(self.stm()?)) } else { None };
            return Ok(Stm::If(c, Box::new(a), b));
        }
        if self.kw("while") {
            let c = self.expr()?;
            self.need("do")?;
            return Ok(Stm::While(c, Box::new(self.stm()?)));
        }
        if self.kw("repeat") {
            let mut v = vec![];
            while !self.kw("until") {
                if *self.p() == Tok::End {
                    return Err(format!("line {}: \"until\" is missing", self.line()));
                }
                v.push(self.stm()?);
                while self.op(";") {}
            }
            return Ok(Stm::Repeat(v, self.expr()?));
        }
        if self.kw("for") {
            let n = match self.adv() {
                Tok::Id(n) => n,
                _ => return Err(format!("line {}: expected a name after \"for\"", self.line())),
            };
            self.need(":=")?;
            let a = self.expr()?;
            let d = if self.kw("downto") {
                -1
            } else {
                self.need("to")?;
                1
            };
            let b = self.expr()?;
            self.need("do")?;
            return Ok(Stm::For(n, a, b, d, Box::new(self.stm()?)));
        }
        let ln = self.line();
        let e = self.expr()?;
        if self.op(":=") {
            return match e {
                Ex::Path(p, _) => Ok(Stm::Assign(p, self.expr()?, ln)),
                _ => Err(format!("line {ln}: can't assign to this")),
            };
        }
        match e {
            Ex::Path(..) => Ok(Stm::Eval(e)),
            _ => Err(format!("line {ln}: this is not a command")),
        }
    }
    fn expr(&mut self) -> Result<Ex, String> {
        let mut a = self.sum()?;
        while let Tok::Op(o) = self.p().clone() {
            if !["=", "<>", "<", ">", "<=", ">="].contains(&o.as_str()) {
                break;
            }
            self.adv();
            a = Ex::Bin(o, Box::new(a), Box::new(self.sum()?));
        }
        Ok(a)
    }
    fn sum(&mut self) -> Result<Ex, String> {
        let mut a = self.mul()?;
        loop {
            let o = match self.p() {
                Tok::Op(o) if o == "+" || o == "-" => o.clone(),
                Tok::Id(o) if o == "or" || o == "xor" => o.clone(),
                _ => return Ok(a),
            };
            self.adv();
            a = Ex::Bin(o, Box::new(a), Box::new(self.mul()?));
        }
    }
    fn mul(&mut self) -> Result<Ex, String> {
        let mut a = self.atom()?;
        loop {
            let o = match self.p() {
                Tok::Op(o) if o == "*" || o == "/" => o.clone(),
                Tok::Id(o) if o == "and" || o == "div" || o == "mod" => o.clone(),
                _ => return Ok(a),
            };
            self.adv();
            a = Ex::Bin(o, Box::new(a), Box::new(self.atom()?));
        }
    }
    fn atom(&mut self) -> Result<Ex, String> {
        let ln = self.line();
        match self.adv() {
            Tok::Num(n) => Ok(Ex::Lit(Val::Num(n))),
            Tok::Str(s) => Ok(Ex::Lit(Val::Str(s))),
            Tok::Op(o) if o == "(" => {
                let e = self.expr()?;
                self.need(")")?;
                Ok(e)
            }
            Tok::Op(o) if o == "-" => Ok(Ex::Neg(Box::new(self.atom()?))),
            Tok::Id(n) if n == "not" => Ok(Ex::Not(Box::new(self.atom()?))),
            Tok::Id(n) if n == "true" => Ok(Ex::Lit(Val::Bool(true))),
            Tok::Id(n) if n == "false" => Ok(Ex::Lit(Val::Bool(false))),
            Tok::Id(n) if n == "nil" => Ok(Ex::Lit(Val::Nil)),
            Tok::Id(n) => {
                let mut p = vec![Seg::Name(n)];
                loop {
                    if self.op(".") {
                        match self.adv() {
                            Tok::Id(m) => p.push(Seg::Name(m)),
                            _ => return Err(format!("line {ln}: expected a name after \".\"")),
                        }
                    } else if self.op("[") {
                        let e = if self.op("]") {
                            Ex::Lit(Val::Nil)
                        } else {
                            let e = self.expr()?;
                            self.need("]")?;
                            e
                        };
                        p.push(Seg::Index(e));
                    } else if self.op("(") {
                        let mut a = vec![];
                        if !self.op(")") {
                            loop {
                                if self.op("[") {
                                    let mut l = vec![];
                                    while !self.op("]") {
                                        if *self.p() == Tok::End {
                                            return Err(format!("line {ln}: \"]\" is missing"));
                                        }
                                        l.push(self.expr()?);
                                        self.op(",");
                                    }
                                    a.push(Ex::List(l));
                                } else {
                                    a.push(self.expr()?);
                                }
                                if !self.op(",") {
                                    break;
                                }
                            }
                            self.need(")")?;
                        }
                        p.push(Seg::Call(a));
                    } else {
                        return Ok(Ex::Path(p, ln));
                    }
                }
            }
            t => Err(format!("line {ln}: did not expect {t:?}")),
        }
    }
}
struct Prog {
    main: Vec<Stm>,
    funcs: Arc<HashMap<String, Func>>,
}
fn parse(s: &str) -> Result<Prog, String> {
    let mut p = Parser { t: lex(s)?, i: 0, funcs: HashMap::new() };
    let main = p.program()?;
    Ok(Prog { main, funcs: Arc::new(p.funcs) })
}
/// Compile check for the editor.
pub fn check(s: &str) -> Result<(), String> {
    parse(s).map(|_| ())
}

// ---- Running --------------------------------------------------------------------------
pub struct Script {
    pub file: Mutex<String>,
    pub auto: AtomicBool,
    pub status: Mutex<String>,
    pub out: Mutex<Vec<String>>,
    pub running: AtomicBool,
    pub paused: AtomicBool,
    stop: AtomicBool,
}
impl Script {
    pub fn new(f: &str, auto: bool) -> Arc<Script> {
        Arc::new(Script {
            file: Mutex::new(f.into()),
            auto: AtomicBool::new(auto),
            status: Mutex::new("Stopped".into()),
            out: Mutex::new(vec![]),
            running: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        })
    }
    pub fn print(&self, s: &str) {
        let mut o = self.out.lock();
        o.push(s.into());
        if o.len() > 1000 {
            o.drain(..300);
        }
    }
    pub fn stop(&self) {
        self.stop.store(true, Relaxed);
    }
    pub fn start(self: &Arc<Self>, c: &C) {
        if self.running.swap(true, AcqRel) {
            self.paused.store(false, Relaxed);
            return;
        }
        self.stop.store(false, Relaxed);
        self.paused.store(false, Relaxed);
        self.out.lock().clear();
        let (s, c) = (self.clone(), c.clone());
        std::thread::spawn(move || {
            let f = s.file.lock().clone();
            let r = std::fs::read_to_string(&f).map_err(|_| "Script file does not exist".to_string()).and_then(|t| parse(&t));
            match r {
                Err(e) => {
                    s.print(&format!("Error: {e}"));
                    c.say("PAL", "error", &format!("{}: {e}", short(&f)));
                    *s.status.lock() = "Error".into();
                }
                Ok(p) => {
                    let mut err = None;
                    loop {
                        *s.status.lock() = "Running".into();
                        let mut r = Run { c: &c, s: &s, v: HashMap::new(), looped: false, steps: 0, f: p.funcs.clone(), stack: vec![] };
                        let res = r.block(&p.main).or_else(|e| if e == EXIT { Ok(()) } else { Err(e) });
                        let again = r.looped;
                        if let Err(e) = res {
                            err = Some(e);
                        }
                        if !again || err.is_some() || s.stop.load(Relaxed) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    *s.status.lock() = match err {
                        Some(e) if !e.is_empty() => {
                            s.print(&format!("Error: {e}"));
                            c.say("PAL", "error", &format!("{}: {e}", short(&f)));
                            "Error".into()
                        }
                        _ => "Stopped".into(),
                    };
                }
            }
            s.running.store(false, Release);
        });
    }
}
fn short(f: &str) -> String {
    Path::new(f).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or(f.into())
}
struct Run<'a> {
    c: &'a C,
    s: &'a Arc<Script>,
    v: HashMap<String, Val>,
    looped: bool,
    steps: u64,
    f: Arc<HashMap<String, Func>>,
    /// Names of the functions being run, innermost last.
    stack: Vec<String>,
}
type R<T> = Result<T, String>;
const EXIT: &str = "\u{1}exit";
impl Run<'_> {
    fn pause(&mut self) -> R<()> {
        self.steps += 1;
        if self.steps % 200 == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        while self.s.paused.load(Relaxed) && !self.s.stop.load(Relaxed) && !self.c.quit.load(Relaxed) {
            *self.s.status.lock() = "Paused".into();
            std::thread::sleep(Duration::from_millis(50));
        }
        if self.s.stop.load(Relaxed) || self.c.quit.load(Relaxed) {
            return Err(String::new());
        }
        Ok(())
    }
    fn wait(&mut self, mut done: impl FnMut(&C) -> bool, label: impl Fn() -> String) -> R<()> {
        while !done(self.c) {
            *self.s.status.lock() = label();
            std::thread::sleep(Duration::from_millis(50));
            self.pause()?;
        }
        *self.s.status.lock() = "Running".into();
        Ok(())
    }
    fn block(&mut self, b: &[Stm]) -> R<()> {
        for s in b {
            self.stm(s)?;
        }
        Ok(())
    }
    fn stm(&mut self, s: &Stm) -> R<()> {
        self.pause()?;
        match s {
            Stm::Nop => {}
            Stm::Exit => return Err(EXIT.into()),
            Stm::Block(b) => self.block(b)?,
            Stm::Eval(e) => {
                self.ev(e)?;
            }
            Stm::If(c, a, b) => {
                if self.ev(c)?.b() {
                    self.stm(a)?
                } else if let Some(b) = b {
                    self.stm(b)?
                }
            }
            Stm::While(c, b) => {
                while self.ev(c)?.b() {
                    self.stm(b)?;
                    self.pause()?;
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            Stm::Repeat(b, c) => loop {
                self.block(b)?;
                self.pause()?;
                std::thread::sleep(Duration::from_millis(1));
                if self.ev(c)?.b() {
                    break;
                }
            },
            Stm::For(n, a, b, d, body) => {
                let (mut i, e) = (self.ev(a)?.n() as i64, self.ev(b)?.n() as i64);
                while if *d > 0 { i <= e } else { i >= e } {
                    self.v.insert(n.clone(), Val::Num(i as f64));
                    self.stm(body)?;
                    i += *d as i64;
                }
            }
            Stm::Assign(p, e, ln) => {
                let v = self.ev(e)?;
                self.assign(p, v).map_err(|e| if e.is_empty() { e } else { format!("line {ln}: {e}") })?;
            }
        }
        Ok(())
    }
    fn assign(&mut self, p: &[Seg], v: Val) -> R<()> {
        let n: Vec<&str> = p.iter().filter_map(|s| if let Seg::Name(n) = s { Some(n.as_str()) } else { None }).collect();
        match n.as_slice() {
            ["pal", "loop"] => self.looped = v.b(),
            ["pal", _] => {}
            [d, m] if self.deck(d).is_some() => {
                let i = self.deck(d).unwrap_or(0);
                let mut st = self.c.eng.st.lock();
                let k = &mut st.decks[i];
                match *m {
                    "volume" => k.vol = v.n().clamp(0.0, 350.0) as f32,
                    "tempo" => k.tempo = v.n().clamp(-25.0, 25.0) as f32,
                    "pitch" => k.pitch = v.n().clamp(-25.0, 25.0) as f32,
                    "paused" => {
                        if v.b() != (k.state == St::Paused) {
                            k.pause()
                        }
                    }
                    m => return Err(format!("\"{m}\" can't be set")),
                }
            }
            ["soundfx", "volume"] => self.c.eng.st.lock().fx_vol = v.n().clamp(0.0, 350.0) as f32,
            ["voicefx", "volume"] => self.c.eng.st.lock().mic_vol = v.n().clamp(0.0, 350.0) as f32,
            ["requestpolicy", "enabled"] => self.c.cfg.lock().req.on = v.b(),
            [x] if self.stack.last().map(|f| f == x).unwrap_or(false) => {
                self.v.insert("result".into(), v);
            }
            [x] => {
                self.v.insert(x.to_string(), v);
            }
            x => return Err(format!("\"{}\" can't be set", x.join("."))),
        }
        Ok(())
    }
    fn deck(&self, n: &str) -> Option<usize> {
        match n {
            "decka" => Some(0),
            "deckb" => Some(1),
            "aux1" => Some(2),
            "aux2" => Some(3),
            "aux3" => Some(4),
            "activeplayer" => Some(self.c.lead()),
            "idleplayer" | "queuedplayer" => Some(1 - self.c.lead().min(1)),
            _ => None,
        }
    }
    fn ev(&mut self, e: &Ex) -> R<Val> {
        Ok(match e {
            Ex::Lit(v) => v.clone(),
            Ex::Not(a) => Val::Bool(!self.ev(a)?.b()),
            Ex::Neg(a) => Val::Num(-self.ev(a)?.n()),
            Ex::List(l) => Val::List(l.iter().map(|e| self.ev(e)).collect::<R<Vec<_>>>()?),
            Ex::Bin(o, a, b) => {
                let x = self.ev(a)?;
                if o == "and" && !x.b() {
                    return Ok(Val::Bool(false));
                }
                if o == "or" && x.b() {
                    return Ok(Val::Bool(true));
                }
                let y = self.ev(b)?;
                let nil = matches!(x, Val::Nil) || matches!(y, Val::Nil);
                let both_nil = matches!(x, Val::Nil) && matches!(y, Val::Nil);
                let text = matches!(x, Val::Str(_)) || matches!(y, Val::Str(_));
                match o.as_str() {
                    "+" if text => Val::Str(x.s() + &y.s()),
                    "+" => match (&x, &y) {
                        (Val::Time(t), o) => Val::Time(*t + CDur::milliseconds((o.n() * 86_400_000.0) as i64)),
                        _ => Val::Num(x.n() + y.n()),
                    },
                    "-" => match (&x, &y) {
                        (Val::Time(t), Val::Num(d)) => Val::Time(*t - CDur::milliseconds((d * 86_400_000.0) as i64)),
                        _ => Val::Num(x.n() - y.n()),
                    },
                    "*" => Val::Num(x.n() * y.n()),
                    "/" => Val::Num(x.n() / y.n()),
                    "div" => {
                        if y.n() as i64 == 0 {
                            return Err("division by zero".into());
                        }
                        Val::Num((x.n() as i64 / y.n() as i64) as f64)
                    }
                    "mod" => {
                        if y.n() as i64 == 0 {
                            return Err("division by zero".into());
                        }
                        Val::Num((x.n() as i64 % y.n() as i64) as f64)
                    }
                    "and" => Val::Bool(x.b() && y.b()),
                    "or" => Val::Bool(x.b() || y.b()),
                    "xor" => Val::Bool(x.b() != y.b()),
                    "=" if nil => Val::Bool(both_nil),
                    "<>" if nil => Val::Bool(!both_nil),
                    c => {
                        let k = if text { x.s().cmp(&y.s()) } else { x.n().total_cmp(&y.n()) };
                        Val::Bool(match c {
                            "=" => k.is_eq(),
                            "<>" => k.is_ne(),
                            "<" => k.is_lt(),
                            ">" => k.is_gt(),
                            "<=" => k.is_le(),
                            _ => k.is_ge(),
                        })
                    }
                }
            }
            Ex::Path(p, ln) => self.path(p).map_err(|e| if e.is_empty() || e.starts_with("line ") { e } else { format!("line {ln}: {e}") })?,
        })
    }
    fn args(&mut self, s: Option<&Seg>) -> R<Vec<Val>> {
        match s {
            Some(Seg::Call(a)) => a.iter().map(|e| self.ev(e)).collect(),
            _ => Ok(vec![]),
        }
    }
    fn path(&mut self, p: &[Seg]) -> R<Val> {
        let first = match &p[0] {
            Seg::Name(n) => n.clone(),
            _ => return Err("bad expression".into()),
        };
        if let Some(func) = self.f.get(&first).cloned() {
            if !self.stack.contains(&first) || matches!(p.get(1), Some(Seg::Call(_))) || func.params.is_empty() {
                let a = self.args(p.get(1))?;
                return self.call(&first, &func, a);
            }
        }
        if let Some(v) = self.v.get(&first).cloned() {
            if p.len() == 1 {
                return Ok(v);
            }
            if let Val::Data(d) = &v {
                return self.data(d.clone(), &p[1..]);
            }
            if let (Val::Song(id), Some(Seg::Index(k))) = (&v, p.get(1)) {
                let (id, k) = (*id, self.ev(k)?.s().to_lowercase());
                return Ok(self.song_field(id, &k));
            }
            if let (Val::Song(_), Some(Seg::Name(m))) = (&v, p.get(1)) {
                if m == "free" {
                    return Ok(Val::Nil);
                }
            }
            return Ok(v);
        }
        if let Some(k) = SELS.iter().position(|s| s.1.to_lowercase() == first) {
            return Ok(Val::Num(k as f64));
        }
        if let (Some(i), Some(Seg::Name(m))) = (self.deck(&first), p.get(1)) {
            let a = self.args(p.get(2))?;
            return self.deck_call(i, m, &a, p.get(3));
        }
        let m = match p.get(1) {
            Some(Seg::Name(m)) => m.clone(),
            _ => String::new(),
        };
        let c = self.c.clone();
        match first.as_str() {
            "enforcerules" | "iptop_" => Ok(Val::Bool(true)),
            "norules" => Ok(Val::Bool(false)),
            "iptop" => Ok(Val::Num(0.0)),
            "ipbottom" => Ok(Val::Num(1.0)),
            "psempty" => Ok(Val::Num(0.0)),
            "psready" => Ok(Val::Num(1.0)),
            "psqueued" => Ok(Val::Num(2.0)),
            "psplaying" => Ok(Val::Num(3.0)),
            "now" => Ok(Val::Time(now())),
            "date" => Ok(Val::Time(now().date().and_time(NaiveTime::MIN))),
            "sunday" => Ok(Val::Num(1.0)),
            "monday" => Ok(Val::Num(2.0)),
            "tuesday" => Ok(Val::Num(3.0)),
            "wednesday" => Ok(Val::Num(4.0)),
            "thursday" => Ok(Val::Num(5.0)),
            "friday" => Ok(Val::Num(6.0)),
            "saturday" => Ok(Val::Num(7.0)),
            "t" => match p.get(1) {
                Some(Seg::Index(e)) => {
                    let k = self.ev(e)?.s();
                    time_mask(&k, now()).map(Val::Time).ok_or(format!("time '{k}' is not understood"))
                }
                _ => Err("T needs a time, such as T['14:00:00']".into()),
            },
            "pal" => {
                let a = self.args(p.get(2))?;
                let n = a.first().map(|v| v.n()).unwrap_or(0.0);
                match m.as_str() {
                    "loop" => return Ok(Val::Bool(self.looped)),
                    "waitforplaycount" => {
                        let goal = c.plays.load(Relaxed) + n as u64;
                        self.wait(|c| c.plays.load(Relaxed) >= goal, || format!("Waiting for {} tracks to play", n as u64))?
                    }
                    "waitforqueue" => self.wait(|c| c.lib.lock().queue.len() <= n as usize, || format!("Waiting for queue to reach {} items", n as u64))?,
                    "waitfortime" => {
                        if let Some(Val::Time(t)) = a.first() {
                            let t = *t;
                            self.wait(move |_| now() >= t, || format!("Waiting for time {} (ETA: {} secs)", t.format("%H:%M:%S"), (t - now()).num_seconds().max(0)))?
                        }
                    }
                    "lockexecution" | "unlockexecution" | "memoryleakwarning" => {}
                    x => return Err(format!("PAL.{x} is not supported")),
                }
                Ok(Val::Nil)
            }
            "cat" | "dir" | "subdir" => {
                let k = match p.get(1) {
                    Some(Seg::Index(e)) => self.ev(e)?.s(),
                    _ => return Ok(Val::Nil),
                };
                let m = match p.get(2) {
                    Some(Seg::Name(m)) => m.clone(),
                    _ => return Ok(Val::Nil),
                };
                if m == "rescan" || m == "free" {
                    return Ok(Val::Nil);
                }
                if m == "name" || m == "path" {
                    return Ok(Val::Str(k));
                }
                let a = self.args(p.get(3))?;
                let mode = SELS.get(a.first().map(|v| v.n() as usize).unwrap_or(0)).map(|s| s.1).unwrap_or("smWeighted");
                let rules = if a.get(1).map(|v| v.b()).unwrap_or(true) { "EnforceRules" } else { "NoRules" };
                let id = c.pick_line(&format!("{first}['{k}'].QueueBottom({mode}, {rules})"));
                match m.as_str() {
                    "queuebottom" | "queuetop" => {
                        match id {
                            Some(i) => c.lib.lock().enqueue(i, m == "queuetop", None),
                            None => self.s.print(&format!("Warning: nothing suitable in [{k}]")),
                        }
                        Ok(Val::Bool(id.is_some()))
                    }
                    "choosesong" => Ok(id.map(Val::Song).unwrap_or(Val::Nil)),
                    x => Err(format!("{first}[].{x} is not supported")),
                }
            }
            "queue" => {
                let a = self.args(p.get(2))?;
                let top = a.last().map(|v| v.n() == 0.0).unwrap_or(false);
                let s = a.first().map(|v| v.s()).unwrap_or_default();
                match m.as_str() {
                    "count" => return Ok(Val::Num(c.lib.lock().queue.len() as f64)),
                    "isempty" => return Ok(Val::Bool(c.lib.lock().queue.is_empty())),
                    "duration" => {
                        let l = c.lib.lock();
                        return Ok(Val::Num(l.queue.iter().filter_map(|q| l.song(q.song)).map(|s| s.dur as f64).sum()));
                    }
                    "add" => {
                        if let Some(Val::Song(i)) = a.first() {
                            c.lib.lock().enqueue(*i, top, None)
                        }
                    }
                    "addfile" | "addurl" => {
                        let id = if s.contains("://") { Some(c.add_url(&s)) } else { c.import(Path::new(&s), 'S') };
                        match id {
                            Some(i) => c.lib.lock().enqueue(i, top, None),
                            None => self.s.print(&format!("File not found: {s}")),
                        }
                    }
                    "addlist" => {
                        let (f, u) = read_playlist(Path::new(&s));
                        let ids: Vec<Id> = f.iter().filter_map(|p| c.import(p, 'S')).chain(u.iter().map(|u| c.add_url(u))).collect();
                        c.deliver(&ids, if top { &Dest::QueueTop } else { &Dest::QueueBottom });
                    }
                    "adddir" => {
                        let mut f = vec![];
                        walk(Path::new(&s), a.get(1).map(|v| v.b()).unwrap_or(false), &mut f);
                        let ids: Vec<Id> = f.iter().filter_map(|p| c.import(p, 'S')).collect();
                        c.deliver(&ids, if top { &Dest::QueueTop } else { &Dest::QueueBottom });
                    }
                    "clear" => {
                        let mut l = c.lib.lock();
                        l.queue.clear();
                        l.touch();
                    }
                    "shuffle" => {
                        use rand::seq::SliceRandom;
                        let mut l = c.lib.lock();
                        l.queue.shuffle(&mut rand::thread_rng());
                        l.touch();
                    }
                    "nextinqueue" => return Ok(c.lib.lock().queue.first().map(|q| Val::Song(q.song)).unwrap_or(Val::Nil)),
                    x => return Err(format!("Queue.{x} is not supported")),
                }
                Ok(Val::Nil)
            }
            "encoders" => {
                match m.as_str() {
                    "startall" => c.enc.lock().iter().for_each(|e| e.start(&c)),
                    "stopall" => c.enc.lock().iter().for_each(|e| e.stop()),
                    "count" => return Ok(Val::Num(c.enc.lock().len() as f64)),
                    x => return Err(format!("Encoders.{x} is not supported")),
                }
                Ok(Val::Nil)
            }
            "relays" => Ok(match m.as_str() {
                "count" => Val::Num(c.relays.lock().len() as f64),
                "viewers" => Val::Num(c.viewers().0 as f64),
                "viewers_high" => Val::Num(c.viewers().1 as f64),
                "atleastoneactive" => Val::Bool(c.relays.lock().iter().any(|r| r.online)),
                _ => Val::Nil,
            }),
            _ => {
                let a = self.args(p.get(1))?;
                let s = a.first().map(|v| v.s()).unwrap_or_default();
                let n = a.first().map(|v| v.n()).unwrap_or(0.0);
                let t = match a.first() {
                    Some(Val::Time(t)) => *t,
                    _ => now(),
                };
                Ok(match first.as_str() {
                    "query" => {
                        let par = match a.get(1) {
                            Some(Val::List(l)) => l.clone(),
                            _ => vec![],
                        };
                        let r = crate::sql::query(&self.c.lib.lock(), &s, &par)?;
                        Val::Data(Arc::new(Mutex::new(r)))
                    }
                    "writeln" | "write" | "writestr" => {
                        self.s.print(&s);
                        Val::Nil
                    }
                    "inttostr" | "floattostr" => Val::Str(s),
                    "strtoint" | "strtofloat" => Val::Num(n),
                    "timetostr" => Val::Str(t.format("%H:%M:%S").to_string()),
                    "datetostr" => Val::Str(t.format("%Y-%m-%d").to_string()),
                    "datetimetostr" => Val::Str(t.format("%Y-%m-%d %H:%M:%S").to_string()),
                    "dayofweek" => {
                        use chrono::Datelike;
                        Val::Num(t.weekday().num_days_from_sunday() as f64 + 1.0)
                    }
                    "hourof" => Val::Num(t.hour() as f64),
                    "length" => Val::Num(s.chars().count() as f64),
                    "uppercase" => Val::Str(s.to_uppercase()),
                    "lowercase" => Val::Str(s.to_lowercase()),
                    "trim" => Val::Str(s.trim().into()),
                    "copy" => Val::Str(s.chars().skip((a.get(1).map(|v| v.n()).unwrap_or(1.0) as usize).saturating_sub(1)).take(a.get(2).map(|v| v.n()).unwrap_or(0.0) as usize).collect()),
                    "pos" => Val::Num(a.get(1).map(|v| v.s()).unwrap_or_default().find(&s).map(|i| i as f64 + 1.0).unwrap_or(0.0)),
                    "random" => Val::Num((rand::random::<f64>() * n.max(1.0)).floor()),
                    "randomize" => Val::Nil,
                    "round" => Val::Num(n.round()),
                    "trunc" => Val::Num(n.trunc()),
                    "fileexists" => Val::Bool(Path::new(&s).exists()),
                    "filetostr" => Val::Str(std::fs::read_to_string(&s).unwrap_or_default()),
                    "webtostr" => Val::Str(crate::net::get(&s).unwrap_or_default()),
                    x => return Err(format!("\"{x}\" is not known")),
                })
            }
        }
    }
    fn call(&mut self, name: &str, f: &Func, a: Vec<Val>) -> R<Val> {
        if self.stack.len() > 200 {
            return Err(format!("{name} calls itself too deeply"));
        }
        let saved = self.v.clone();
        for (k, p) in f.params.iter().enumerate() {
            self.v.insert(p.clone(), a.get(k).cloned().unwrap_or(Val::Nil));
        }
        self.v.insert("result".into(), Val::Nil);
        self.stack.push(name.to_string());
        let r = self.block(&f.body);
        self.stack.pop();
        let out = self.v.get("result").cloned().unwrap_or(Val::Nil);
        // Globals keep what the procedure did to them; its own names go away.
        let inner = std::mem::replace(&mut self.v, saved);
        for (k, v) in inner {
            let own = f.params.contains(&k) || f.locals.contains(&k) || k == "result";
            if !own && self.v.contains_key(&k) {
                self.v.insert(k, v);
            }
        }
        match r {
            Err(e) if e == EXIT => Ok(out),
            Err(e) => Err(e),
            Ok(()) => Ok(out),
        }
    }
    fn data(&mut self, d: Arc<Mutex<crate::sql::DataSet>>, rest: &[Seg]) -> R<Val> {
        let k = match rest.first() {
            Some(Seg::Index(e)) => {
                let k = self.ev(e)?.s();
                return Ok(d.lock().get(&k));
            }
            Some(Seg::Name(m)) => m.clone(),
            _ => return Ok(Val::Nil),
        };
        let mut q = d.lock();
        let n = q.rows.len();
        Ok(match k.as_str() {
            "eof" => Val::Bool(q.i >= n),
            "bof" => Val::Bool(q.i == 0),
            "isempty" => Val::Bool(n == 0),
            "recordcount" => Val::Num(n as f64),
            "next" => {
                q.i = (q.i + 1).min(n);
                Val::Nil
            }
            "prior" | "previous" => {
                q.i = q.i.saturating_sub(1);
                Val::Nil
            }
            "first" => {
                q.i = 0;
                Val::Nil
            }
            "last" => {
                q.i = n.saturating_sub(1);
                Val::Nil
            }
            "free" | "close" => Val::Nil,
            "fieldbyname" | "values" => {
                drop(q);
                let a = self.args(rest.get(1))?;
                return Ok(d.lock().get(&a.first().map(|v| v.s()).unwrap_or_default()));
            }
            x => return Err(format!("a data set has no \"{x}\"")),
        })
    }
    fn song_field(&self, id: Id, k: &str) -> Val {
        let l = self.c.lib.lock();
        match l.song(id) {
            None => Val::Nil,
            Some(s) => match k {
                "artist" => Val::Str(s.artist.clone()),
                "title" => Val::Str(s.title.clone()),
                "album" => Val::Str(s.album.clone()),
                "filename" => Val::Str(s.file.clone()),
                "genre" => Val::Str(s.genre.clone()),
                "songtype" => Val::Str(s.kind.to_string()),
                "duration" => Val::Num(s.dur as f64),
                "weight" => Val::Num(s.weight as f64),
                "id" | "songid" => Val::Num(s.id as f64),
                "intro" => Val::Num(s.cue_intro.unwrap_or(0) as f64),
                "overlay" => Val::Str(if s.overlay { "yes" } else { "no" }.into()),
                "count_played" => Val::Num(s.count as f64),
                _ => Val::Str(String::new()),
            },
        }
    }
    fn deck_call(&mut self, i: usize, m: &str, a: &[Val], rest: Option<&Seg>) -> R<Val> {
        let c = self.c.clone();
        match m {
            "play" => c.play(i, false),
            "fadetoplay" => c.play(i, true),
            "stop" => c.eng.st.lock().decks[i].stop(),
            "pause" => c.eng.st.lock().decks[i].pause(),
            "next" => c.next(i, false),
            "fadetonext" => c.next(i, true),
            "fadetostop" => c.fade_out(i, After::Stop),
            "fadetopause" => c.fade_out(i, After::Pause),
            "eject" => c.eng.st.lock().decks[i].eject(),
            "seek" | "seektime" => {
                let ms = a.first().map(|v| v.n()).unwrap_or(0.0);
                c.eng.st.lock().decks[i].seek(ms / 1000.0 * crate::track::SR as f64)
            }
            "queuesong" => {
                return Ok(Val::Bool(match a.first() {
                    Some(Val::Song(id)) => c.load_song(i, *id, None),
                    _ => false,
                }))
            }
            "getsonginfo" => {
                let id = c.eng.st.lock().decks[i].song;
                if let (Some(id), Some(Seg::Index(k))) = (id, rest) {
                    let k = self.ev(k)?.s().to_lowercase();
                    return Ok(self.song_field(id, &k));
                }
                return Ok(id.map(Val::Song).unwrap_or(Val::Nil));
            }
            _ => {
                let st = c.eng.st.lock();
                let d = &st.decks[i];
                return Ok(match m {
                    "volume" | "getvolume" => Val::Num(d.vol as f64),
                    "curtime" | "getcurtime" => Val::Num((d.cur_s() * 1000.0).round()),
                    "duration" | "getduration" => Val::Num((d.dur_s() * 1000.0).round()),
                    "tempo" => Val::Num(d.tempo as f64),
                    "pitch" => Val::Num(d.pitch as f64),
                    "paused" => Val::Bool(d.state == St::Paused),
                    "status" | "getstatus" => Val::Num(match d.state {
                        St::Empty => 0.0,
                        St::Stopped => 1.0,
                        St::Paused => 2.0,
                        St::Playing => 3.0,
                    }),
                    x => return Err(format!("a player has no \"{x}\"")),
                });
            }
        }
        Ok(Val::Nil)
    }
}

/// '14:00:00', '+00:15:00', 'xx:45:00', 'NextHour', 'Next15'...
pub fn time_mask(k: &str, n: NaiveDateTime) -> Option<NaiveDateTime> {
    let l = k.to_lowercase();
    let every = match l.as_str() {
        "nexthour" | "next60" => Some(60),
        "nexthalfhour" | "next30" => Some(30),
        "nextquarter" | "next15" => Some(15),
        _ => l.strip_prefix("next").and_then(|x| x.parse::<u32>().ok()),
    };
    if let Some(m) = every.filter(|m| *m > 0) {
        let base = n.date().and_hms_opt(n.hour(), 0, 0)?;
        let k = n.minute() / m + 1;
        return Some(base + CDur::minutes((k * m) as i64));
    }
    if let Some(r) = l.strip_prefix('+') {
        let t = NaiveTime::parse_from_str(r, "%H:%M:%S").ok()?;
        return Some(n + CDur::seconds(t.num_seconds_from_midnight() as i64));
    }
    if let Some(r) = l.strip_prefix("xx:") {
        let mut p = r.split(':').map(|x| x.parse::<u32>().unwrap_or(0));
        let t = n.date().and_hms_opt(n.hour(), p.next()?, p.next().unwrap_or(0))?;
        return Some(if t <= n { t + CDur::hours(1) } else { t });
    }
    Some(n.date().and_time(NaiveTime::parse_from_str(&l, "%H:%M:%S").ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn samples_compile() {
        for (n, t) in SAMPLES {
            assert!(check(t).is_ok(), "{n}: {:?}", check(t));
        }
        assert!(check("while x do begin").is_err());
        assert!(check("function Twice(x : Integer) : Integer; forward;\nfunction Twice(x : Integer) : Integer;\nbegin\n  Result := x * 2;\nend;\nWriteLn(IntToStr(Twice(4)));").is_ok());
    }
    #[test]
    fn picks() {
        let p = parse_pick("Cat['Music (All)'].QueueTop(smLRPA, NoRules);").unwrap();
        assert!(p.kind == "cat" && p.arg == "Music (All)" && p.mode == Sel::Lrpa && !p.enforce && p.top);
        let p = parse_pick(crate::config::DEFAULT_WHEEL.lines().next().unwrap()).unwrap();
        assert!(p.mode == Sel::Lemming && p.enforce && !p.top);
    }
    #[test]
    fn masks() {
        let n = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap().and_hms_opt(13, 47, 0).unwrap();
        let f = |k| time_mask(k, n).unwrap().format("%H:%M:%S").to_string();
        assert_eq!(f("NextHour"), "14:00:00");
        assert_eq!(f("Next15"), "14:00:00");
        assert_eq!(f("xx:45:00"), "14:45:00");
        assert_eq!(f("+01:00:00"), "14:47:00");
    }
}
