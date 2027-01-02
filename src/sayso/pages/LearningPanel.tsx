import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { toast } from "sonner";
import { commands, type LearningSettings } from "@/bindings";
import { Button } from "@/components/ui/Button";
import { Row, Switch } from "../ui";

export const LearningPanel: React.FC = () => {
  const { t } = useTranslation();
  const [data, setData] = useState<LearningSettings>({
    enabled: false,
    words: [],
  });
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let disposed = false;
    let revision = 0;
    const refresh = async () => {
      const current = ++revision;
      try {
        const next = await commands.getLearning();
        if (!disposed && current === revision) setData(next);
      } catch {
        if (!disposed) toast.error(t("sayso.learning.error"));
      }
    };
    const stop = listen("learning-changed", refresh);
    void refresh();
    return () => {
      disposed = true;
      void stop.then((fn) => fn());
    };
  }, [t]);
  const update = async (
    request: ReturnType<typeof commands.setLearningEnabled>,
  ) => {
    setBusy(true);
    try {
      const result = await request;
      if (result.status === "ok") setData(result.data);
      else toast.error(t("sayso.learning.error"));
    } catch {
      toast.error(t("sayso.learning.error"));
    } finally {
      setBusy(false);
    }
  };
  return (
    <section className="rounded-card shadow-card bg-surface px-4 shrink-0 max-h-[42%] overflow-y-auto">
      <Row
        title={t("sayso.learning.title")}
        description={t("sayso.learning.description")}
      >
        <Switch
          label={t("sayso.learning.title")}
          checked={data.enabled}
          disabled={busy}
          onChange={(enabled) =>
            void update(commands.setLearningEnabled(enabled))
          }
        />
      </Row>
      {data.words.length > 0 && (
        <>
          <div className="flex items-center justify-between border-t border-border py-1">
            <span className="text-sm font-medium">
              {t("sayso.learning.words")}
            </span>
            <Button
              size="sm"
              variant="danger-ghost"
              disabled={busy}
              onClick={() => void update(commands.deleteLearnedWord(null))}
            >
              {t("sayso.learning.clear")}
            </Button>
          </div>
          {data.words
            .slice()
            .reverse()
            .map((word) => (
              <div
                key={word.wrong}
                className="flex items-center gap-2 text-sm py-1"
              >
                <span className="text-muted">{word.wrong}</span>
                <span aria-hidden>→</span>
                <span className="flex-1">{word.correct}</span>
                <Button
                  size="sm"
                  variant="danger-ghost"
                  disabled={busy}
                  aria-label={t("sayso.learning.remove", { word: word.wrong })}
                  onClick={() =>
                    void update(commands.deleteLearnedWord(word.wrong))
                  }
                >
                  {t("sayso.common.delete")}
                </Button>
              </div>
            ))}
        </>
      )}
    </section>
  );
};
