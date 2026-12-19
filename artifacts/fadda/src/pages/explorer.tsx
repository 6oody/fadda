import { useEffect, useMemo, useState } from "react";
import { Zap, Loader2, Search, ChevronLeft, ChevronDown, Folder, FileText, ScanSearch } from "lucide-react";
import {
  useListDrives,
  useGetDriveTree,
  getGetDriveTreeQueryKey,
  useScanDrive,
  useDeleteSingleItem,
  type FileTreeNode,
} from "@workspace/api-client-react";
import { useToast } from "@/hooks/use-toast";
import { cn } from "@/lib/utils";
import { bytes, ms, useInvalidateAll } from "@/lib/fmt";
import { useDrive } from "@/components/shell";
import { Card, EmptyState, Ltr, SkeletonRows, btnDel, btnGhost, btnPrimary } from "@/components/bits";

type Rect = { x: number; y: number; w: number; h: number; n: FileTreeNode };

function squarify(nodes: FileTreeNode[], x: number, y: number, w: number, h: number): Rect[] {
  const items = nodes.filter((n) => n.sizeBytes > 0).sort((a, b) => b.sizeBytes - a.sizeBytes);
  const total = items.reduce((s, n) => s + n.sizeBytes, 0);
  if (!total) return [];
  const out: Rect[] = [];
  let rest = items.map((n) => ({ n, a: (n.sizeBytes / total) * w * h }));
  while (rest.length) {
    const short = Math.min(w, h);
    let row: typeof rest = [];
    let best = Infinity;
    for (const it of rest) {
      const r = [...row, it];
      const s = r.reduce((q, v) => q + v.a, 0);
      const worst = Math.max(...r.map((v) => Math.max((short * short * v.a) / (s * s), (s * s) / (short * short * v.a))));
      if (worst > best) break;
      best = worst;
      row = r;
    }
    const s = row.reduce((q, v) => q + v.a, 0);
    const thick = s / short;
    let off = 0;
    for (const v of row) {
      const len = v.a / thick;
      out.push(w >= h ? { x, y: y + off, w: thick, h: len, n: v.n } : { x: x + off, y, w: len, h: thick, n: v.n });
      off += len;
    }
    if (w >= h) { x += thick; w -= thick; } else { y += thick; h -= thick; }
    rest = rest.slice(row.length);
  }
  return out;
}

const hue: Record<string, number> = { system: 4, apps: 211, games: 265, cache: 135, media: 35, dev: 190, personal: 330, other: 240 };

function Row({ n, depth, max, onDelete }: { n: FileTreeNode; depth: number; max: number; onDelete: (id: string) => void }) {
  const [open, setOpen] = useState(false);
  const has = !!n.children?.length;
  return (
    <>
      <div data-testid={`row-tree-${n.id}`} className="grid h-9 grid-cols-[1fr_120px_80px_56px] items-center gap-3 px-4 text-sm hover:bg-secondary/50">
        <button onClick={() => has && setOpen(!open)} className="flex min-w-0 items-center gap-1.5 text-right" style={{ paddingRight: depth * 16 }} data-testid={`button-expand-${n.id}`}>
          <span className={cn("text-muted-foreground", !has && "invisible")}>{open ? <ChevronDown className="size-3.5" /> : <ChevronLeft className="size-3.5" />}</span>
          {n.isDir ? <Folder className="size-4 shrink-0 text-primary/70" /> : <FileText className="size-4 shrink-0 text-muted-foreground" />}
          <span className="truncate" title={n.path}>{n.name}</span>
        </button>
        <div className="h-[3px] overflow-hidden rounded-full bg-muted">
          <div className="h-full rounded-full bg-primary/70" style={{ width: `${Math.max(1, (n.sizeBytes / max) * 100)}%` }} />
        </div>
        <Ltr className="text-left text-foreground/80">{bytes(n.sizeBytes)}</Ltr>
        <div className="flex justify-end">
          {n.safetyTier === "SAFE" && n.cleanupItemId && (
            <button data-testid={`button-delete-node-${n.id}`} onClick={() => onDelete(n.cleanupItemId as string)} className={btnDel}>امسح</button>
          )}
        </div>
      </div>
      {open && n.children?.map((c) => <Row key={c.id} n={c} depth={depth + 1} max={max} onDelete={onDelete} />)}
    </>
  );
}

