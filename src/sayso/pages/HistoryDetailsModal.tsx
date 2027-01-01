import React, { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
  commands,
  type AsrTrace,
  type EntryBill,
  type HistoryEntry,
  type LlmTrace,
  type ModelCost,
} from "@/bindings";
import { useCostFormat } from "../cost";
import { Modal } from "../Modal";
import {
  LOCAL_PROVIDER,
  ProviderIcon,
  useProviderNames,
  type ProviderKind,
} from "../ProviderIcon";
import { Chip } from "../ui";

const DetailRow: React.FC<{ label: string; children: React.ReactNode }> = ({
  label,
  children,
}) => (
  <div className="flex items-start justify-between gap-4 py-2">
    <span className="shrink-0 text-[13px] text-muted">{label}</span>
    <span className="min-w-0 text-[13px] text-end tabular-nums break-words">
      {children}
    </span>
  </div>
);

const Block: React.FC<{ title: string; children: React.ReactNode }> = ({
  title,
  children,
}) => (
  <section className="pt-4">
    <h3 className="pb-1 text-[12px] font-semibold text-muted">{title}</h3>
    <div className="divide-y divide-border">{children}</div>
  </section>
);

const Muted: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <p className="py-2 text-[13px] text-muted leading-relaxed">{children}</p>
);

/** An entry from before billing only knows its route; show that as one call
 * whose cost is unknown (or zero, for a local model). */
const fromTrace = (
  kind: ProviderKind,
  trace: AsrTrace | LlmTrace,
): ModelCost => {
  const local =
    trace.provider === LOCAL_PROVIDER ||
    trace.provider === "apple_intelligence";
  return {
    kind,
    provider: trace.provider,
    model: trace.model ?? "",
    local,
    calls: 1,
    failed_calls: 0,
    unknown_calls: local ? 0 : 1,
    missing_price: false,
    billed_by_tokens: false,
    seconds: null,
    seconds_estimated: false,
    input_tokens: trace.usage?.input ?? null,
    cached_tokens: null,
    output_tokens: trace.usage?.output ?? null,
    total_ms: trace.ms,
    average_ms: trace.ms,
    cost_nano: 0,
  };
};

const ModelRows: React.FC<{ model: ModelCost; ms: number | null }> = ({
  model,
  ms,
}) => {
  const { t, i18n } = useTranslation();
  const { providerName, modelName } = useProviderNames();
  const { modelCost, latency } = useCostFormat();
  const numbers = useMemo(
    () => new Intl.NumberFormat(i18n.language),
    [i18n.language],
  );
  const tokens = (label: string, value: number | null) => (
    <DetailRow label={label}>
      {value === null ? t("sayso.cost.unknown") : numbers.format(value)}
    </DetailRow>
  );
  const noUsage = model.seconds === null && model.input_tokens === null;

  return (
    <div className="divide-y divide-border">
      <DetailRow label={t("sayso.history.provider")}>
        <span className="inline-flex items-center gap-1.5">
          <ProviderIcon id={model.provider} size={14} />
          {providerName(model.provider, model.kind)}
        </span>
      </DetailRow>
      {model.kind === "asr" && (
        <DetailRow label={t("sayso.history.route")}>
          <Chip tone={model.local ? "neutral" : "accent"}>
            {model.local ? t("sayso.history.local") : t("sayso.history.cloud")}
          </Chip>
        </DetailRow>
      )}
      <DetailRow label={t("sayso.history.model")}>
        {modelName(model.provider, model.model) ?? t("sayso.common.notSet")}
      </DetailRow>
      {/* A speech model billed by the second has no tokens worth showing. */}
      {model.seconds !== null && !model.billed_by_tokens ? (
        <DetailRow label={t("sayso.cost.billedSeconds")}>
          {t(
            model.seconds_estimated
              ? "sayso.cost.secondsEstimated"
              : "sayso.history.latencySeconds",
            { seconds: numbers.format(model.seconds) },
          )}
        </DetailRow>
      ) : noUsage ? (
        !model.local && (
          <DetailRow label={t("sayso.cost.usage")}>
            <span className="text-muted">
              {t("sayso.history.tokensNotReported")}
            </span>
          </DetailRow>
        )
      ) : (
        <>
          {tokens(t("sayso.history.inputTokens"), model.input_tokens)}
          {tokens(t("sayso.cost.cachedTokens"), model.cached_tokens)}
          {tokens(t("sayso.history.outputTokens"), model.output_tokens)}
        </>
      )}
      {model.calls > 1 && (
        <DetailRow label={t("sayso.cost.requests")}>
          {numbers.format(model.calls)}
        </DetailRow>
      )}
      {model.failed_calls > 0 && (
        <DetailRow label={t("sayso.cost.failedCalls")}>
          {numbers.format(model.failed_calls)}
        </DetailRow>
      )}
      {ms !== null && (
        <DetailRow label={t("sayso.history.latency")}>{latency(ms)}</DetailRow>
      )}
      <DetailRow label={t("sayso.cost.cost")}>
        {modelCost(model, 6)}
        {model.unknown_calls > 0 && model.missing_price && (
          <div className="text-[12px] text-muted">
            {t("sayso.cost.setPrice")}
          </div>
        )}
      </DetailRow>
    </div>
  );
};

