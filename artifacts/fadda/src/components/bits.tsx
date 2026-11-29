import type { ReactNode } from "react";
import { RotateCw } from "lucide-react";
import { cn } from "@/lib/utils";
import { tierMeta, type Tier } from "@/lib/fmt";

export function Ltr({ children, className }: { children: ReactNode; className?: string }) {
  return <span dir="ltr" className={cn("ltr", className)}>{children}</span>;
}

export function TierBadge({ tier }: { tier: Tier }) {
  const m = tierMeta[tier];
  return <span className={cn("inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-xs font-medium", m.cls)}>{m.ar}</span>;
}

export function Card({ children, className }: { children: ReactNode; className?: string }) {
  return <section className={cn("overflow-hidden rounded-2xl border border-card-border bg-card shadow-[0_1px_2px_rgba(0,0,0,0.04),0_1px_8px_rgba(0,0,0,0.03)] dark:shadow-none", className)}>{children}</section>;
}

export function SkeletonRows({ n = 5 }: { n?: number }) {
  return (
    <div className="divide-y divide-border" aria-hidden>
      {Array.from({ length: n }).map((_, i) => (
        <div key={i} className="flex h-12 items-center gap-3 px-4">
          <div className="size-8 shrink-0 animate-pulse rounded-lg bg-muted" />
          <div className="h-3 w-2/5 animate-pulse rounded bg-muted" />
        </div>
      ))}
    </div>
  );
}

export function ErrorState({ onRetry }: { onRetry?: () => void }) {
  return (
    <div className="flex items-center justify-center gap-3 py-10 text-sm text-muted-foreground">
      تعذّر التحميل
      {onRetry && (
        <button data-testid="button-retry" onClick={onRetry} className="inline-flex items-center gap-1 text-primary hover:underline">
          <RotateCw className="size-3.5" /> إعادة
        </button>
      )}
    </div>
  );
}

export function EmptyState({ icon, title, children }: { icon: ReactNode; title: string; children?: ReactNode }) {
  return (
    <div className="flex flex-col items-center gap-3 py-14 text-sm text-muted-foreground">
      <span className="text-muted-foreground/60">{icon}</span>
      {title}
      {children}
    </div>
  );
}

export const btnPrimary = "inline-flex items-center justify-center gap-1.5 rounded-full bg-primary px-4 h-8 shadow-sm text-sm font-medium text-primary-foreground transition hover:brightness-110 active:scale-[0.98] disabled:opacity-50 disabled:pointer-events-none";
export const btnGhost = "inline-flex items-center justify-center gap-1.5 rounded-full border border-border bg-card px-3.5 h-8 shadow-sm text-sm text-foreground/80 transition hover:bg-secondary active:scale-[0.98] disabled:opacity-50 disabled:pointer-events-none";
export const btnRow = "inline-flex items-center gap-1 rounded-full bg-secondary px-3 h-6 text-xs font-medium text-primary transition hover:bg-primary hover:text-white active:scale-95 disabled:opacity-40";
export const btnDel = "inline-flex items-center gap-1 rounded-full bg-secondary px-3 h-6 text-xs font-medium text-protected transition hover:bg-protected hover:text-white active:scale-95 disabled:opacity-40";
export const iconBtn = "grid size-7 place-items-center rounded-md text-muted-foreground transition hover:bg-secondary hover:text-foreground";

export function IconTile({ children, hue }: { children: ReactNode; hue: number }) {
  return <span className="grid size-7 shrink-0 place-items-center rounded-[7px] text-white shadow-sm" style={{ background: `linear-gradient(180deg, hsl(${hue} 80% 62%), hsl(${hue} 75% 50%))` }}>{children}</span>;
}
