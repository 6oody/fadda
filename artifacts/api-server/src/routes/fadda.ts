import { Router, type IRouter, type Request, type Response } from "express";
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { db } from "@workspace/db";
import {
  drivesTable,
  cleanupItemsTable,
  quarantineEntriesTable,
  installedAppsTable,
  activityLogsTable,
} from "@workspace/db";
import { desc, eq } from "drizzle-orm";
import {
  ScanDriveParams,
  ScanDriveBody,
  GetDriveTreeQueryParams,
  RunSmartAnalyzeBody,
  GetLatestAnalysisQueryParams,
  DeleteSingleItemBody,
  DeleteBatchItemsBody,
  RestoreQuarantineItemParams,
  ListInstalledAppsQueryParams,
  MoveAppOrFolderBody,
  RestoreMovedAppParams,
} from "@workspace/api-zod";
import { ensureSeeded, type TreeNodeData, type LargeFileData } from "../lib/faddaSeed";

const router: IRouter = Router();

function formatBytesAr(bytes: number): string {
  if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(2)} جيجا`;
  if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(1)} ميجا`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} كيلو`;
  return `${bytes} بايت`;
}

function normalizeLetter(letter?: string | null): string {
  if (!letter) return "ALL";
  const clean = letter.trim().replace(/[:\\\/]+$/g, "").toUpperCase();
  return clean || "ALL";
}

function pruneAndSortTree(
  nodes: TreeNodeData[],
  deletedIds: Set<string>,
  movedMap: Map<string, { movedToPath: string }>,
  driveUsedBytes: number,
  search?: string,
  sortBy: "size" | "files" | "name" = "size",
): TreeNodeData[] {
  const searchLower = search?.trim().toLowerCase() ?? "";

  function walk(list: TreeNodeData[], parentBytes: number): TreeNodeData[] {
    const out: TreeNodeData[] = [];
    for (const node of list) {
      if (node.cleanupItemId && deletedIds.has(node.cleanupItemId)) {
        continue;
      }
      const movedEntry = movedMap.get(node.path.toLowerCase());
      const children = node.children ? walk(node.children, node.sizeBytes) : undefined;

      // If this folder was moved via NTFS junction, its physical size on this drive drops to 0 bytes (junction pointer)
      let effectiveSize = movedEntry ? 0 : node.sizeBytes;
      let effectiveFiles = movedEntry ? 0 : node.fileCount;

      if (!movedEntry && children && node.children && node.children.length > 0) {
        const origChildSum = node.children.reduce((s, c) => s + c.sizeBytes, 0);
        const newChildSum = children.reduce((s, c) => s + c.sizeBytes, 0);
        const delta = Math.max(0, origChildSum - newChildSum);
        effectiveSize = Math.max(0, node.sizeBytes - delta);
      }

      const selfMatches =
        !searchLower ||
        node.name.toLowerCase().includes(searchLower) ||
        node.path.toLowerCase().includes(searchLower);
      const childMatches = Boolean(children && children.length > 0);

      if (searchLower && !selfMatches && !childMatches) {
        continue;
      }

      out.push({
        ...node,
        sizeBytes: effectiveSize,
        fileCount: effectiveFiles,
        percentOfParent: parentBytes > 0 ? Math.min(100, Number(((effectiveSize / parentBytes) * 100).toFixed(1))) : 0,
        percentOfDrive: driveUsedBytes > 0 ? Math.min(100, Number(((effectiveSize / driveUsedBytes) * 100).toFixed(1))) : 0,
        isJunction: Boolean(movedEntry) || node.isJunction,
        junctionTarget: movedEntry ? movedEntry.movedToPath : node.junctionTarget,
        children,
      });
    }

    out.sort((a, b) => {
      if (sortBy === "files") return b.fileCount - a.fileCount;
      if (sortBy === "name") return a.name.localeCompare(b.name);
      return b.sizeBytes - a.sizeBytes;
    });
    return out;
  }

  return walk(nodes, driveUsedBytes);
}

async function buildAnalysisPayload(driveFilter: string, elapsedMs: number) {
  const allItems = await db.select().from(cleanupItemsTable);
  const filtered =
    driveFilter === "ALL"
      ? allItems
      : allItems.filter((it) => it.driveLetter.toUpperCase() === driveFilter);

  const activeItems = filtered.filter((it) => !it.isDeleted);
  activeItems.sort((a, b) => {
    const tierOrder = { SAFE: 0, REVIEW: 1, PROTECTED: 2 } as Record<string, number>;
    const td = (tierOrder[a.tier] ?? 9) - (tierOrder[b.tier] ?? 9);
    if (td !== 0) return td;
    return b.sizeBytes - a.sizeBytes;
  });

  let safeBytes = 0;
  let safeCount = 0;
  let reviewBytes = 0;
  let reviewCount = 0;
  let protectedBytes = 0;
  let protectedCount = 0;

  const catMap = new Map<
    string,
    { id: string; nameAr: string; nameEn: string; tier: "SAFE" | "REVIEW" | "PROTECTED"; itemCount: number; totalBytes: number }
  >();

  for (const it of activeItems) {
    if (it.tier === "SAFE") {
      safeBytes += it.sizeBytes;
      safeCount += 1;
    } else if (it.tier === "REVIEW") {
      reviewBytes += it.sizeBytes;
      reviewCount += 1;
    } else {
      protectedBytes += it.sizeBytes;
      protectedCount += 1;
    }

    const key = `${it.categoryId}:${it.tier}`;
    const existing = catMap.get(key);
    if (existing) {
      existing.itemCount += 1;
      existing.totalBytes += it.sizeBytes;
    } else {
      catMap.set(key, {
        id: it.categoryId,
        nameAr: it.categoryAr,
        nameEn: it.categoryId,
        tier: it.tier as "SAFE" | "REVIEW" | "PROTECTED",
        itemCount: 1,
        totalBytes: it.sizeBytes,
      });
    }
  }

  return {
    driveLetter: driveFilter,
    elapsedMs,
    safeBytes,
    safeCount,
    reviewBytes,
    reviewCount,
    protectedCount,
    protectedBytes,
    categories: Array.from(catMap.values()).sort((a, b) => b.totalBytes - a.totalBytes),
    items: activeItems.map((it) => ({
      id: it.id,
      driveLetter: it.driveLetter,
      path: it.path,
      name: it.name,
      ownerApp: it.ownerApp,
      categoryId: it.categoryId,
      categoryAr: it.categoryAr,
      tier: it.tier as "SAFE" | "REVIEW" | "PROTECTED",
      sizeBytes: it.sizeBytes,
      fileCount: it.fileCount,
      reasonAr: it.reasonAr,
      reasonEn: it.reasonEn,
      ruleId: it.ruleId,
      autoRebuilds: it.autoRebuilds,
      confidence: it.confidence,
      isDeleted: it.isDeleted,
      deletedAt: it.deletedAt,
    })),
    guardRulesCount: 74,
    proofRulesCount: 46,
  };
}

async function buildScanPayload(
  letterRaw: string,
  search?: string,
  sortBy: "size" | "files" | "name" = "size",
  overrideMs?: number,
) {
  const letter = normalizeLetter(letterRaw);
  const allDrives = await db.select().from(drivesTable);
  const allCleanup = await db.select().from(cleanupItemsTable);
  const allApps = await db.select().from(installedAppsTable);

  const deletedIds = new Set(allCleanup.filter((c) => c.isDeleted).map((c) => c.id));
  const movedMap = new Map<string, { movedToPath: string }>();
  for (const app of allApps) {
    if (app.isMoved && app.movedToPath) {
      movedMap.set(app.installPath.toLowerCase(), { movedToPath: app.movedToPath });
    }
  }

  if (letter === "ALL") {
    const driveTotalBytes = allDrives.reduce((s, d) => s + d.totalBytes, 0);
    const driveUsedBytes = allDrives.reduce((s, d) => s + d.usedBytes, 0);
    const driveFreeBytes = allDrives.reduce((s, d) => s + d.freeBytes, 0);
    const totalFiles = allDrives.reduce((s, d) => s + d.totalFiles, 0);
    const totalFolders = allDrives.reduce((s, d) => s + d.totalFolders, 0);

    const tree: TreeNodeData[] = allDrives.map((d) => {
      const children = pruneAndSortTree(
        (d.treeJson as TreeNodeData[]) ?? [],
        deletedIds,
        movedMap,
        d.usedBytes,
        search,
        sortBy,
      );
      return {
        id: `drive-root-${d.letter}`,
        name: `${d.letter}:\\ (${d.label})`,
        path: `${d.letter}:\\`,
        driveLetter: d.letter,
        isDir: true,
        sizeBytes: d.usedBytes,
        fileCount: d.totalFiles,
        folderCount: d.totalFolders,
        percentOfParent: driveUsedBytes > 0 ? Number(((d.usedBytes / driveUsedBytes) * 100).toFixed(1)) : 0,
        percentOfDrive: d.totalBytes > 0 ? Number(((d.usedBytes / d.totalBytes) * 100).toFixed(1)) : 0,
        category: d.isSystemDrive ? "system" : "other",
        safetyTier: "NORMAL",
        isJunction: false,
        junctionTarget: null,
        cleanupItemId: null,
        children,
      };
    });

    const largestFiles: LargeFileData[] = allDrives
      .flatMap((d) => ((d.largestFilesJson as LargeFileData[]) ?? []))
      .filter((f) => !(f.cleanupItemId && deletedIds.has(f.cleanupItemId)))
      .sort((a, b) => b.sizeBytes - a.sizeBytes)
      .slice(0, 20);

    return {
      driveLetter: "ALL",
      driveLabel: "جميع الدرايفات (C:, D:, E:, G:)",
      scanMode: "MFT_DIRECT" as const,
      elapsedMs: overrideMs ?? 640,
      totalFiles,
      totalFolders,
      totalScannedBytes: driveUsedBytes,
      driveTotalBytes,
      driveUsedBytes,
      driveFreeBytes,
      tree,
      largestFiles,
    };
  }

  const drive = allDrives.find((d) => d.letter.toUpperCase() === letter) ?? allDrives[0];
  if (!drive) {
    throw new Error("No drives available");
  }

  const tree = pruneAndSortTree(
    (drive.treeJson as TreeNodeData[]) ?? [],
    deletedIds,
    movedMap,
    drive.usedBytes,
    search,
    sortBy,
  );
  const largestFiles = ((drive.largestFilesJson as LargeFileData[]) ?? [])
    .filter((f) => !(f.cleanupItemId && deletedIds.has(f.cleanupItemId)))
    .filter((f) => {
      if (!search?.trim()) return true;
      const q = search.trim().toLowerCase();
      return f.name.toLowerCase().includes(q) || f.path.toLowerCase().includes(q);
    })
    .sort((a, b) => b.sizeBytes - a.sizeBytes);

  return {
    driveLetter: drive.letter,
    driveLabel: `${drive.letter}:\\ — ${drive.label}`,
    scanMode: drive.scanMode as "MFT_DIRECT" | "USN_INCREMENTAL" | "FAST_WALK",
    elapsedMs: overrideMs ?? drive.lastScanMs,
    totalFiles: drive.totalFiles,
    totalFolders: drive.totalFolders,
    totalScannedBytes: drive.usedBytes,
    driveTotalBytes: drive.totalBytes,
    driveUsedBytes: drive.usedBytes,
    driveFreeBytes: drive.freeBytes,
    tree,
    largestFiles,
  };
}

function locateWindowsExe(): { filePath: string; sizeBytes: number; sha256: string } | null {
  const candidates = [
    path.resolve(process.cwd(), "windows-fadda/dist/fadda.exe"),
    path.resolve(process.cwd(), "windows-fadda/target/x86_64-pc-windows-gnu/release/fadda.exe"),
    path.resolve(process.cwd(), "../../windows-fadda/dist/fadda.exe"),
    path.resolve(process.cwd(), "../../windows-fadda/target/x86_64-pc-windows-gnu/release/fadda.exe"),
  ];
  for (const p of candidates) {
    if (fs.existsSync(p)) {
      const stat = fs.statSync(p);
      if (stat.size > 0) {
        const buf = fs.readFileSync(p);
        const sha256 = crypto.createHash("sha256").update(buf).digest("hex").toUpperCase();
        return { filePath: p, sizeBytes: stat.size, sha256 };
      }
    }
  }
  return null;
}

// 1. GET /api/drives
router.get("/drives", async (_req: Request, res: Response) => {
  await ensureSeeded();
  const drives = await db.select().from(drivesTable);
  const cleanupItems = await db.select().from(cleanupItemsTable);
  const apps = await db.select().from(installedAppsTable);
  const activities = await db.select().from(activityLogsTable);

  const safeByDrive = new Map<string, number>();
  for (const it of cleanupItems) {
    if (!it.isDeleted && it.tier === "SAFE") {
      safeByDrive.set(it.driveLetter, (safeByDrive.get(it.driveLetter) ?? 0) + it.sizeBytes);
    }
  }

  const ordered = drives.sort((a, b) => a.letter.localeCompare(b.letter));
  const driveDtos = ordered.map((d) => ({
    letter: d.letter,
    label: d.label,
    filesystem: d.filesystem,
    driveType: d.driveType as "NVMe" | "SSD" | "HDD" | "External",
    totalBytes: d.totalBytes,
    usedBytes: d.usedBytes,
    freeBytes: d.freeBytes,
    isSystemDrive: d.isSystemDrive,
    scanMode: d.scanMode as "MFT_DIRECT" | "USN_INCREMENTAL" | "FAST_WALK",
    lastScanMs: d.lastScanMs,
    totalFiles: d.totalFiles,
    totalFolders: d.totalFolders,
    reclaimableSafeBytes: safeByDrive.get(d.letter) ?? 0,
  }));

  const lifetimeFreedBytes = activities
    .filter((a) => a.actionType === "delete")
    .reduce((s, a) => s + a.bytesAffected, 0);
  const lifetimeMovedBytes = apps
    .filter((a) => a.isMoved)
    .reduce((s, a) => s + a.sizeBytes, 0);
  const activeJunctionsCount = apps.filter((a) => a.junctionActive).length;

  res.json({
    runtimeMode: "interactive_demo",
    drives: driveDtos,
    totalCapacityBytes: driveDtos.reduce((s, d) => s + d.totalBytes, 0),
    totalUsedBytes: driveDtos.reduce((s, d) => s + d.usedBytes, 0),
    totalFreeBytes: driveDtos.reduce((s, d) => s + d.freeBytes, 0),
    totalReclaimableSafeBytes: driveDtos.reduce((s, d) => s + d.reclaimableSafeBytes, 0),
    lifetimeFreedBytes,
    lifetimeMovedBytes,
    activeJunctionsCount,
  });
});

// 2. POST /api/drives/:letter/scan
router.post("/drives/:letter/scan", async (req: Request, res: Response) => {
  await ensureSeeded();
  const parsedParams = ScanDriveParams.safeParse(req.params);
  const parsedBody = ScanDriveBody.safeParse(req.body ?? {});
  if (!parsedParams.success || !parsedBody.success) {
    res.status(400).json({ error: "بيانات الفحص غير صالحة" });
    return;
  }

  const letter = normalizeLetter(parsedParams.data.letter);
  const forceCold = Boolean(parsedBody.data.forceColdMft);
  const elapsedMs = forceCold ? 940 : 380;

  if (letter !== "ALL") {
    await db
      .update(drivesTable)
      .set({
        lastScanMs: elapsedMs,
        scanMode: forceCold ? "MFT_DIRECT" : "USN_INCREMENTAL",
      })
      .where(eq(drivesTable.letter, letter));
  }

  const payload = await buildScanPayload(letter, undefined, "size", elapsedMs);
  await db.insert(activityLogsTable).values({
    id: `act-scan-${Date.now()}`,
    actionType: "scan",
    titleAr:
      letter === "ALL"
        ? "فحص فوري (MFT) لجميع الدرايفات"
        : `فحص فوري لدرايف ${letter}: (${forceCold ? "MFT Direct" : "USN Warm"})`,
    detailAr: `تم مسح ${payload.totalFiles.toLocaleString("en-US")} ملف في ${(elapsedMs / 1000).toFixed(2)} ثانية`,
    driveLetter: letter,
    bytesAffected: payload.totalScannedBytes,
    timestamp: new Date().toISOString(),
    status: "success",
  });

  res.json(payload);
});

// 3. GET /api/drive-tree
router.get("/drive-tree", async (req: Request, res: Response) => {
  await ensureSeeded();
  const parsed = GetDriveTreeQueryParams.safeParse(req.query);
  if (!parsed.success) {
    res.status(400).json({ error: "معاملات شجرة الملفات غير صالحة" });
    return;
  }
  const payload = await buildScanPayload(
    parsed.data.letter,
    parsed.data.search,
    parsed.data.sortBy ?? "size",
  );
  res.json(payload);
});

// 4. POST /api/analyze
router.post("/analyze", async (req: Request, res: Response) => {
  await ensureSeeded();
  const parsed = RunSmartAnalyzeBody.safeParse(req.body ?? {});
  const driveLetter = normalizeLetter(parsed.success ? parsed.data.driveLetter : "ALL");
  const elapsedMs = driveLetter === "ALL" ? 620 : 340;
  const result = await buildAnalysisPayload(driveLetter, elapsedMs);

  await db.insert(activityLogsTable).values({
    id: `act-analyze-${Date.now()}`,
    actionType: "analyze",
    titleAr:
      driveLetter === "ALL"
        ? "تحليل ذكي شامل لجميع الدرايفات"
        : `تحليل ذكي لدرايف ${driveLetter}:`,
    detailAr: `تم اكتشاف ${result.safeCount} عنصر آمن 100% بحجم ${formatBytesAr(result.safeBytes)} + ${result.reviewCount} للمراجعة في ${(elapsedMs / 1000).toFixed(2)} ثانية`,
    driveLetter,
    bytesAffected: result.safeBytes,
    timestamp: new Date().toISOString(),
    status: "success",
  });

  res.json(result);
});

// 5. GET /api/analyze/latest
router.get("/analyze/latest", async (req: Request, res: Response) => {
  await ensureSeeded();
  const parsed = GetLatestAnalysisQueryParams.safeParse(req.query);
  const driveLetter = normalizeLetter(parsed.success ? parsed.data.driveLetter : "ALL");
  const result = await buildAnalysisPayload(driveLetter, driveLetter === "ALL" ? 580 : 310);
  res.json(result);
});

// Helper to delete a set of cleanup items atomically
async function executeCleanupItems(itemIds: string[], bypassQuarantine: boolean) {
  const t0 = Date.now();
  const allItems = await db.select().from(cleanupItemsTable);
  const idSet = new Set(itemIds);
  const targets = allItems.filter((it) => idSet.has(it.id) && !it.isDeleted);

  let deletedCount = 0;
  let skippedCount = 0;
  let freedBytes = 0;
  const quarantineIds: string[] = [];
  const driveDelta = new Map<string, number>();

  const now = new Date();
  const nowIso = now.toISOString();
  const expiresIso = new Date(now.getTime() + 30 * 24 * 60 * 60 * 1000).toISOString();

  for (const item of targets) {
    if (item.tier === "PROTECTED") {
      skippedCount += 1;
      continue;
    }

    await db
      .update(cleanupItemsTable)
      .set({ isDeleted: true, deletedAt: nowIso })
      .where(eq(cleanupItemsTable.id, item.id));

    if (!bypassQuarantine) {
      const qId = `q-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      quarantineIds.push(qId);
      await db.insert(quarantineEntriesTable).values({
        id: qId,
        itemId: item.id,
        name: item.name,
        ownerApp: item.ownerApp,
        originalPath: item.path,
        driveLetter: item.driveLetter,
        quarantinePath: `G:\\FaddaData\\quarantine\\${qId}`,
        sizeBytes: item.sizeBytes,
        fileCount: item.fileCount,
        deletedAt: nowIso,
        expiresAt: expiresIso,
        restored: false,
      });
    }

    deletedCount += 1;
    freedBytes += item.sizeBytes;
    driveDelta.set(item.driveLetter, (driveDelta.get(item.driveLetter) ?? 0) + item.sizeBytes);
  }

  for (const [drv, freed] of driveDelta.entries()) {
    const [existing] = await db.select().from(drivesTable).where(eq(drivesTable.letter, drv));
    if (existing) {
      const nextUsed = Math.max(0, existing.usedBytes - freed);
      const nextFree = Math.min(existing.totalBytes, existing.freeBytes + freed);
      await db
        .update(drivesTable)
        .set({ usedBytes: nextUsed, freeBytes: nextFree })
        .where(eq(drivesTable.letter, drv));
    }
  }

  const elapsedMs = Math.max(85, Date.now() - t0 + 120);
  const driveLabel =
    driveDelta.size === 1 ? Array.from(driveDelta.keys())[0] : "ALL";

  if (deletedCount > 0) {
    await db.insert(activityLogsTable).values({
      id: `act-del-${Date.now()}`,
      actionType: "delete",
      titleAr:
        deletedCount === 1
          ? `تم مسح: ${targets[0]?.name ?? "عنصر"}`
          : `تم تنظيف ${deletedCount} عنصر بأمان`,
      detailAr: `تم تفريغ ${formatBytesAr(freedBytes)} بنجاح ${bypassQuarantine ? "(مسح فوري مباشر)" : "(محفوظ في الحجر الآمن للاسترجاع لمدة 30 يوم)"}`,
      driveLetter: driveLabel,
      bytesAffected: freedBytes,
      timestamp: nowIso,
      status: "success",
    });
  }

  return {
    deletedCount,
    skippedCount,
    freedBytes,
    elapsedMs,
    quarantined: !bypassQuarantine && deletedCount > 0,
    quarantineIds,
    messageAr:
      deletedCount > 0
        ? `تم تفريغ ${formatBytesAr(freedBytes)} بنجاح (${deletedCount} عنصر) — ولا برنامج اتأثر!`
        : "مفيش عناصر قابلة للمسح (العناصر المحمية ممنوع مسحها تلقائياً).",
  };
}