export const HistoryDetailsModal: React.FC<{
  entry: HistoryEntry;
  open: boolean;
  onClose: () => void;
}> = ({ entry, open, onClose }) => {
  const { t, i18n } = useTranslation();
  const { money } = useCostFormat();
  const [bill, setBill] = useState<EntryBill | null>(null);

  // `entry` changes when a retry updates it, which adds to the bill.
  useEffect(() => {
    if (!open) return;
    let current = true;
    void commands.getEntryBill(entry.id).then((result) => {
      if (!current) return;
      if (result.status === "error") toast.error(result.error);
      else setBill(result.data);
    });
    return () => {
      current = false;
    };
  }, [open, entry]);

  const modelRows = (kind: ProviderKind, trace: AsrTrace | LlmTrace | null) => {
    const billed = bill?.models.filter((m) => m.kind === kind) ?? [];
    const models =
      billed.length > 0 || !trace ? billed : [fromTrace(kind, trace)];
    return models.map((model) => (
      <ModelRows
        key={`${model.provider}/${model.model}`}
        model={model}
        // Chunks are sent in parallel, so the time the user waited is the
        // route's own, not the sum over its calls.
        ms={
          trace?.provider === model.provider &&
          (trace.model ?? "") === model.model
            ? trace.ms
            : model.total_ms
        }
      />
    ));
  };
  const asrRows = modelRows("asr", entry.asr);
  const llmRows = modelRows("llm", entry.llm);

  const dateFormat = useMemo(
    () =>
      new Intl.DateTimeFormat(i18n.language, {
        dateStyle: "medium",
        timeStyle: "medium",
      }),
    [i18n.language],
  );

  const inserted = entry.post_processed_text;
  const showInserted =
    inserted !== null && inserted !== entry.transcription_text;

  return (
    <Modal open={open} onClose={onClose} title={t("sayso.history.details")}>
      <Block title={t("sayso.history.recognition")}>
        {asrRows.length > 0 ? (
          asrRows
        ) : (
          <Muted>{t("sayso.history.unknown")}</Muted>
        )}
      </Block>

      <Block title={t("sayso.history.textModel")}>
        {llmRows}
        {!entry.llm && (
          <Muted>
            {entry.asr
              ? t("sayso.history.noTextModelResult")
              : t("sayso.history.unknown")}
          </Muted>
        )}
      </Block>

      {bill && (
        <Block title={t("sayso.cost.title")}>
          <DetailRow label={t("sayso.cost.total")}>
            <span className="font-semibold">
              {bill.complete || bill.cost_nano > 0
                ? money(bill.cost_nano, 6)
                : t("sayso.cost.unknown")}
            </span>
            {!bill.complete && (
              <div className="text-[12px] text-muted">
                {t("sayso.cost.incomplete")}
              </div>
            )}
          </DetailRow>
        </Block>
      )}

      <Block title={t("sayso.history.content")}>
        <DetailRow label={t("sayso.history.time")}>
          {dateFormat.format(new Date(entry.timestamp * 1000))}
        </DetailRow>
        <DetailRow label={t("sayso.history.duration")}>
          {t("sayso.history.latencySeconds", {
            seconds: (entry.audio_ms / 1000).toFixed(1),
          })}
        </DetailRow>
        <div className="py-2">
          <div className="text-[13px] text-muted">
            {t("sayso.history.rawTranscript")}
          </div>
          <p className="mt-1 text-[13px] leading-relaxed whitespace-pre-wrap break-words">
            {entry.transcription_text.trim() || t("sayso.history.emptyText")}
          </p>
        </div>
        {showInserted && (
          <div className="py-2">
            <div className="text-[13px] text-muted">
              {t("sayso.history.finalText")}
            </div>
            <p className="mt-1 text-[13px] leading-relaxed whitespace-pre-wrap break-words">
              {inserted}
            </p>
          </div>
        )}
      </Block>
    </Modal>
  );
};
