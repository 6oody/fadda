import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { Link, useLocation } from "wouter";
import { History, Sun, Moon, Download } from "lucide-react";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { useListDrives } from "@workspace/api-client-react";
import { cn } from "@/lib/utils";
import { bytes } from "@/lib/fmt";
import { isDriveStripAggregatePartial, projectDriveStripCapacity } from "@/lib/drive-strip-capacity";
import { Ltr, iconBtn } from "./bits";

const DriveCtx = createContext<{ drive: string; setDrive: (d: string) => void }>({ drive: "ALL", setDrive: () => {} });
export const useDrive = () => useContext(DriveCtx);

const tabs = [
  { href: "/", label: "تنظيف" },
  { href: "/explorer", label: "الملفات" },
  { href: "/mover", label: "نقل البرامج" },
];

function useTheme() {
  const [dark, setDark] = useState(() => localStorage.getItem("fadda-macos-theme") === "dark");
  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
    localStorage.setItem("fadda-macos-theme", dark ? "dark" : "light");
  }, [dark]);
  return { dark, toggle: () => setDark((d) => !d) };
}

function DriveStrip() {
  const { drive, setDrive } = useDrive();
  const { data } = useListDrives();
  if (!data) return <div className="mx-auto h-12 w-80 animate-pulse rounded-xl bg-muted" />;
  const item = (
    key: string,
    label: ReactNode,
    capacity: ReturnType<typeof projectDriveStripCapacity>,
    partial = false,
  ) => (
    <button key={key} data-testid={`button-drive-${key}`} onClick={() => setDrive(key)}
      className={cn("flex w-[88px] shrink-0 flex-col gap-1 rounded-[9px] px-2.5 py-1.5 text-right transition",
        drive === key ? "bg-card shadow-[0_1px_3px_rgba(0,0,0,0.12)] dark:bg-secondary" : "hover:bg-black/[0.03] dark:hover:bg-white/[0.04]")}>
      <span className="flex items-baseline justify-between gap-1 text-xs">
        <span className="font-semibold">{label}</span>
        {capacity ? (
          <Ltr className="text-[10px] text-muted-foreground">{bytes(capacity.freeBytes, 0)}</Ltr>
        ) : (
          <span dir="rtl" className="text-[10px] leading-tight text-muted-foreground">السعة غير متاحة</span>
        )}
      </span>
      {capacity ? (
        <span className="h-[3px] w-full overflow-hidden rounded-full bg-black/[0.07] dark:bg-white/10">
          <span className={cn("block h-full rounded-full", capacity.usedFraction > 0.88 ? "bg-protected" : "bg-primary")} style={{ width: `${capacity.usedFraction * 100}%` }} />
        </span>
      ) : (
        <span className="h-[3px]" aria-hidden />
      )}
      {partial && (
        <span dir="rtl" className="whitespace-normal text-[9px] leading-tight text-muted-foreground">
          السعات المعروفة فقط
        </span>
      )}
    </button>
  );
  return (
    <div className="flex justify-center">
      <div className="flex max-w-full gap-0.5 overflow-x-auto rounded-xl bg-black/[0.04] p-1 dark:bg-white/[0.05]">
        {item(
          "ALL",
          "الكل",
          projectDriveStripCapacity(data.totalCapacityBytes, data.totalUsedBytes, data.totalFreeBytes),
          isDriveStripAggregatePartial(data.totalCapacityBytes, data.drives),
        )}
        {data.drives.map((d) => item(d.letter, <Ltr className="font-semibold">{d.letter}:</Ltr>, projectDriveStripCapacity(d.totalBytes, d.usedBytes, d.freeBytes)))}
      </div>
    </div>
  );
}

export function Shell({ children }: { children: ReactNode }) {
  const [loc] = useLocation();
  const { dark, toggle } = useTheme();
  const [drive, setDrive] = useState("ALL");
  const { data } = useListDrives();
  const showDrives = loc === "/" || loc.startsWith("/explorer") || loc.startsWith("/mover");

  return (
    <DriveCtx.Provider value={{ drive, setDrive }}>
      <div className="min-h-[100dvh]">
        <header className="sticky top-0 z-40 border-b border-black/[0.08] bg-white/70 backdrop-blur-xl backdrop-saturate-150 dark:border-white/[0.08] dark:bg-[hsl(240_4%_14%/0.75)]">
          <div className="mx-auto grid h-[52px] max-w-6xl grid-cols-[1fr_auto_1fr] items-center gap-3 px-4">
            <div className="flex items-center gap-4">
              <div dir="ltr" className="hidden gap-2 sm:flex" aria-hidden>
                <span className="size-3 rounded-full bg-[#ff5f57] ring-1 ring-black/10" />
                <span className="size-3 rounded-full bg-[#febc2e] ring-1 ring-black/10" />
                <span className="size-3 rounded-full bg-[#28c840] ring-1 ring-black/10" />
              </div>
              <Link href="/" data-testid="link-brand" className="flex items-center gap-1.5">
                <span className="text-[13px] font-semibold">فضّي</span>
                {data && (
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <span data-testid="badge-runtime" className={cn("size-1.5 rounded-full", data.runtimeMode === "windows_native" ? "bg-safe" : "bg-muted-foreground/40")} />
                    </TooltipTrigger>
                    <TooltipContent>{data.runtimeMode === "windows_native" ? "محرّك Windows" : "معاينة تفاعلية"}</TooltipContent>
                  </Tooltip>
                )}
              </Link>
            </div>
            <nav className="flex rounded-lg bg-black/[0.05] p-0.5 dark:bg-white/[0.07]">
              {tabs.map((t) => {
                const active = t.href === "/" ? loc === "/" : loc.startsWith(t.href);
                return (
                  <Link key={t.href} href={t.href} data-testid={`link-tab-${t.href.replace("/", "") || "clean"}`}
                    className={cn("rounded-md px-3.5 py-1 text-[13px] transition",
                      active ? "bg-card font-medium text-foreground shadow-[0_1px_2px_rgba(0,0,0,0.15)] dark:bg-[hsl(240_4%_30%)]" : "text-foreground/65 hover:text-foreground")}>
                    {t.label}
                  </Link>
                );
              })}
            </nav>
            <div className="flex items-center justify-end gap-0.5">
              <Tooltip>
                <TooltipTrigger asChild>
                  <Link href="/quarantine" data-testid="link-history" className={cn(iconBtn, loc.startsWith("/quarantine") && "bg-secondary text-primary")}><History className="size-4" /></Link>
                </TooltipTrigger>
                <TooltipContent>السجل</TooltipContent>
              </Tooltip>
              <button data-testid="button-theme" onClick={toggle} className={iconBtn} aria-label="theme">
                {dark ? <Sun className="size-4" /> : <Moon className="size-4" />}
              </button>
              <Link href="/download" data-testid="link-download"
                className={cn("ms-1 hidden h-7 items-center gap-1.5 rounded-full px-3 text-xs font-medium transition md:inline-flex",
                  loc.startsWith("/download") ? "bg-primary text-primary-foreground" : "bg-secondary text-foreground/80 hover:text-foreground")}>
                <Download className="size-3.5" /> تحميل <Ltr>fadda.exe</Ltr>
              </Link>
            </div>
          </div>
        </header>
        <main className="mx-auto max-w-5xl space-y-5 px-4 py-5">
          {showDrives && <DriveStrip />}
          {children}
        </main>
      </div>
    </DriveCtx.Provider>
  );
}