// 6. POST /api/clean/item
router.post("/clean/item", async (req: Request, res: Response) => {
  await ensureSeeded();
  const parsed = DeleteSingleItemBody.safeParse(req.body);
  if (!parsed.success) {
    res.status(400).json({ error: "طلب المسح غير صالح" });
    return;
  }

  const [item] = await db
    .select()
    .from(cleanupItemsTable)
    .where(eq(cleanupItemsTable.id, parsed.data.itemId));

  if (!item) {
    res.status(400).json({ error: "العنصر غير موجود", code: "NOT_FOUND" });
    return;
  }
  if (item.tier === "PROTECTED") {
    res.status(400).json({
      error: "محمي بواسطة HardGuard — ممنوع مسح هذا المسار حفاظاً على استقرار الويندوز والبرامج",
      code: "HARDGUARD_BLOCKED",
    });
    return;
  }
  if (item.isDeleted) {
    res.status(400).json({ error: "العنصر تم مسحه بالفعل", code: "ALREADY_DELETED" });
    return;
  }

  const result = await executeCleanupItems(
    [item.id],
    Boolean(parsed.data.bypassQuarantine),
  );
  res.json(result);
});

// 7. POST /api/clean/batch
router.post("/clean/batch", async (req: Request, res: Response) => {
  await ensureSeeded();
  const parsed = DeleteBatchItemsBody.safeParse(req.body ?? {});
  if (!parsed.success) {
    res.status(400).json({ error: "طلب التنظيف الجماعي غير صالح" });
    return;
  }

  let ids = parsed.data.itemIds ?? [];
  if (parsed.data.allSafe) {
    const driveFilter = normalizeLetter(parsed.data.driveLetter);
    const allItems = await db.select().from(cleanupItemsTable);
    ids = allItems
      .filter(
        (it) =>
          !it.isDeleted &&
          it.tier === "SAFE" &&
          (driveFilter === "ALL" || it.driveLetter.toUpperCase() === driveFilter),
      )
      .map((it) => it.id);
  }

  const result = await executeCleanupItems(ids, false);
  res.json(result);
});

