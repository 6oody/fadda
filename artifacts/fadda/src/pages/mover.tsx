import { useState } from "react";
import { Loader2, FolderInput, CheckCircle2, Lock, Package } from "lucide-react";
import {
  useListDrives,
  useListInstalledApps,
  getListInstalledAppsQueryKey,
  useMoveAppOrFolder,
  useRestoreMovedApp,
  type InstalledApp,
  type MoveAppResult,
} from "@workspace/api-client-react";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { useToast } from "@/hooks/use-toast";
import { bytes, useInvalidateAll } from "@/lib/fmt";
import { useDrive } from "@/components/shell";
import { Card, EmptyState, ErrorState, IconTile, Ltr, SkeletonRows, btnGhost, btnPrimary, btnRow } from "@/components/bits";

const catHue: Record<string, number> = { game: 265, creative: 330, dev: 211, browser: 190, utility: 135, media: 35 };

const sel = "h-6 rounded-full border-0 bg-secondary px-2 text-xs outline-none focus:ring-2 focus:ring-primary/40";

export default function Mover() {
  const { drive } = useDrive();
  const drives = useListDrives();
  const params = drive === "ALL" ? undefined : { driveLetter: drive };
  const apps = useListInstalledApps(params, { query: { queryKey: getListInstalledAppsQueryKey(params) } });
  const move = useMoveAppOrFolder();
  const restore = useRestoreMovedApp();
  const { toast } = useToast();
  const invalidate = useInvalidateAll();
  const [targets, setTargets] = useState<Record<string, string>>({});
  const [result, setResult] = useState<MoveAppResult | null>(null);
  const [custom, setCustom] = useState(false);
  const [cPath, setCPath] = useState("");
  const [cDrive, setCDrive] = useState("");

  const all = drives.data?.drives ?? [];
  const targetFor = (a: InstalledApp) => targets[a.id] ?? all.filter((d) => d.letter !== a.driveLetter).sort((x, y) => y.freeBytes - x.freeBytes)[0]?.letter ?? "";

  const onMoved = { onSuccess: (r: MoveAppResult) => { setCustom(false); setResult(r); invalidate(); }, onError: () => toast({ title: "تعذّر النقل", variant: "destructive" as const }) };

  return (
    <>
      <div className="flex items-center justify-end">
        <button data-testid="button-custom-move" onClick={() => { setCustom(true); setCDrive(all[1]?.letter ?? all[0]?.letter ?? ""); }} className={btnGhost}>
          <FolderInput className="size-4" /> نقل مجلد
        </button>
      </div>

      <Card>
        <div className="grid h-9 grid-cols-[1fr_56px_80px_140px] items-center gap-3 border-b border-border px-4 text-xs text-muted-foreground">
          <span>البرنامج</span><span>القرص</span><span className="text-left">الحجم</span><span />
        </div>
        {apps.isLoading ? <SkeletonRows n={7} /> : apps.isError ? <ErrorState onRetry={() => apps.refetch()} /> : !apps.data?.apps.length ? (
          <EmptyState icon={<Package className="size-6" />} title="لا توجد برامج" />
        ) : (
          <ul className="divide-y divide-border">
            {apps.data.apps.map((a) => {
              const t = targetFor(a);
              const pending = move.isPending && move.variables?.data?.appId === a.id;
              return (
                <li key={a.id} data-testid={`row-app-${a.id}`} className="grid h-14 grid-cols-[1fr_56px_80px_140px] items-center gap-3 px-4 hover:bg-secondary/50">
                  <span className="flex min-w-0 items-center gap-3"><IconTile hue={catHue[a.category] ?? 211}><span className="text-xs font-semibold">{a.name.slice(0, 1).toUpperCase()}</span></IconTile><span className="truncate text-[13px]" title={a.installPath}>{a.name}</span></span>
                  <Ltr className="w-fit rounded-full bg-secondary px-2 py-0.5 text-[11px] text-muted-foreground">{a.driveLetter}:</Ltr>
                  <Ltr className="text-left text-sm text-foreground/80">{bytes(a.sizeBytes)}</Ltr>
                  <div className="flex items-center justify-end gap-1.5">
                    {a.isMoved ? (
                      <button data-testid={`button-restore-app-${a.id}`} disabled={restore.isPending}
                        onClick={() => restore.mutate({ id: a.id }, { onSuccess: () => { invalidate(); toast({ title: `رجع ${a.name}` }); }, onError: () => toast({ title: "تعذّر", variant: "destructive" }) })}
                        className={btnRow}>
                        {restore.isPending && restore.variables?.id === a.id && <Loader2 className="size-3 animate-spin" />} رجّع
                      </button>
                    ) : !a.isMovable ? (
                      <Tooltip><TooltipTrigger asChild><Lock className="me-2.5 size-3.5 text-muted-foreground" /></TooltipTrigger><TooltipContent>{a.blockReasonAr ?? "غير قابل للنقل"}</TooltipContent></Tooltip>
                    ) : (
                      <>
                        <select data-testid={`select-target-${a.id}`} value={t} onChange={(e) => setTargets({ ...targets, [a.id]: e.target.value })} className={sel} dir="ltr">
                          {all.filter((d) => d.letter !== a.driveLetter).map((d) => (
                            <option key={d.letter} value={d.letter} disabled={d.freeBytes < a.sizeBytes * 1.05}>{d.letter}:</option>
                          ))}
                        </select>
                        <button data-testid={`button-move-${a.id}`} disabled={!t || move.isPending}
                          onClick={() => move.mutate({ data: { appId: a.id, targetDrive: t } }, onMoved)} className={btnRow}>
                          {pending && <Loader2 className="size-3 animate-spin" />} انقل
                        </button>
                      </>
                    )}
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </Card>

      <Dialog open={custom} onOpenChange={setCustom}>
        <DialogContent dir="rtl" className="max-w-sm">
          <DialogHeader><DialogTitle className="text-right text-base">نقل مجلد</DialogTitle></DialogHeader>
          <div className="space-y-3">
            <input data-testid="input-custom-path" dir="ltr" value={cPath} onChange={(e) => setCPath(e.target.value)} placeholder="C:\Users\...\Videos" className="ltr h-9 w-full rounded-lg border border-input bg-secondary px-3 text-sm outline-none focus:border-primary" />
            <div className="flex gap-2">
              {all.map((d) => (
                <button key={d.letter} data-testid={`button-target-${d.letter}`} onClick={() => setCDrive(d.letter)}
                  className={`h-8 flex-1 rounded-lg border text-sm ${cDrive === d.letter ? "border-primary bg-primary/10" : "border-border"}`}><Ltr>{d.letter}:</Ltr></button>
              ))}
            </div>
            <button data-testid="button-confirm-move" disabled={!cPath.trim() || !cDrive || move.isPending}
              onClick={() => move.mutate({ data: { customSourcePath: cPath.trim(), targetDrive: cDrive } }, onMoved)} className={`${btnPrimary} w-full`}>
              {move.isPending && <Loader2 className="size-4 animate-spin" />} انقل
            </button>
          </div>
        </DialogContent>
      </Dialog>

      <Dialog open={!!result} onOpenChange={(o) => !o && setResult(null)}>
        <DialogContent dir="rtl" className="max-w-sm">
          <DialogHeader><DialogTitle className="text-right text-base">{result?.appName}</DialogTitle></DialogHeader>
          <ol className="space-y-1">
            {result?.steps.map((s, i) => (
              <li key={s.step} className="rise flex items-center gap-2 text-sm" style={{ animationDelay: `${i * 90}ms` }}>
                <CheckCircle2 className={`size-4 ${s.status === "skipped" ? "text-muted-foreground" : "text-safe"}`} />
                <span className="flex-1">{s.labelAr}</span>
              </li>
            ))}
          </ol>
          {result && <div dir="ltr" className="ltr truncate text-left text-[11px] text-muted-foreground" title={result.destinationPath}>{result.destinationPath}</div>}
          <button data-testid="button-move-done" onClick={() => setResult(null)} className={`${btnPrimary} w-full`}>تم</button>
        </DialogContent>
      </Dialog>
    </>
  );
}
