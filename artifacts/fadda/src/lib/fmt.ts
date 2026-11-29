import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";

export function bytes(n: number | undefined | null, d = 1): string {
  const v = Number(n ?? 0);
  if (!v) return "0 B";
  const u = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.min(u.length - 1, Math.floor(Math.log(Math.abs(v)) / Math.log(1024)));
  return `${(v / Math.pow(1024, i)).toFixed(i === 0 ? 0 : d)} ${u[i]}`;
}

export function num(n: number | undefined | null) {
  return Number(n ?? 0).toLocaleString("en-US");
}

export function ms(n: number | undefined | null) {
  const v = Number(n ?? 0);
  return v < 1000 ? `${Math.round(v)} ms` : `${(v / 1000).toFixed(2)} s`;
}

export function dateAr(s: string | undefined | null) {
  if (!s) return "—";
  try {
    return new Date(s).toLocaleString("ar-EG", { dateStyle: "medium", timeStyle: "short" });
  } catch {
    return s;
  }
}

export function relAr(s: string) {
  const diff = (Date.now() - new Date(s).getTime()) / 1000;
  if (diff < 60) return "الآن";
  if (diff < 3600) return `قبل ${Math.floor(diff / 60)} د`;
  if (diff < 86400) return `قبل ${Math.floor(diff / 3600)} س`;
  return `قبل ${Math.floor(diff / 86400)} يوم`;
}

export type Tier = "SAFE" | "REVIEW" | "PROTECTED" | "NORMAL";
export const tierMeta: Record<Tier, { ar: string; cls: string; dot: string; bar: string }> = {
  SAFE: { ar: "آمن", cls: "text-safe bg-safe/12", dot: "bg-safe", bar: "hsl(var(--safe))" },
  REVIEW: { ar: "مراجعة", cls: "text-review bg-review/12", dot: "bg-review", bar: "hsl(var(--review))" },
  PROTECTED: { ar: "محمي", cls: "text-protected bg-protected/12", dot: "bg-protected", bar: "hsl(var(--protected))" },
  NORMAL: { ar: "عادي", cls: "text-muted-foreground bg-muted", dot: "bg-muted-foreground", bar: "hsl(var(--accent))" },
};

export function useInvalidateAll() {
  const qc = useQueryClient();
  return useCallback(() => qc.invalidateQueries(), [qc]);
}
