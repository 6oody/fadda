import { useMemo, useState } from "react";
import { Trash2, Undo2, Lock, Loader2, CheckCircle2, Sparkles, Globe, FileClock, Package, HardDrive, ChevronDown } from "lucide-react";
import {
  useGetLatestAnalysis,
  getGetLatestAnalysisQueryKey,
  useRunSmartAnalyze,
  useDeleteSingleItem,
  useDeleteBatchItems,
  useRestoreLastCleanup,
  type CleanupItem,
} from "@workspace/api-client-react";
import { useToast } from "@/hooks/use-toast";
import { ToastAction } from "@/components/ui/toast";
import { cn } from "@/lib/utils";
import { bytes, useInvalidateAll } from "@/lib/fmt";
import { useDrive } from "@/components/shell";
import { Card, EmptyState, IconTile, Ltr, SkeletonRows, TierBadge, btnDel, btnGhost, btnPrimary } from "@/components/bits";

function iconFor(it: CleanupItem) {
  const k = (it.categoryId + " " + it.name).toLowerCase();
  if (/chrome|edge|firefox|browser|كاش/.test(k)) return { I: Globe, h: 211 };
  if (/temp|log|مؤقت/.test(k)) return { I: FileClock, h: 35 };
  if (/update|installer|تحديث/.test(k)) return { I: Package, h: 265 };
  return { I: HardDrive, h: 200 };
}

type Filter = "ALL" | "SAFE" | "REVIEW" | "PROTECTED";
const filters: [Filter, string][] = [["ALL", "الكل"], ["SAFE", "آمن"], ["REVIEW", "مراجعة"], ["PROTECTED", "محمي"]];

function quarantineToastCopy(movedCount: number, skippedCount: number) {
  return {
    title: movedCount > 0 ? `اتنقل ${movedCount} عنصر للحجر` : "ما اتنقلش أي عنصر للحجر",
    ...(skippedCount > 0 ? { description: `لم يُنقل ${skippedCount} عنصر` } : {}),
  };
}

