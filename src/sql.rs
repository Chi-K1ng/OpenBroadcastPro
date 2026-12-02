//! Script queries: reading SELECT statements over the studio's own library, the same table and
//! column names the original's database used (songlist, historylist, queuelist, requestlist,
//! category, categorylist). Changing data this way is refused: the studio keeps the library itself.
use crate::library::*;
use crate::pal::Val;
use chrono::NaiveDateTime;

pub type Rec = Vec<(String, Val)>;
#[derive(Default, Debug)]
pub struct DataSet {
    pub rows: Vec<Rec>,
    pub i: usize,
}
impl DataSet {
    pub fn get(&self, k: &str) -> Val {
        let k = k.to_lowercase();
        self.rows.get(self.i).and_then(|r| r.iter().find(|(n, _)| *n == k || n.rsplit('.').next() == Some(k.as_str())).map(|x| x.1.clone())).unwrap_or(Val::Nil)
    }
}

fn t(d: Option<NaiveDateTime>) -> Val {
    d.map(Val::Time).unwrap_or(Val::Nil)
}
fn s(x: &str) -> Val {
    Val::Str(x.to_string())
}
fn n<N: Into<f64>>(x: N) -> Val {
    Val::Num(x.into())
}
fn song(x: &Song) -> Rec {
    let v: Vec<(&str, Val)> = vec![
        ("id", n(x.id as f64)),
        ("filename", s(&x.file)),
        ("artist", s(&x.artist)),
        ("title", s(&x.title)),
        ("album", s(&x.album)),
        ("albumyear", s(&x.year)),
        ("genre", s(&x.genre)),
        ("label", s(&x.label)),
        ("pline", s(&x.pline)),
        ("composer", s(&x.composer)),
        ("isrc", s(&x.isrc)),
        ("catalog", s(&x.catalog)),
        ("upc", s(&x.upc)),
        ("trackno", n(x.trackno)),
        ("website", s(&x.website)),
        ("buycd", s(&x.buycd)),
        ("picture", s(&x.picture)),
        ("lyrics", s(&x.lyrics)),
        ("info", s(&x.info)),
        ("mood", s(&x.mood)),
        ("rating", n(x.rating)),
        ("songtype", s(&x.kind.to_string())),
        ("status", n(if x.gone { 1 } else { 0 })),
        ("weight", n(x.weight)),
        ("balance", n(x.balance)),
        ("duration", n(x.dur)),
        ("bpm", n(x.bpm)),
        ("date_added", Val::Time(x.added)),
        ("date_played", t(x.played)),
        ("date_artist_played", t(x.artist_played)),
        ("date_album_played", t(x.album_played)),
        ("date_title_played", t(x.title_played)),
        ("count_played", n(x.count)),
        ("count_requested", n(x.requested)),
        ("last_requested", t(x.last_req)),
        ("overlay", s(if x.overlay { "yes" } else { "no" })),
        ("songrights", s(&x.rights)),
        ("playlimit_count", n(x.limit)),
        ("playlimit_action", s(&x.limit_action)),
    ];
    v.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}
