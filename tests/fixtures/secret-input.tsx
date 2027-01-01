import React, { useState } from "react";
import { createRoot } from "react-dom/client";
import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import en from "../../src/i18n/locales/en/translation.json";
import { SecretInput } from "../../src/sayso/ui";
import "../../src/App.css";

await i18n.use(initReactI18next).init({
  lng: "en",
  resources: { en: { translation: en } },
});

function Fixture() {
  const [key, setKey] = useState("sk-stored");
  const [saves, setSaves] = useState(0);
  return (
    <div style={{ width: 480, padding: 24 }}>
      <SecretInput
        aria-label="API key"
        value={key}
        onChange={(e) => setKey(e.target.value)}
        onBlur={() => setSaves((n) => n + 1)}
      />
      <output>{saves}</output>
    </div>
  );
}

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <Fixture />
  </React.StrictMode>,
);
