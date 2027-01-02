import { platform } from "@tauri-apps/plugin-os";
import { LearningPanel } from "./LearningPanel";
import React, { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { toast } from "sonner";
import { BookOpen, Plus, Search, Trash2 } from "lucide-react";
import { commands, type DictionaryEntry } from "@/bindings";
import { Button } from "@/components/ui/Button";
import { useSettings } from "@/hooks/useSettings";
import { Page, Section, TextInput } from "../ui";

interface DraftEntry {
  key: number;
  term: string;
  /**
   * The stored entry. Aliases, translation and note have no field here, but
   * older or imported entries may carry them, so editing must not drop them.
   */
  stored?: DictionaryEntry;
}

let nextKey = 1;

const toDraft = (entry: DictionaryEntry): DraftEntry => ({
  key: nextKey++,
  term: entry.term,
  stored: entry,
});

const toEntry = ({ term, stored }: DraftEntry): DictionaryEntry => ({
  ...stored,
  term: term.trim(),
});

export const DictionaryPage: React.FC = () => {
  const { t } = useTranslation();
  const { settings, refreshSettings } = useSettings();
  const [drafts, setDrafts] = useState<DraftEntry[] | null>(null);
  const [query, setQuery] = useState("");
  const [importOpen, setImportOpen] = useState(false);
  const [importText, setImportText] = useState("");
  const saveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Load once; afterwards the local draft is the source of truth while editing,
  // so rows with an empty term are not dropped mid-typing.
  useEffect(() => {
    if (settings && drafts === null) {
      setDrafts((settings.dictionary ?? []).map(toDraft));
    }
  }, [settings, drafts]);

  const persist = (next: DraftEntry[]) => {
    if (saveTimer.current) clearTimeout(saveTimer.current);
    saveTimer.current = setTimeout(() => {
      const entries = next.map(toEntry).filter((e) => e.term);
      void commands.updateDictionary(entries).then(() => refreshSettings());
    }, 500);
  };

  useEffect(
    () => () => {
      if (saveTimer.current) clearTimeout(saveTimer.current);
    },
    [],
  );

  const update = (key: number, term: string) => {
    setDrafts((current) => {
      const next = (current ?? []).map((d) =>
        d.key === key ? { ...d, term } : d,
      );
      persist(next);
      return next;
    });
  };

  const remove = (key: number) => {
    setDrafts((current) => {
      const next = (current ?? []).filter((d) => d.key !== key);
      persist(next);
      return next;
    });
  };

  const add = () => {
    setQuery("");
    const key = nextKey++;
    setDrafts((current) => [{ key, term: "" }, ...(current ?? [])]);
  };

  const runImport = async (replace: boolean) => {
    const entries = await commands.importDictionaryText(importText, replace);
    setDrafts(entries.map(toDraft));
    await refreshSettings();
    setImportOpen(false);
    setImportText("");
    toast.success(t("sayso.dictionary.imported", { count: entries.length }));
  };

  const exportText = async () => {
    const text = await commands.exportDictionaryText();
    await writeText(text);
    toast.success(t("sayso.dictionary.copied"));
  };

  const showSearch = (drafts?.length ?? 0) > 6;

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return drafts ?? [];
    return (drafts ?? []).filter((d) => d.term.toLowerCase().includes(q));
  }, [drafts, query]);

  return (
    <Page
      title={t("sayso.dictionary.title")}
      description={t("sayso.dictionary.description")}
      fill
    >
      {platform() === "macos" && <LearningPanel />}
      <Section
        fill
        icon={<BookOpen size={20} />}
        title={t("sayso.dictionary.title")}
        actions={
          <>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setImportOpen(!importOpen)}
            >
              {t("sayso.dictionary.import")}
            </Button>
            <Button variant="ghost" size="sm" onClick={() => void exportText()}>
              {t("sayso.dictionary.export")}
            </Button>
            <Button variant="primary" size="sm" onClick={add}>
              <Plus size={14} />
              {t("sayso.dictionary.add")}
            </Button>
          </>
        }
        // Omitted entirely when there is nothing to pin, so the card does not
        // grow a stray divider under its header.
        toolbar={
          !importOpen && !showSearch ? undefined : (
            <>
              {importOpen && (
                <div className="py-4 flex flex-col gap-2">
                  <div className="text-[15px] font-semibold">
                    {t("sayso.dictionary.importTitle")}
                  </div>
                  <textarea
                    className="w-full min-w-0 min-h-32 p-3 text-sm font-mono rounded-control border border-border bg-surface focus:outline-none focus:border-accent focus:ring-2 focus:ring-accent/25"
                    placeholder={t("sayso.dictionary.importPlaceholder")}
                    value={importText}
                    spellCheck={false}
                    onChange={(e) => setImportText(e.target.value)}
                  />
                  <div className="flex flex-wrap gap-2 justify-end">
                    <Button
                      variant="secondary"
                      size="sm"
                      onClick={() => void runImport(true)}
                      disabled={!importText.trim()}
                    >
                      {t("sayso.dictionary.importReplace")}
                    </Button>
                    <Button
                      variant="primary"
                      size="sm"
                      onClick={() => void runImport(false)}
                      disabled={!importText.trim()}
                    >
                      {t("sayso.dictionary.importMerge")}
                    </Button>
                  </div>
                </div>
              )}

              {showSearch && (
                <div className="py-3">
                  <div className="relative">
                    <Search
                      size={15}
                      className="absolute start-3 top-1/2 -translate-y-1/2 text-muted"
                    />
                    <TextInput
                      className="w-full ps-9"
                      placeholder={t("sayso.dictionary.search")}
                      value={query}
                      onChange={(e) => setQuery(e.target.value)}
                    />
                  </div>
                </div>
              )}
            </>
          )
        }
      >
        {drafts !== null && drafts.length === 0 && (
          <p className="py-6 text-sm text-muted">
            {t("sayso.dictionary.empty")}
          </p>
        )}

        {visible.map((draft) => (
          <div key={draft.key} className="group flex items-center gap-1 py-0.5">
            {/* Borderless until hovered or focused, so the list reads as
                plain words. The small margin keeps the focus ring from being
                clipped by the scrolling list. */}
            <TextInput
              className="flex-1 ms-0.5 border-transparent bg-transparent hover:border-border focus:bg-surface"
              aria-label={t("sayso.dictionary.term")}
              placeholder={t("sayso.dictionary.term")}
              value={draft.term}
              autoFocus={!draft.term}
              spellCheck={false}
              onChange={(e) => update(draft.key, e.target.value)}
            />
            <button
              type="button"
              className="h-7 w-7 shrink-0 grid place-items-center rounded-control text-muted hover:text-error hover:bg-error/10 cursor-pointer transition-opacity opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
              aria-label={t("sayso.common.delete")}
              title={t("sayso.common.delete")}
              onClick={() => remove(draft.key)}
            >
              <Trash2 size={14} />
            </button>
          </div>
        ))}
      </Section>
    </Page>
  );
};
