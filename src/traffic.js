import { t, locale } from "./locale.js";
export function size(b) {
  if (b == null || !Number.isFinite(Number(b))) return "—";
  b = Number(b);
  const decimal = n => n.toLocaleString(locale(), { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  return b < 1024 ? b + t("b") : b < 1048576 ? decimal(b / 1024) + t("kb") : decimal(b / 1048576) + t("mb");
}

export function handshake(status) {
  const value = status?.handshake;
  if (typeof value !== "number" && !(typeof value === "string" && value.trim())) return null;
  const seconds = Number(value);
  return Number.isFinite(seconds) && seconds >= 0 ? seconds : null;
}
