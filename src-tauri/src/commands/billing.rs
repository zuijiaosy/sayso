use crate::billing::{built_in_price, CallKind, ModelPrice, Price, BUILT_IN_PRICES};
use crate::managers::history::HistoryManager;
use crate::settings::{get_settings, write_settings, AppSettings, AsrProviderKind};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::sync::Arc;
use tauri::{AppHandle, State};

/// One line of the price list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct PriceRow {
    pub kind: CallKind,
    pub provider: String,
    pub model: String,
    /// The price in effect; `None` when the model has none yet.
    pub price: Option<Price>,
    /// The default to go back to, for models that ship with one.
    pub built_in: Option<Price>,
    pub edited: bool,
}

/// Built-in models, then the ones the user priced, then any other model that
/// is selected or has been called.
fn price_rows(settings: &AppSettings, called: Vec<(CallKind, String, String)>) -> Vec<PriceRow> {
    let mut models: Vec<(CallKind, String, String)> = BUILT_IN_PRICES
        .iter()
        .map(|(kind, provider, model, _)| (*kind, provider.to_string(), model.to_string()))
        .collect();
    models.extend(
        settings
            .model_prices
            .iter()
            .map(|p| (p.kind, p.provider.clone(), p.model.clone())),
    );
    if settings.asr_provider == AsrProviderKind::Cloud {
        let (provider, model) = crate::asr::cloud_provider_and_model(settings);
        models.push((CallKind::Asr, provider.to_string(), model));
    }
    let text_provider = &settings.post_process_provider_id;
    if text_provider != crate::settings::APPLE_INTELLIGENCE_PROVIDER_ID {
        if let Some(model) = settings.post_process_models.get(text_provider) {
            models.push((CallKind::Llm, text_provider.clone(), model.clone()));
        }
    }
    models.extend(called);

    let mut rows: Vec<PriceRow> = Vec::new();
    for (kind, provider, model) in models {
        let model = model.trim().to_string();
        if model.is_empty()
            || rows
                .iter()
                .any(|r| r.provider == provider && r.model == model)
        {
            continue;
        }
        let own = settings
            .model_prices
            .iter()
            .find(|p| p.provider == provider && p.model == model);
        let built_in = built_in_price(&provider, &model);
        rows.push(PriceRow {
            kind,
            price: own.map(|p| p.price).or(built_in),
            built_in,
            edited: own.is_some(),
            provider,
            model,
        });
    }
    rows
}

#[tauri::command]
#[specta::specta]
pub async fn get_model_prices(
    app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
) -> Result<Vec<PriceRow>, String> {
    let called = history_manager.called_models().map_err(|e| e.to_string())?;
    Ok(price_rows(&get_settings(&app), called))
}

/// Set a model's price, or go back to the built-in one (or to none) with
/// `price: None`. Only calls made from now on use it.
#[tauri::command]
#[specta::specta]
pub fn set_model_price(
    app: AppHandle,
    kind: CallKind,
    provider: String,
    model: String,
    price: Option<Price>,
) -> Result<(), String> {
    // Calls are logged with the trimmed name, so the price must match that.
    let model = model.trim().to_string();
    if provider.trim().is_empty() || model.is_empty() {
        return Err("Provider and model are required".into());
    }
    if price.is_some_and(|p| !p.is_valid()) {
        return Err("Price is out of range".into());
    }
    let mut settings = get_settings(&app);
    settings
        .model_prices
        .retain(|p| p.provider != provider || p.model != model);
    if let Some(price) = price {
        settings.model_prices.push(ModelPrice {
            kind,
            provider,
            model,
            price,
        });
    }
    write_settings(&app, settings);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn price_list_has_built_in_edited_and_unpriced_models_once() {
        let mut settings = crate::settings::get_default_settings();
        settings.asr_provider = AsrProviderKind::Cloud;
        settings.post_process_provider_id = "custom".into();
        settings
            .post_process_models
            .insert("custom".into(), "my-model".into());
        settings.model_prices = vec![ModelPrice {
            kind: CallKind::Asr,
            provider: "stepfun".into(),
            model: "stepaudio-2.5-asr".into(),
            price: Price::Duration { per_hour: 7 },
        }];
        let called = vec![(CallKind::Llm, "custom".to_string(), "my-model".to_string())];
        let rows = price_rows(&settings, called);
        assert_eq!(rows.len(), 6);
        let step = rows.iter().find(|r| r.provider == "stepfun").unwrap();
        assert!(step.edited);
        assert_eq!(step.price, Some(Price::Duration { per_hour: 7 }));
        assert_eq!(
            step.built_in,
            Some(Price::Duration {
                per_hour: 450_000_000
            })
        );
        let custom = rows.iter().find(|r| r.provider == "custom").unwrap();
        assert_eq!((custom.price, custom.edited), (None, false));
    }
}
