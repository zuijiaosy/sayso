use crate::actions::{process_transcription_output, OutputFailure};
use crate::billing::CallKind;
use crate::managers::{
    history::{BillingSummary, CallSession, EntryBill, HistoryManager, PaginatedHistory, UsageDay},
    transcription::TranscriptionManager,
};
use crate::trace::{elapsed_ms, AsrTrace, LOCAL_ASR_PROVIDER};
use crate::voice::SessionMode;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
#[specta::specta]
pub async fn get_history_entries(
    _app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    cursor: Option<i64>,
    limit: Option<usize>,
    mode: Option<SessionMode>,
    query: Option<String>,
) -> Result<PaginatedHistory, String> {
    history_manager
        .get_history_entries(cursor, limit, mode, query)
        .await
        .map_err(|e| e.to_string())
}

/// Per-day usage totals backing the Usage page.
#[tauri::command]
#[specta::specta]
pub async fn get_usage_days(
    _app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    mode: Option<SessionMode>,
) -> Result<Vec<UsageDay>, String> {
    history_manager
        .get_usage_days(mode)
        .map_err(|e| e.to_string())
}

/// What one history entry cost, per model.
#[tauri::command]
#[specta::specta]
pub async fn get_entry_bill(
    history_manager: State<'_, Arc<HistoryManager>>,
    id: i64,
) -> Result<EntryBill, String> {
    history_manager
        .get_entry_bill(id)
        .map_err(|e| e.to_string())
}

