import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { commands, type Phrase } from "@/bindings";
import { Button } from "@/components/ui/Button";
import { useSettingsStore } from "@/stores/settingsStore";
import { Row, TextInput } from "../ui";

export const Phrases: React.FC = () => {
  const { t } = useTranslation();
  const phrases = useSettingsStore((s) => s.settings?.phrases) ?? [];
  const [draft, setDraft] = useState<(Phrase & { index: number }) | null>(null);
  const [busy, setBusy] = useState(false);
  const persist = async (next: Phrase[]) => {
    setBusy(true);
    try {
      const result = await commands.updatePhrases(next);
      if (result.status === "error") {
        toast.error(t("sayso.phrases.invalid"));
        return;
      }
      useSettingsStore.setState((s) => ({
        settings: s.settings ? { ...s.settings, phrases: next } : null,
      }));
      setDraft(null);
    } catch {
      toast.error(t("sayso.phrases.error"));
    } finally {
      setBusy(false);
    }
  };
  if (draft) {
    const save = () => {
      const next = phrases.slice();
      next[draft.index] = {
        trigger: draft.trigger.trim(),
        expansion: draft.expansion,
      };
      void persist(next);
    };
    return (
      <>
        <Row stacked title={t("sayso.phrases.trigger")}>
          <TextInput
            aria-label={t("sayso.phrases.trigger")}
            className="w-full"
            maxLength={80}
            value={draft.trigger}
            onChange={(e) => setDraft({ ...draft, trigger: e.target.value })}
          />
        </Row>
        <Row
          stacked
          title={t("sayso.phrases.expansion")}
          description={t("sayso.phrases.limits")}
        >
          <textarea
            className="w-full min-h-36 p-3 rounded-control border border-border bg-surface text-sm focus:outline-accent"
            aria-label={t("sayso.phrases.expansion")}
            maxLength={4000}
            value={draft.expansion}
            onChange={(e) => setDraft({ ...draft, expansion: e.target.value })}
          />
        </Row>
        <div className="py-4 flex justify-end gap-2">
          <Button
            variant="secondary"
            disabled={busy}
            onClick={() => setDraft(null)}
          >
            {t("sayso.common.cancel")}
          </Button>
          <Button
            disabled={busy || !draft.trigger.trim() || !draft.expansion.trim()}
            onClick={save}
          >
            {t("sayso.common.save")}
          </Button>
        </div>
      </>
    );
  }
  return (
    <>
      <div className="py-3 flex justify-end">
        <Button
          size="sm"
          disabled={busy || phrases.length >= 200}
          onClick={() =>
            setDraft({ trigger: "", expansion: "", index: phrases.length })
          }
        >
          {t("sayso.phrases.add")}
        </Button>
      </div>
      {!phrases.length && (
        <p className="py-4 text-sm text-muted">{t("sayso.phrases.empty")}</p>
      )}
      {phrases.map((phrase, index) => (
        <Row
          key={phrase.trigger}
          title={<span className="break-all">{phrase.trigger}</span>}
          description={
            <span className="line-clamp-2 whitespace-pre-wrap break-all">
              {phrase.expansion}
            </span>
          }
        >
          <Button
            variant="ghost"
            disabled={busy}
            onClick={() => setDraft({ ...phrase, index })}
          >
            {t("sayso.rules.edit")}
          </Button>
          <Button
            variant="danger-ghost"
            disabled={busy}
            onClick={() => void persist(phrases.filter((_, i) => i !== index))}
          >
            {t("sayso.common.delete")}
          </Button>
        </Row>
      ))}
    </>
  );
};