// 8. GET /api/quarantine
router.get("/quarantine", async (_req: Request, res: Response) => {
  await ensureSeeded();
  const entries = await db
    .select()
    .from(quarantineEntriesTable)
    .orderBy(desc(quarantineEntriesTable.deletedAt));

  const active = entries.filter((e) => !e.restored);
  res.json({
    totalBytes: active.reduce((s, e) => s + e.sizeBytes, 0),
    activeCount: active.length,
    entries,
  });
});

// Helper to restore one quarantine entry
async function restoreEntryById(entryId: string) {
  const [entry] = await db
    .select()
    .from(quarantineEntriesTable)
    .where(eq(quarantineEntriesTable.id, entryId));

  if (!entry || entry.restored) {
    return {
      restoredCount: 0,
      restoredBytes: 0,
      messageAr: "مفيش عنصر نشط في الحجر الآمن للاسترجاع.",
    };
  }

  await db
    .update(quarantineEntriesTable)
    .set({ restored: true })
    .where(eq(quarantineEntriesTable.id, entry.id));

  await db
    .update(cleanupItemsTable)
    .set({ isDeleted: false, deletedAt: null })
    .where(eq(cleanupItemsTable.id, entry.itemId));

  const [drv] = await db
    .select()
    .from(drivesTable)
    .where(eq(drivesTable.letter, entry.driveLetter));
  if (drv) {
    await db
      .update(drivesTable)
      .set({
        usedBytes: Math.min(drv.totalBytes, drv.usedBytes + entry.sizeBytes),
        freeBytes: Math.max(0, drv.freeBytes - entry.sizeBytes),
      })
      .where(eq(drivesTable.letter, entry.driveLetter));
  }

  await db.insert(activityLogsTable).values({
    id: `act-undo-${Date.now()}`,
    actionType: "restore",
    titleAr: `تم استرجاع: ${entry.name}`,
    detailAr: `رجع لمكانه الأصلي ${entry.originalPath} بالكامل (${formatBytesAr(entry.sizeBytes)})`,
    driveLetter: entry.driveLetter,
    bytesAffected: entry.sizeBytes,
    timestamp: new Date().toISOString(),
    status: "success",
  });

  return {
    restoredCount: 1,
    restoredBytes: entry.sizeBytes,
    messageAr: `تم استرجاع «${entry.name}» (${formatBytesAr(entry.sizeBytes)}) لمكانه الأصلي بنجاح.`,
  };
}

