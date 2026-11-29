import { useState } from "react";
import { Undo2, Loader2, Archive, History } from "lucide-react";
import { useListQuarantine, useListActivity, useRestoreQuarantineItem, useRestoreLastCleanup } from "@workspace/api-client-react";
import { useToast } from "@/hooks/use-toast";
import { cn } from "@/lib/utils";
import { bytes, relAr, useInvalidateAll } from "@/lib/fmt";
import { Card, EmptyState, ErrorState, Ltr, SkeletonRows, btnGhost, btnRow } from "@/components/bits";

export default function Quarantine() {
  const qz = useListQuarantine();
  const act = useListActivity();
  const restore = useRestoreQuarantineItem();
  const undo = useRestoreLastCleanup();
  const { toast } = useToast();
  const invalidate = useInvalidateAll();
  const [tab, setTab] = useState<"q" | "log">("q");
  const entries = (qz.data?.entries ?? []).filter((e) => !e.restored);

  return (
    <>
      <div className="flex flex-wrap items-center gap-3">
        <div className="flex rounded-lg bg-black/[0.05] p-0.5 dark:bg-white/[0.07]">
          {([["q", "الحجر"], ["log", "السجل"]] as const).map(([k, l]) => (
            <button key={k} data-testid={`button-tab-${k}`} onClick={() => setTab(k)} className={cn("rounded-md px-3.5 py-1 text-[13px]", tab === k ? "bg-card font-medium shadow-sm dark:bg-[hsl(240_4%_30%)]" : "text-muted-foreground")}>{l}</button>
          ))}
        </div>
        <span className="text-xs text-muted-foreground">
          حُرّر <Ltr className="text-foreground">{bytes(act.data?.lifetimeFreedBytes)}</Ltr> · نُقل <Ltr className="text-foreground">{bytes(act.data?.lifetimeMovedBytes)}</Ltr>
        </span>
        <button data-testid="button-undo-last-cleanup" disabled={undo.isPending} className={`${btnGhost} ms-auto`}
          onClick={() => undo.mutate(undefined, { onSuccess: (r) => { invalidate(); toast({ title: `استُرجع ${bytes(r.restoredBytes)}` }); }, onError: () => toast({ title: "لا يوجد ما يُسترجع", variant: "destructive" }) })}>
          {undo.isPending ? <Loader2 className="size-4 animate-spin" /> : <Undo2 className="size-4" />} تراجع عن آخر تنظيف
        </button>
      </div>

      <Card>
        {tab === "q" ? (
          qz.isLoading ? <SkeletonRows /> : qz.isError ? <ErrorState onRetry={() => qz.refetch()} /> : !entries.length ? (
            <EmptyState icon={<Archive className="size-6" />} title="الحجر فارغ" />
          ) : (
            <ul className="divide-y divide-border">
              {entries.map((e) => (
                <li key={e.id} data-testid={`row-quarantine-${e.id}`} className="flex h-12 items-center gap-3 px-4 hover:bg-secondary/50">
                  <span className="min-w-0 flex-1 truncate text-sm" title={e.originalPath}>{e.name}</span>
                  <span className="text-xs text-muted-foreground">{relAr(e.deletedAt)}</span>
                  <Ltr className="w-20 text-left text-sm text-foreground/80">{bytes(e.sizeBytes)}</Ltr>
                  <button data-testid={`button-restore-${e.id}`} disabled={restore.isPending} className={btnRow}
                    onClick={() => restore.mutate({ id: e.id }, { onSuccess: () => { invalidate(); toast({ title: "استُرجع" }); }, onError: () => toast({ title: "تعذّر", variant: "destructive" }) })}>
                    {restore.isPending && restore.variables?.id === e.id && <Loader2 className="size-3 animate-spin" />} استرجع
                  </button>
                </li>
              ))}
            </ul>
          )
        ) : act.isLoading ? <SkeletonRows /> : act.isError ? <ErrorState onRetry={() => act.refetch()} /> : !act.data?.entries.length ? (
          <EmptyState icon={<History className="size-6" />} title="لا يوجد نشاط" />
        ) : (
          <ul className="divide-y divide-border">
            {act.data.entries.map((e) => (
              <li key={e.id} data-testid={`row-activity-${e.id}`} className="flex h-11 items-center gap-3 px-4">
                <span className={cn("size-1.5 rounded-full", e.status === "warning" ? "bg-review" : "bg-primary")} />
                <span className="min-w-0 flex-1 truncate text-sm" title={e.detailAr}>{e.titleAr}</span>
                {e.bytesAffected > 0 && <Ltr className="text-xs text-muted-foreground">{bytes(e.bytesAffected)}</Ltr>}
                <span className="w-20 text-left text-xs text-muted-foreground">{relAr(e.timestamp)}</span>
              </li>
            ))}
          </ul>
        )}
      </Card>
    </>
  );
}