export default function Explorer() {
  const { drive, setDrive } = useDrive();
  const drives = useListDrives();
  const letter = drive;
  const [q, setQ] = useState("");
  const [search, setSearch] = useState("");
  const [stack, setStack] = useState<FileTreeNode[]>([]);
  const { toast } = useToast();
  const invalidate = useInvalidateAll();

  useEffect(() => {
    if (drive === "ALL" && drives.data?.drives.length) setDrive(drives.data.drives[0].letter);
  }, [drive, drives.data, setDrive]);
  useEffect(() => { const t = setTimeout(() => setSearch(q.trim()), 300); return () => clearTimeout(t); }, [q]);
  useEffect(() => setStack([]), [letter, search]);

  const params = { letter, sortBy: "size" as const, ...(search ? { search } : {}) };
  const tree = useGetDriveTree(params, { query: { enabled: !!letter && letter !== "ALL", queryKey: getGetDriveTreeQueryKey(params), retry: false } });
  const scan = useScanDrive();
  const del = useDeleteSingleItem();

  const runScan = () => scan.mutate({ letter, data: { forceColdMft: false } }, {
    onSuccess: (r) => { invalidate(); toast({ title: `اكتمل في ${ms(r.elapsedMs)}` }); },
    onError: () => toast({ title: "فشل الفحص", variant: "destructive" }),
  });
  const deleteItem = (id: string) => del.mutate({ data: { itemId: id, bypassQuarantine: false } }, {
    onSuccess: (r) => {
      invalidate();
      toast({
        title: r.deletedCount > 0 ? `اتنقل ${r.deletedCount} عنصر للحجر` : "ما اتنقلش أي عنصر للحجر",
        ...(r.skippedCount > 0 ? { description: `لم يُنقل ${r.skippedCount} عنصر` } : {}),
      });
    },
    onError: () => toast({ title: "تعذّر الحذف", variant: "destructive" }),
  });

  const d = tree.data;
  const level = stack.length ? stack[stack.length - 1].children ?? [] : d?.tree ?? [];
  const rects = useMemo(() => squarify(level, 0, 0, 100, 100), [level]);
  const max = Math.max(1, ...level.map((n) => n.sizeBytes));

  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <button data-testid="button-scan" onClick={runScan} disabled={scan.isPending || letter === "ALL"} className={btnPrimary}>
          {scan.isPending ? <Loader2 className="size-4 animate-spin" /> : <Zap className="size-4" />} فحص فوري
        </button>
        <div className="relative w-full max-w-xs flex-1">
          <Search className="absolute right-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
          <input data-testid="input-search" value={q} onChange={(e) => setQ(e.target.value)} placeholder="بحث" className="h-9 w-full rounded-lg border-0 bg-black/[0.05] pr-9 pl-3 text-sm outline-none focus:ring-2 focus:ring-primary/40 dark:bg-white/[0.07]" />
        </div>
        {d && <span className="ms-auto text-xs text-muted-foreground"><Ltr>{ms(d.elapsedMs)}</Ltr></span>}
      </div>

      {stack.length > 0 && (
        <div className="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
          <button data-testid="button-crumb-root" onClick={() => setStack([])} className="hover:text-foreground"><Ltr>{letter}:</Ltr></button>
          {stack.map((s, i) => (
            <span key={s.id} className="flex items-center gap-1">
              <ChevronLeft className="size-3" />
              <button data-testid={`button-crumb-${i}`} onClick={() => setStack(stack.slice(0, i + 1))} className="hover:text-foreground">{s.name}</button>
            </span>
          ))}
        </div>
      )}

      <Card className="p-1">
        {tree.isLoading ? <div className="h-[320px] animate-pulse rounded-md bg-muted" /> : !d ? (
          <EmptyState icon={<ScanSearch className="size-6" />} title="لم يُفحص بعد">
            <button onClick={runScan} data-testid="button-scan-empty" className={btnGhost}>فحص فوري</button>
          </EmptyState>
        ) : rects.length === 0 ? <EmptyState icon={<Folder className="size-6" />} title="فارغ" /> : (
          <div dir="ltr" className="relative h-[320px] w-full overflow-hidden rounded-xl">
            {rects.map((r, i) => {
              const h = hue[r.n.category] ?? 220;
              const drill = !!r.n.children?.length;
              return (
                <button key={r.n.id} data-testid={`tile-${r.n.id}`} title={`${r.n.name} — ${bytes(r.n.sizeBytes)}`}
                  onClick={() => drill && setStack([...stack, r.n])}
                  className={cn("absolute overflow-hidden border-[3px] border-card p-2 text-left transition hover:brightness-95", drill ? "cursor-pointer" : "cursor-default")}
                  style={{ left: `${r.x}%`, top: `${r.y}%`, width: `${r.w}%`, height: `${r.h}%`, borderRadius: 10, background: `hsl(${h} 70% ${82 - (i % 4) * 3}%)` }}>
                  {r.w * r.h > 70 && (
                    <div className="text-[11px] leading-tight text-black/75">
                      <div dir="auto" className="truncate font-medium" style={{ fontFamily: "var(--app-font-sans)" }}>{r.n.name}</div>
                      <div className="ltr opacity-75">{bytes(r.n.sizeBytes)}</div>
                    </div>
                  )}
                </button>
              );
            })}
          </div>
        )}
      </Card>

      {d && (
        <Card>
          <div className="grid h-9 grid-cols-[1fr_120px_80px_56px] items-center gap-3 border-b border-border px-4 text-xs text-muted-foreground">
            <span>الاسم</span><span>الاستخدام</span><span className="text-left">الحجم</span><span />
          </div>
          {tree.isFetching && !d ? <SkeletonRows /> : (
            <div className="max-h-[440px] overflow-y-auto">
              {level.map((n) => <Row key={n.id} n={n} depth={0} max={max} onDelete={deleteItem} />)}
              {!stack.length && d.largestFiles.length > 0 && (
                <>
                  <div className="border-y border-border bg-muted/40 px-4 py-1.5 text-xs text-muted-foreground">أكبر الملفات</div>
                  {d.largestFiles.map((f) => (
                    <div key={f.id} data-testid={`row-file-${f.id}`} className="grid h-9 grid-cols-[1fr_120px_80px_56px] items-center gap-3 px-4 text-sm hover:bg-secondary/50">
                      <span className="flex min-w-0 items-center gap-1.5" title={f.path}><FileText className="size-4 shrink-0 text-muted-foreground" /><span className="truncate">{f.name}</span></span>
                      <span />
                      <Ltr className="text-left text-foreground/80">{bytes(f.sizeBytes)}</Ltr>
                      <div className="flex justify-end">
                        {f.cleanupItemId && f.safetyTier === "SAFE" && (
                          <button data-testid={`button-delete-file-${f.id}`} onClick={() => deleteItem(f.cleanupItemId as string)} className={btnDel}>امسح</button>
                        )}
                      </div>
                    </div>
                  ))}
                </>
              )}
            </div>
          )}
        </Card>
      )}
    </>
  );
}
