import React from "react";
import { createRoot } from "react-dom/client";
import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { mockIPC } from "@tauri-apps/api/mocks";
import en from "../../src/i18n/locales/en/translation.json";
import zh from "../../src/i18n/locales/zh/translation.json";
import { HistoryDetailsModal } from "../../src/sayso/pages/HistoryDetailsModal";
import { HistoryPage } from "../../src/sayso/pages/HistoryPage";
import { ModelsPage } from "../../src/sayso/pages/ModelsPage";
import { UsagePage } from "../../src/sayso/pages/UsagePage";
import { useSettingsStore } from "../../src/stores/settingsStore";
import type {
  AppSettings,
  BillingSummary,
  EntryBill,
  HistoryEntry,
  ModelCost,
  Price,
  PriceRow,
} from "../../src/bindings";
import "../../src/App.css";

const params = new URLSearchParams(location.search);
const view = params.get("view");
const scenario = params.get("scenario");
await i18n.use(initReactI18next).init({
  lng: params.get("language") ?? "en",
  resources: { en: { translation: en }, zh: { translation: zh } },
});

const cost = (part: Partial<ModelCost>): ModelCost => ({
  kind: "asr",
  provider: "dashscope",
  model: "qwen-audio-4-asr",
  local: false,
  calls: 1,
  failed_calls: 0,
  unknown_calls: 0,
  missing_price: false,
  billed_by_tokens: false,
  seconds: null,
  seconds_estimated: false,
  input_tokens: null,
  cached_tokens: null,
  output_tokens: null,
  total_ms: 767,
  average_ms: 767,
  cost_nano: 0,
  ...part,
});

const speech = cost({ seconds: 11, cost_nano: 2_200_000 });
// One reply was rejected and one used: 2 x 0.0002968 CNY.
const chat = cost({
  kind: "llm",
  provider: "deepseek",
  model: "deepseek-flash",
  billed_by_tokens: true,
  calls: 2,
  failed_calls: 1,
  input_tokens: 1776,
  cached_tokens: 1280,
  output_tokens: 18,
  total_ms: 900,
  average_ms: 450,
  cost_nano: 593_600,
});
const unpriced = cost({
  kind: "llm",
  provider: "custom",
  model: "my-model",
  unknown_calls: 1,
  missing_price: true,
  input_tokens: 888,
  cached_tokens: 0,
  output_tokens: 9,
});
// Reports seconds too, but is charged by token.
const tokenSpeech = cost({
  provider: "glm",
  model: "glm-asr-2512",
  billed_by_tokens: true,
  seconds: 11,
  input_tokens: 193,
  cached_tokens: 0,
  output_tokens: 27,
  cost_nano: 3_088_000,
});
const local = cost({ provider: "local", model: "whisper", local: true });

const bills: Record<string, EntryBill> = {
  priced: { models: [speech, chat], cost_nano: 2_793_600, complete: true },
  unpriced: {
    models: [speech, unpriced],
    cost_nano: 2_200_000,
    complete: false,
  },
  tokens: { models: [tokenSpeech], cost_nano: 3_088_000, complete: true },
  local: { models: [local], cost_nano: 0, complete: true },
  legacy: { models: [], cost_nano: 0, complete: false },
};
const bill = bills[scenario ?? ""] ?? bills.priced;
const trace = (kind: ModelCost["kind"]) => {
  const model = bill.models.find((m) => m.kind === kind);
  return model
    ? {
        provider: model.provider,
        model: model.model,
        usage: null,
        ms: model.average_ms,
      }
    : null;
};
const entry: HistoryEntry = {
  id: 1,
  is_rewrite: false,
  file_name: "test.wav",
  timestamp: 1_798_778_000,
  saved: false,
  title: "Test",
  transcription_text: "嗯今天下午三点开会",
  post_processed_text: "今天下午三点开会。",
  post_process_prompt: null,
  post_process_requested: true,
  mode: "dictate",
  audio_ms: 10_500,
  asr:
    scenario === "legacy"
      ? {
          provider: "dashscope",
          model: "qwen3-asr-flash",
          usage: { input: 262, output: 37 },
          ms: 920,
        }
      : trace("asr"),
  llm: trace("llm"),
  cost:
    scenario === "legacy"
      ? null
      : { cost_nano: bill.cost_nano, complete: bill.complete },
};
const listed: HistoryEntry[] = [
  { ...entry, cost: { cost_nano: 4_050_840, complete: true } },
  {
    ...entry,
    post_processed_text: "文本模型没有填价格",
    cost: { cost_nano: 400_000, complete: false },
  },
  {
    ...entry,
    post_processed_text: "两个模型都没有价格",
    cost: { cost_nano: 0, complete: false },
  },
  {
    ...entry,
    post_processed_text: "本地模型",
    cost: { cost_nano: 0, complete: true },
  },
  { ...entry, post_processed_text: "升级前的记录", cost: null },
].map((e, i) => ({ ...e, id: i + 1 }));

