import { useState } from "react";
import { Download, Copy, Check } from "lucide-react";
import { useGetWindowsBuildInfo } from "@workspace/api-client-react";
import { bytes } from "@/lib/fmt";
import { Card, ErrorState, Ltr, SkeletonRows, btnPrimary } from "@/components/bits";

export default function DownloadPage() {
  const b = useGetWindowsBuildInfo();
  const [copied, setCopied] = useState(false);
  const d = b.data;
  if (b.isLoading) return <Card><SkeletonRows n={3} /></Card>;
  if (b.isError || !d) return <Card><ErrorState onRetry={() => b.refetch()} /></Card>;

  return (
    <div className="mx-auto max-w-lg space-y-4 pt-6">
      <Card className="p-6">
        <div className="flex items-center gap-4">
          <span className="grid size-12 place-items-center rounded-[14px] bg-gradient-to-b from-[hsl(211_100%_62%)] to-[hsl(211_100%_48%)] shadow-md text-xl font-bold text-primary-foreground">ف</span>
          <div className="min-w-0 flex-1">
            <Ltr className="block font-semibold">{d.filename}</Ltr>
            <Ltr className="block text-xs text-muted-foreground">v{d.version} · {d.targetTriple} · {bytes(d.sizeBytes)}</Ltr>
          </div>
        </div>
        <a data-testid="link-download-exe" href={d.available ? d.downloadUrl : undefined} aria-disabled={!d.available}
          className={`${btnPrimary} mt-5 h-10 w-full ${d.available ? "" : "pointer-events-none opacity-50"}`}>
          <Download className="size-4" /> {d.available ? "تحميل" : "غير متاح حالياً"}
        </a>
        <button data-testid="button-copy-hash" onClick={() => { navigator.clipboard?.writeText(d.sha256); setCopied(true); setTimeout(() => setCopied(false), 1500); }}
          className="mt-3 flex w-full items-start gap-2 rounded-lg bg-muted px-3 py-2 text-foreground/75 hover:text-foreground">
          {copied ? <Check className="mt-0.5 size-3.5 shrink-0 text-safe" /> : <Copy className="mt-0.5 size-3.5 shrink-0" />}
          <span dir="ltr" className="ltr min-w-0 break-all text-left text-[11px] leading-tight">SHA-256 {d.sha256}</span>
        </button>
      </Card>
      {d.quickStartStepsAr.length > 0 && (
        <Card className="p-5">
          <ol className="space-y-2">
            {d.quickStartStepsAr.map((s, i) => (
              <li key={i} className="flex gap-3 text-sm">
                <Ltr className="grid size-5 shrink-0 place-items-center rounded-full bg-secondary text-[11px]">{i + 1}</Ltr>
                <span className="text-foreground/85">{s}</span>
              </li>
            ))}
          </ol>
        </Card>
      )}
    </div>
  );
}
