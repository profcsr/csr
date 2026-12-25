//! Languages: simple key → text tables, one file per language.
//!
//! To add a language: copy `en.rs` to a new file, translate the right-hand
//! side, add a variant to [`Lang`] and its table to [`table`]. The tests
//! check that no language has a key English lacks and that `{placeholders}`
//! match; a text not yet translated shows in English.

mod en;
mod id;

use std::sync::atomic::{AtomicU8, Ordering};

use crate::config::choice::choice;

choice!(
    /// A language of the launcher's interface.
    Lang {
        En => "en", "lang.en";
        Id => "id", "lang.id";
    }
);

type Table = &'static [(&'static str, &'static str)];

fn table(lang: Lang) -> Table {
    match lang {
        Lang::En => en::STRINGS,
        Lang::Id => id::STRINGS,
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(lang: Lang) {
    let i = <Lang as crate::config::Choice>::ALL
        .iter()
        .position(|&l| l == lang)
        .unwrap_or(0);
    CURRENT.store(i as u8, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    let all = <Lang as crate::config::Choice>::ALL;
    all.get(CURRENT.load(Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or(Lang::En)
}

fn lookup(lang: Lang, key: &str) -> Option<&'static str> {
    table(lang).iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// The text for `key` in the current language, falling back to English,
/// then to the key itself (so a missing text is visible, never a crash).
pub fn tr(key: &str) -> &str {
    lookup(lang(), key)
        .or_else(|| lookup(Lang::En, key))
        .unwrap_or(key)
}

/// [`tr`] with `{name}` placeholders filled in.
pub fn trf(key: &str, args: &[(&str, &str)]) -> String {
    let mut s = tr(key).to_string();
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), value);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Choice;
    use std::collections::BTreeSet;

    fn placeholders(s: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            let Some(j) = rest[i..].find('}') else { break };
            out.insert(rest[i..i + j + 1].to_string());
            rest = &rest[i + j + 1..];
        }
        out
    }

    /// English has every key once; another language may lag behind (its
    /// missing texts show in English) but never has a key English lacks,
    /// and its `{placeholders}` always match.
    #[test]
    fn languages_match_english() {
        let en: Vec<&str> = en::STRINGS.iter().map(|(k, _)| *k).collect();
        let en_set: BTreeSet<&str> = en.iter().copied().collect();
        assert_eq!(en.len(), en_set.len(), "duplicate English key");
        for &lang in Lang::ALL {
            let t = table(lang);
            let keys: BTreeSet<&str> = t.iter().map(|(k, _)| *k).collect();
            assert_eq!(keys.len(), t.len(), "duplicate key in {lang:?}");
            let extra: Vec<&&str> = keys.difference(&en_set).collect();
            assert!(
                extra.is_empty(),
                "{lang:?} has keys English lacks: {extra:?}"
            );
            for (k, v) in t {
                let english = lookup(Lang::En, k).unwrap_or_default();
                assert_eq!(placeholders(v), placeholders(english), "{lang:?} {k}");
                assert!(!v.trim().is_empty(), "{lang:?} {k} is empty");
            }
        }
    }

    /// Every `tr("…")` / `trf("…")` literal in the sources, and every key
    /// built from data, exists in English.
    #[test]
    fn every_key_used_in_code_exists() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let files = crate::fsutil::list_files(&src).unwrap();
        let mut missing = Vec::new();
        for rel in files {
            if rel.starts_with("i18n") {
                continue;
            }
            let text = std::fs::read_to_string(src.join(&rel)).unwrap();
            for call in ["tr(\"", "trf(\"", "tip(\""] {
                for (i, _) in text.match_indices(call) {
                    // Whole word only (`push_str("` is not `tr("`).
                    let before = text[..i].chars().next_back();
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let rest = &text[i + call.len()..];
                    let key = &rest[..rest.find('"').unwrap()];
                    if lookup(Lang::En, key).is_none() {
                        missing.push(format!("{}: {key}", rel.display()));
                    }
                }
            }
        }
        // Keys built from data.
        use crate::config::*;
        fn all<C: Choice>(out: &mut Vec<String>) {
            out.extend(C::ALL.iter().map(|c| c.label_key().to_string()));
        }
        let mut keys: Vec<String> = Vec::new();
        all::<Console>(&mut keys);
        all::<Controls>(&mut keys);
        all::<Prompts>(&mut keys);
        all::<Overlay>(&mut keys);
        all::<Lang>(&mut keys);
        for o in options::OPTIONS {
            keys.push(o.title_key());
            keys.push(o.desc_key());
            if !o.choices.is_empty() {
                keys.push(o.choice_key("default"));
                keys.extend(o.choices.iter().map(|(c, _)| o.choice_key(c)));
            }
        }
        for t in options::Tier::ALL {
            for suffix in ["", ".desc", ".badge"] {
                keys.push(format!("{}{suffix}", t.key()));
            }
        }
        for g in options::Gate::ALL {
            keys.push(g.key().to_string());
        }
        for e in [
            options::Evidence::Measured,
            options::Evidence::Author,
            options::Evidence::Claimed,
            options::Evidence::None,
        ] {
            keys.push(e.key().to_string());
        }
        for s in graphics::SETTINGS.iter().chain(graphics::NATIVE_SETTINGS) {
            keys.push(s.title_key());
            keys.push(s.desc_key());
        }
        all::<DataHome>(&mut keys);
        for g in graphics::Group::ALL {
            keys.push(g.key().to_string());
        }
        for p in presets::Preset::ALL {
            keys.push(p.key().to_string());
            keys.push(format!("{}.desc", p.key()));
        }
        let hw = crate::system::Hardware {
            cores: Some(16),
            threads: Some(32),
            vram: Some(6 * crate::system::GIB),
            ..Default::default()
        };
        for p in presets::Preset::ALL {
            for r in presets::plan(p, &hw, &crate::engine::ini::IniDoc::default()).reasons {
                keys.push(r.what.to_string());
                keys.push(r.why.to_string());
            }
        }
        use crate::config::{recommend, vram};
        keys.extend(recommend::WHY_KEYS.iter().map(|k| k.to_string()));
        for a in recommend::Advice::ALL {
            keys.push(a.key().to_string());
        }
        for k in [
            "why.console",
            "why.resolution",
            "why.upscaler_mode",
            "why.frame_generation",
            "why.gi",
            "vram.seg.series_s",
            "vram.seg.series_x",
            "vram.seg.max_detail",
            "vram.seg.resolution",
            "vram.seg.upscaler_mode",
            "vram.seg.frame_generation",
            "vram.seg.frame_warp",
            "warn.xess_2x",
            "warn.xess_4x",
        ] {
            keys.push(k.to_string());
        }
        for v in [
            vram::Verdict::Fits,
            vram::Verdict::Tight,
            vram::Verdict::Over,
        ] {
            keys.push(v.key().to_string());
        }
        for e in crate::engine::PlanError::ALL {
            keys.push(e.message_key().to_string());
        }
        for f in crate::config::profile::FIELDS {
            keys.push(f.title_key());
        }
        use crate::saves::SaveError;
        for e in [
            SaveError::UnknownLayout,
            SaveError::NoSaves,
            SaveError::Io(std::io::Error::other("x")),
        ] {
            keys.push(e.message_key().to_string());
        }
        for id in crate::system::checks::IDS {
            for suffix in ["", ".ok", ".bad"] {
                keys.push(format!("check.{id}{suffix}"));
            }
        }
        for c in crate::engine::bindings::CONTROLS {
            keys.push(c.label_key());
        }
        for f in crate::system::checks::Fix::ALL {
            for suffix in ["", ".title", ".body", ".done"] {
                keys.push(format!("{}{suffix}", f.key()));
            }
        }
        for t in crate::system::CpuTier::ALL {
            keys.push(t.label_key().to_string());
        }
        for m in crate::bench::history::METRICS {
            keys.push(m.key.to_string());
        }
        for (_, k) in crate::tools::hotkeys::HOTKEYS {
            keys.push(k.to_string());
        }
        for r in crate::config::suggest::RULES {
            keys.push(r.text_key());
            keys.extend(r.tags.iter().map(|t| t.key().to_string()));
            keys.push(
                r.fact_text(&crate::system::Hardware::default())
                    .0
                    .to_string(),
            );
        }
        for k in keys {
            if lookup(Lang::En, &k).is_none() {
                missing.push(k);
            }
        }
        assert!(missing.is_empty(), "missing texts: {missing:#?}");
    }

    #[test]
    fn fallback_and_placeholders() {
        set_lang(Lang::Id);
        assert_eq!(lang(), Lang::Id);
        assert_eq!(tr("no.such.key"), "no.such.key");
        set_lang(Lang::En);
        assert_eq!(trf("setup.step", &[("n", "2")]), "Step 2 of 3");
    }
}