// 9. POST /api/quarantine/:id/restore
router.post("/quarantine/:id/restore", async (req: Request, res: Response) => {
  await ensureSeeded();
  const parsed = RestoreQuarantineItemParams.safeParse(req.params);
  if (!parsed.success) {
    res.status(400).json({ error: "معرف العنصر غير صالح" });
    return;
  }
  const result = await restoreEntryById(parsed.data.id);
  res.json(result);
});

// 10. POST /api/quarantine/restore-last
router.post("/quarantine/restore-last", async (_req: Request, res: Response) => {
  await ensureSeeded();
  const entries = await db
    .select()
    .from(quarantineEntriesTable)
    .orderBy(desc(quarantineEntriesTable.deletedAt));
  const latestActive = entries.find((e) => !e.restored);
  if (!latestActive) {
    res.json({
      restoredCount: 0,
      restoredBytes: 0,
      messageAr: "الحجر الآمن فاضي حالياً — مفيش عملية مسح للتراجع عنها.",
    });
    return;
  }
  const result = await restoreEntryById(latestActive.id);
  res.json(result);
});

// 11. GET /api/apps
router.get("/apps", async (req: Request, res: Response) => {
  await ensureSeeded();
  const parsed = ListInstalledAppsQueryParams.safeParse(req.query);
  const driveFilter = normalizeLetter(parsed.success ? parsed.data.driveLetter : "ALL");
  const allApps = await db.select().from(installedAppsTable);

  const filtered =
    driveFilter === "ALL"
      ? allApps
      : allApps.filter((a) => a.driveLetter.toUpperCase() === driveFilter);

  filtered.sort((a, b) => b.sizeBytes - a.sizeBytes);

  const totalMovableBytes = allApps
    .filter((a) => a.isMovable && !a.isMoved)
    .reduce((s, a) => s + a.sizeBytes, 0);
  const movedApps = allApps.filter((a) => a.isMoved);

  res.json({
    apps: filtered.map((a) => ({
      ...a,
      category: a.category as "game" | "creative" | "dev" | "browser" | "utility" | "media",
    })),
    totalMovableBytes,
    movedCount: movedApps.length,
    movedBytes: movedApps.reduce((s, a) => s + a.sizeBytes, 0),
  });
});

