import {
  pgTable,
  text,
  bigint,
  integer,
  boolean,
  doublePrecision,
  jsonb,
} from "drizzle-orm/pg-core";

export const drivesTable = pgTable("fadda_drives", {
  letter: text("letter").primaryKey(),
  label: text("label").notNull(),
  filesystem: text("filesystem").notNull().default("NTFS"),
  driveType: text("drive_type").notNull(),
  totalBytes: bigint("total_bytes", { mode: "number" }).notNull(),
  usedBytes: bigint("used_bytes", { mode: "number" }).notNull(),
  freeBytes: bigint("free_bytes", { mode: "number" }).notNull(),
  isSystemDrive: boolean("is_system_drive").notNull().default(false),
  scanMode: text("scan_mode").notNull().default("MFT_DIRECT"),
  lastScanMs: doublePrecision("last_scan_ms").notNull().default(420),
  totalFiles: integer("total_files").notNull().default(0),
  totalFolders: integer("total_folders").notNull().default(0),
  treeJson: jsonb("tree_json").notNull(),
  largestFilesJson: jsonb("largest_files_json").notNull(),
});

export const cleanupItemsTable = pgTable("fadda_cleanup_items", {
  id: text("id").primaryKey(),
  driveLetter: text("drive_letter").notNull(),
  path: text("path").notNull(),
  name: text("name").notNull(),
  ownerApp: text("owner_app").notNull(),
  categoryId: text("category_id").notNull(),
  categoryAr: text("category_ar").notNull(),
  tier: text("tier").notNull(), // SAFE | REVIEW | PROTECTED
  sizeBytes: bigint("size_bytes", { mode: "number" }).notNull(),
  fileCount: integer("file_count").notNull().default(0),
  reasonAr: text("reason_ar").notNull(),
  reasonEn: text("reason_en").notNull(),
  ruleId: text("rule_id").notNull(),
  autoRebuilds: boolean("auto_rebuilds").notNull().default(true),
  confidence: doublePrecision("confidence").notNull().default(1.0),
  isDeleted: boolean("is_deleted").notNull().default(false),
  deletedAt: text("deleted_at"),
});

export const quarantineEntriesTable = pgTable("fadda_quarantine_entries", {
  id: text("id").primaryKey(),
  itemId: text("item_id").notNull(),
  name: text("name").notNull(),
  ownerApp: text("owner_app").notNull(),
  originalPath: text("original_path").notNull(),
  driveLetter: text("drive_letter").notNull(),
  quarantinePath: text("quarantine_path").notNull(),
  sizeBytes: bigint("size_bytes", { mode: "number" }).notNull(),
  fileCount: integer("file_count").notNull().default(0),
  deletedAt: text("deleted_at").notNull(),
  expiresAt: text("expires_at").notNull(),
  restored: boolean("restored").notNull().default(false),
});

export const installedAppsTable = pgTable("fadda_installed_apps", {
  id: text("id").primaryKey(),
  name: text("name").notNull(),
  publisher: text("publisher").notNull(),
  category: text("category").notNull(), // game | creative | dev | browser | utility | media
  driveLetter: text("drive_letter").notNull(),
  originalDriveLetter: text("original_drive_letter").notNull(),
  installPath: text("install_path").notNull(),
  sizeBytes: bigint("size_bytes", { mode: "number" }).notNull(),
  fileCount: integer("file_count").notNull().default(0),
  isMovable: boolean("is_movable").notNull().default(true),
  blockReasonAr: text("block_reason_ar"),
  isMoved: boolean("is_moved").notNull().default(false),
  movedToPath: text("moved_to_path"),
  movedAt: text("moved_at"),
  junctionActive: boolean("junction_active").notNull().default(false),
  isRunning: boolean("is_running").notNull().default(false),
});

export const activityLogsTable = pgTable("fadda_activity_logs", {
  id: text("id").primaryKey(),
  actionType: text("action_type").notNull(), // scan | analyze | delete | restore | move_app | restore_app
  titleAr: text("title_ar").notNull(),
  detailAr: text("detail_ar").notNull(),
  driveLetter: text("drive_letter").notNull(),
  bytesAffected: bigint("bytes_affected", { mode: "number" }).notNull().default(0),
  timestamp: text("timestamp").notNull(),
  status: text("status").notNull().default("success"),
});
