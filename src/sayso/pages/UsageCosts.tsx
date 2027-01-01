import React, { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Coins } from "lucide-react";
import {
  commands,
  events,
  type BillingSummary,
  type CostTotal,
} from "@/bindings";
import { useCostFormat } from "../cost";
import { ProviderIcon, useProviderNames } from "../ProviderIcon";
import { Row, Section } from "../ui";

/** What the cloud models cost, over every mode. */
export const UsageCosts: React.FC<{ weekStart: Date }> = ({ weekStart }) => {
  const { t, i18n } = useTranslation();
  const { providerName, modelName } = useProviderNames();
  const { money, modelCost, latency } = useCostFormat();
  const [summary, setSummary] = useState<BillingSummary | null>(null);
  const since = weekStart.getTime() / 1000;

  const load = useCallback(async () => {
    const result = await commands.getBillingSummary(since);
    if (result.status === "error") toast.error(result.error);
    else setSummary(result.data);
  }, [since]);

  useEffect(() => {
    void load();
    const listeners = [
      events.historyUpdatePayload.listen(({ payload }) => {
        if (payload.action === "added" || payload.action === "updated") {
          void load();
        }
      }),
      // Calls with no history entry: cancelled, or a connection test.
      events.billingChangedEvent.listen(() => void load()),
    ];
    return () => listeners.forEach((l) => void l.then((stop) => stop()));
  }, [load]);

  const dateFormat = useMemo(
    () => new Intl.DateTimeFormat(i18n.language, { dateStyle: "medium" }),
    [i18n.language],
  );

  if (!summary) return null;

  const total = (label: string, value: CostTotal) => (
    <div>
      <div className="text-[12px] text-muted">{label}</div>
      <div className="mt-1 text-[20px] leading-7 font-bold tabular-nums tracking-tight">
        {money(value.cost_nano, 4)}
      </div>
      {value.unknown_calls > 0 && (
        <div className="text-[12px] text-muted">
          {t("sayso.cost.incomplete")}
        </div>
      )}
    </div>
  );

  return (
    <Section
      icon={<Coins size={20} />}
      title={t("sayso.cost.title")}
      description={
        summary.since === null
          ? t("sayso.cost.none")
          : t("sayso.cost.description", {
              date: dateFormat.format(new Date(summary.since * 1000)),
            })
      }
    >
      <div className="grid grid-cols-3 gap-3 py-4">
        {total(t("sayso.cost.week"), summary.week)}
        {total(t("sayso.cost.all"), summary.all)}
        <div>
          <div className="text-[12px] text-muted">
            {t("sayso.cost.unknownCalls")}
          </div>
          <div className="mt-1 text-[20px] leading-7 font-bold tabular-nums tracking-tight">
            {summary.all.unknown_calls}
          </div>
        </div>
      </div>
      {summary.models.map((model) => (
        <Row
          key={`${model.kind}/${model.provider}/${model.model}/${model.local}`}
          title={
            <span className="inline-flex flex-wrap items-center gap-1.5">
              <ProviderIcon id={model.provider} size={14} />
              {providerName(model.provider, model.kind)}
              {model.model && ` · ${modelName(model.provider, model.model)}`}
            </span>
          }
          description={[
            t("sayso.cost.calls", { count: model.calls }),
            model.average_ms !== null &&
              t("sayso.cost.averageLatency", {
                latency: latency(model.average_ms),
              }),
            model.unknown_calls > 0 &&
              t(
                model.missing_price
                  ? "sayso.cost.noPrice"
                  : "sayso.cost.noUsage",
                { count: model.unknown_calls },
              ),
          ]
            .filter(Boolean)
            .join(" · ")}
        >
          <span className="text-[14px] font-semibold tabular-nums">
            {modelCost(model, 4)}
          </span>
        </Row>
      ))}
    </Section>
  );
};
