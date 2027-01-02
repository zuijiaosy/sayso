import React from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { Toaster } from "sonner";
import type { HistoryEntry } from "../../src/bindings";
import "../../src/App.css";

const params = new URLSearchParams(location.search);
Object.assign(window, {
  __TAURI_OS_PLUGIN_INTERNALS__: { platform: params.get("os") ?? "macos" },
});
let learning = {
  enabled: false,
  words: [
    { wrong: "githab", correct: "Github" },
    { wrong: "codex", correct: "Codex" },
  ],
};
const language = params.get("language") ?? "en";
const entry: HistoryEntry = {
  id: 42,
  is_rewrite: false,
  file_name: "sample.wav",
  timestamp: 100,
  saved: false,
  title: "Sample",
  transcription_text: "",
  post_processed_text: null,
  post_process_prompt: null,
  post_process_requested: true,
  mode: "translate",
  audio_ms: 1000,
  asr: null,
  llm: null,
  cost: null,
};
let rejectRetry: (() => void) | undefined;
mockIPC(
  async (cmd, args) => {
    switch (cmd) {
      case "get_learning":
        return learning;
      case "set_learning_enabled":
        learning = {
          ...learning,
          enabled: (args as { enabled: boolean }).enabled,
        };
        return learning;
      case "delete_learned_word": {
        const wrong = (args as { wrong: string | null }).wrong;
        learning = {
          ...learning,
          words: learning.words.filter((word) => wrong && word.wrong !== wrong),
        };
        return learning;
      }
      case "update_phrases":
        document.body.dataset.phrases = JSON.stringify(
          (args as { phrases: unknown[] }).phrases,
        );
        return;
      case "update_dictation_post_mode":
        document.body.dataset.mode = (args as { mode: string }).mode;
        return;
      case "get_default_dictation_prompts":
        return { fix: "default", polish: "default", scene: "default" };
      case "running_apps":
        return [{ name: "Editor", bundle_id: "org.example.editor" }];
      case "plugin:dialog|open":
        return "/Applications/Sample.app";
      case "identify_app":
        return { name: "Sample", bundle_id: "org.example.sample" };
      case "update_app_rules":
        document.body.dataset.rules = JSON.stringify(
          (args as { rules: unknown[] }).rules,
        );
        return;
      case "get_app_settings":
        return { app_language: language };
      case "get_history_entries":
        return {
          entries: [
            entry,
            {
              ...entry,
              id: 44,
              is_rewrite: true,
              transcription_text: "Rewrite only",
            },
            { ...entry, id: 43, file_name: "", transcription_text: "Pruned" },
          ],
          has_more: false,
        };
      case "retry_history_entry_transcription":
        document.body.dataset.retryId = String((args as { id: number }).id);
        return new Promise((_, reject) => {
          rejectRetry = () => reject("translation");
        });
      case "list_translate_targets":
        return [];
      case "get_voice_session":
        return {
          mode: params.has("rewrite") ? "rewrite" : "dictate",
          target_language: "en-US",
          failure: null,
          recognition: {
            entry_id: params.has("missing") ? null : 42,
            reason: params.get("reason") ?? "network",
          },
        };
      case "retry_failed_recognition":
        document.body.dataset.retries = String(
          Number(document.body.dataset.retries ?? 0) + 1,
        );
        return;
      case "dismiss_translation_failure":
        await emit("hide-overlay");
        return;
    }
  },
  { shouldMockEvents: true },
);
await import("../../src/i18n");
const { ModelsPage } = await import("../../src/sayso/pages/ModelsPage");
const { useModelStore } = await import("../../src/stores/modelStore");
useModelStore.setState({ initialized: true });
const { DictionaryPage } = await import("../../src/sayso/pages/DictionaryPage");
const { PersonalizationPage } = await import(
  "../../src/sayso/pages/PersonalizationPage"
);
const { HistoryPage } = await import("../../src/sayso/pages/HistoryPage");
const { default: RecordingOverlay } = await import(
  "../../src/overlay/RecordingOverlay"
);
const { useSettingsStore } = await import("../../src/stores/settingsStore");
useSettingsStore.setState({
  isLoading: false,
  settings: {
    app_rules: [],
    dictation_post_mode: "polish",
  } as import("../../src/bindings").AppSettings,
});
createRoot(document.getElementById("root")!).render(
  params.has("models") ? (
    <ModelsPage />
  ) : params.has("learn") ? (
    <div className="h-screen flex flex-col">
      <button
        onClick={() => {
          learning = {
            ...learning,
            words: [...learning.words, { wrong: "edtor", correct: "editor" }],
          };
          void emit("learning-changed");
        }}
      >
        Simulate correction
      </button>
      <DictionaryPage />
    </div>
  ) : params.has("rules") ? (
    <>
      <PersonalizationPage />
      <Toaster />
    </>
  ) : params.has("overlay") ? (
    <>
      <button
        style={{ position: "relative", zIndex: 1 }}
        onClick={() => void emit("show-overlay", "asr_failed")}
      >
        Show failure
      </button>
      <button onClick={() => void emit("show-overlay", "limit_reached")}>
        Show limit
      </button>
      <button onClick={() => void emit("show-overlay", "recording")}>
        Record
      </button>
      <RecordingOverlay />
    </>
  ) : (
    <>
      <button onClick={() => rejectRetry?.()}>Reject</button>
      <HistoryPage />
      <Toaster />
    </>
  ),
);
