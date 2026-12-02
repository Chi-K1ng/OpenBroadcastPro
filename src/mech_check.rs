//! Measures the build against mechanics.json, the values read from the original.
#![cfg(test)]
use crate::config::{GapCfg, ReqRules, Rules, XFadeCfg, BITRATES};
use crate::dsp::{curve_pct, fader_db, Curve, EQ_FREQS};
use crate::library::BANDS;
use serde_json::Value;

fn sheet() -> Vec<Value> {
    let v: Value = serde_json::from_str(include_str!("../mechanics.json")).unwrap();
    v["values"].as_array().unwrap().clone()
}
fn num(s: &[Value], name: &str) -> f64 {
    s.iter().find(|v| v["name"] == name).unwrap_or_else(|| panic!("{name} missing from sheet"))["value"].as_f64().unwrap_or_else(|| panic!("{name} not a number"))
}
fn text(s: &[Value], name: &str) -> String {
    s.iter().find(|v| v["name"] == name).unwrap_or_else(|| panic!("{name} missing from sheet"))["value"].as_str().unwrap().to_string()
}

#[test]
fn defaults_match_sheet() {
    let s = sheet();
    let x = XFadeCfg::default();
    assert_eq!(x.fade_in.ms as f64, num(&s, "fade in time"));
    assert_eq!(x.fade_in.level as f64, num(&s, "fade in level"));
    assert_eq!(x.fade_out.ms as f64, num(&s, "fade out time"));
    assert_eq!(x.fade_out.level as f64, num(&s, "fade out level"));
    assert_eq!(x.fade_in.curve, Curve::SCurve);
    assert_eq!(text(&s, "fade in curve"), "S-Curve");
    assert_eq!(x.trigger_db as f64, num(&s, "crossfade trigger"));
    assert_eq!(x.min_ms as f64, num(&s, "crossfade shortest"));
    assert_eq!(x.max_ms as f64, num(&s, "crossfade longest"));
    assert_eq!(x.short_secs as f64, num(&s, "do not fade tracks at or under"));
    let g = GapCfg::default();
    assert_eq!(g.front_db as f64, num(&s, "front trigger"));
    assert_eq!(g.back_db as f64, num(&s, "back trigger"));
    assert_eq!(g.blip_ms as f64, num(&s, "blip time"));
    assert_eq!(g.max_gap as f64, num(&s, "end song after silence of"));
    let r = Rules::default();
    for (n, v) in [("artist", r.artist), ("title", r.title), ("track", r.track), ("album", r.album)] {
        assert_eq!(v as f64, num(&s, &format!("same {n} not within")), "{n}");
    }
    let q = ReqRules::default();
    assert_eq!(q.limit as f64, num(&s, "votes per viewer"));
    assert_eq!(q.interval as f64, num(&s, "vote interval"));
    assert_eq!(q.daily as f64, num(&s, "daily limit"));
    assert_eq!(q.port as f64, num(&s, "web request port"));
    for (n, lo, hi) in BANDS {
        assert_eq!(lo as f64, num(&s, &format!("{n} weight from")), "{n}");
        assert_eq!(hi as f64, num(&s, &format!("{n} weight below")), "{n}");
    }
    let eq: Vec<String> = EQ_FREQS.iter().map(|f| if *f >= 1000.0 { format!("{}k", f / 1000.0) } else { format!("{f}") }).collect();
    assert_eq!(eq.join(" "), text(&s, "bands"));
    let mp3: Vec<u32> = text(&s, "MP3 bitrates").split(' ').map(|b| b.parse().unwrap()).filter(|b| *b != 56 && *b != 144).collect();
    assert_eq!(BITRATES.to_vec(), mp3);
}

#[test]
fn fade_curves_follow_sheet_formulas() {
    // Measured from the build's fade function at many points, against the sheet's formulas.
    for i in 0..=20 {
        let t = i as f32 / 20.0;
        for level in [80.0f32, 90.0, 100.0] {
            let apply = |c: f32| level / 100.0 * c + (100.0 - level);
            let lin = apply(100.0 * t);
            let s_in = apply(((180.0 * t - 180.0).to_radians().cos() + 1.0) * 50.0);
            let exp = apply(100.0 * t.powi(4));
            assert!((curve_pct(Curve::Linear, t, true, level) - lin).abs() < 1e-3);
            assert!((curve_pct(Curve::SCurve, t, true, level) - s_in).abs() < 1e-3);
            assert!((curve_pct(Curve::Exponential, t, true, level) - exp).abs() < 1e-3);
        }
    }
    // The fader: 255 steps is 0 dB, the top (350) is about +2.8 dB.
    assert_eq!(fader_db(255.0), "0.0 dB");
    assert_eq!(fader_db(350.0), format!("{:+.1} dB", 20.0 * (350.0f32 / 255.0).log10()));
}
