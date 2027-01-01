import React, { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Plus } from "lucide-react";
import {
  commands,
  type CallKind,
  type PeakHours,
  type Price,
  type PriceRow,
  type TokenRates,
} from "@/bindings";
import { Button } from "@/components/ui/Button";
import { useSettings } from "@/hooks/useSettings";
import { hoursText, parseHours, parseYuan, yuanText } from "../cost";
import { ProviderIcon, useProviderNames } from "../ProviderIcon";
import { Row, Segmented, SelectInput, Switch, TextInput } from "../ui";

type Unit = "second" | "hour" | "tokens";
type RateText = Record<keyof TokenRates, string>;

const SECONDS_PER_HOUR = 3600;
const RATE_KEYS = ["input", "cached", "output"] as const;
const EMPTY_RATES: RateText = { input: "", cached: "", output: "" };
/** DeepSeek's hours, as `PeakHours::DEEPSEEK` in billing.rs. */
const DEFAULT_PEAK_HOURS: PeakHours = {
  hours: parseHours("9-12, 14-18") ?? 0,
  weekdays_only: true,
};
const ASR_VENDORS = ["dashscope", "glm", "stepfun"];

const ratesToText = (rates: TokenRates): RateText => ({
  input: yuanText(rates.input),
  cached: yuanText(rates.cached),
  output: yuanText(rates.output),
});

/** An empty cached price means "no discount": same as the input price. */
const textToRates = (text: RateText): TokenRates | null => {
  const input = parseYuan(text.input);
  const cached = text.cached.trim() === "" ? input : parseYuan(text.cached);
  const output = parseYuan(text.output);
  if (input === null || cached === null || output === null) return null;
  return { input, cached, output };
};

