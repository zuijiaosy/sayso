//! Deterministic cleanup. Never infer a replacement without an explicit cue.
use once_cell::sync::Lazy;
use regex::Regex;

static PROTECTED: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
    r#"["'“”‘’「」『』`/\\_@{}=<>]|[a-zA-Z]\.[a-zA-Z]|[a-z][A-Z]|[A-Za-z]-[A-Za-z]|如果|假如|假设|万一|要是|否则|除非|若|不行|也不|不是|没有|不要|(?i:\b(?:if|unless|not)\b)"#
).expect("valid protected text pattern")
});

const MARKERS: [&str; 4] = ["更正一下", "说错了", "应该是", "不对"];
const WEEK: &str = r"(?:星期|周|礼拜)[一二三四五六日天]";
const CLOCK: &str = r"(?:[0-9一二三四五六七八九十两]{1,3}点(?:半|[0-9一二三四五六七八九十]{1,3}分)?|[0-9]{1,2}[:：][0-9]{2})";
const DAYPART: &str = r"(?:凌晨|早上|上午|中午|下午|晚上)";
const NUMBER: &str = r"(?:[0-9]{1,9}(?:\.[0-9]{1,3})?|[零一二三四五六七八九十百千万两]{1,8})";

static VALUES: Lazy<Vec<(Regex, Regex)>> = Lazy::new(|| {
    let patterns = [
        format!(r"(?P<day>{WEEK})?(?P<part>{DAYPART})?(?P<clock>{CLOCK})"),
        WEEK.into(),
        format!(r"(?:{NUMBER}月)?{NUMBER}[日号]"),
        format!(
            r"{NUMBER}(?P<unit>万元|元|块钱|块|美元|个|件|份|台|本|张|人|次|公里|公斤|米|分钟|小时|天)"
        ),
        r"(?:[vV]|版本)?[0-9]{1,4}(?:\.[0-9]{1,4}){1,3}".into(),
    ];
    patterns
        .iter()
        .map(|p| {
            (
                Regex::new(&format!("(?:{p})$")).expect("value suffix"),
                Regex::new(&format!("^(?:{p})")).expect("value prefix"),
            )
        })
        .collect()
});

// Clauses are bounded before matching. Keep the surrounding context, and
// only inherit a missing day or time of day, never an unrelated unit.
fn correct(left: &str, right: &str) -> Option<String> {
    if left.len() > 384 || right.len() > 384 {
        return None;
    }
    for (end, start) in VALUES.iter() {
        let (Some(a), Some(b)) = (end.captures(left), start.captures(right)) else {
            continue;
        };
        if a.name("unit").map(|v| v.as_str()) != b.name("unit").map(|v| v.as_str()) {
            return None;
        }
        let prefix = &left[..a.get(0)?.start()];
        let suffix = &right[b.get(0)?.end()..];
        if prefix.ends_with(['.', '-'])
            || suffix.starts_with(['.', '不', '也', '或'])
            || suffix.starts_with(|c: char| c.is_ascii_digit())
        {
            return None;
        }
        // Do not treat adjacent decimals as versions without a cue. Keep
        // the original version label when only the number was corrected.
        let mut out = prefix.to_owned();
        if a[0].contains('.') && a.name("unit").is_none() {
            let label = a[0].trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
            if label.is_empty() && a[0].matches('.').count() < 2 {
                return None;
            }
            if b[0].starts_with(|c: char| c.is_ascii_digit()) {
                out.push_str(label);
            }
        }
        if let Some(clock) = b.name("clock") {
            for field in ["day", "part"] {
                if let Some(value) = b.name(field).or_else(|| a.name(field)) {
                    out.push_str(value.as_str());
                }
            }
            out.push_str(clock.as_str());
        } else {
            if let Some((month, _)) = a[0].split_once('月') {
                if !b[0].contains('月') {
                    out.push_str(month);
                    out.push('月');
                }
            }
            out.push_str(&b[0]);
        }
        out.push_str(suffix);
        return Some(out);
    }
    None
}

const STARTS: &[&str] = &[
    "我想",
    "我们",
    "我觉得",
    "我需要",
    "这个问题",
    "请帮我",
    "麻烦你",
    "今天",
    "明天",
    "I think ",
    "We need ",
];
fn dedup_start(mut text: &str) -> &str {
    for &start in STARTS {
        while let Some(rest) = text
            .strip_prefix(start)
            .filter(|s| s.starts_with(start) && s.len() > start.len())
        {
            text = rest;
        }
    }
    text
}

fn filler(text: &str) -> bool {
    matches!(text, "嗯" | "呃" | "啊" | "那个" | "就是说")
        || text.eq_ignore_ascii_case("um")
        || text.eq_ignore_ascii_case("uh")
}

fn repeated(a: &str, b: &str) -> bool {
    a == b
        && a.len() <= 120
        && a.chars().count() >= 3
        && !a
            .chars()
            .any(|c| c.is_numeric() || "零一二三四五六七八九十两".contains(c))
}

