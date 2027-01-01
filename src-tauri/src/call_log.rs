//! Every request sent to a model, and what the vendor said it used.
//!
//! A request can be billed even when its text is thrown away: the output was
//! unusable, a later chunk failed, or the user cancelled. So each request is
//! logged as it starts and filled in as it ends, outside the future that runs
//! it. A future dropped half-way (timeout, cancel) leaves its call
//! `Unfinished`, with the cost unknown.

use crate::billing::{CallKind, CallUsage};
use serde_json::Value;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallStatus {
    Ok,
    /// The model answered, but the reply could not be used. Still billed.
    Rejected,
    /// Never reached the model: no connection, or an HTTP 4xx. Not billed.
    Refused,
    /// No usable answer (timeout, cancel, server error). May have been billed.
    Unfinished,
}

impl CallStatus {
    /// As stored in `model_calls.status`.
    pub fn as_str(self) -> &'static str {
        match self {
            CallStatus::Ok => "ok",
            CallStatus::Rejected => "rejected",
            CallStatus::Refused => "refused",
            CallStatus::Unfinished => "unfinished",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CallRecord {
    pub kind: CallKind,
    pub provider: String,
    pub model: String,
    /// Ran on this computer, so it costs nothing.
    pub local: bool,
    /// Unix seconds; decides which time-of-day price applies.
    pub started_at: i64,
    pub ms: Option<i64>,
    pub status: CallStatus,
    pub usage: CallUsage,
}

/// The calls made for one operation. Clones share the same list, so chunks can
/// be sent in parallel.
#[derive(Clone, Debug, Default)]
pub struct CallLog(Arc<Mutex<Vec<CallRecord>>>);

impl CallLog {
    fn records(&self) -> MutexGuard<'_, Vec<CallRecord>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn push(&self, record: CallRecord) -> usize {
        let mut records = self.records();
        records.push(record);
        records.len() - 1
    }

    /// Log a request that is about to be sent.
    pub fn start(&self, kind: CallKind, provider: &str, model: &str, local: bool) -> PendingCall {
        let index = self.push(CallRecord {
            kind,
            provider: provider.to_string(),
            model: model.trim().to_string(),
            local,
            started_at: chrono::Utc::now().timestamp(),
            ms: None,
            status: CallStatus::Unfinished,
            usage: CallUsage::default(),
        });
        PendingCall {
            log: self.clone(),
            index,
            started: Instant::now(),
        }
    }

    /// Log a run of an on-device model, which costs nothing.
    pub fn local(&self, kind: CallKind, provider: &str, model: Option<&str>, ms: Option<i64>) {
        self.push(CallRecord {
            kind,
            provider: provider.to_string(),
            model: model.unwrap_or_default().to_string(),
            local: true,
            started_at: chrono::Utc::now().timestamp(),
            ms,
            status: CallStatus::Ok,
            usage: CallUsage::default(),
        });
    }

    /// The latest answer from the text model turned out to be unusable.
    pub fn reject_last_reply(&self) {
        if let Some(call) = self
            .records()
            .iter_mut()
            .rev()
            .find(|c| c.kind == CallKind::Llm && c.status == CallStatus::Ok)
        {
            call.status = CallStatus::Rejected;
        }
    }

    pub fn snapshot(&self) -> Vec<CallRecord> {
        self.records().clone()
    }

    /// Forget calls that have been saved.
    pub fn clear(&self) {
        self.records().clear();
    }
}

/// A request in flight. Dropping it without an answer leaves it `Unfinished`.
pub struct PendingCall {
    log: CallLog,
    index: usize,
    started: Instant,
}

impl PendingCall {
    fn update(&self, change: impl FnOnce(&mut CallRecord)) {
        if let Some(record) = self.log.records().get_mut(self.index) {
            change(record);
        }
    }

    /// The request failed without an answer. Only a failed connection proves
    /// that the vendor never saw it.
    pub fn failed(self, error: &reqwest::Error) {
        if error.is_connect() || error.is_builder() {
            self.update(|c| c.status = CallStatus::Refused);
        }
    }

    /// The vendor answered with an HTTP error.
    pub fn http_error(self, status: u16) {
        if (400..500).contains(&status) {
            self.update(|c| c.status = CallStatus::Refused);
        }
    }

