import React from "react";
import { createRoot } from "react-dom/client";
import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import { mockIPC } from "@tauri-apps/api/mocks";
import en from "../../src/i18n/locales/en/translation.json";
import zh from "../../src/i18n/locales/zh/translation.json";
import { DictionaryPage } from "../../src/sayso/pages/DictionaryPage";
import { useSettingsStore } from "../../src/stores/settingsStore";
import type { AppSettings, DictionaryEntry } from "../../src/bindings";
import "../../src/App.css";

Object.assign(window, { __TAURI_OS_PLUGIN_INTERNALS__: { platform: "linux" } });
const params = new URLSearchParams(location.search);
await i18n.use(initReactI18next).init({
  lng: params.get("language") ?? "en",
  resources: { en: { translation: en }, zh: { translation: zh } },
});

// The last dictionary sent to the backend, for the test to read.
const saved = document.getElementById("saved")!;
mockIPC((command, args) => {
  if (command === "update_dictionary") {
    const { entries } = args as { entries: DictionaryEntry[] };
    saved.textContent = JSON.stringify(entries);
    return entries;
  }
  return null;
});

const dictionary: DictionaryEntry[] = [
  { term: "Codex", aliases: ["code x"], translation: "Codex", note: "tool" },
  { term: "顺口说", aliases: [], translation: null, note: null },
];
useSettingsStore.setState({
  isLoading: false,
  settings: { dictionary } as AppSettings,
  refreshSettings: async () => {},
});

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <div style={{ height: 420, display: "flex" }}>
      <DictionaryPage />
    </div>
  </React.StrictMode>,
);
