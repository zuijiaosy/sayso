import { platform } from "@tauri-apps/plugin-os";
import { Phrases } from "./Phrases";
import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import {
  commands,
  type AppChoice,
  type AppRule,
  type RuleMode,
} from "@/bindings";
import { Button } from "@/components/ui/Button";
import { useSettingsStore } from "@/stores/settingsStore";
import {
  Page,
  Row,
  SelectInput,
  Switch,
  TabbedSection,
  TextInput,
} from "../ui";

const modes: RuleMode[] = ["global", "off", "local", "fix", "polish", "scene"];
type Tab = "apps" | "phrases";
export const PersonalizationPage: React.FC = () => {
  const { t } = useTranslation();
  const mac = platform() === "macos";
  const [tab, setTab] = useState<Tab>(mac ? "apps" : "phrases");
  const tabs: { value: Tab; label: string; description: string }[] = [];
  if (mac)
    tabs.push({
      value: "apps",
      label: t("sayso.rules.apps"),
      description: t("sayso.rules.hint"),
    });
  tabs.push({
    value: "phrases",
    label: t("sayso.phrases.title"),
    description: t("sayso.phrases.hint"),
  });
  return (
    <Page title={t("sayso.nav.personalization")}>
      <TabbedSection<Tab> tabs={tabs} value={tab} onChange={setTab}>
        {tab === "apps" && mac ? <AppRules /> : <Phrases />}
      </TabbedSection>
    </Page>
  );
};

const AppRules: React.FC = () => {
  const { t } = useTranslation();
  const settings = useSettingsStore((s) => s.settings);
  const rules = settings?.app_rules ?? [];
  const [apps, setApps] = useState<AppChoice[]>([]);
  const [draft, setDraft] = useState<AppRule | null>(null);
  const [saving, setSaving] = useState(false);
  const error = () => toast.error(t("sayso.rules.error"));
  useEffect(() => {
    const refresh = () =>
      void commands
        .runningApps()
        .then(setApps)
        .catch(() => toast.error(t("sayso.rules.error")));
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [t]);
  const choose = (app: AppChoice) => {
    if (
      rules.some(
        (r) => r.bundle_id.toLowerCase() === app.bundle_id.toLowerCase(),
      )
    ) {
      toast.error(t("sayso.rules.duplicate"));
      return;
    }
    setDraft({ ...app, mode: "global", instruction: "", strip_period: false });
  };
  const browse = async () => {
    try {
      const path = await open({
        multiple: false,
        filters: [{ name: t("sayso.rules.apps"), extensions: ["app"] }],
      });
      if (!path) return;
      const app = await commands.identifyApp(path);
      if (app) choose(app);
      else error();
    } catch {
      error();
    }
  };
  const persist = async (next: AppRule[]) => {
    setSaving(true);
    try {
      const result = await commands.updateAppRules(next);
      if (result.status === "error") {
        error();
        return;
      }
      useSettingsStore.setState((state) => ({
        settings: state.settings
          ? { ...state.settings, app_rules: next }
          : null,
      }));
      setDraft(null);
    } catch {
      error();
    } finally {
      setSaving(false);
    }
  };
  const mode =
    draft?.mode === "global" ? settings?.dictation_post_mode : draft?.mode;
  const off = mode === "off" || mode === "local";
  return (
    <>
      {draft ? (
        <>
          <Row stacked title={draft.bundle_id}>
            <TextInput
              className="w-full"
              aria-label={t("sayso.rules.name")}
              value={draft.name}
              onChange={(e) => setDraft({ ...draft, name: e.target.value })}
            />
          </Row>
          <Row title={t("sayso.rules.mode")}>
            <SelectInput
              aria-label={t("sayso.rules.mode")}
              value={draft.mode}
              onChange={(e) =>
                setDraft({ ...draft, mode: e.target.value as RuleMode })
              }
            >
              {modes.map((mode) => (
                <option key={mode} value={mode}>
                  {t(`sayso.rules.modes.${mode}`)}
                </option>
              ))}
            </SelectInput>
          </Row>
          <Row
            stacked
            title={t("sayso.rules.instruction")}
            description={t("sayso.rules.offHint")}
          >
            <TextInput
              className="w-full"
              aria-label={t("sayso.rules.instruction")}
              placeholder={t("sayso.rules.example")}
              maxLength={300}
              disabled={off}
              value={draft.instruction}
              onChange={(e) =>
                setDraft({ ...draft, instruction: e.target.value })
              }
            />
          </Row>
          <Row
            title={t("sayso.rules.period")}
            description={t("sayso.rules.periodHint")}
          >
            <Switch
              label={t("sayso.rules.period")}
              checked={draft.strip_period}
              onChange={(strip_period) => setDraft({ ...draft, strip_period })}
            />
          </Row>
          <div className="flex justify-end gap-2 py-3">
            <Button
              variant="secondary"
              disabled={saving}
              onClick={() => setDraft(null)}
            >
              {t("sayso.common.cancel")}
            </Button>
            <Button
              disabled={saving || !draft.name.trim()}
              onClick={() => {
                const next = {
                  ...draft,
                  name: draft.name.trim(),
                  instruction: draft.instruction.trim(),
                };
                const index = rules.findIndex(
                  (r) => r.bundle_id === draft.bundle_id,
                );
                void persist(
                  index === -1
                    ? [...rules, next]
                    : rules.map((rule, i) => (i === index ? next : rule)),
                );
              }}
            >
              {t("sayso.common.save")}
            </Button>
          </div>
        </>
      ) : (
        <>
          <div className="flex gap-2 items-center py-4">
            <SelectInput
              className="min-w-0 flex-1"
              aria-label={t("sayso.rules.running")}
              value=""
              disabled={saving}
              onChange={(e) => {
                const app = apps.find((a) => a.bundle_id === e.target.value);
                if (app) choose(app);
              }}
            >
              <option value="">{t("sayso.rules.running")}</option>
              {apps.map((a) => (
                <option key={a.bundle_id} value={a.bundle_id}>
                  {a.name}
                </option>
              ))}
            </SelectInput>
            <Button
              variant="secondary"
              disabled={saving}
              onClick={() => void browse()}
            >
              {t("sayso.rules.browse")}
            </Button>
          </div>
          {rules.length === 0 && (
            <p className="py-4 text-sm text-muted">{t("sayso.rules.empty")}</p>
          )}
          {rules.map((r) => (
            <Row key={r.bundle_id} title={r.name} description={r.bundle_id}>
              <Button
                variant="ghost"
                disabled={saving}
                onClick={() => setDraft(r)}
              >
                {t("sayso.rules.edit")}
              </Button>
              <Button
                variant="danger-ghost"
                disabled={saving}
                onClick={() =>
                  void persist(
                    rules.filter((other) => other.bundle_id !== r.bundle_id),
                  )
                }
              >
                {t("sayso.common.delete")}
              </Button>
            </Row>
          ))}
        </>
      )}
    </>
  );
};