fn clean_line(line: &str) -> String {
    if PROTECTED.is_match(line) {
        return line.into();
    }
    let mut parts: Vec<(String, &str)> = Vec::new();
    let mut cue = None;
    let mut skipped = false;
    for chunk in line.split_inclusive(['，', ',', '。', '！', '？', '!', '?', '；', ';']) {
        let body = chunk.trim_end_matches(['，', ',', '。', '！', '？', '!', '?', '；', ';']);
        let punctuation = &chunk[body.len()..];
        let token = body.trim();
        let comma = matches!(punctuation, "，" | ",");
        if comma && filler(token) {
            skipped = true;
            continue;
        }
        let after_comma = parts.last().is_some_and(|(_, p)| matches!(*p, "，" | ","));
        if after_comma && comma && MARKERS.contains(&token) && cue.is_none() {
            cue = Some((body.to_owned(), punctuation));
            continue;
        }
        if after_comma {
            let inline = MARKERS.iter().find_map(|m| token.strip_prefix(m));
            let candidate = inline.or_else(|| cue.as_ref().map(|_| token));
            if let (Some(right), Some((left, p))) = (candidate, parts.last_mut()) {
                if let Some(replacement) = correct(left.trim_end(), right.trim_start()) {
                    *left = replacement;
                    *p = punctuation;
                    cue = None;
                    continue;
                }
            }
        }
        if let Some(marker) = cue.take() {
            parts.push(marker);
        }
        let original = token;
        let mut token = token;
        while let Some((first, rest)) = token.split_once(char::is_whitespace) {
            // "uh huh" expresses agreement, rather than a hesitation.
            if first.eq_ignore_ascii_case("uh")
                && rest
                    .split_whitespace()
                    .next()
                    .is_some_and(|word| word.eq_ignore_ascii_case("huh"))
            {
                break;
            }
            if !matches!(
                first.to_ascii_lowercase().as_str(),
                "um" | "uh" | "嗯" | "呃"
            ) || rest.trim().is_empty()
            {
                break;
            }
            token = rest.trim_start();
        }
        let token = dedup_start(token);
        if parts.last().is_some_and(|(prev, p)| {
            matches!(*p, "," | "，")
                && STARTS.iter().any(|s| {
                    s.trim() == prev.trim() && token.starts_with(s) && token.len() > s.len()
                })
        }) {
            parts.pop();
        }
        if let Some((previous, p)) = parts.last_mut() {
            if matches!(*p, "," | "，" | "。") && repeated(previous.trim(), token) {
                *p = punctuation;
                continue;
            }
        }
        let value = if token == original {
            if parts.is_empty() && skipped {
                body.trim_start()
            } else {
                body
            }
        } else {
            token
        };
        parts.push((value.to_owned(), punctuation));
    }
    if let Some(marker) = cue {
        parts.push(marker);
    }
    let mut out = String::with_capacity(line.len());
    for (body, punctuation) in parts {
        out.push_str(&body);
        out.push_str(punctuation);
    }
    if out.trim().is_empty() {
        line.into()
    } else {
        out
    }
}

// Removing a cue can make two clauses adjacent. Require a fixed point,
// with a bounded number of passes for adversarially nested repetitions.
fn stable_line(line: &str) -> String {
    let first = clean_line(line);
    if first == line {
        return first;
    }
    let second = clean_line(&first);
    if first == second || clean_line(&second) == second {
        second
    } else {
        line.to_owned()
    }
}

pub fn clean(text: &str) -> String {
    text.split('\n')
        .map(stable_line)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conservative_edits_are_idempotent() {
        for (spoken, expected) in [
            ("嗯，那个，我们开始吧。", "我们开始吧。"),
            ("Um, uh, please send it.", "please send it."),
            ("我想，我想明天去", "我想明天去"),
            ("Um please check", "please check"),
            ("升级到版本1.2，不对，1.3", "升级到版本1.3"),
            ("我想我想明天去", "我想明天去"),
            ("我们走，我们走。", "我们走。"),
            ("周四下午三点，不对，周五三点", "周五下午三点"),
            (
                "会议定在周四下午三点，应该是四点开始",
                "会议定在周四下午四点开始",
            ),
            ("下周四，不对，周五再说", "下周五再说"),
            ("改到3月5号，说错了，6号", "改到3月6号"),
            ("预算100元，更正一下，200元。", "预算200元。"),
            ("订两份，不对，三份", "订三份"),
            ("版本v1.2.3，不对，v1.3.0", "版本v1.3.0"),
            ("今天上午10:00，不对，11:00见", "今天上午11:00见"),
        ] {
            let cleaned = clean(spoken);
            assert_eq!(cleaned, expected, "{spoken}");
            assert_eq!(clean(&cleaned), cleaned);
        }
    }
    #[test]
    fn protected_and_ambiguous_text_is_unchanged() {
        for text in [
            "看看",
            "1.2，不对，1.3",
            "  保持缩进",
            "假设三点，不对，四点",
            "非常非常好",
            "啊！真漂亮",
            "那个文件发给我",
            "好啊，明天见",
            "嗯，‘那个’是代词",
            "呃，`foo`",
            "嗯，https://example.com",
            "嗯，/tmp/a",
            "嗯，myFile",
            "嗯，file_name",
            "周四不行，周五也不行",
            "三点不对，四点也不对",
            "如果三点，不对，四点",
            "三点，不对，四个",
            "重复123，重复123",
            "一二三，一二三",
            "5元，不对，6个",
            "要是周四，不对，周五",
            "你好，你好",
            "那个。",
            "uh huh",
            "Umberto",
            "周四，周五",
            "三点，不对，四点不行",
        ] {
            assert_eq!(clean(text), text);
        }
    }
    #[test]
    fn long_input_stays_linear() {
        let text = "嗯，明天见，".repeat(20000);
        assert_eq!(clean(&text), "明天见，");
        let long = "正常内容".repeat(50000);
        assert_eq!(clean(&long), long);
    }
}
