//! What a model call costs, in CNY, from the vendor's published unit prices.
//!
//! Pure: no clock, settings or database. Amounts are integers in nano-yuan
//! (1e-9 CNY), rounded once per call, so sums never drift.

use chrono::{DateTime, Datelike, FixedOffset, Timelike, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

const SECONDS_PER_HOUR: i128 = 3_600;
const TOKENS_PER_PRICE_UNIT: i128 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CallKind {
    Asr,
    Llm,
}

/// What one call used, as the vendor reported it. `None` means not reported,
/// which is different from zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CallUsage {
    pub seconds: Option<i64>,
    /// `seconds` was worked out from the audio sent, not reported.
    pub seconds_estimated: bool,
    /// All input tokens, including the cached ones.
    pub input_tokens: Option<i64>,
    pub cached_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
}

impl CallUsage {
    /// Read the `usage` block of a response body.
    pub fn from_response(body: &Value) -> CallUsage {
        let Some(usage) = body.get("usage") else {
            return CallUsage::default();
        };
        let read = |paths: &[&str]| {
            paths
                .iter()
                .find_map(|path| usage.pointer(path).and_then(Value::as_i64))
                .filter(|n| *n >= 0)
        };
        CallUsage {
            seconds: read(&["/duration", "/seconds"]),
            seconds_estimated: false,
            input_tokens: read(&["/input_tokens", "/prompt_tokens"]),
            cached_tokens: read(&[
                "/prompt_cache_hit_tokens",
                "/prompt_tokens_details/cached_tokens",
                "/input_tokens_details/cached_tokens",
            ]),
            output_tokens: read(&["/output_tokens", "/completion_tokens"]),
        }
    }

    /// Fill in missing seconds from the length of the audio that was sent. A
    /// vendor that reports tokens instead bills by those, so nothing is missing.
    pub fn or_estimated_seconds(mut self, model: &str, sent_ms: i64) -> CallUsage {
        if self.seconds.is_none() && self.input_tokens.is_none() {
            self.seconds = Some(estimate_billed_seconds(model, sent_ms));
            self.seconds_estimated = true;
        }
        self
    }
}

/// Whole seconds a vendor bills for one uploaded chunk. Measured against real
/// responses, see `tests/fixtures/vendor_usage.json`.
fn estimate_billed_seconds(model: &str, sent_ms: i64) -> i64 {
    let ms = sent_ms.max(0);
    if model.starts_with("qwen3-asr") {
        ms / 1000
    } else if model.starts_with("stepaudio") {
        (ms + 999) / 1000
    } else {
        (ms + 500) / 1000
    }
}

/// Nano-yuan per million tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TokenRates {
    pub input: i64,
    pub cached: i64,
    pub output: i64,
}

/// When a peak price applies, in Beijing time and whole hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PeakHours {
    /// Bit `h` is set when the hour starting at `h`:00 is peak.
    pub hours: u32,
    /// Saturday and Sunday are off-peak all day.
    pub weekdays_only: bool,
}

impl PeakHours {
    /// Monday to Friday, 9:00-12:00 and 14:00-18:00. Also what a price saved
    /// before the hours could be chosen meant.
    pub const DEEPSEEK: PeakHours = PeakHours {
        hours: 0b11_1100_1110_0000_0000,
        weekdays_only: true,
    };

    fn is_valid(&self) -> bool {
        (1..1 << 24).contains(&self.hours)
    }

    /// Public holidays are off-peak at DeepSeek but are not known here, so a
    /// weekday holiday is charged at the peak price.
    fn contains(&self, at_unix: i64) -> bool {
        let beijing = FixedOffset::east_opt(8 * 3600).expect("valid offset");
        let Some(at) = DateTime::from_timestamp(at_unix, 0) else {
            return false;
        };
        let at = at.with_timezone(&beijing);
        let weekend = matches!(at.weekday(), Weekday::Sat | Weekday::Sun);
        !(self.weekdays_only && weekend) && self.hours & (1 << at.hour()) != 0
    }
}

impl Default for PeakHours {
    fn default() -> Self {
        Self::DEEPSEEK
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "unit", rename_all = "snake_case")]
pub enum Price {
    /// Nano-yuan per hour of audio.
    Duration { per_hour: i64 },
    /// `peak` replaces `rates` during `peak_hours`.
    Tokens {
        rates: TokenRates,
        peak: Option<TokenRates>,
        #[serde(default)]
        peak_hours: PeakHours,
    },
}

/// The unit price one call was charged at. Saved with the call, so changing a
/// price later leaves old records alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "unit", rename_all = "snake_case")]
pub enum AppliedPrice {
    Duration { per_hour: i64 },
    Tokens { rates: TokenRates, peak: bool },
}