/// Rows of a table, with the song's columns added as songlist.* where the table points at one.
fn table(l: &Library, name: &str, with_song: bool) -> Result<Vec<Rec>, String> {
    let join = |mut r: Rec, id: Id| {
        if with_song {
            if let Some(x) = l.song(id) {
                for (k, v) in song(x) {
                    r.push((format!("songlist.{k}"), v));
                }
            }
        }
        r
    };
    Ok(match name {
        "songlist" => l.songs.iter().map(song).collect(),
        "historylist" => l
            .history
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let r = vec![
                    ("id".into(), n(i as f64 + 1.0)),
                    ("songid".into(), n(h.song as f64)),
                    ("filename".into(), s(&h.file)),
                    ("artist".into(), s(&h.artist)),
                    ("title".into(), s(&h.title)),
                    ("album".into(), s(&h.album)),
                    ("duration".into(), n(h.dur)),
                    ("date_played".into(), Val::Time(h.at)),
                    ("listeners".into(), n(h.listeners)),
                    ("songtype".into(), s(&h.kind.to_string())),
                    ("label".into(), s(&h.label)),
                    ("isrc".into(), s(&h.isrc)),
                    ("composer".into(), s(&h.composer)),
                    ("requestid".into(), n(if h.request { 1 } else { 0 })),
                ];
                join(r, h.song)
            })
            .collect(),
        "queuelist" => l
            .queue
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let r = vec![("id".into(), n(q.qid as f64)), ("songid".into(), n(q.song as f64)), ("sortid".into(), n(i as f64)), ("requestid".into(), n(q.req.unwrap_or(0) as f64))];
                join(r, q.song)
            })
            .collect(),
        "requestlist" => l
            .requests
            .iter()
            .map(|q| {
                let r = vec![
                    ("id".into(), n(q.id as f64)),
                    ("songid".into(), n(q.song as f64)),
                    ("t_stamp".into(), Val::Time(q.at)),
                    ("host".into(), s(&q.host)),
                    ("name".into(), s(&q.name)),
                    ("msg".into(), s(&q.msg)),
                    ("code".into(), n(q.code)),
                    ("eta".into(), Val::Time(q.eta)),
                    ("status".into(), s(&q.status)),
                ];
                join(r, q.song)
            })
            .collect(),
        "category" => l.cats.iter().map(|c| vec![("id".into(), n(c.id as f64)), ("name".into(), s(&c.name)), ("parentid".into(), n(c.parent as f64))]).collect(),
        "categorylist" => l
            .cats
            .iter()
            .flat_map(|c| c.songs.iter().enumerate().map(move |(i, x)| (c.id, i, *x)))
            .map(|(c, i, x)| join(vec![("categoryid".into(), n(c as f64)), ("songid".into(), n(x as f64)), ("sortid".into(), n(i as f64))], x))
            .collect(),
        x => return Err(format!("there is no table \"{x}\"")),
    })
}