export default function Cleaner() {
  const { drive } = useDrive();
  const [filter, setFilter] = useState<Filter>("ALL");
  const [gone, setGone] = useState<Set<string>>(new Set());
  const [canUndo, setCanUndo] = useState(false);
  const [openId, setOpenId] = useState<string | null>(null);
  const { toast } = useToast();
  const invalidate = useInvalidateAll();

  const params = { driveLetter: drive };
  const analysis = useGetLatestAnalysis(params, { query: { queryKey: getGetLatestAnalysisQueryKey(params), retry: false } });
  const analyze = useRunSmartAnalyze();
  const del = useDeleteSingleItem();
  const batch = useDeleteBatchItems();
  const undo = useRestoreLastCleanup();

  const doUndo = () =>
    undo.mutate(undefined, {
      onSuccess: (r) => { setGone(new Set()); setCanUndo(false); invalidate(); toast({ title: `استُرجع ${bytes(r.restoredBytes)}` }); },
      onError: () => toast({ title: "لا يوجد ما يُسترجع", variant: "destructive" }),
    });
  const undoAction = <ToastAction altText="تراجع" onClick={doUndo}>تراجع</ToastAction>;

  const runAnalyze = () =>
    analyze.mutate({ data: { driveLetter: drive } }, {
      onSuccess: () => { setGone(new Set()); invalidate(); },
      onError: () => toast({ title: "فشل التحليل", variant: "destructive" }),
    });

  const deleteOne = (it: CleanupItem) => {
    setGone((g) => new Set(g).add(it.id));
    del.mutate({ data: { itemId: it.id, bypassQuarantine: false } }, {
      onSuccess: (r) => { setCanUndo(true); invalidate(); toast({ ...quarantineToastCopy(r.deletedCount, r.skippedCount), action: undoAction }); },
      onError: () => {
        setGone((g) => { const n = new Set(g); n.delete(it.id); return n; });
        toast({ title: "تعذّر الحذف", variant: "destructive" });
      },
    });
  };

  const deleteAllSafe = () =>
    batch.mutate({ data: { allSafe: true, driveLetter: drive } }, {
      onSuccess: (r) => { setCanUndo(true); invalidate(); toast({ ...quarantineToastCopy(r.deletedCount, r.skippedCount), action: undoAction }); },
      onError: () => toast({ title: "تعذّر المسح", variant: "destructive" }),
    });

  const a = analysis.data;
  const items = useMemo(() => (a?.items ?? []).filter((i) => !i.isDeleted && !gone.has(i.id)), [a, gone]);
  const shown = filter === "ALL" ? items : items.filter((i) => i.tier === filter);
  const safeLeft = items.filter((i) => i.tier === "SAFE").reduce((s, i) => s + i.sizeBytes, 0);

  return (
    <>
      <Card className="relative">
        {analyze.isPending && <div className="scan-sweep absolute inset-y-0 w-1/3 bg-gradient-to-l from-transparent via-primary/[0.07] to-transparent" />}
        <div className="relative flex flex-col items-center gap-3 px-6 py-8 text-center">
          <div>
            <div className="text-xs text-muted-foreground">حجم العناصر المرشحة للحجر · مش تقدير للمساحة اللي هتتحرر</div>
            <Ltr className="block text-5xl font-semibold tracking-tight">{a ? bytes(safeLeft) : "—"}</Ltr>
          </div>
          <div className="mt-1 flex items-center gap-2">
            {canUndo && (
              <button data-testid="button-undo" onClick={doUndo} disabled={undo.isPending} className={btnGhost}>
                <Undo2 className="size-4" /> تراجع
              </button>
            )}
            <button data-testid="button-analyze" onClick={runAnalyze} disabled={analyze.isPending} className={btnGhost}>
              {analyze.isPending ? <Loader2 className="size-4 animate-spin" /> : <Sparkles className="size-4" />} حلّل
            </button>
            <button data-testid="button-clean-all-safe" onClick={deleteAllSafe} disabled={batch.isPending || safeLeft === 0} className={btnPrimary}>
              {batch.isPending ? <Loader2 className="size-4 animate-spin" /> : <Trash2 className="size-4" />} امسح الآمن
            </button>
          </div>
        </div>
      </Card>

      <Card>
        <div className="flex justify-center border-b border-border px-3 py-2.5"><div className="flex rounded-lg bg-secondary p-0.5">
          {filters.map(([k, l]) => (
            <button key={k} data-testid={`button-filter-${k}`} onClick={() => setFilter(k)}
              className={cn("rounded-md px-3 py-0.5 text-xs transition", filter === k ? "bg-card font-medium text-foreground shadow-sm dark:bg-[hsl(240_4%_30%)]" : "text-muted-foreground hover:text-foreground")}>
              {l}
            </button>
          ))}
        </div></div>
        {analysis.isLoading ? <SkeletonRows n={7} /> : !a ? (
          <EmptyState icon={<Sparkles className="size-6" />} title="لم يُحلَّل بعد">
            <button data-testid="button-analyze-empty" onClick={runAnalyze} className={btnPrimary}>حلّل</button>
          </EmptyState>
        ) : shown.length === 0 ? (
          <EmptyState icon={<CheckCircle2 className="size-6" />} title="نظيف" />
        ) : (
          <ul className="divide-y divide-border [&>li]:border-border">
            {shown.map((it) => {
              const { I, h } = iconFor(it);
              const open = openId === it.id;
              return (
                <li key={it.id} data-testid={`row-item-${it.id}`} className="ms-14">
                  <div className="-ms-14 flex h-12 items-center gap-3 ps-4 pe-4">
                    <IconTile hue={h}><I className="size-4" /></IconTile>
                    <button data-testid={`button-expand-${it.id}`} onClick={() => setOpenId(open ? null : it.id)} className="flex min-w-0 flex-1 items-center gap-1.5 text-right">
                      <span className="truncate text-[13px]">{it.name}</span>
                      <ChevronDown className={cn("size-3.5 shrink-0 text-muted-foreground/60 transition", open && "rotate-180")} />
                    </button>
                    <TierBadge tier={it.tier} />
                    <Ltr className="w-20 text-left text-[13px] text-muted-foreground">{bytes(it.sizeBytes)}</Ltr>
                    <div className="flex w-14 justify-end">
                      {it.tier === "PROTECTED" ? (
                        <Lock className="me-3 size-3.5 text-muted-foreground" />
                      ) : (
                        <button data-testid={`button-delete-${it.id}`} onClick={() => deleteOne(it)} className={btnDel}>امسح</button>
                      )}
                    </div>
                  </div>
                  {open && (
                    <div className="rise -ms-14 space-y-1 pb-3 pe-4 ps-[60px]">
                      <div className="text-xs text-muted-foreground">{it.reasonAr}</div>
                      <div dir="ltr" className="ltr break-all text-left text-[11px] text-muted-foreground/80">{it.path}</div>
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </Card>
    </>
  );
}