impl Price {
    /// Whether every amount is one a user could have meant (not negative, and
    /// at most 1,000,000 CNY per unit) and a peak price has hours.
    pub fn is_valid(&self) -> bool {
        let ok = |nano: i64| (0..=1_000_000_000_000_000).contains(&nano);
        let all = |r: &TokenRates| ok(r.input) && ok(r.cached) && ok(r.output);
        match self {
            Price::Duration { per_hour } => ok(*per_hour),
            Price::Tokens {
                rates,
                peak,
                peak_hours,
            } => {
                all(rates)
                    && peak
                        .as_ref()
                        .is_none_or(|peak| all(peak) && peak_hours.is_valid())
            }
        }
    }
}

/// A price the user set for one model. Replaces the built-in one, if any.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ModelPrice {
    pub kind: CallKind,
    pub provider: String,
    pub model: String,
    pub price: Price,
}

/// Vendor list prices, read from the official pages on 2027-01-01:
/// - https://help.aliyun.com/zh/model-studio/model-pricing (Beijing region)
/// - https://platform.stepfun.com/docs/zh/guides/pricing/details
/// - https://docs.bigmodel.cn/cn/guide/start/pricing
/// - https://api-docs.deepseek.com/zh-cn/quick_start/pricing
pub const BUILT_IN_PRICES: [(CallKind, &str, &str, Price); 5] = [
    // 0.0002 CNY per second.
    (
        CallKind::Asr,
        "dashscope",
        "qwen-audio-4-asr",
        Price::Duration {
            per_hour: 720_000_000,
        },
    ),
    // 0.00022 CNY per second.
    (
        CallKind::Asr,
        "dashscope",
        "qwen3-asr-flash",
        Price::Duration {
            per_hour: 792_000_000,
        },
    ),
    // 0.45 CNY per hour.
    (
        CallKind::Asr,
        "stepfun",
        "stepaudio-2.5-asr",
        Price::Duration {
            per_hour: 450_000_000,
        },
    ),
    // 16 CNY per million input tokens, output free, no cache discount listed.
    (
        CallKind::Asr,
        "glm",
        "glm-asr-2512",
        Price::Tokens {
            rates: TokenRates {
                input: 16_000_000_000,
                cached: 16_000_000_000,
                output: 0,
            },
            peak: None,
            peak_hours: PeakHours::DEEPSEEK,
        },
    ),
    // Off-peak 1 / 0.02 / 4 CNY per million tokens, double at peak.
    (
        CallKind::Llm,
        "deepseek",
        "deepseek-flash",
        Price::Tokens {
            rates: TokenRates {
                input: 1_000_000_000,
                cached: 20_000_000,
                output: 4_000_000_000,
            },
            peak: Some(TokenRates {
                input: 2_000_000_000,
                cached: 40_000_000,
                output: 8_000_000_000,
            }),
            peak_hours: PeakHours::DEEPSEEK,
        },
    ),
];

pub fn built_in_price(provider: &str, model: &str) -> Option<Price> {
    BUILT_IN_PRICES
        .iter()
        .find(|(_, p, m, _)| *p == provider && *m == model)
        .map(|(_, _, _, price)| *price)
}

/// The price in effect for a model: the user's own, else the built-in one.
pub fn price_for(own: &[ModelPrice], provider: &str, model: &str) -> Option<Price> {
    own.iter()
        .find(|p| p.provider == provider && p.model == model)
        .map(|p| p.price)
        .or_else(|| built_in_price(provider, model))
}

fn divide_half_up(amount: i128, by: i128) -> Option<i64> {
    i64::try_from((amount + by / 2) / by).ok()
}

/// The unit price that applies to a call made at `at_unix`, and its cost in
/// nano-yuan. The cost is `None` when the usage this price needs was not
/// reported.
pub fn charge(usage: &CallUsage, price: &Price, at_unix: i64) -> (AppliedPrice, Option<i64>) {
    match *price {
        Price::Duration { per_hour } => {
            let cost = usage.seconds.and_then(|seconds| {
                divide_half_up(i128::from(seconds) * i128::from(per_hour), SECONDS_PER_HOUR)
            });
            (AppliedPrice::Duration { per_hour }, cost)
        }
        Price::Tokens {
            rates,
            peak,
            peak_hours,
        } => {
            let peak = peak.filter(|_| peak_hours.contains(at_unix));
            let applied = AppliedPrice::Tokens {
                rates: peak.unwrap_or(rates),
                peak: peak.is_some(),
            };
            (applied, token_cost(usage, peak.unwrap_or(rates)))
        }
    }
}

