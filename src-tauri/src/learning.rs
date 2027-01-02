//! Opt-in, local correction pairs. No field contents are persisted or emitted.
use crate::settings::DictionaryEntry;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_store::StoreExt;

const KEY: &str = "dictation_learning";
#[cfg(any(target_os = "macos", test))]
const MAX_WORDS: usize = 200;

#[derive(Clone, Serialize, Deserialize, Type, PartialEq, Eq)]
pub struct LearnedWord {
    pub wrong: String,
    pub correct: String,
}

#[derive(Clone, Default, Serialize, Deserialize, Type)]
pub struct LearningSettings {
    pub enabled: bool,
    pub words: Vec<LearnedWord>,
}

#[derive(Default)]
pub struct LearningState {
    settings: Mutex<LearningSettings>,
    epoch: std::sync::atomic::AtomicU64,
}

impl LearningState {
    pub fn load(app: &AppHandle) -> Self {
        let settings = app
            .store(crate::portable::store_path(
                crate::settings::SETTINGS_STORE_PATH,
            ))
            .inspect_err(|_| log::warn!("Learning store unavailable"))
            .ok()
            .and_then(|store| store.get(KEY))
            .and_then(|data| {
                serde_json::from_value(data)
                    .inspect_err(|_| log::warn!("Invalid learning settings"))
                    .ok()
            })
            .unwrap_or_default();
        Self {
            settings: Mutex::new(settings),
            ..Default::default()
        }
    }
    fn update(
        &self,
        app: &AppHandle,
        edit: impl FnOnce(&mut LearningSettings),
    ) -> Result<LearningSettings, String> {
        let mut guard = self.settings.lock().unwrap_or_else(|p| p.into_inner());
        let mut next = guard.clone();
        edit(&mut next);
        let store = app
            .store(crate::portable::store_path(
                crate::settings::SETTINGS_STORE_PATH,
            ))
            .map_err(|_| "store")?;
        store.set(KEY, serde_json::to_value(&next).map_err(|_| "store")?);
        *guard = next.clone();
        self.epoch.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        drop(guard);
        let _ = app.emit("learning-changed", ());
        Ok(next)
    }
}