const PriceEditor: React.FC<{
  row: PriceRow;
  onSave: (price: Price) => Promise<void>;
  onCancel: () => void;
}> = ({ row, onSave, onCancel }) => {
  const { t } = useTranslation();
  const { price } = row;
  const [unit, setUnit] = useState<Unit>(
    price
      ? price.unit === "tokens"
        ? "tokens"
        : "hour"
      : row.kind === "asr"
        ? "second"
        : "tokens",
  );
  const [duration, setDuration] = useState(
    price?.unit === "duration" ? yuanText(price.per_hour) : "",
  );
  const [rates, setRates] = useState<RateText>(
    price?.unit === "tokens" ? ratesToText(price.rates) : EMPTY_RATES,
  );
  const savedPeak = price?.unit === "tokens" ? price.peak : null;
  const savedHours =
    (price?.unit === "tokens" && price.peak_hours) || DEFAULT_PEAK_HOURS;
  const [hasPeak, setHasPeak] = useState(savedPeak !== null);
  const [peak, setPeak] = useState<RateText>(
    savedPeak ? ratesToText(savedPeak) : EMPTY_RATES,
  );
  const [hours, setHours] = useState(hoursText(savedHours.hours));
  const [weekdaysOnly, setWeekdaysOnly] = useState(savedHours.weekdays_only);
  const [saving, setSaving] = useState(false);
  // A built-in model keeps the unit its vendor bills by.
  const units: Unit[] = !row.built_in
    ? ["second", "hour", "tokens"]
    : row.built_in.unit === "tokens"
      ? ["tokens"]
      : ["second", "hour"];

  /** The price as typed, or the message that says what is wrong with it. */
  const build = (): Price | string => {
    if (unit === "tokens") {
      const flat = textToRates(rates);
      const high = hasPeak ? textToRates(peak) : null;
      if (!flat || (hasPeak && !high)) return t("sayso.prices.invalid");
      const mask = hasPeak ? parseHours(hours) : DEFAULT_PEAK_HOURS.hours;
      if (mask === null) return t("sayso.prices.invalidHours");
      return {
        unit: "tokens",
        rates: flat,
        peak: high,
        peak_hours: { hours: mask, weekdays_only: weekdaysOnly },
      };
    }
    const nano = parseYuan(duration);
    if (nano === null) return t("sayso.prices.invalid");
    return {
      unit: "duration",
      per_hour: unit === "second" ? nano * SECONDS_PER_HOUR : nano,
    };
  };

  const save = async () => {
    const built = build();
    if (typeof built === "string") {
      toast.error(built);
      return;
    }
    setSaving(true);
    await onSave(built);
    setSaving(false);
  };

  const rateFields = (
    title: string | null,
    values: RateText,
    onChange: (next: RateText) => void,
  ) => (
    <div>
      {title && <div className="pb-1.5 text-[12px] text-muted">{title}</div>}
      <div className="grid grid-cols-3 gap-2">
        {RATE_KEYS.map((key) => (
          <label key={key} className="min-w-0 text-[12px] text-muted">
            {t(`sayso.prices.${key}`)}
            <TextInput
              inputMode="decimal"
              className="mt-1 w-full"
              value={values[key]}
              aria-label={[title, t(`sayso.prices.${key}`)]
                .filter(Boolean)
                .join(" ")}
              placeholder={
                key === "cached" ? t("sayso.prices.sameAsInput") : undefined
              }
              onChange={(e) => onChange({ ...values, [key]: e.target.value })}
            />
          </label>
        ))}
      </div>
    </div>
  );

  return (
    <div className="flex flex-col gap-3">
      {units.length > 1 && (
        <div className="self-start">
          <Segmented<Unit>
            value={unit}
            onChange={setUnit}
            options={units.map((value) => ({
              value,
              label: t(`sayso.prices.units.${value}`),
            }))}
          />
        </div>
      )}
      {unit === "tokens" ? (
        <>
          {rateFields(
            hasPeak ? t("sayso.prices.offPeak") : null,
            rates,
            setRates,
          )}
          <label className="flex items-center gap-2 text-[13px]">
            <Switch
              checked={hasPeak}
              onChange={setHasPeak}
              label={t("sayso.prices.hasPeak")}
            />
            {t("sayso.prices.hasPeak")}
          </label>
          {hasPeak && (
            <>
              {rateFields(t("sayso.prices.peak"), peak, setPeak)}
              <div className="flex flex-wrap items-end gap-x-4 gap-y-2">
                <label className="text-[12px] text-muted">
                  {t("sayso.prices.peakHours")}
                  <TextInput
                    className="mt-1 block w-48"
                    value={hours}
                    onChange={(e) => setHours(e.target.value)}
                  />
                </label>
                <label className="flex h-9 items-center gap-2 text-[13px]">
                  <Switch
                    checked={weekdaysOnly}
                    onChange={setWeekdaysOnly}
                    label={t("sayso.prices.weekdaysOnly")}
                  />
                  {t("sayso.prices.weekdaysOnly")}
                </label>
              </div>
              <p className="text-[12px] text-muted">
                {t("sayso.prices.peakHint")}
              </p>
            </>
          )}
        </>
      ) : (
        <TextInput
          inputMode="decimal"
          className="w-40"
          value={duration}
          aria-label={t(`sayso.prices.units.${unit}`)}
          onChange={(e) => setDuration(e.target.value)}
        />
      )}
      <div className="flex gap-2">
        <Button size="sm" disabled={saving} onClick={() => void save()}>
          {t("sayso.common.save")}
        </Button>
        <Button variant="secondary" size="sm" onClick={onCancel}>
          {t("sayso.common.cancel")}
        </Button>
      </div>
    </div>
  );
};

/** Price a model that is not in the list yet. */
const AddModel: React.FC<{
  taken: (provider: string, model: string) => boolean;
  onSave: (row: PriceRow, price: Price) => Promise<void>;
  onCancel: () => void;
}> = ({ taken, onSave, onCancel }) => {
  const { t } = useTranslation();
  const { settings } = useSettings();
  const { providerName } = useProviderNames();
  const [kind, setKind] = useState<CallKind>("llm");
  const textProviders = (settings?.post_process_providers ?? [])
    .map((p) => p.id)
    .filter((id) => id !== "apple_intelligence");
  const providers = kind === "asr" ? ASR_VENDORS : textProviders;
  const [chosen, setChosen] = useState(settings?.post_process_provider_id);
  const provider =
    chosen && providers.includes(chosen) ? chosen : (providers[0] ?? "");
  const [model, setModel] = useState("");

  const row: PriceRow = {
    kind,
    provider,
    model: model.trim(),
    price: null,
    built_in: null,
    edited: false,
  };

  const save = async (price: Price) => {
    if (!row.model) toast.error(t("sayso.prices.modelRequired"));
    else if (taken(provider, row.model)) toast.error(t("sayso.prices.exists"));
    else await onSave(row, price);
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="self-start">
        <Segmented<CallKind>
          value={kind}
          onChange={setKind}
          options={[
            { value: "llm", label: t("sayso.models.text.title") },
            { value: "asr", label: t("sayso.models.asr.title") },
          ]}
        />
      </div>
      <div className="grid grid-cols-2 gap-2">
        <label className="min-w-0 text-[12px] text-muted">
          {t("sayso.history.provider")}
          <SelectInput
            className="mt-1 w-full"
            value={provider}
            onChange={(e) => setChosen(e.target.value)}
          >
            {providers.map((id) => (
              <option key={id} value={id}>
                {providerName(id, kind)}
              </option>
            ))}
          </SelectInput>
        </label>
        <label className="min-w-0 text-[12px] text-muted">
          {t("sayso.prices.modelName")}
          <TextInput
            className="mt-1 w-full"
            autoCorrect="off"
            autoCapitalize="off"
            spellCheck={false}
            value={model}
            onChange={(e) => setModel(e.target.value)}
          />
        </label>
      </div>
      <p className="text-[12px] text-muted">{t("sayso.prices.modelHint")}</p>
      {/* Speech and text models start with a different unit. */}
      <PriceEditor key={kind} row={row} onSave={save} onCancel={onCancel} />
    </div>
  );
};