fn token_cost(usage: &CallUsage, rates: TokenRates) -> Option<i64> {
    let input = usage.input_tokens?;
    // Without a cache count the split only matters if it has its own price.
    let cached = match usage.cached_tokens {
        Some(cached) => cached.min(input),
        None if rates.cached == rates.input => 0,
        None => return None,
    };
    let output = match usage.output_tokens {
        Some(output) => output,
        None if rates.output == 0 => 0,
        None => return None,
    };
    let amount = i128::from(input - cached) * i128::from(rates.input)
        + i128::from(cached) * i128::from(rates.cached)
        + i128::from(output) * i128::from(rates.output);
    divide_half_up(amount, TOKENS_PER_PRICE_UNIT)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLES: &str = include_str!("../tests/fixtures/vendor_usage.json");

    #[derive(Deserialize)]
    struct Sample {
        model: String,
        sent_ms: Option<i64>,
        usage: Option<Value>,
    }

    fn samples(model: &str) -> Vec<(Option<i64>, CallUsage)> {
        let all: Vec<Sample> = serde_json::from_str(SAMPLES).unwrap();
        all.into_iter()
            .filter(|s| s.model == model && s.usage.is_some())
            .map(|s| {
                let body = serde_json::json!({ "usage": s.usage });
                (s.sent_ms, CallUsage::from_response(&body))
            })
            .collect()
    }

    fn beijing(text: &str) -> i64 {
        DateTime::parse_from_rfc3339(&format!("{text}+08:00"))
            .unwrap()
            .timestamp()
    }

    fn cost(provider: &str, model: &str, usage: CallUsage, at: i64) -> Option<i64> {
        charge(&usage, &built_in_price(provider, model).unwrap(), at).1
    }

    fn seconds(n: i64) -> CallUsage {
        CallUsage {
            seconds: Some(n),
            ..Default::default()
        }
    }

    fn tokens(input: i64, cached: Option<i64>, output: i64) -> CallUsage {
        CallUsage {
            input_tokens: Some(input),
            cached_tokens: cached,
            output_tokens: Some(output),
            ..Default::default()
        }
    }

    // Expected amounts below are worked out by hand from the official prices.

    #[test]
    fn duration_prices_match_hand_calculation() {
        let at = beijing("2026-12-28T10:00:00");
        // 11 s x 0.0002 = 0.0022 CNY
        assert_eq!(
            cost("dashscope", "qwen-audio-4-asr", seconds(11), at),
            Some(2_200_000)
        );
        // 10 s x 0.00022 = 0.0022 CNY
        assert_eq!(
            cost("dashscope", "qwen3-asr-flash", seconds(10), at),
            Some(2_200_000)
        );
        // 11 s x 0.45 / 3600 = 0.001375 CNY
        assert_eq!(
            cost("stepfun", "stepaudio-2.5-asr", seconds(11), at),
            Some(1_375_000)
        );
    }

    #[test]
    fn glm_bills_input_tokens_only() {
        // 193 x 16 / 1,000,000 = 0.003088 CNY; the 27 output tokens are free.
        let usage = tokens(193, Some(0), 27);
        assert_eq!(cost("glm", "glm-asr-2512", usage, 0), Some(3_088_000));
    }

    #[test]
    fn cached_input_is_cheaper_and_peak_doubles() {
        let usage = tokens(888, Some(640), 9);
        // 640 x 0.02 + 248 x 1 + 9 x 4 = 296.8 per million = 0.0002968 CNY
        let saturday = beijing("2026-12-26T10:00:00");
        assert_eq!(
            cost("deepseek", "deepseek-flash", usage, saturday),
            Some(296_800)
        );
        let monday = beijing("2026-12-28T10:00:00");
        assert_eq!(
            cost("deepseek", "deepseek-flash", usage, monday),
            Some(593_600)
        );
    }

    #[test]
    fn peak_boundaries_follow_beijing_time() {
        for (time, peak) in [
            ("2026-12-28T08:59:59", false),
            ("2026-12-28T09:00:00", true),
            ("2026-12-28T11:59:59", true),
            ("2026-12-28T12:00:00", false),
            ("2026-12-28T13:59:59", false),
            ("2026-12-28T14:00:00", true),
            ("2026-12-28T17:59:59", true),
            ("2026-12-28T18:00:00", false),
            ("2027-01-01T10:00:00", true), // Friday holiday: accepted as too high
            ("2027-01-02T10:00:00", false),
            ("2027-01-03T15:00:00", false),
        ] {
            let hours = PeakHours::DEEPSEEK;
            assert_eq!(hours.contains(beijing(time)), peak, "{time}");
        }
    }

    #[test]
    fn chosen_peak_hours_can_cross_midnight_and_include_weekends() {
        // SiliconFlow: 8:00 to 2:00 the next day, every day.
        let hours = PeakHours {
            hours: 0xFF_FF03,
            weekdays_only: false,
        };
        for (time, peak) in [
            ("2027-01-02T07:59:59", false), // Saturday
            ("2027-01-02T08:00:00", true),
            ("2027-01-02T23:59:59", true),
            ("2027-01-03T01:59:59", true),
            ("2027-01-03T02:00:00", false),
        ] {
            assert_eq!(hours.contains(beijing(time)), peak, "{time}");
        }
        let rates = |yuan: i64| TokenRates {
            input: yuan * 1_000_000_000,
            cached: yuan * 20_000_000,
            output: yuan * 4_000_000_000,
        };
        let price = |peak_hours| Price::Tokens {
            rates: rates(1),
            peak: Some(rates(2)),
            peak_hours,
        };
        // 260 x 2 + 1792 x 0.04 + 4 x 8 = 623.68 per million
        let usage = tokens(2052, Some(1792), 4);
        let (applied, cost) = charge(&usage, &price(hours), beijing("2027-01-02T14:56:09"));
        assert_eq!(cost, Some(623_680));
        assert!(matches!(applied, AppliedPrice::Tokens { peak: true, .. }));

        assert!(price(hours).is_valid());
        for hours in [0, 1 << 24] {
            assert!(!price(PeakHours {
                hours,
                weekdays_only: false
            })
            .is_valid());
        }
    }

    #[test]
    fn a_price_saved_without_hours_keeps_the_deepseek_ones() {
        let rates = r#"{"input":1,"cached":1,"output":1}"#;
        let saved = format!(r#"{{"unit":"tokens","rates":{rates},"peak":{rates}}}"#);
        let price: Price = serde_json::from_str(&saved).unwrap();
        assert!(matches!(
            price,
            Price::Tokens { peak: Some(_), peak_hours, .. } if peak_hours == PeakHours::DEEPSEEK
        ));
    }

    #[test]
    fn missing_usage_is_unknown_not_zero() {
        let none = CallUsage::default();
        assert_eq!(cost("dashscope", "qwen3-asr-flash", none, 0), None);
        assert_eq!(cost("glm", "glm-asr-2512", none, 0), None);
        // No cache count: the input cannot be split between the two prices.
        let usage = tokens(888, None, 9);
        assert_eq!(cost("deepseek", "deepseek-flash", usage, 0), None);
    }

    #[test]
    fn prices_match_on_provider_and_model() {
        assert!(built_in_price("deepseek", "deepseek-flash").is_some());
        assert!(built_in_price("custom", "deepseek-flash").is_none());
        assert!(built_in_price("dashscope", "qwen3.8-flash").is_none());
        let own = [ModelPrice {
            kind: CallKind::Asr,
            provider: "stepfun".into(),
            model: "stepaudio-2.5-asr".into(),
            price: Price::Duration { per_hour: 1 },
        }];
        assert_eq!(
            price_for(&own, "stepfun", "stepaudio-2.5-asr"),
            Some(Price::Duration { per_hour: 1 })
        );
        assert_eq!(
            price_for(&own, "glm", "glm-asr-2512"),
            built_in_price("glm", "glm-asr-2512")
        );
    }

    #[test]
    fn rounding_happens_once_per_call_half_up() {
        let price = |per_hour| Price::Duration { per_hour };
        assert_eq!(charge(&seconds(1), &price(1_799), 0).1, Some(0));
        assert_eq!(charge(&seconds(1), &price(1_800), 0).1, Some(1));
    }

    #[test]
    fn estimated_seconds_match_every_recorded_response() {
        for model in ["qwen-audio-4-asr", "qwen3-asr-flash", "stepaudio-2.5-asr"] {
            let samples = samples(model);
            assert!(samples.len() >= 5, "{model}");
            for (sent_ms, usage) in samples {
                let sent_ms = sent_ms.unwrap();
                let estimated = CallUsage::default().or_estimated_seconds(model, sent_ms);
                assert_eq!(estimated.seconds, usage.seconds, "{model} {sent_ms} ms");
                assert!(estimated.seconds_estimated);
                assert_eq!(usage.or_estimated_seconds(model, sent_ms), usage);
            }
        }
    }

    #[test]
    fn token_billed_speech_gets_no_estimated_seconds() {
        for (sent_ms, usage) in samples("glm-asr-2512") {
            let usage = usage.or_estimated_seconds("glm-asr-2512", sent_ms.unwrap());
            assert_eq!(usage.seconds, None);
            assert!(!usage.seconds_estimated);
        }
    }

    #[test]
    fn cache_counts_are_read_from_every_vendor() {
        let cached = |model| {
            samples(model)
                .iter()
                .map(|(_, usage)| usage.cached_tokens)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            cached("deepseek-flash"),
            [0, 640, 640, 640, 640].map(Some).to_vec()
        );
        assert_eq!(cached("qwen3.8-flash"), vec![Some(0); 5]);
        assert_eq!(cached("deepseek-ai/DeepSeek-V4.1-Flash"), vec![Some(0); 5]);
        assert_eq!(cached("glm-asr-2512"), vec![Some(0); 6]);
    }
}