    /// The vendor answered with a JSON body.
    pub fn answered(self, body: &Value) {
        self.update(|c| {
            c.status = CallStatus::Ok;
            c.usage = CallUsage::from_response(body);
        });
    }

    /// A speech vendor answered; `usable` says whether the reply held a
    /// transcript. `sent_ms` is the length of the audio in this request.
    pub fn transcribed(self, status: u16, body: &str, usable: bool, sent_ms: i64) {
        let usage = serde_json::from_str(body)
            .map(|body| CallUsage::from_response(&body))
            .unwrap_or_default();
        // Silence can come back as an HTTP error that is still a usable (empty)
        // result; nothing says it was billed, so do not make up seconds for it.
        if usable && (200..300).contains(&status) {
            self.update(|c| {
                c.status = CallStatus::Ok;
                c.usage = usage.or_estimated_seconds(&c.model, sent_ms);
            });
        } else if usage != CallUsage::default() {
            self.update(|c| {
                c.status = CallStatus::Rejected;
                c.usage = usage;
            });
        } else {
            self.http_error(status);
        }
    }
}

impl Drop for PendingCall {
    fn drop(&mut self) {
        let ms = crate::trace::elapsed_ms(self.started);
        self.update(|c| c.ms = Some(ms));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(log: &CallLog) -> CallRecord {
        let calls = log.snapshot();
        assert_eq!(calls.len(), 1);
        calls.into_iter().next().unwrap()
    }

    #[test]
    fn a_dropped_request_stays_unfinished() {
        let log = CallLog::default();
        let request = {
            let log = log.clone();
            async move {
                let _call = log.start(CallKind::Llm, "deepseek", "deepseek-flash", false);
                std::future::pending::<()>().await;
            }
        };
        tauri::async_runtime::block_on(async {
            let limit = std::time::Duration::from_millis(5);
            assert!(tokio::time::timeout(limit, request).await.is_err());
        });
        let call = only(&log);
        assert_eq!(call.status, CallStatus::Unfinished);
        assert_eq!(call.usage, CallUsage::default());
        assert!(call.ms.is_some());
    }

    #[test]
    fn http_errors_are_free_only_when_the_request_was_refused() {
        for (status, expected) in [
            (400, CallStatus::Refused),
            (429, CallStatus::Refused),
            (500, CallStatus::Unfinished),
            (503, CallStatus::Unfinished),
        ] {
            let log = CallLog::default();
            log.start(CallKind::Asr, "stepfun", "stepaudio-2.5-asr", false)
                .transcribed(status, r#"{"error":{}}"#, false, 600);
            assert_eq!(only(&log).status, expected, "{status}");
        }
    }

    #[test]
    fn an_unusable_transcript_keeps_its_usage() {
        let log = CallLog::default();
        log.start(CallKind::Asr, "dashscope", "qwen3-asr-flash", false)
            .transcribed(200, r#"{"usage":{"seconds":3}}"#, false, 3_400);
        let call = only(&log);
        assert_eq!(call.status, CallStatus::Rejected);
        assert_eq!(call.usage.seconds, Some(3));
        assert!(!call.usage.seconds_estimated);
    }

    #[test]
    fn missing_seconds_are_estimated_per_chunk() {
        let log = CallLog::default();
        for sent_ms in [176_200, 13_800] {
            log.start(CallKind::Asr, "stepfun", "stepaudio-2.5-asr", false)
                .transcribed(200, r#"{"text":"hi"}"#, true, sent_ms);
        }
        let seconds: Vec<_> = log.snapshot().iter().map(|c| c.usage.seconds).collect();
        assert_eq!(seconds, [Some(177), Some(14)]);
    }

    #[test]
    fn rejecting_marks_only_the_last_text_reply() {
        let log = CallLog::default();
        let body = serde_json::json!({"usage": {"prompt_tokens": 5, "completion_tokens": 1}});
        for _ in 0..2 {
            log.start(CallKind::Llm, "deepseek", "deepseek-flash", false)
                .answered(&body);
        }
        log.reject_last_reply();
        let calls = log.snapshot();
        assert_eq!(calls[0].status, CallStatus::Ok);
        assert_eq!(calls[1].status, CallStatus::Rejected);
        assert_eq!(calls[1].usage.input_tokens, Some(5));
    }
}