/** The price list: built-in models, models in use, and ones the user added. */
export const ModelPrices: React.FC = () => {
  const { t } = useTranslation();
  const { providerName } = useProviderNames();
  const [rows, setRows] = useState<PriceRow[]>([]);
  const [editing, setEditing] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);

  const load = useCallback(async () => {
    const result = await commands.getModelPrices();
    if (result.status === "error") toast.error(result.error);
    else setRows(result.data);
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const change = async (row: PriceRow, price: Price | null) => {
    const result = await commands.setModelPrice(
      row.kind,
      row.provider,
      row.model,
      price,
    );
    if (result.status === "error") {
      toast.error(result.error);
      return;
    }
    setEditing(null);
    setAdding(false);
    await load();
  };

  const describe = (price: Price | null) => {
    if (!price) return t("sayso.prices.notSet");
    if (price.unit === "duration") {
      const perHour = t("sayso.prices.perHour", {
        price: yuanText(price.per_hour),
      });
      // Vendors quote either unit, so show both when the second one is exact.
      return price.per_hour % SECONDS_PER_HOUR === 0
        ? `${perHour} · ${t("sayso.prices.perSecond", {
            price: yuanText(price.per_hour / SECONDS_PER_HOUR),
          })}`
        : perHour;
    }
    const rates = (r: TokenRates) =>
      t("sayso.prices.perMillion", ratesToText(r));
    const hours = price.peak_hours ?? DEFAULT_PEAK_HOURS;
    return price.peak ? (
      <>
        {t("sayso.prices.offPeak")} {rates(price.rates)}
        <br />
        {t("sayso.prices.peak")} {rates(price.peak)}
        <br />
        {t(
          hours.weekdays_only
            ? "sayso.prices.peakWeekdays"
            : "sayso.prices.peakDaily",
          { hours: hoursText(hours.hours) },
        )}
      </>
    ) : (
      rates(price.rates)
    );
  };

  return (
    <>
      {rows.map((row) => {
        const key = `${row.provider}/${row.model}`;
        const open = editing === key;
        return (
          <Row
            key={key}
            stacked={open}
            title={
              <span className="inline-flex flex-wrap items-center gap-1.5">
                <ProviderIcon id={row.provider} size={14} />
                {providerName(row.provider, row.kind)} · {row.model}
              </span>
            }
            description={describe(row.price)}
          >
            {open ? (
              <PriceEditor
                row={row}
                onSave={(price) => change(row, price)}
                onCancel={() => setEditing(null)}
              />
            ) : (
              <div className="flex gap-2">
                {row.edited && (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => void change(row, null)}
                  >
                    {row.built_in
                      ? t("sayso.prices.restore")
                      : t("sayso.prices.clear")}
                  </Button>
                )}
                <Button
                  variant="secondary"
                  size="sm"
                  aria-label={`${t("sayso.prices.edit")} ${row.model}`}
                  onClick={() => setEditing(key)}
                >
                  {t("sayso.prices.edit")}
                </Button>
              </div>
            )}
          </Row>
        );
      })}
      {adding ? (
        <Row title={t("sayso.prices.add")} stacked>
          <AddModel
            taken={(provider, model) =>
              rows.some((r) => r.provider === provider && r.model === model)
            }
            onSave={change}
            onCancel={() => setAdding(false)}
          />
        </Row>
      ) : (
        <div className="py-4">
          <Button variant="secondary" size="sm" onClick={() => setAdding(true)}>
            <Plus size={14} />
            {t("sayso.prices.add")}
          </Button>
        </div>
      )}
    </>
  );
};