// ---- Reading the statement ---------------------------------------------------------------
#[derive(Clone, Debug, PartialEq)]
enum T {
    W(String),
    S(String),
    N(f64),
    P,
    O(String),
}
fn lex(q: &str) -> Result<Vec<T>, String> {
    let c: Vec<char> = q.chars().collect();
    let (mut i, mut o) = (0, vec![]);
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch == '\'' {
            let mut t = String::new();
            i += 1;
            loop {
                match c.get(i) {
                    None => return Err("text in the query is not closed".into()),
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
            o.push(T::S(t));
        } else if ch == '?' || (ch == ':' && c.get(i + 1).map(|x| x.is_alphabetic()).unwrap_or(false)) {
            i += 1;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            o.push(T::P);
        } else if ch.is_ascii_digit() {
            let a = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            o.push(T::N(c[a..i].iter().collect::<String>().parse().map_err(|_| "bad number in query")?));
        } else if ch.is_alphabetic() || ch == '_' || ch == '$' {
            let a = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '.' || c[i] == '*' || c[i] == '$') {
                i += 1;
            }
            o.push(T::W(c[a..i].iter().collect::<String>().to_lowercase()));
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            if ["<=", ">=", "<>", "!="].contains(&two.as_str()) {
                o.push(T::O(if two == "!=" { "<>".into() } else { two }));
                i += 2;
            } else {
                o.push(T::O(ch.to_string()));
                i += 1;
            }
        }
    }
    Ok(o)
}
#[derive(Debug, Clone)]
enum E {
    Col(String),
    Lit(Val),
    Cmp(String, Box<E>, Box<E>),
    And(Box<E>, Box<E>),
    Or(Box<E>, Box<E>),
    Not(Box<E>),
    Null(Box<E>, bool),
    In(Box<E>, Vec<E>),
    True,
}
struct P<'a> {
    t: Vec<T>,
    i: usize,
    par: &'a [Val],
    k: usize,
}
impl P<'_> {
    fn peek(&self) -> Option<&T> {
        self.t.get(self.i)
    }
    fn word(&mut self, w: &str) -> bool {
        if self.peek() == Some(&T::W(w.into())) {
            self.i += 1;
            return true;
        }
        false
    }
    fn op(&mut self, w: &str) -> bool {
        if self.peek() == Some(&T::O(w.into())) {
            self.i += 1;
            return true;
        }
        false
    }
    fn or(&mut self) -> Result<E, String> {
        let mut a = self.and()?;
        while self.word("or") {
            a = E::Or(Box::new(a), Box::new(self.and()?));
        }
        Ok(a)
    }
    fn and(&mut self) -> Result<E, String> {
        let mut a = self.not()?;
        while self.word("and") {
            a = E::And(Box::new(a), Box::new(self.not()?));
        }
        Ok(a)
    }
    fn not(&mut self) -> Result<E, String> {
        if self.word("not") {
            return Ok(E::Not(Box::new(self.not()?)));
        }
        if self.op("(") {
            let e = self.or()?;
            if !self.op(")") {
                return Err("a \")\" is missing in the query".into());
            }
            return Ok(e);
        }
        let a = self.val()?;
        if self.word("is") {
            let neg = self.word("not");
            if !self.word("null") {
                return Err("expected NULL after IS".into());
            }
            return Ok(E::Null(Box::new(a), !neg));
        }
        let neg = self.word("not");
        if self.word("in") {
            if !self.op("(") {
                return Err("expected ( after IN".into());
            }
            let mut l = vec![];
            loop {
                l.push(self.val()?);
                if !self.op(",") {
                    break;
                }
            }
            self.op(")");
            let e = E::In(Box::new(a), l);
            return Ok(if neg { E::Not(Box::new(e)) } else { e });
        }
        let o = match self.peek() {
            Some(T::O(o)) if ["=", "<>", "<", ">", "<=", ">="].contains(&o.as_str()) => o.clone(),
            Some(T::W(w)) if w == "like" => "like".into(),
            _ => return Err("a comparison is missing in the query".into()),
        };
        self.i += 1;
        let b = self.val()?;
        // songlist.ID = queuelist.songID and the like: the tables are already joined.
        if let (E::Col(x), E::Col(y), "=") = (&a, &b, o.as_str()) {
            if x.contains('.') && y.contains('.') && x.split('.').next() != y.split('.').next() {
                return Ok(E::True);
            }
        }
        let e = E::Cmp(o, Box::new(a), Box::new(b));
        Ok(if neg { E::Not(Box::new(e)) } else { e })
    }
    fn val(&mut self) -> Result<E, String> {
        let neg = self.op("-");
        let v = match self.t.get(self.i).cloned() {
            Some(T::W(w)) if w == "null" => E::Lit(Val::Nil),
            Some(T::W(w)) => E::Col(w),
            Some(T::S(x)) => E::Lit(Val::Str(x)),
            Some(T::N(x)) => E::Lit(Val::Num(if neg { -x } else { x })),
            Some(T::P) => {
                let v = self.par.get(self.k).cloned().ok_or("the query needs more values than were given")?;
                self.k += 1;
                E::Lit(v)
            }
            _ => return Err("a value is missing in the query".into()),
        };
        self.i += 1;
        Ok(v)
    }
}
fn col(r: &Rec, c: &str) -> Val {
    if let Some(v) = r.iter().find(|(k, _)| k == c) {
        return v.1.clone();
    }
    let short = c.rsplit('.').next().unwrap_or(c);
    r.iter().find(|(k, _)| k == short).or_else(|| r.iter().find(|(k, _)| k.rsplit('.').next() == Some(short))).map(|x| x.1.clone()).unwrap_or(Val::Nil)
}
fn num(v: &Val) -> Option<f64> {
    match v {
        Val::Num(n) => Some(*n),
        Val::Bool(b) => Some(*b as i32 as f64),
        Val::Time(t) => Some(t.and_utc().timestamp_millis() as f64),
        Val::Str(s) => s.trim().parse().ok(),
        _ => None,
    }
}
fn text(v: &Val) -> String {
    match v {
        Val::Str(s) => s.clone(),
        Val::Num(n) if n.fract() == 0.0 => format!("{}", *n as i64),
        Val::Num(n) => n.to_string(),
        Val::Time(t) => t.format("%Y-%m-%d %H:%M:%S").to_string(),
        Val::Nil => String::new(),
        x => format!("{x:?}"),
    }
}
fn order(a: &Val, b: &Val) -> std::cmp::Ordering {
    match (a, b) {
        (Val::Nil, Val::Nil) => std::cmp::Ordering::Equal,
        (Val::Nil, _) => std::cmp::Ordering::Less,
        (_, Val::Nil) => std::cmp::Ordering::Greater,
        (Val::Str(_), Val::Str(_)) => text(a).cmp(&text(b)),
        _ => match (num(a), num(b)) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            _ => text(a).cmp(&text(b)),
        },
    }
}
fn like(v: &str, p: &str) -> bool {
    let (v, p): (Vec<char>, Vec<char>) = (v.to_lowercase().chars().collect(), p.to_lowercase().chars().collect());
    fn go(v: &[char], p: &[char]) -> bool {
        match p.first() {
            None => v.is_empty(),
            Some('%') => (0..=v.len()).any(|k| go(&v[k..], &p[1..])),
            Some('_') => !v.is_empty() && go(&v[1..], &p[1..]),
            Some(c) => v.first() == Some(c) && go(&v[1..], &p[1..]),
        }
    }
    go(&v, &p)
}
fn eval(e: &E, r: &Rec) -> bool {
    let v = |x: &E| match x {
        E::Col(c) => col(r, c),
        E::Lit(v) => v.clone(),
        _ => Val::Nil,
    };
    match e {
        E::True => true,
        E::And(a, b) => eval(a, r) && eval(b, r),
        E::Or(a, b) => eval(a, r) || eval(b, r),
        E::Not(a) => !eval(a, r),
        E::Null(a, is) => matches!(v(a), Val::Nil) == *is,
        E::In(a, l) => {
            let x = v(a);
            l.iter().any(|y| order(&x, &v(y)).is_eq())
        }
        E::Cmp(o, a, b) => {
            let (x, y) = (v(a), v(b));
            if o == "like" {
                return like(&text(&x), &text(&y));
            }
            if matches!(x, Val::Nil) || matches!(y, Val::Nil) {
                return false;
            }
            let k = order(&x, &y);
            match o.as_str() {
                "=" => k.is_eq(),
                "<>" => k.is_ne(),
                "<" => k.is_lt(),
                ">" => k.is_gt(),
                "<=" => k.is_le(),
                _ => k.is_ge(),
            }
        }
        _ => false,
    }
}