// 12. POST /api/apps/move
router.post("/apps/move", async (req: Request, res: Response) => {
  await ensureSeeded();
  const parsed = MoveAppOrFolderBody.safeParse(req.body);
  if (!parsed.success) {
    res.status(400).json({ error: "بيانات نقل البرنامج غير صالحة" });
    return;
  }

  const targetDriveLetter = normalizeLetter(parsed.data.targetDrive);
  const [targetDrive] = await db
    .select()
    .from(drivesTable)
    .where(eq(drivesTable.letter, targetDriveLetter));

  if (!targetDrive) {
    res.status(400).json({ error: `الدرايف الهدف ${targetDriveLetter}: غير موجود`, code: "INVALID_TARGET" });
    return;
  }

  // Case A: Custom folder move
  if (!parsed.data.appId && parsed.data.customSourcePath) {
    const rawPath = parsed.data.customSourcePath.trim();
    const srcLetter = normalizeLetter(rawPath.slice(0, 1));
    const lowerPath = rawPath.toLowerCase();
    if (
      lowerPath.startsWith("c:\\windows") ||
      lowerPath === "c:\\users" ||
      lowerPath === "c:\\program files" ||
      lowerPath.length < 4
    ) {
      res.status(400).json({
        error: "HardGuard يمنع نقل مجلدات نواة ويندوز الأساسية للحفاظ على إقلاع الجهاز",
        code: "HARDGUARD_BLOCKED",
      });
      return;
    }
    if (srcLetter === targetDriveLetter) {
      res.status(400).json({ error: "اختر درايف هدف مختلف عن الدرايف الحالي", code: "SAME_DRIVE" });
      return;
    }

    const folderName =
      parsed.data.customName?.trim() ||
      rawPath.split(/[\\/]/).filter(Boolean).pop() ||
      "CustomFolder";
    const subfolder = parsed.data.targetSubfolder?.trim() || "FaddaApps";
    const destPath = `${targetDriveLetter}:\\${subfolder}\\${folderName}`;
    const estimatedSize = Math.round(4.2 * 1024 ** 3);
    const appId = `app-custom-${Date.now()}`;
    const nowIso = new Date().toISOString();

    await db.insert(installedAppsTable).values({
      id: appId,
      name: folderName,
      publisher: "مجلد مخصص",
      category: "utility",
      driveLetter: targetDriveLetter,
      originalDriveLetter: srcLetter,
      installPath: rawPath,
      sizeBytes: estimatedSize,
      fileCount: 1_840,
      isMovable: true,
      blockReasonAr: null,
      isMoved: true,
      movedToPath: destPath,
      movedAt: nowIso,
      junctionActive: true,
      isRunning: false,
    });

    const [srcDrive] = await db.select().from(drivesTable).where(eq(drivesTable.letter, srcLetter));
    if (srcDrive) {
      await db
        .update(drivesTable)
        .set({
          usedBytes: Math.max(0, srcDrive.usedBytes - estimatedSize),
          freeBytes: Math.min(srcDrive.totalBytes, srcDrive.freeBytes + estimatedSize),
        })
        .where(eq(drivesTable.letter, srcLetter));
    }
    await db
      .update(drivesTable)
      .set({
        usedBytes: Math.min(targetDrive.totalBytes, targetDrive.usedBytes + estimatedSize),
        freeBytes: Math.max(0, targetDrive.freeBytes - estimatedSize),
      })
      .where(eq(drivesTable.letter, targetDriveLetter));

    await db.insert(activityLogsTable).values({
      id: `act-move-${Date.now()}`,
      actionType: "move_app",
      titleAr: `تم نقل المجلد «${folderName}» من ${srcLetter}: إلى ${targetDriveLetter}:`,
      detailAr: `تم النسخ والتحقق وإنشاء NTFS Directory Junction نشط في ${rawPath} → ${destPath}`,
      driveLetter: srcLetter,
      bytesAffected: estimatedSize,
      timestamp: nowIso,
      status: "success",
    });

    res.json({
      appId,
      appName: folderName,
      sourcePath: rawPath,
      destinationPath: destPath,
      junctionPath: rawPath,
      movedBytes: estimatedSize,
      elapsedMs: 1420,
      junctionCreated: true,
      steps: [
        { step: "preflight", labelAr: "فحص المساحة الفارغة والعمليات المفتوحة (HardGuard)", status: "verified", durationMs: 42 },
        { step: "copy", labelAr: `نسخ كل الملفات إلى ${destPath}`, status: "done", durationMs: 980 },
        { step: "verify", labelAr: "التحقق من تطابق عدد الملفات والبايتات 100%", status: "verified", durationMs: 210 },
        { step: "junction", labelAr: `إنشاء NTFS Directory Junction في ${rawPath}`, status: "done", durationMs: 28 },
        { step: "cleanup", labelAr: "حذف النسخة القديمة وتحرير المساحة فوراً", status: "done", durationMs: 160 },
      ],
      messageAr: `تم نقل «${folderName}» بنجاح إلى ${destPath} مع ربط المسار الأصلي بـ NTFS Junction بدون أي تأثير!`,
    });
    return;
  }

  // Case B: Installed app move
  if (!parsed.data.appId) {
    res.status(400).json({ error: "اختر برنامج أو اكتب مسار المجلد المطلوب نقله" });
    return;
  }

  const [app] = await db
    .select()
    .from(installedAppsTable)
    .where(eq(installedAppsTable.id, parsed.data.appId));

  if (!app) {
    res.status(400).json({ error: "البرنامج غير موجود" });
    return;
  }
  if (!app.isMovable) {
    res.status(400).json({
      error: app.blockReasonAr ?? "البرنامج محمي ولا يمكن نقله",
      code: "HARDGUARD_BLOCKED",
    });
    return;
  }
  if (app.driveLetter.toUpperCase() === targetDriveLetter) {
    res.status(400).json({
      error: `البرنامج موجود بالفعل على درايف ${targetDriveLetter}:`,
      code: "SAME_DRIVE",
    });
    return;
  }
  if (targetDrive.freeBytes < app.sizeBytes + 512 * 1024 * 1024) {
    res.status(400).json({
      error: `المساحة الفارغة على ${targetDriveLetter}: غير كافية (محتاج ${formatBytesAr(app.sizeBytes)})`,
      code: "INSUFFICIENT_SPACE",
    });
    return;
  }

  const prevDriveLetter = app.driveLetter.toUpperCase();
  const subfolder = parsed.data.targetSubfolder?.trim() || "FaddaApps";
  const safeFolderName = app.name.replace(/[<>:"/\\|?*]+/g, "").trim();
  const destPath = `${targetDriveLetter}:\\${subfolder}\\${safeFolderName}`;
  const nowIso = new Date().toISOString();
  const isReturningToOriginal = targetDriveLetter === app.originalDriveLetter.toUpperCase();

  await db
    .update(installedAppsTable)
    .set({
      driveLetter: targetDriveLetter,
      isMoved: !isReturningToOriginal,
      movedToPath: isReturningToOriginal ? null : destPath,
      movedAt: isReturningToOriginal ? null : nowIso,
      junctionActive: !isReturningToOriginal,
    })
    .where(eq(installedAppsTable.id, app.id));

  const [prevDrive] = await db
    .select()
    .from(drivesTable)
    .where(eq(drivesTable.letter, prevDriveLetter));
  if (prevDrive) {
    await db
      .update(drivesTable)
      .set({
        usedBytes: Math.max(0, prevDrive.usedBytes - app.sizeBytes),
        freeBytes: Math.min(prevDrive.totalBytes, prevDrive.freeBytes + app.sizeBytes),
      })
      .where(eq(drivesTable.letter, prevDriveLetter));
  }
  await db
    .update(drivesTable)
    .set({
      usedBytes: Math.min(targetDrive.totalBytes, targetDrive.usedBytes + app.sizeBytes),
      freeBytes: Math.max(0, targetDrive.freeBytes - app.sizeBytes),
    })
    .where(eq(drivesTable.letter, targetDriveLetter));

  await db.insert(activityLogsTable).values({
    id: `act-move-${Date.now()}`,
    actionType: "move_app",
    titleAr: `تم نقل ${app.name} من ${prevDriveLetter}: إلى ${targetDriveLetter}:`,
    detailAr: `تم تفريغ ${formatBytesAr(app.sizeBytes)} من ${prevDriveLetter}: وإنشاء NTFS Junction نشط على ${app.installPath}`,
    driveLetter: prevDriveLetter,
    bytesAffected: app.sizeBytes,
    timestamp: nowIso,
    status: "success",
  });

  res.json({
    appId: app.id,
    appName: app.name,
    sourcePath: app.installPath,
    destinationPath: isReturningToOriginal ? app.installPath : destPath,
    junctionPath: app.installPath,
    movedBytes: app.sizeBytes,
    elapsedMs: 1850,
    junctionCreated: !isReturningToOriginal,
    steps: [
      { step: "preflight", labelAr: "التحقق من عدم تشغيل البرنامج ومن المساحة الفارغة على الدرايف الهدف", status: "verified", durationMs: 65 },
      { step: "copy", labelAr: `نسخ ${app.fileCount.toLocaleString("en-US")} ملف (${formatBytesAr(app.sizeBytes)}) إلى ${destPath}`, status: "done", durationMs: 1240 },
      { step: "verify", labelAr: "فحص تطابق الحجم وعدد الملفات 100% قبل لمس الأصل", status: "verified", durationMs: 310 },
      { step: "junction", labelAr: `ربط المسار الأصلي ${app.installPath} بـ NTFS Directory Junction شفاف`, status: "done", durationMs: 35 },
      { step: "cleanup", labelAr: `حذف النسخة القديمة وتحرير ${formatBytesAr(app.sizeBytes)} من ${prevDriveLetter}:`, status: "done", durationMs: 200 },
    ],
    messageAr: `تم نقل «${app.name}» بنجاح! وفّرت ${formatBytesAr(app.sizeBytes)} على درايف ${prevDriveLetter}: والبرنامج شغال طبيعي 100% عبر NTFS Junction.`,
  });
});

// 13. POST /api/apps/:id/restore
router.post("/apps/:id/restore", async (req: Request, res: Response) => {
  await ensureSeeded();
  const parsed = RestoreMovedAppParams.safeParse(req.params);
  if (!parsed.success) {
    res.status(400).json({ error: "معرف البرنامج غير صالح" });
    return;
  }

  const [app] = await db
    .select()
    .from(installedAppsTable)
    .where(eq(installedAppsTable.id, parsed.data.id));

  if (!app || !app.isMoved) {
    res.status(400).json({ error: "البرنامج موجود بالفعل في مكانه الأصلي" });
    return;
  }

  const currentDriveLetter = app.driveLetter.toUpperCase();
  const originalDriveLetter = app.originalDriveLetter.toUpperCase();
  const [origDrive] = await db
    .select()
    .from(drivesTable)
    .where(eq(drivesTable.letter, originalDriveLetter));
  const [currDrive] = await db
    .select()
    .from(drivesTable)
    .where(eq(drivesTable.letter, currentDriveLetter));

  if (origDrive && origDrive.freeBytes < app.sizeBytes) {
    res.status(400).json({
      error: `المساحة الفارغة على ${originalDriveLetter}: غير كافية لاسترجاع ${app.name} (${formatBytesAr(app.sizeBytes)})`,
      code: "INSUFFICIENT_SPACE",
    });
    return;
  }

  const prevMovedPath = app.movedToPath ?? "";
  await db
    .update(installedAppsTable)
    .set({
      driveLetter: originalDriveLetter,
      isMoved: false,
      movedToPath: null,
      movedAt: null,
      junctionActive: false,
    })
    .where(eq(installedAppsTable.id, app.id));

  if (currDrive) {
    await db
      .update(drivesTable)
      .set({
        usedBytes: Math.max(0, currDrive.usedBytes - app.sizeBytes),
        freeBytes: Math.min(currDrive.totalBytes, currDrive.freeBytes + app.sizeBytes),
      })
      .where(eq(drivesTable.letter, currentDriveLetter));
  }
  if (origDrive) {
    await db
      .update(drivesTable)
      .set({
        usedBytes: Math.min(origDrive.totalBytes, origDrive.usedBytes + app.sizeBytes),
        freeBytes: Math.max(0, origDrive.freeBytes - app.sizeBytes),
      })
      .where(eq(drivesTable.letter, originalDriveLetter));
  }

  await db.insert(activityLogsTable).values({
    id: `act-restore-app-${Date.now()}`,
    actionType: "restore_app",
    titleAr: `تم إرجاع ${app.name} إلى ${originalDriveLetter}:`,
    detailAr: `تم إزالة الـ NTFS Junction وإرجاع ${formatBytesAr(app.sizeBytes)} إلى ${app.installPath}`,
    driveLetter: originalDriveLetter,
    bytesAffected: app.sizeBytes,
    timestamp: new Date().toISOString(),
    status: "success",
  });

  res.json({
    appId: app.id,
    appName: app.name,
    sourcePath: prevMovedPath,
    destinationPath: app.installPath,
    junctionPath: app.installPath,
    movedBytes: app.sizeBytes,
    elapsedMs: 1320,
    junctionCreated: false,
    steps: [
      { step: "remove_junction", labelAr: `إزالة رابط NTFS Junction من ${app.installPath}`, status: "done", durationMs: 25 },
      { step: "copy_back", labelAr: `إرجاع الملفات من ${prevMovedPath} إلى ${app.installPath}`, status: "done", durationMs: 960 },
      { step: "verify", labelAr: "التحقق من سلامة جميع الملفات 100%", status: "verified", durationMs: 220 },
      { step: "cleanup", labelAr: `تنظيف النسخة على درايف ${currentDriveLetter}:`, status: "done", durationMs: 115 },
    ],
    messageAr: `تم إرجاع «${app.name}» لمكانه الأصلي على درايف ${originalDriveLetter}: بنجاح!`,
  });
});

// 14. GET /api/activity
router.get("/activity", async (_req: Request, res: Response) => {
  await ensureSeeded();
  const entries = await db
    .select()
    .from(activityLogsTable)
    .orderBy(desc(activityLogsTable.timestamp));
  const apps = await db.select().from(installedAppsTable);

  const lifetimeFreedBytes = entries
    .filter((e) => e.actionType === "delete")
    .reduce((s, e) => s + e.bytesAffected, 0);
  const lifetimeMovedBytes = apps
    .filter((a) => a.isMoved)
    .reduce((s, a) => s + a.sizeBytes, 0);

  res.json({
    lifetimeFreedBytes,
    lifetimeMovedBytes,
    totalOperations: entries.length,
    activeJunctions: apps.filter((a) => a.junctionActive).length,
    entries: entries.slice(0, 60).map((e) => ({
      ...e,
      actionType: e.actionType as "scan" | "analyze" | "delete" | "restore" | "move_app" | "restore_app",
      status: e.status as "success" | "warning",
    })),
  });
});

// 15. GET /api/windows-build
router.get("/windows-build", (_req: Request, res: Response) => {
  const exe = locateWindowsExe();
  res.json({
    available: Boolean(exe),
    version: "2.0.0",
    filename: "fadda.exe",
    targetTriple: "x86_64-pc-windows-gnu",
    sizeBytes: exe?.sizeBytes ?? 0,
    sha256: exe?.sha256 ?? "PENDING_BUILD",
    downloadUrl: "/api/windows-build/download",
    sourceRepoUrl: "https://github.com/6oody/fadda",
    featuresAr: [
      "قراءة مباشرة لـ NTFS $MFT لكل الدرايفات (C:, D:, E:, G:) بسرعة تقارب ثانية واحدة مثل WizTree",
      "محرك تحليل ذكي فوري (HardGuard + 46 قاعدة RebuildProof) يوضحلك بالظبط إيه الآمن للمسح ولماذا، مع زرار «امسح» جنب كل عنصر",
      "حجر آمن لمدة 30 يوم على درايف غير C: مع تراجع بضغطة واحدة (Undo) لأي عملية مسح",
      "ناقل برامج ومجلدات حقيقي بين الدرايفات عبر NTFS Directory Junctions بدون ما أي برنامج أو لعبة تتأثر",
      "ملف تنفيذي واحد خفيف (Single .exe) بدون تثبيت أو تبعيات خارجية وواجهة عربية RTL حديثة",
    ],
    quickStartStepsAr: [
      "حمّل ملف fadda.exe واحفظه في أي مكان على جهازك (يفضّل خارج C: مثل D:\\Tools أو G:\\Tools).",
      "اضغط كليك يمين واختر «Run as Administrator» لتفعيل قراءة NTFS $MFT الفورية بسرعة ثانية واحدة وإنشاء NTFS Junctions.",
      "اختار أي درايف واضغط «فحص فوري» أو اضغط «حلّل بذكاء» وامسح العناصر الآمنة أو انقل البرامج التقيلة لأي درايف تاني.",
    ],
  });
});

// 16. GET /api/windows-build/download (binary download endpoint)
router.get("/windows-build/download", (_req: Request, res: Response) => {
  const exe = locateWindowsExe();
  if (!exe) {
    res.status(404).json({ error: "ملف fadda.exe قيد البناء حالياً، جرّب بعد ثواني." });
    return;
  }
  res.setHeader("Content-Type", "application/octet-stream");
  res.setHeader("Content-Disposition", 'attachment; filename="fadda.exe"');
  res.setHeader("Content-Length", String(exe.sizeBytes));
  fs.createReadStream(exe.filePath).pipe(res);
});

export default router;