#[tauri::command]
#[specta::specta]
pub fn get_learning(app: AppHandle) -> LearningSettings {
    app.state::<LearningState>()
        .settings
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

#[tauri::command]
#[specta::specta]
pub fn set_learning_enabled(app: AppHandle, enabled: bool) -> Result<LearningSettings, String> {
    if !cfg!(target_os = "macos") {
        return Err("unsupported".into());
    }
    app.state::<LearningState>()
        .update(&app, |s| s.enabled = enabled)
}

#[tauri::command]
#[specta::specta]
pub fn delete_learned_word(
    app: AppHandle,
    wrong: Option<String>,
) -> Result<LearningSettings, String> {
    app.state::<LearningState>().update(&app, |s| {
        s.words
            .retain(|word| wrong.as_ref().is_some_and(|w| *w != word.wrong))
    })
}

fn hints(settings: &LearningSettings, user: &[DictionaryEntry]) -> Vec<DictionaryEntry> {
    if !settings.enabled {
        return vec![];
    }
    let protected: Vec<_> = user
        .iter()
        .flat_map(|e| std::iter::once(&e.term).chain(&e.aliases))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    settings
        .words
        .iter()
        .rev()
        .filter(|word| {
            let key = word.wrong.to_ascii_lowercase();
            !protected
                .iter()
                .any(|s| s.contains(&key) || key.contains(s))
        })
        .map(|word| DictionaryEntry {
            term: word.correct.clone(),
            aliases: vec![word.wrong.clone()],
            translation: None,
            note: None,
        })
        .collect()
}

pub fn active_hints(app: &AppHandle, user: &[DictionaryEntry]) -> Vec<DictionaryEntry> {
    if !cfg!(target_os = "macos") {
        return vec![];
    }
    app.try_state::<LearningState>()
        .map(|state| {
            hints(
                &state.settings.lock().unwrap_or_else(|p| p.into_inner()),
                user,
            )
        })
        .unwrap_or_default()
}

#[cfg(any(target_os = "macos", test))]
fn remember(words: &mut Vec<LearnedWord>, word: LearnedWord) {
    words.retain(|other| !other.wrong.eq_ignore_ascii_case(&word.wrong));
    words.push(word);
    if words.len() > MAX_WORDS {
        words.drain(..words.len() - MAX_WORDS);
    }
}

#[cfg(any(target_os = "macos", test))]
fn close_spelling(a: &str, b: &str) -> bool {
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    let (a, b) = (a.to_ascii_lowercase(), b.to_ascii_lowercase());
    let (short, long) = if a.len() <= b.len() {
        (a.as_bytes(), b.as_bytes())
    } else {
        (b.as_bytes(), a.as_bytes())
    };
    if short.len() < 4 || long.len() - short.len() > 1 {
        return false;
    }
    let i = short.iter().zip(long).take_while(|(x, y)| x == y).count();
    if short.len() != long.len() {
        return short[i..] == long[i + 1..];
    }
    short[i + 1..] == long[i + 1..]
        || (i + 1 < short.len()
            && short[i] == long[i + 1]
            && short[i + 1] == long[i]
            && short[i + 2..] == long[i + 2..])
}

#[cfg(any(target_os = "macos", test))]
fn correction(
    before: &str,
    after: &str,
    homophones: impl Fn(&str, &str) -> bool,
) -> Option<LearnedWord> {
    if before == after
        || before.starts_with(after)
        || after.starts_with(before)
        || before.is_empty()
        || after.is_empty()
    {
        return None;
    }
    let a: Vec<_> = before.chars().collect();
    let b: Vec<_> = after.chars().collect();
    let mut start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut tail = a[start..]
        .iter()
        .rev()
        .zip(b[start..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let han = |c: char| matches!(c, '一'..='鿿');
    let latin = |c: char| c.is_ascii_alphabetic();
    // Allow a missing letter inside a word, never a suffix addition or a deletion.
    if start + tail == a.len()
        && b.len() == a.len() + 1
        && start > 0
        && tail > 0
        && latin(a[start - 1])
        && latin(a[start])
        && latin(b[start])
    {
        start -= 1;
    }
    if start + tail == a.len() || start + tail == b.len() {
        return None;
    }
    if latin(a[start]) && latin(b[start]) {
        while start > 0 && latin(a[start - 1]) {
            start -= 1;
        }
        while tail > 0 && latin(a[a.len() - tail]) {
            tail -= 1;
        }
    } else if han(a[start]) && han(b[start]) && a.len() - start - tail == 1 {
        // Do not learn single-character global replacements.
        if tail > 0 && han(a[a.len() - tail]) {
            tail -= 1;
        } else if start > 0 && han(a[start - 1]) {
            start -= 1;
        } else {
            return None;
        }
    }
    let old = &a[start..a.len() - tail];
    let new = &b[start..b.len() - tail];
    if !(2..=16).contains(&old.len()) || !(2..=16).contains(&new.len()) {
        return None;
    }
    let forbidden = |c: &char| {
        c.is_numeric() || "零一二三四五六七八九十百千万亿两不无否未没别勿非莫".contains(*c)
    };
    if old.iter().chain(new).any(forbidden) {
        return None;
    }
    if start > 0 && "_./@-".contains(a[start - 1]) || tail > 0 && "_/@-".contains(a[a.len() - tail])
    {
        return None;
    }
    let wrong: String = old.iter().collect();
    let correct: String = new.iter().collect();
    let negative = |s: &str| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "not"
                | "no"
                | "never"
                | "none"
                | "without"
                | "cannot"
                | "one"
                | "two"
                | "three"
                | "four"
                | "five"
                | "six"
                | "seven"
                | "eight"
                | "nine"
                | "ten"
        )
    };
    if negative(&wrong) || negative(&correct) {
        return None;
    }
    let is_latin = |s: &str| s.chars().all(latin);
    let is_han = |s: &str| s.chars().all(han);
    let valid = if is_latin(&wrong) && is_latin(&correct) {
        close_spelling(&wrong, &correct)
    } else if is_han(&wrong) && is_han(&correct) {
        old.len() <= 4 && old.len() == new.len() && homophones(&wrong, &correct)
    } else {
        is_han(&wrong)
            && old.len() <= 6
            && !wrong.contains([
                '我', '你', '他', '去', '了', '要', '请', '吗', '是', '天', '很', '会', '的', '说',
                '好',
            ])
            && (start + tail > 0
                || wrong.contains([
                    '克', '斯', '特', '埃', '尔', '艾', '迪', '德', '姆', '布', '吉', '泰', '派',
                    '卡', '普', '科', '比', '格', '库', '莱', '拉', '罗', '亚', '谢', '飞', '瑞',
                    '欧', '麦',
                ]))
            && is_latin(&correct)
            && correct.chars().any(|c| c.is_ascii_uppercase())
            && new.len() <= 12
    };
    valid.then_some(LearnedWord { wrong, correct })
}

#[cfg(target_os = "macos")]
fn same_sound(a: &str, b: &str) -> bool {
    use objc2_foundation::{NSString, NSStringTransformMandarinToLatin};
    // SAFETY: the transform is an immutable Foundation string constant.
    let pinyin = |s: &str| {
        NSString::from_str(s)
            .stringByApplyingTransform_reverse(unsafe { NSStringTransformMandarinToLatin }, false)
            .map(|v| v.to_string())
    };
    matches!((pinyin(a),pinyin(b)),(Some(x),Some(y)) if x==y && !x.is_empty())
}

#[cfg(target_os = "macos")]
mod observer {
    use super::*;
    use crate::accessibility::{Insertion, Observation};
    use std::sync::{atomic::Ordering, mpsc};
    use std::time::{Duration, Instant};

    pub struct Probe(mpsc::Sender<(Instant, String)>);

    impl Probe {
        // Run concurrently with history persistence and the paste guard. A
        // snapshot that misses the injection deadline is simply discarded.
        pub fn prepare(
            app: &AppHandle,
            session: u64,
            target: Option<&crate::focus_target::FrontApp>,
        ) -> Option<Self> {
            let state = app.try_state::<LearningState>()?;
            let epoch = state.epoch.load(Ordering::SeqCst);
            if !state.settings.try_lock().ok()?.enabled {
                return None;
            }
            let target = target?;
            if crate::focus_target::is_terminal(target.bundle_id.as_deref())
                || target.pid as u32 == std::process::id()
            {
                return None;
            }
            let pid = target.pid;
            let (tx, rx) = mpsc::channel::<(Instant, String)>();
            let handle = app.clone();
            std::thread::spawn(move || {
                let state = handle.state::<LearningState>();
                let active = || {
                    crate::actions::session_current(session)
                        && state.epoch.load(Ordering::SeqCst) == epoch
                };
                if !active() {
                    return;
                }
                let Some(field) = Insertion::before(pid) else {
                    return;
                };
                let captured = Instant::now();
                let Ok((started, text)) = rx.recv_timeout(Duration::from_secs(10)) else {
                    return;
                };
                if captured > started || !active() || text.is_empty() || text.len() > 8192 {
                    return;
                }
                let length = text.encode_utf16().count() as isize;
                let deadline = started + Duration::from_secs(20);
                let mut stable: Option<(String, Instant)> = None;
                let mut confirmed = false;
                while Instant::now() < deadline && active() {
                    std::thread::sleep(Duration::from_millis(if confirmed { 400 } else { 160 }));
                    if !active() || Instant::now() >= deadline {
                        return;
                    }
                    let Some(observation) =
                        field.observe(length, !confirmed, || active() && Instant::now() < deadline)
                    else {
                        return;
                    };
                    let Observation::Text(current) = observation else {
                        if !confirmed {
                            return;
                        }
                        stable = None;
                        continue;
                    };
                    if !confirmed {
                        if current != text {
                            return;
                        }
                        confirmed = true;
                        continue;
                    }
                    if current == text {
                        stable = None;
                        continue;
                    }
                    if let Some((previous, since)) = &stable {
                        if *previous == current {
                            if since.elapsed() < Duration::from_secs(1) {
                                continue;
                            }
                            if let Some(word) = correction(&text, &current, same_sound) {
                                if active()
                                    && Instant::now() < deadline
                                    && state
                                        .update(&handle, |settings| {
                                            if settings.enabled && active() {
                                                remember(&mut settings.words, word);
                                            }
                                        })
                                        .is_err()
                                {
                                    log::warn!("Could not save a learned correction");
                                }
                            }
                            return;
                        }
                    }
                    stable = Some((current, Instant::now()));
                }
            });
            Some(Self(tx))
        }

        pub fn confirm(self, started: Instant, text: String) {
            let _ = self.0.send((started, text));
        }
    }
}

#[cfg(target_os = "macos")]
pub use observer::Probe;

#[cfg(test)]
mod tests {
    use super::*;
    fn pair(a: &str, b: &str) -> Option<LearnedWord> {
        correction(a, b, |x, y| {
            matches!((x, y), ("帐户", "账户") | ("在见", "再见"))
        })
    }
    #[test]
    fn only_one_short_correction() {
        for (before, after, wrong, correct) in [
            ("打开帐户设置", "打开账户设置", "帐户", "账户"),
            ("请看扣戴克斯。", "请看Codex。", "扣戴克斯", "Codex"),
            ("Use codex now", "Use Codex now", "codex", "Codex"),
            (
                "use speling here",
                "use spelling here",
                "speling",
                "spelling",
            ),
            ("fix tehre please", "fix there please", "tehre", "there"),
            ("use Githab here", "use Github here", "Githab", "Github"),
        ] {
            let found = pair(before, after).expect(before);
            assert_eq!(
                (found.wrong.as_str(), found.correct.as_str()),
                (wrong, correct)
            );
        }
    }
    #[test]
    fn rejects_unrelated_or_risky_edits() {
        for (before, after) in [
            ("周一见", "周二见"),
            ("我不去", "我会去"),
            ("改为12", "改为13"),
            ("三点", "十点"),
            ("发送内容", "删除内容"),
            ("delete a word", "delete word"),
            ("one", "one more"),
            ("OK", ""),
            ("hello there", "new sentence"),
            ("we can go", "we cannot go"),
            ("扣戴克斯", "codex"),
            ("hello world", "Hello World"),
            ("user_id", "user_Id"),
            ("foo", "bar"),
            ("帐户", "帐户"),
            ("明天去开会", "Talk"),
            ("今天很好", "Great"),
            ("明天", "Tomorrow"),
            ("go now", "no now"),
        ] {
            assert!(pair(before, after).is_none(), "{before}");
        }
    }
    #[test]
    fn manual_dictionary_wins_and_learning_is_bounded() {
        let mut settings = LearningSettings::default();
        let mut word = pair("use codex", "use Codex").unwrap();
        remember(&mut settings.words, word.clone());
        assert!(hints(&settings, &[]).is_empty());
        settings.enabled = true;
        word.correct = "CODEX".into();
        remember(&mut settings.words, word);
        assert_eq!(settings.words.len(), 1);
        let learned = hints(&settings, &[]);
        assert_eq!(
            crate::voice::apply_dictionary_replacements("codex /codex https://codex.org", &learned),
            "CODEX /codex https://codex.org"
        );
        assert!(hints(&settings, &learned).is_empty());
        for n in 0..MAX_WORDS {
            remember(
                &mut settings.words,
                LearnedWord {
                    wrong: n.to_string(),
                    correct: "x".into(),
                },
            );
        }
        assert_eq!(settings.words.len(), MAX_WORDS);
        assert_eq!(settings.words[0].wrong, "0");
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn foundation_checks_mandarin_pronunciation() {
        assert!(same_sound("帐户", "账户"));
        assert!(!same_sound("今天", "明天"));
    }
}