/// Runs one SELECT statement.
pub fn query(l: &Library, q: &str, par: &[Val]) -> Result<DataSet, String> {
    let mut p = P { t: lex(q.trim().trim_end_matches(';'))?, i: 0, par, k: 0 };
    if !p.word("select") {
        return Err("only SELECT queries can run here: the studio keeps the library itself".into());
    }
    p.word("distinct");
    // Columns
    let mut cols: Vec<(String, String)> = vec![];
    let mut count = None;
    loop {
        match p.t.get(p.i).cloned() {
            Some(T::O(o)) if o == "*" => {
                p.i += 1;
                cols.push(("*".into(), String::new()));
            }
            Some(T::W(w)) if w == "count" || w == "count(" => {
                p.i += 1;
                while !p.op(")") && p.i < p.t.len() {
                    p.i += 1;
                }
                count = Some("count".to_string());
            }
            Some(T::W(w)) => {
                p.i += 1;
                cols.push((w.clone(), String::new()));
            }
            Some(T::S(s)) => {
                p.i += 1;
                cols.push((format!("'{s}"), String::new()));
            }
            _ => return Err("the columns to read are missing".into()),
        }
        if p.word("as") {
            let a = match p.t.get(p.i).cloned() {
                Some(T::W(w)) => w,
                _ => return Err("a name is missing after AS".into()),
            };
            p.i += 1;
            if count.is_some() && (cols.is_empty() || cols.last().map(|c| !c.1.is_empty()).unwrap_or(true)) {
                count = Some(a);
            } else if let Some(c) = cols.last_mut() {
                c.1 = a;
            }
        }
        if !p.op(",") {
            break;
        }
    }
    if !p.word("from") {
        return Err("FROM is missing".into());
    }
    let mut tables = vec![];
    loop {
        match p.t.get(p.i).cloned() {
            Some(T::W(w)) => tables.push(w),
            _ => return Err("a table name is missing".into()),
        }
        p.i += 1;
        if p.word("left") || p.word("inner") {
            p.word("outer");
        }
        if p.word("join") {
            continue;
        }
        if p.word("on") {
            let _ = p.or()?;
        }
        if !p.op(",") {
            break;
        }
    }
    let with_song = tables.iter().any(|t| t == "songlist") && tables.len() > 1;
    let base = tables.iter().find(|t| *t != "songlist").cloned().unwrap_or_else(|| "songlist".into());
    let mut rows = table(l, &base, with_song)?;
    if p.word("where") {
        let e = p.or()?;
        rows.retain(|r| eval(&e, r));
    }
    if p.word("group") {
        return Err("GROUP BY is not supported here".into());
    }
    if p.word("order") {
        p.word("by");
        let mut keys = vec![];
        loop {
            let c = match p.t.get(p.i).cloned() {
                Some(T::W(w)) => w,
                _ => return Err("a column is missing after ORDER BY".into()),
            };
            p.i += 1;
            let desc = p.word("desc");
            if !desc {
                p.word("asc");
            }
            keys.push((c, desc));
            if !p.op(",") {
                break;
            }
        }
        rows.sort_by(|a, b| {
            for (c, d) in &keys {
                let k = order(&col(a, c), &col(b, c));
                if k.is_ne() {
                    return if *d { k.reverse() } else { k };
                }
            }
            std::cmp::Ordering::Equal
        });
    }
    let (mut skip, mut take) = (0usize, usize::MAX);
    if p.word("limit") {
        if let Some(T::N(n)) = p.t.get(p.i).cloned() {
            p.i += 1;
            take = n as usize;
            if p.op(",") {
                if let Some(T::N(m)) = p.t.get(p.i).cloned() {
                    p.i += 1;
                    skip = take;
                    take = m as usize;
                }
            }
        }
        if p.word("offset") {
            if let Some(T::N(m)) = p.t.get(p.i).cloned() {
                p.i += 1;
                skip = m as usize;
            }
        }
    }
    if p.i < p.t.len() {
        return Err(format!("the query could not be read past \"{}\"", match &p.t[p.i] {
            T::W(w) | T::O(w) | T::S(w) => w.clone(),
            T::N(n) => n.to_string(),
            T::P => "?".into(),
        }));
    }
    if let Some(name) = count {
        return Ok(DataSet { rows: vec![vec![(name, Val::Num(rows.len() as f64))]], i: 0 });
    }
    let rows: Vec<Rec> = rows
        .into_iter()
        .skip(skip)
        .take(take)
        .map(|r| {
            if cols.iter().any(|c| c.0 == "*" || c.0.ends_with(".*")) {
                return r;
            }
            cols.iter().map(|(c, a)| (if a.is_empty() { c.rsplit('.').next().unwrap_or(c).to_string() } else { a.clone() }, if let Some(s) = c.strip_prefix('\'') { Val::Str(s.into()) } else { col(&r, c) })).collect()
        })
        .collect();
    Ok(DataSet { rows, i: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn select() {
        let mut l = Library::default();
        for (i, a) in ["Ann", "Bob", "Cid"].iter().enumerate() {
            l.add(Song { file: format!("f{i}"), artist: a.to_string(), title: format!("T{i}"), weight: 10.0 * (i + 1) as f32, ..Default::default() });
        }
        let ids: Vec<Id> = l.songs.iter().map(|s| s.id).collect();
        l.enqueue(ids[2], false, None);
        let q = query(&l, "SELECT * FROM songlist WHERE weight >= :w ORDER BY weight DESC", &[Val::Num(20.0)]).unwrap();
        assert_eq!(q.rows.len(), 2);
        assert_eq!(q.get("artist").s(), "Cid");
        let q = query(&l, "SELECT songlist.artist, songlist.title FROM queuelist, songlist WHERE (songlist.ID = queuelist.songID)", &[]).unwrap();
        assert_eq!(q.get("title").s(), "T2");
        let q = query(&l, "select count(*) as cnt from songlist where artist like 'b%' or artist in ('Ann')", &[]).unwrap();
        assert_eq!(q.get("cnt").n(), 2.0);
        assert!(query(&l, "DELETE FROM songlist", &[]).is_err());
        let q = query(&l, "SELECT filename FROM songlist ORDER BY artist LIMIT 1", &[]).unwrap();
        assert_eq!((q.rows.len(), q.get("filename").s()), (1, "f0".to_string()));
    }
}