/// Cost totals backing the Usage page.
#[tauri::command]
#[specta::specta]
pub async fn get_billing_summary(
    history_manager: State<'_, Arc<HistoryManager>>,
    week_start: i64,
) -> Result<BillingSummary, String> {
    history_manager
        .get_billing_summary(week_start)
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn toggle_history_entry_saved(
    _app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    id: i64,
) -> Result<(), String> {
    history_manager
        .toggle_saved_status(id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn get_audio_file_path(
    _app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    file_name: String,
) -> Result<String, String> {
    let path = history_manager.get_audio_file_path(&file_name);
    path.to_str()
        .ok_or_else(|| "Invalid file path".to_string())
        .map(|s| s.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn delete_history_entry(
    _app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    id: i64,
) -> Result<(), String> {
    history_manager
        .delete_entry(id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn retry_history_entry_transcription(app: AppHandle, id: i64) -> Result<(), String> {
    retry_recording(&app, id, None, RetryOrigin::History)
        .await
        .map(|_| ())
        .map_err(|err| match err {
            RetryError::Recognition(reason) => reason.to_string(),
            RetryError::Translation(_) => "translation".into(),
            RetryError::Recording => "recording".into(),
        })
}

pub(crate) enum RetryError {
    Recognition(&'static str),
    Translation(crate::voice::FailedTranslation),
    Recording,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RetryOrigin {
    History,
    Overlay,
}

fn keep_model_result(
    origin: RetryOrigin,
    request_failed: bool,
    previous: Option<&str>,
    model_ran: bool,
) -> bool {
    origin == RetryOrigin::History
        && request_failed
        && model_ran
        && previous.is_some_and(|s| !s.trim().is_empty())
}

/// Reuse the original session context. Only the overlay caller may paste.
pub(crate) async fn retry_recording(
    app: &AppHandle,
    id: i64,
    selection: Option<&crate::rewrite::Selection>,
    origin: RetryOrigin,
) -> Result<(String, bool), RetryError> {
    let history_manager = app.state::<Arc<HistoryManager>>();
    let transcription_manager = app.state::<Arc<TranscriptionManager>>();
    let entry = history_manager
        .get_entry_by_id(id)
        .await
        .map_err(|_| RetryError::Recording)?
        .filter(|e| !e.file_name.is_empty() && e.is_rewrite == selection.is_some())
        .ok_or(RetryError::Recording)?;
    let (mode, target, bundle_id) = history_manager
        .retry_context(id)
        .map_err(|_| RetryError::Recording)?;
    // Recognize with the same engine a new recording would use, so the
    // recorded route matches what actually ran.
    let settings = crate::settings::get_settings(app);
    // A retry is billed again, so its calls are added to the entry's.
    let calls = CallSession::new(&history_manager, Some(id));
    // A rewrite model retry needs only the instruction already recognized.
    let (transcription, asr) =
        if mode == SessionMode::Rewrite && !entry.transcription_text.trim().is_empty() {
            (entry.transcription_text.clone(), entry.asr.clone())
        } else {
            let audio_path = history_manager.get_audio_file_path(&entry.file_name);
            let samples = crate::audio_toolkit::read_wav_samples(&audio_path)
                .map_err(|_| RetryError::Recording)?;

            if samples.is_empty() {
                return Err(RetryError::Recording);
            }

            let started = std::time::Instant::now();
            let (transcription, mut asr) =
                if settings.asr_provider == crate::settings::AsrProviderKind::Cloud {
                    let cloud = crate::asr::transcribe_cloud(&settings, &samples, calls.log())
                        .await
                        .map_err(|e| {
                            log::error!("Transcription retry failed: {e}");
                            RetryError::Recognition(e.reason_code())
                        })?;
                    let trace = AsrTrace {
                        provider: cloud.provider.to_string(),
                        model: Some(cloud.model).filter(|m| !m.trim().is_empty()),
                        usage: cloud.usage,
                        ms: None,
                    };
                    (cloud.text, trace)
                } else {
                    transcription_manager.initiate_model_load();
                    let tm = Arc::clone(&transcription_manager);
                    let text = tauri::async_runtime::spawn_blocking(move || tm.transcribe(samples))
                        .await
                        .map_err(|e| {
                            log::error!("Local transcription retry failed: {e}");
                            RetryError::Recognition("other")
                        })?
                        .map_err(|e| {
                            log::error!("Local transcription retry failed: {e}");
                            RetryError::Recognition("other")
                        })?;
                    let trace = AsrTrace {
                        provider: LOCAL_ASR_PROVIDER.to_string(),
                        model: transcription_manager
                            .get_current_model()
                            .or_else(|| Some(settings.selected_model.clone()))
                            .filter(|m| !m.is_empty()),
                        usage: None,
                        ms: None,
                    };
                    (text, trace)
                };
            asr.ms = Some(elapsed_ms(started));
            if asr.provider == LOCAL_ASR_PROVIDER {
                calls
                    .log()
                    .local(CallKind::Asr, &asr.provider, asr.model.as_deref(), asr.ms);
            }

            if crate::actions::is_blank_transcription(&transcription) {
                return Err(RetryError::Recognition("noSpeech"));
            }

            (transcription, Some(asr))
        };
    let rule = crate::personalization::matched(&settings, bundle_id.as_deref());
    let result = process_transcription_output(
        app,
        &transcription,
        mode,
        target
            .as_deref()
            .unwrap_or(&settings.translate_target_language),
        rule.as_ref(),
        selection,
        calls.log(),
    )
    .await;
    let phrase = result.as_ref().is_ok_and(|processed| processed.phrase);
    let (post_processed_text, post_process_prompt, llm, output) = match result {
        Ok(processed)
            if keep_model_result(
                origin,
                processed.cleanup_failed,
                entry.post_processed_text.as_deref(),
                entry.llm.is_some() || entry.post_process_prompt.is_some(),
            ) =>
        {
            (None, None, None, Err(RetryError::Recognition("cleanup")))
        }
        Ok(processed) => (
            processed.post_processed_text,
            processed.post_process_prompt,
            processed.llm,
            Ok(processed.final_text),
        ),
        Err(OutputFailure::Rewrite(reason)) => {
            (None, None, None, Err(RetryError::Recognition(reason)))
        }
        Err(OutputFailure::Translation(failure)) => {
            (None, None, None, Err(RetryError::Translation(failure)))
        }
    };
    history_manager
        .update_transcription(
            id,
            transcription,
            post_processed_text,
            post_process_prompt,
            asr,
            llm,
            output.is_err(),
            phrase,
            calls.log(),
        )
        .map_err(|_| RetryError::Recording)?;
    output.map(|text| {
        (
            text,
            matches!(mode, SessionMode::Dictate | SessionMode::Scene) && !phrase,
        )
    })
}

#[tauri::command]
#[specta::specta]
pub async fn update_history_limit(
    app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    limit: usize,
) -> Result<(), String> {
    let mut settings = crate::settings::get_settings(&app);
    settings.history_limit = limit;
    crate::settings::write_settings(&app, settings);

    history_manager
        .cleanup_old_entries()
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn update_recording_retention_period(
    app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    period: String,
) -> Result<(), String> {
    use crate::settings::RecordingRetentionPeriod;

    let retention_period = match period.as_str() {
        "never" => RecordingRetentionPeriod::Never,
        "preserve_limit" => RecordingRetentionPeriod::PreserveLimit,
        "days3" => RecordingRetentionPeriod::Days3,
        "weeks2" => RecordingRetentionPeriod::Weeks2,
        "months3" => RecordingRetentionPeriod::Months3,
        _ => return Err(format!("Invalid retention period: {}", period)),
    };

    let mut settings = crate::settings::get_settings(&app);
    settings.recording_retention_period = retention_period;
    crate::settings::write_settings(&app, settings);

    history_manager
        .cleanup_old_entries()
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_only_protects_a_model_result_on_history_request_failure() {
        for origin in [RetryOrigin::Overlay, RetryOrigin::History] {
            for failed in [false, true] {
                // not configured versus a failed request
                for (previous, model) in [
                    (None, false),
                    (Some(""), false),
                    (Some("dictionary only"), false),
                    (Some("polished"), true),
                ] {
                    assert_eq!(
                        keep_model_result(origin, failed, previous, model),
                        origin == RetryOrigin::History && failed && model
                    );
                }
            }
        }
    }
}