const summary: BillingSummary =
  scenario === "empty"
    ? {
        week: { cost_nano: 0, unknown_calls: 0 },
        all: { cost_nano: 0, unknown_calls: 0 },
        since: null,
        models: [],
      }
    : {
        week: { cost_nano: 2_793_600, unknown_calls: 0 },
        all: { cost_nano: 1_204_993_600, unknown_calls: 1 },
        since: 1_798_778_000,
        models: [speech, chat, unpriced],
      };

const row = (
  kind: PriceRow["kind"],
  provider: string,
  model: string,
  built_in: Price | null,
): PriceRow => ({
  kind,
  provider,
  model,
  price: built_in,
  built_in,
  edited: false,
});
let prices: PriceRow[] = [
  row("asr", "dashscope", "qwen-audio-4-asr", {
    unit: "duration",
    per_hour: 720_000_000,
  }),
  row("asr", "dashscope", "qwen3-asr-flash", {
    unit: "duration",
    per_hour: 792_000_000,
  }),
  row("asr", "stepfun", "stepaudio-2.5-asr", {
    unit: "duration",
    per_hour: 450_000_000,
  }),
  row("asr", "glm", "glm-asr-2512", {
    unit: "tokens",
    rates: { input: 16_000_000_000, cached: 16_000_000_000, output: 0 },
    peak: null,
  }),
  row("llm", "deepseek", "deepseek-flash", {
    unit: "tokens",
    rates: { input: 1_000_000_000, cached: 20_000_000, output: 4_000_000_000 },
    peak: { input: 2_000_000_000, cached: 40_000_000, output: 8_000_000_000 },
  }),
  row("llm", "custom", "my-model", null),
];

mockIPC(
  (command, args) => {
    switch (command) {
      case "get_entry_bill":
        return bill;
      case "get_history_entries":
        return { entries: listed, has_more: false };
      case "get_billing_summary":
        return summary;
      case "get_usage_days":
      case "get_available_models":
        return [];
      case "get_model_prices":
        return prices;
      case "set_model_price": {
        const { provider, model, price } = args as {
          provider: string;
          model: string;
          price: Price | null;
        };
        if (!prices.some((p) => p.provider === provider && p.model === model)) {
          const { kind } = args as { kind: PriceRow["kind"] };
          prices = [...prices, row(kind, provider, model, null)];
        }
        prices = prices.map((p) =>
          p.provider === provider && p.model === model
            ? { ...p, price: price ?? p.built_in, edited: price !== null }
            : p,
        );
        return null;
      }
      default:
        return null;
    }
  },
  { shouldMockEvents: true },
);
useSettingsStore.setState({
  isLoading: false,
  settings: {
    asr_provider: "cloud",
    cloud_asr_provider: "dashscope",
    post_process_provider_id: "custom",
    post_process_providers: [
      { id: "deepseek", label: "DeepSeek", base_url: "" },
      { id: "custom", label: "Custom", base_url: "" },
    ],
  } as unknown as AppSettings,
  refreshSettings: async () => {},
});

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <div style={{ height: "100vh", display: "flex" }}>
      {view === "usage" ? (
        <UsagePage />
      ) : view === "history" ? (
        <HistoryPage />
      ) : view === "prices" ? (
        <ModelsPage />
      ) : (
        <HistoryDetailsModal entry={entry} open onClose={() => {}} />
      )}
    </div>
  </React.StrictMode>,
);
