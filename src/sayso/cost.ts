import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { ModelCost } from "@/bindings";

/** Amounts are stored as whole nano-yuan; 1 CNY = 1e9. */
const NANO = 1_000_000_000;
/** Same cap as `Price::is_valid` in billing.rs. */
const MAX_PRICE_NANO = 1_000_000 * NANO;

/** Parse a price typed in yuan, exactly; `null` when it is not a price. */
export const parseYuan = (text: string): number | null => {
  const match = /^(\d{1,7})(?:\.(\d{1,9}))?$/.exec(text.trim());
  if (!match) return null;
  const nano =
    Number(match[1]) * NANO + Number((match[2] ?? "").padEnd(9, "0"));
  return nano <= MAX_PRICE_NANO ? nano : null;
};

/** The exact decimal text of a nano-yuan amount, for prices and inputs. */
export const yuanText = (nano: number): string => {
  const fraction = String(nano % NANO)
    .padStart(9, "0")
    .replace(/0+$/, "");
  return `${Math.floor(nano / NANO)}${fraction && `.${fraction}`}`;
};

/** Parse peak hours such as "9-12, 14-18" or "8-2" (past midnight) into the
 * bit mask of `PeakHours.hours`; `null` when it is not a list of hours. */
export const parseHours = (text: string): number | null => {
  const parts = text.split(/[,，、;；]/).map((part) => part.trim());
  let mask = 0;
  for (const part of parts) {
    const match = /^(\d{1,2})(?::00)?\s*[-–—~～至]\s*(\d{1,2})(?::00)?$/.exec(
      part,
    );
    if (!match) return null;
    const [start, end] = [Number(match[1]), Number(match[2])];
    if (start > 23 || end > 24 || start === end) return null;
    const length = (end - start + 24) % 24 || 24;
    for (let i = 0; i < length; i += 1) mask |= 1 << (start + i) % 24;
  }
  return mask;
};

/** The inverse of `parseHours`. */
export const hoursText = (mask: number): string => {
  const on = (hour: number) => (mask & (1 << (hour + 24) % 24)) !== 0;
  const hours = Array.from({ length: 24 }, (_, hour) => hour);
  if (hours.every(on)) return "0-24";
  return hours
    .filter((hour) => on(hour) && !on(hour - 1))
    .map((start) => {
      let end = start + 1;
      while (on(end)) end += 1;
      return `${start}-${end > 24 ? end - 24 : end}`;
    })
    .join(", ");
};

/** Formatters for costs; `digits` is the most decimals shown. */
export const useCostFormat = () => {
  const { t, i18n } = useTranslation();
  const formats = useMemo(() => {
    const build = (digits: number) =>
      new Intl.NumberFormat(i18n.language, {
        minimumFractionDigits: 2,
        maximumFractionDigits: digits,
      });
    return { 4: build(4), 6: build(6) };
  }, [i18n.language]);

  const money = useCallback(
    (nano: number, digits: 4 | 6) => {
      const smallest = 10 ** -digits;
      const yuan = nano / NANO;
      return yuan > 0 && yuan < smallest
        ? `< ¥${smallest.toFixed(digits)}`
        : `¥${formats[digits].format(yuan)}`;
    },
    [formats],
  );

  /** One model's cost, or "unknown" when none of its calls has one. */
  const modelCost = useCallback(
    (model: ModelCost, digits: 4 | 6) =>
      model.unknown_calls === model.calls
        ? t("sayso.cost.unknown")
        : money(model.cost_nano, digits),
    [money, t],
  );

  const latency = useCallback(
    (ms: number) =>
      ms < 1000
        ? t("sayso.history.latencyMs", {
            ms: new Intl.NumberFormat(i18n.language).format(ms),
          })
        : t("sayso.history.latencySeconds", {
            seconds: (ms / 1000).toFixed(2),
          }),
    [t, i18n.language],
  );

  return { money, modelCost, latency };
};
