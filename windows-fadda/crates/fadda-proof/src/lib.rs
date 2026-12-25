//! P1 Recommendation Evidence + System-Level REVIEW Category Probe.
//! CRITICAL INVARIANT: `ProvenSafeToken` remains opaque and required by fadda-exec.
//! Current path/tag rules, indexed age, AI and references do not establish
//! independent ownership, inactive use, or rebuild availability. They cannot
//! mint or reauthorize a SAFE cleanup. Preserve review observations only.
//! System categories requiring OS APIs or user consent (hiberfil.sys, pagefile.sys, Windows.old,
//! WinSxS, Recycle Bin, Prefetch, Installer $PatchCache$, System Restore) are emitted strictly
//! as `VerdictTier::Review` with NO `ProvenSafeToken`.

pub mod review_detail;

use fadda_core::{AiSuggestion, AnalyzedItem, NetRefLabel, NetRefVerdict, VerdictTier};
use fadda_guard::{normalize_path_lower, HardGuard};
use std::fs;
use std::path::{Path, PathBuf};

const CACHE_DIR_TAG_MAX_BYTES: usize = 4096;
const CACHE_DIR_TAG_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

fn cache_dir_tag_digest(bytes: &[u8]) -> Option<[u8; 32]> {
    (bytes.len() <= CACHE_DIR_TAG_MAX_BYTES && bytes.starts_with(CACHE_DIR_TAG_SIGNATURE))
        .then(|| fadda_core::sha256(bytes))
}

#[derive(Debug, Clone)]
#[allow(dead_code)] // Legacy evidence can be inspected in tests, never minted.
enum RebuildEvidence {
    Rule(&'static RebuildRule),
    // Kept as a legacy evidence type so revalidation can explicitly refuse
    // prior tag-only evidence; the current mint path cannot construct it.
    #[allow(dead_code)]
    CacheDirTag([u8; 32]),
}

impl RebuildEvidence {
    fn matches_current_at(
        &self,
        _norm: &str,
        _check_guard: impl FnOnce() -> bool,
        _current_tag: impl FnOnce() -> Option<[u8; 32]>,
    ) -> bool {
        // Every currently representable legacy proof is path/tag evidence
        // only. No independent live ownership/activity/rebuild proof exists.
        // Refuse before guard/tag callbacks rather than reauthorizing by path.
        false
    }

    #[cfg(test)]
    fn matches_current(
        &self,
        current_rule: Option<&RebuildRule>,
        current_tag: impl FnOnce() -> Option<[u8; 32]>,
    ) -> bool {
        match self {
            Self::Rule(expected) => {
                !rule_requires_review(expected)
                    && current_rule.is_some_and(|current| std::ptr::eq(*expected, current))
            }
            // Equality is only an evidence-byte check. matches_current_at
            // rejects tag-only evidence before this helper is reached.
            Self::CacheDirTag(expected) => current_tag().as_ref() == Some(expected),
        }
    }
}

/// Opaque legacy capability type required by the executor. Current evidence
/// can never construct a validated token; revalidation refuses legacy proofs.
#[derive(Debug, Clone)]
pub struct ProvenSafeToken {
    path: PathBuf,
    evidence: RebuildEvidence,
    is_temp_or_cache: bool,
}

impl ProvenSafeToken {
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn rule_id(&self) -> &str {
        match &self.evidence {
            RebuildEvidence::Rule(rule) => rule.id,
            RebuildEvidence::CacheDirTag(_) => "cachedir_tag",
        }
    }
    pub fn owner_app(&self) -> &str {
        match &self.evidence {
            RebuildEvidence::Rule(rule) => rule.owner,
            RebuildEvidence::CacheDirTag(_) => "CACHEDIR.TAG",
        }
    }
    pub fn is_temp_or_cache(&self) -> bool {
        self.is_temp_or_cache
    }
}

#[derive(Debug, Clone)]
pub struct RebuildRule {
    pub id: &'static str,
    pub owner: &'static str,
    pub path_contains: &'static str,
    pub reason_ar: &'static str,
    pub reason_en: &'static str,
    pub min_age_days: u32,
}

/// Documented cloud-backed Electron / WebView2 apps whose Service Worker / WebStorage `CacheStorage`
/// is strictly an HTTP asset cache re-fetched from cloud servers (distinct from IndexedDB / Local Storage).
const CLOUD_CACHESTORAGE_APPS: &[&str] = &[
    "\\appdata\\roaming\\notion\\",
    "\\microsoft\\msteams\\",
    "\\appdata\\roaming\\code\\",
    "\\microsoft\\olk\\",
    "\\appdata\\roaming\\discord\\",
    "\\appdata\\roaming\\canva\\",
    "\\appdata\\roaming\\framer\\",
    "\\appdata\\roaming\\figma\\",
    "\\appdata\\roaming\\perplexity\\",
    "\\appdata\\roaming\\slack\\",
    "\\claude\\",
];

/// Electron / VS Code-family apps whose `CachedData` holds V8 bytecode snapshots regenerated on launch.
const ELECTRON_CACHEDDATA_APPS: &[&str] = &[
    "\\appdata\\roaming\\code\\",
    "\\appdata\\roaming\\antigravity ide\\",
    "\\appdata\\roaming\\cursor\\",
];

/// Deterministic recommendation rules (v1.3): documented rebuildable caches plus
/// review-only mixed temporary trees, offline-sensitive pip caches and diagnostics.

pub const RULES: &[RebuildRule] = &[
    // --- Documented system-level cache / diagnostic categories ---
    RebuildRule {
        id: "win_temp",
        owner: "Windows",
        path_contains: "\\windows\\temp",
        reason_ar: "ملفات ويندوز المؤقتة؛ محتاجة مراجعة الاستخدام قبل التنضيف",
        reason_en: "Windows temporary files; active use and disposal need review",
        min_age_days: 0,
    },
    RebuildRule {
        id: "user_temp",
        owner: "Windows",
        path_contains: "\\appdata\\local\\temp",
        reason_ar: "ملفات مؤقتة للمستخدم؛ ممكن تشمل شغل لسه ما اكتملش",
        reason_en: "User temporary files; may include unfinished work",
        min_age_days: 0,
    },
    // No Windows Update download/old-download proof: path/age do not establish
    // that servicing no longer needs the files. Delivery Optimization also
    // requires OS-managed pin/eligibility evidence, not a directory/tag name.
    RebuildRule {
        id: "win_wer",
        owner: "Windows Error Reporting",
        path_contains: "\\microsoft\\windows\\wer\\reportarchive",
        reason_ar: "أرشيف تقارير أخطاء ويندوز؛ ممكن تحتاجه لتشخيص الأعطال",
        reason_en:
            "Windows Error Reporting archive; local reports may still be needed for troubleshooting",
        min_age_days: 7,
    },
    RebuildRule {
        id: "win_crashdumps",
        owner: "Windows",
        path_contains: "\\appdata\\local\\crashdumps",
        reason_ar: "ملفات تشخيص أعطال؛ ممكن تحتاجها للمراجعة",
        reason_en: "Application crash dumps; may still be needed for troubleshooting",
        min_age_days: 3,
    },
    // Explorer contains more than thumbnail caches. Keep it out of these
    // directory rules until thumbnail-cache files can be proven individually.
    RebuildRule {
        id: "win_cryptnet_urlcache",
        owner: "Windows CryptoAPI",
        path_contains: "\\appdata\\locallow\\microsoft\\cryptneturlcache\\content",
        reason_ar: "كاش شهادات Cryptnet لويندوز، بيتحمل تاني تلقائي",
        reason_en: "Windows Cryptnet URL certificate cache, re-fetched automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "win_rdp_bitmap_cache",
        owner: "Windows Remote Desktop",
        path_contains: "\\appdata\\local\\microsoft\\terminal server client\\cache",
        reason_ar: "كاش صور سطح المكتب البعيد، بيتبني تاني تلقائي",
        reason_en: "RDP bitmap cache, rebuilt automatically on connect",
        min_age_days: 0,
    },
    // --- Chromium / Electron / WebView2 structural cache proofs (AppData-scoped in match_rule_norm) ---
    RebuildRule {
        id: "chromium_cache_data",
        owner: "Chromium/Electron/WebView2",
        path_contains: "\\cache\\cache_data",
        reason_ar: "كاش HTTP لتطبيقات Chromium/Electron، بيتبني تاني تلقائي",
        reason_en: "Chromium/Electron/WebView2 HTTP Cache_Data, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "chromium_component_crx_cache",
        owner: "Chromium/WebView2",
        path_contains: "\\component_crx_cache",
        reason_ar: "كاش حزم تحديثات مكونات Chromium، بيتحمل تاني عند الحاجة",
        reason_en: "Chromium component updater CRX archive cache, re-downloaded on demand",
        min_age_days: 0,
    },
    RebuildRule {
        id: "chromium_grshadercache",
        owner: "Chromium/Electron/WebView2",
        path_contains: "\\grshadercache",
        reason_ar: "كاش شيدرز Skia/ANGLE، بيتبني تاني تلقائي",
        reason_en: "Chromium GrShaderCache, rebuilt automatically by GPU driver",
        min_age_days: 0,
    },
    RebuildRule {
        id: "chromium_gpucache",
        owner: "Chromium/Electron/WebView2",
        path_contains: "\\gpucache",
        reason_ar: "كاش كارت الشاشة للتطبيق، بيتبني تاني تلقائي",
        reason_en: "Chromium GPUCache, rebuilt automatically on render",
        min_age_days: 0,
    },
    RebuildRule {
        id: "chromium_dawn_webgpu",
        owner: "Chromium/Electron/WebView2",
        path_contains: "\\dawnwebgpucache",
        reason_ar: "كاش WebGPU للتطبيق، بيتبني تاني تلقائي",
        reason_en: "Chromium Dawn WebGPU shader cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "chromium_dawn_graphite",
        owner: "Chromium/Electron/WebView2",
        path_contains: "\\dawngraphitecache",
        reason_ar: "كاش Graphite GPU للتطبيق، بيتبني تاني تلقائي",
        reason_en: "Chromium Dawn Graphite cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "chromium_sw_scriptcache",
        owner: "Chromium/Electron/WebView2",
        path_contains: "\\service worker\\scriptcache",
        reason_ar: "كاش سكربتات Service Worker، بيتبني تاني تلقائي",
        reason_en: "Chromium Service Worker ScriptCache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "chromium_shared_dict_cache",
        owner: "Chromium/Electron",
        path_contains: "\\shared dictionary\\cache",
        reason_ar: "كاش قواميس الضغط HTTP، بيتحمل تاني تلقائي",
        reason_en: "Chromium Shared Dictionary HTTP cache, re-fetched automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "chromium_browsermetrics",
        owner: "Chromium/WebView2",
        path_contains: "\\browsermetrics",
        reason_ar: "ملفات قياسات أداء مؤقتة، آمنة للمسح",
        reason_en: "Chromium BrowserMetrics temporary telemetry buffers",
        min_age_days: 0,
    },
    RebuildRule {
        id: "cloud_app_cachestorage",
        owner: "Cloud Electron/WebView2 App",
        path_contains: "\\cachestorage",
        reason_ar: "كاش ملفات التطبيق السحابي (CacheStorage)، بيتحمل تاني من السيرفر",
        reason_en: "Cloud-backed app Service Worker CacheStorage, re-fetched from server",
        min_age_days: 0,
    },
    // --- Browser-specific & WebView2 caches ---
    RebuildRule {
        id: "chrome_cache",
        owner: "Google Chrome",
        path_contains: "\\google\\chrome\\user data\\default\\cache",
        reason_ar: "كاش متصفح كروم، بيتبني تاني تلقائي",
        reason_en: "Chrome HTTP cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "chrome_gpu_cache",
        owner: "Google Chrome",
        path_contains: "\\google\\chrome\\user data\\default\\gpucache",
        reason_ar: "كاش كارت الشاشة لكروم، بيتبني تاني تلقائي",
        reason_en: "Chrome GPU shader cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "edge_cache",
        owner: "Microsoft Edge",
        path_contains: "\\microsoft\\edge\\user data\\default\\cache",
        reason_ar: "كاش متصفح إيدج، بيتبني تاني تلقائي",
        reason_en: "Edge HTTP cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "edge_gpu_cache",
        owner: "Microsoft Edge",
        path_contains: "\\microsoft\\edge\\user data\\default\\gpucache",
        reason_ar: "كاش كارت الشاشة لإيدج، بيتبني تاني تلقائي",
        reason_en: "Edge GPU shader cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "edge_dawn_cache",
        owner: "Microsoft Edge",
        path_contains: "\\microsoft\\edge\\user data\\default\\dawnwebgpucache",
        reason_ar: "كاش WebGPU لإيدج، بيتبني تاني تلقائي",
        reason_en: "Edge Dawn WebGPU cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "brave_cache",
        owner: "Brave Browser",
        path_contains: "\\bravesoftware\\brave-browser\\user data\\default\\cache",
        reason_ar: "كاش متصفح بريف، بيتبني تاني تلقائي",
        reason_en: "Brave HTTP cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "vivaldi_cache",
        owner: "Vivaldi Browser",
        path_contains: "\\vivaldi\\user data\\default\\cache",
        reason_ar: "كاش متصفح فيفالدي، بيتبني تاني تلقائي",
        reason_en: "Vivaldi HTTP cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "vivaldi_gpu_cache",
        owner: "Vivaldi Browser",
        path_contains: "\\vivaldi\\user data\\default\\gpucache",
        reason_ar: "كاش كارت الشاشة لفيفالدي، بيتبني تاني تلقائي",
        reason_en: "Vivaldi GPU cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "operagx_cache",
        owner: "Opera GX",
        path_contains: "\\opera software\\opera gx stable\\default\\cache",
        reason_ar: "كاش متصفح أوبرا GX، بيتبني تاني تلقائي",
        reason_en: "Opera GX HTTP cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "operagx_gpu_cache",
        owner: "Opera GX",
        path_contains: "\\opera software\\opera gx stable\\default\\gpucache",
        reason_ar: "كاش كارت الشاشة لأوبرا GX، بيتبني تاني تلقائي",
        reason_en: "Opera GX GPU cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "firefox_cache2",
        owner: "Mozilla Firefox",
        path_contains: "\\mozilla\\firefox\\profiles\\",
        reason_ar: "كاش فايرفوكس، بيتبني تاني تلقائي",
        reason_en: "Firefox cache2 entries, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "zen_cache2",
        owner: "Zen Browser",
        path_contains: "\\zen\\profiles\\",
        reason_ar: "كاش متصفح Zen، بيتبني تاني تلقائي",
        reason_en: "Zen Browser cache2 entries, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "qtwebengine_cache",
        owner: "QtWebEngine",
        path_contains: "\\qtwebengine\\default\\cache",
        reason_ar: "كاش متصفح QtWebEngine المدمج، بيتبني تاني تلقائي",
        reason_en: "QtWebEngine HTTP cache, rebuilt automatically",
        min_age_days: 0,
    },
    // --- GPU & DirectX shader caches ---
    RebuildRule {
        id: "nvidia_dxcache",
        owner: "NVIDIA Driver",
        path_contains: "\\nvidia\\dxcache",
        reason_ar: "كاش شيدرز إنفيديا، الدرايفر بيبنيه تاني تلقائي",
        reason_en: "NVIDIA DirectX shader cache, rebuilt by driver",
        min_age_days: 0,
    },
    RebuildRule {
        id: "nvidia_glcache",
        owner: "NVIDIA Driver",
        path_contains: "\\nvidia\\glcache",
        reason_ar: "كاش OpenGL لإنفيديا، بيتبني تاني تلقائي",
        reason_en: "NVIDIA OpenGL cache, rebuilt by driver",
        min_age_days: 0,
    },
    RebuildRule {
        id: "amd_dxcache",
        owner: "AMD Driver",
        path_contains: "\\amd\\dxcache",
        reason_ar: "كاش شيدرز AMD، بيتبني تاني تلقائي",
        reason_en: "AMD DirectX shader cache, rebuilt by driver",
        min_age_days: 0,
    },
    RebuildRule {
        id: "d3d_shadercache",
        owner: "DirectX",
        path_contains: "\\appdata\\local\\d3dscache",
        reason_ar: "كاش Direct3D، ويندوز بيبنيه تاني تلقائي",
        reason_en: "Direct3D shader cache, rebuilt automatically",
        min_age_days: 0,
    },
    // --- Developer package caches ---
    RebuildRule {
        id: "pip_cache",
        owner: "Python pip",
        path_contains: "\\appdata\\local\\pip\\cache",
        reason_ar: "كاش pip؛ ممكن تحتاج الملفات للتثبيت من غير إنترنت",
        reason_en: "Python pip cache; contents may be needed for offline installs",
        min_age_days: 0,
    },
    RebuildRule {
        id: "yarn_cache",
        owner: "Yarn",
        path_contains: "\\appdata\\local\\yarn\\cache",
        reason_ar: "كاش حزم Yarn، بيتحمل تاني تلقائي",
        reason_en: "Yarn cache, re-downloaded on install",
        min_age_days: 0,
    },
    RebuildRule {
        id: "cargo_cache",
        owner: "Rust Cargo",
        path_contains: "\\.cargo\\registry\\cache",
        reason_ar: "كاش حزم Rust Cargo، بيتحمل تاني تلقائي",
        reason_en: "Cargo crates cache, re-downloaded on build",
        min_age_days: 0,
    },
    RebuildRule {
        id: "nuget_cache",
        owner: "NuGet",
        path_contains: "\\appdata\\local\\nuget\\v3-cache",
        reason_ar: "كاش NuGet، بيتحمل تاني تلقائي",
        reason_en: "NuGet v3 HTTP cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "javacpp_cache",
        owner: "JavaCPP",
        path_contains: "\\.javacpp\\cache",
        reason_ar: "كاش مكتبات JavaCPP، بيتفك تاني تلقائي عند التشغيل",
        reason_en: "JavaCPP extracted native library cache, re-extracted on launch",
        min_age_days: 0,
    },
    // --- Documented desktop app caches & scratch temps ---
    RebuildRule {
        id: "vscode_cache",
        owner: "VS Code",
        path_contains: "\\appdata\\roaming\\code\\cache",
        reason_ar: "كاش VS Code، بيتبني تاني تلقائي",
        reason_en: "VS Code cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "electron_cacheddata",
        owner: "VS Code / Electron IDE",
        path_contains: "\\cacheddata",
        reason_ar: "كاش بيانات V8 المترجمة للـ IDE، بيتبني تاني تلقائي",
        reason_en: "Electron IDE CachedData bytecode cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "discord_cache",
        owner: "Discord",
        path_contains: "\\appdata\\roaming\\discord\\cache",
        reason_ar: "كاش ديسكورد، بيتبني تاني تلقائي",
        reason_en: "Discord media cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "spotify_cache",
        owner: "Spotify",
        path_contains: "\\appdata\\local\\spotify\\data",
        reason_ar: "كاش أغاني سبوتيفاي، بيتحمل تاني تلقائي",
        reason_en: "Spotify streaming cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "spotify_browser_cache",
        owner: "Spotify",
        path_contains: "\\appdata\\local\\spotify\\browser\\cache",
        reason_ar: "كاش متصفح سبوتيفاي، بيتبني تاني تلقائي",
        reason_en: "Spotify browser cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "steam_htmlcache",
        owner: "Steam",
        path_contains: "\\appdata\\local\\steam\\htmlcache",
        reason_ar: "كاش متصفح ستيم، بيتبني تاني تلقائي",
        reason_en: "Steam browser HTML cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "riot_cache",
        owner: "Riot Client",
        path_contains: "\\appdata\\roaming\\riot client\\cache",
        reason_ar: "كاش Riot Client، بيتبني تاني تلقائي",
        reason_en: "Riot Client HTTP cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "riot_ux_cache",
        owner: "Riot Client",
        path_contains: "\\appdata\\roaming\\riot-client-ux\\cache",
        reason_ar: "كاش واجهة Riot Client، بيتبني تاني تلقائي",
        reason_en: "Riot Client UX cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "notion_cache",
        owner: "Notion",
        path_contains: "\\appdata\\roaming\\notion\\partitions\\notion\\cache",
        reason_ar: "كاش تطبيق Notion، بيتبني تاني تلقائي",
        reason_en: "Notion HTTP cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "canva_cache",
        owner: "Canva",
        path_contains: "\\appdata\\roaming\\canva\\cache",
        reason_ar: "كاش تطبيق Canva، بيتبني تاني تلقائي",
        reason_en: "Canva HTTP cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "obsidian_cache",
        owner: "Obsidian",
        path_contains: "\\appdata\\roaming\\obsidian\\cache",
        reason_ar: "كاش تطبيق Obsidian، بيتبني تاني تلقائي",
        reason_en: "Obsidian HTTP cache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "affinity_temp",
        owner: "Serif Affinity",
        path_contains: "\\appdata\\roaming\\affinity\\affinity\\3.0\\temp",
        reason_ar: "ملفات جلسات Affinity للمراجعة؛ إغلاق الجلسة مش متحقق",
        reason_en: "Affinity session temp files; app closure and eligibility not verified",
        min_age_days: 1,
    },
    RebuildRule {
        id: "epic_cef_webcache",
        owner: "Epic Games Launcher",
        path_contains: "\\epicgameslauncher\\saved\\webcache",
        reason_ar: "كاش متصفح Epic Games المدمج، بيتبني تاني تلقائي",
        reason_en: "Epic Games Launcher CEF webcache, rebuilt automatically",
        min_age_days: 0,
    },
    RebuildRule {
        id: "valorant_cef_webcache",
        owner: "VALORANT",
        path_contains: "\\valorant\\saved\\webcache",
        reason_ar: "كاش متصفح VALORANT المدمج، بيتبني تاني تلقائي",
        reason_en: "VALORANT CEF webcache, rebuilt automatically",
        min_age_days: 0,
    },
    // --- Age-gated crash reports & dumps (min_age_days: 3) ---
    RebuildRule {
        id: "app_crashpad_reports",
        owner: "App Crashpad",
        path_contains: "\\crashpad\\reports",
        reason_ar: "تقارير أعطال Crashpad؛ ممكن تحتاجها للتشخيص",
        reason_en: "Crashpad reports; may still be needed for troubleshooting",
        min_age_days: 3,
    },
    RebuildRule {
        id: "app_crashreports",
        owner: "App CrashReports",
        path_contains: "\\crashreports\\reports",
        reason_ar: "تقارير أعطال؛ ممكن تحتاجها للتشخيص",
        reason_en: "Application CrashReports; review only",
        min_age_days: 3,
    },
    RebuildRule {
        id: "app_crash_reports_spaced",
        owner: "App Crash Reports",
        path_contains: "\\crash reports\\reports",
        reason_ar: "تقارير أعطال؛ ممكن تحتاجها للتشخيص",
        reason_en: "Application Crash Reports; review only",
        min_age_days: 3,
    },
    RebuildRule {
        id: "app_uwp_crashdumps",
        owner: "Windows App CrashDumps",
        path_contains: "\\ac\\crashdumps",
        reason_ar: "ملفات أعطال تطبيقات ويندوز؛ للمراجعة فقط",
        reason_en: "UWP crash dumps; review only",
        min_age_days: 3,
    },
    RebuildRule {
        id: "discord_crashlogs",
        owner: "Discord",
        path_contains: "\\appdata\\roaming\\discord\\module_data\\crashlogs",
        reason_ar: "سجلات أعطال ديسكورد؛ للمراجعة فقط",
        reason_en: "Discord crash logs; review only",
        min_age_days: 3,
    },
    // --- Age-gated scoped app diagnostic logs (NEVER Windows\Logs or ESE DataStore\Logs) ---
    RebuildRule {
        id: "msteams_logs",
        owner: "Microsoft Teams",
        path_contains: "\\microsoft\\msteams\\logs",
        reason_ar: "سجلات تشخيص Microsoft Teams؛ للمراجعة فقط",
        reason_en: "Microsoft Teams diagnostic logs; review only",
        min_age_days: 3,
    },
    RebuildRule {
        id: "discord_logs",
        owner: "Discord",
        path_contains: "\\appdata\\roaming\\discord\\logs",
        reason_ar: "سجلات تشخيص ديسكورد؛ للمراجعة فقط",
        reason_en: "Discord diagnostic logs; review only",
        min_age_days: 7,
    },
    RebuildRule {
        id: "adobe_logs",
        owner: "Adobe",
        path_contains: "\\appdata\\roaming\\adobe\\logs\\",
        reason_ar: "سجلات تشخيص برامج Adobe؛ للمراجعة فقط",
        reason_en: "Adobe diagnostic logs; review only",
        min_age_days: 7,
    },
    RebuildRule {
        id: "riot_client_logs",
        owner: "Riot Client",
        path_contains: "\\appdata\\local\\riot games\\riot client\\logs",
        reason_ar: "سجلات تشخيص Riot Client؛ للمراجعة فقط",
        reason_en: "Riot Client diagnostic logs; review only",
        min_age_days: 7,
    },
    RebuildRule {
        id: "glasswire_logs",
        owner: "GlassWire",
        path_contains: "\\appdata\\local\\glasswire\\client-full\\log",
        reason_ar: "سجلات تشخيص GlassWire؛ للمراجعة فقط",
        reason_en: "GlassWire diagnostic logs; review only",
        min_age_days: 7,
    },
    RebuildRule {
        id: "unreal_saved_logs",
        owner: "Unreal Engine App",
        path_contains: "\\saved\\logs",
        reason_ar: "سجلات تشغيل التطبيق؛ للمراجعة فقط",
        reason_en: "Unreal Engine diagnostic logs; review only",
        min_age_days: 7,
    },
    RebuildRule {
        id: "hytale_logs",
        owner: "Hytale",
        path_contains: "\\appdata\\local\\hytalesaves\\logs",
        reason_ar: "سجلات تشخيص؛ للمراجعة فقط",
        reason_en: "Application diagnostic logs; review only",
        min_age_days: 7,
    },
];

/// Pre-indexed sizes of system directories so `probe_system_review_items` avoids expensive re-walks.
#[derive(Debug, Default, Clone)]
pub struct SystemDirSizes {
    pub windows_old: u64,
    pub winsxs: u64,
    pub recycle_bin: u64,
    pub prefetch: u64,
    pub patch_cache: u64,
    pub system_volume_info: u64,
}

/// V1 matches the conventional Windows local-profile cache root only.
/// Do not grant proof to redirected, packaged, roaming, or nested lookalikes.
fn firefox_cache2_exact_path_v1(norm: &str) -> bool {
    let mut parts = norm.split('\\');
    let Some(drive) = parts.next().map(str::as_bytes) else {
        return false;
    };
    if drive.len() != 2 || !drive[0].is_ascii_lowercase() || drive[1] != b':' {
        return false;
    }
    let valid_name = |name: &str| {
        !name.contains('\u{fffd}')
            && fadda_core::storage::write_guard::validate_component(name).is_ok()
    };
    if parts.next() != Some("users") || !parts.next().is_some_and(valid_name) {
        return false;
    }
    for expected in ["appdata", "local", "mozilla", "firefox", "profiles"] {
        if parts.next() != Some(expected) {
            return false;
        }
    }
    parts.next().is_some_and(valid_name) && parts.next() == Some("cache2") && parts.next().is_none()
}

/// Negative-only fence for the retired npm rule's exact former text scope,
/// including prefix lookalikes. A generic tag cannot show that a local-only
/// package is recoverable or that the directory contains only npm cache data.
fn retired_npm_cache_scope(norm: &str) -> bool {
    norm.contains("\\appdata\\local\\npm-cache")
}

/// Negative-only fences: never promote OS-managed update/cache trees or
/// known installed dependency trees based on path, model, or generic tags.
/// Substring scope deliberately also refuses lookalikes of these retired
/// proofs; it grants no new write authority.
fn withheld_cleanup_scope(norm: &str) -> bool {
    retired_npm_cache_scope(norm)
        || norm.contains("\\windows\\softwaredistribution\\download")
        || norm.contains("\\windows\\softwaredistribution.old\\download")
        || norm.contains("\\deliveryoptimization\\cache")
        || norm.contains("\\.nuget\\packages")
        || norm.contains("\\site-packages")
}

// A folder name or indexed age cannot establish disposal of mixed Temp
// trees, or that package downloads/builds can be repeated offline. Match
// remains useful for review copy, never as proof of cleanup authority.
fn review_only_cleanup_scope(norm: &str) -> bool {
    norm.contains("\\windows\\temp")
        || norm.contains("\\appdata\\local\\temp")
        || norm.contains("\\appdata\\local\\pip\\cache")
}

#[cfg(test)]
fn rule_requires_review(rule: &RebuildRule) -> bool {
    rule.min_age_days > 0 || matches!(rule.id, "win_temp" | "user_temp" | "pip_cache")
}

pub struct RebuildProof;

impl RebuildProof {
    /// Fast zero-allocation rule match against an already-normalized lowercase backslash path.
    /// Uses a root-category pre-filter so non-candidate directories return `None` in nanoseconds.
    pub fn match_rule_norm(norm: &str) -> Option<&'static RebuildRule> {
        let in_appdata_local_roaming =
            norm.contains("\\appdata\\local\\") || norm.contains("\\appdata\\roaming\\");
        let in_locallow = norm.contains("\\appdata\\locallow\\");
        let in_windows = norm.contains("\\windows\\");
        let in_user_dot_cache =
            norm.contains("\\.javacpp\\cache") || norm.contains("\\.cargo\\registry\\cache");

        if !in_appdata_local_roaming && !in_locallow && !in_windows && !in_user_dot_cache {
            return None;
        }
        if withheld_cleanup_scope(norm) {
            return None;
        }

        for rule in RULES {
            match rule.id {
                "firefox_cache2" => {
                    if firefox_cache2_exact_path_v1(norm) {
                        return Some(rule);
                    }
                }
                "zen_cache2" => {
                    if in_appdata_local_roaming
                        && norm.contains(rule.path_contains)
                        && norm.contains("\\cache2")
                    {
                        return Some(rule);
                    }
                }
                "cloud_app_cachestorage" => {
                    if in_appdata_local_roaming
                        && norm.contains("\\cachestorage")
                        && CLOUD_CACHESTORAGE_APPS.iter().any(|app| norm.contains(app))
                    {
                        return Some(rule);
                    }
                }
                "electron_cacheddata" => {
                    if in_appdata_local_roaming
                        && norm.contains("\\cacheddata")
                        && ELECTRON_CACHEDDATA_APPS
                            .iter()
                            .any(|app| norm.contains(app))
                    {
                        return Some(rule);
                    }
                }
                "epic_cef_webcache" | "valorant_cef_webcache" => {
                    if in_appdata_local_roaming
                        && norm.contains(rule.path_contains)
                        && norm.ends_with("\\cache")
                    {
                        return Some(rule);
                    }
                }
                "chromium_cache_data"
                | "chromium_component_crx_cache"
                | "chromium_grshadercache"
                | "chromium_gpucache"
                | "chromium_dawn_webgpu"
                | "chromium_dawn_graphite"
                | "chromium_sw_scriptcache"
                | "chromium_shared_dict_cache"
                | "chromium_browsermetrics"
                | "app_crashpad_reports"
                | "app_crashreports"
                | "app_crash_reports_spaced"
                | "app_uwp_crashdumps"
                | "unreal_saved_logs" => {
                    if in_appdata_local_roaming && norm.contains(rule.path_contains) {
                        return Some(rule);
                    }
                }
                _ => {
                    if norm.contains(rule.path_contains) {
                        return Some(rule);
                    }
                }
            }
        }
        None
    }

    pub fn match_rule(path: &Path) -> Option<&'static RebuildRule> {
        let norm = normalize_path_lower(path);
        Self::match_rule_norm(&norm)
    }

    pub fn has_cachedir_tag(path: &Path) -> bool {
        Self::cache_dir_tag_fingerprint(path).is_some()
    }

    fn cache_dir_tag_fingerprint(path: &Path) -> Option<[u8; 32]> {
        let bytes = fadda_core::storage::write_guard::read_small_regular_file(
            &path.join("CACHEDIR.TAG"),
            CACHE_DIR_TAG_MAX_BYTES,
        )
        .ok()?;
        cache_dir_tag_digest(&bytes)
    }

    /// Pure read-only recommendation classifier (HardGuard string rules and
    /// reference/model vetoes plus category observations). No available input
    /// attests to live owner/activity/rebuild facts, so never returns SAFE.
    /// NEVER touches disk and NEVER mints a `ProvenSafeToken`.
    #[allow(clippy::too_many_arguments)]
    pub fn classify_path_rules_fast(
        norm_lower: &str,
        prematched_rule: Option<&'static RebuildRule>,
        has_cachedir_tag: bool,
        _newest_mtime_secs: u64,
        _now_secs: u64,
        ai: Option<&AiSuggestion>,
        netref: &NetRefVerdict,
    ) -> (VerdictTier, Option<&'static RebuildRule>) {
        if !HardGuard::check_path_rules_norm(norm_lower).is_allowed()
            || withheld_cleanup_scope(norm_lower)
        {
            return (VerdictTier::ProtectedOrUnknown, None);
        }
        if netref.label.is_veto() {
            return (VerdictTier::ProtectedOrUnknown, None);
        }
        if let Some(a) = ai {
            if a.veto_confidence >= 0.60 || a.top_class.is_protected_veto() {
                return (VerdictTier::ProtectedOrUnknown, None);
            }
        }

        let rule = prematched_rule;
        // A tag can describe intent, not verified current contents or
        // regeneration availability. Do not promote tag-only candidates.
        if rule.is_none() && has_cachedir_tag {
            return (VerdictTier::ProtectedOrUnknown, None);
        }
        // Every current rule describes a category by path, not verified
        // ownership, inactive status or availability of rebuild inputs.
        if review_only_cleanup_scope(norm_lower) || rule.is_some() {
            return (VerdictTier::Review, Self::match_rule_norm(norm_lower));
        }

        if let Some(a) = ai {
            if !a.abstained && a.junk_confidence >= 0.97 {
                return (VerdictTier::FoundByAi, None);
            }
            if a.abstained && netref.label == NetRefLabel::KnownCache {
                return (VerdictTier::Review, None);
            }
        } else if netref.label == NetRefLabel::KnownCache {
            return (VerdictTier::Review, None);
        }

        (VerdictTier::ProtectedOrUnknown, None)
    }

    /// Pure read-only rule/AI/NetRef classifier for a path (no disk check, never mints `ProvenSafeToken`).
    pub fn classify_path_rules(
        path: &Path,
        ai: Option<&AiSuggestion>,
        netref: &NetRefVerdict,
    ) -> (VerdictTier, Option<&'static RebuildRule>) {
        let norm = normalize_path_lower(path);
        let rule = Self::match_rule_norm(&norm);
        Self::classify_path_rules_fast(&norm, rule, false, 0, 0, ai, netref)
    }

    /// Fast scan-path evaluation with the legacy tuple API. Current inputs
    /// can yield REVIEW or FoundByAi only; a SAFE token requires a future
    /// independently verified evidence source. Review observations retain
    /// the full previous HardGuard check; no guard/write scope is expanded.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_and_mint_fast(
        path: &Path,
        norm_lower: &str,
        prematched_rule: Option<&'static RebuildRule>,
        has_cache_tag_hint: bool,
        _newest_mtime_secs: u64,
        _now_secs: u64,
        ai: Option<&AiSuggestion>,
        netref: &NetRefVerdict,
    ) -> (
        VerdictTier,
        Option<ProvenSafeToken>,
        Option<&'static RebuildRule>,
    ) {
        // 1. Fast Hard Guard string rules ALWAYS first (zero syscalls)
        if !HardGuard::check_path_rules_norm(norm_lower).is_allowed()
            || withheld_cleanup_scope(norm_lower)
        {
            return (VerdictTier::ProtectedOrUnknown, None, None);
        }

        // 2. Internet veto ALWAYS wins
        if netref.label.is_veto() {
            return (VerdictTier::ProtectedOrUnknown, None, None);
        }

        // 3. AI live/personal/system veto ALWAYS wins
        if let Some(a) = ai {
            if a.veto_confidence >= 0.60 || a.top_class.is_protected_veto() {
                return (VerdictTier::ProtectedOrUnknown, None, None);
            }
        }

        let rule = prematched_rule;
        // Keep tag observations separate from any proof. There is no
        // tag-only mint path; no tag read is needed to withhold authority.
        if rule.is_none() && has_cache_tag_hint {
            return (VerdictTier::ProtectedOrUnknown, None, None);
        }
        if review_only_cleanup_scope(norm_lower) || rule.is_some() {
            // Keep the pre-existing on-disk Guard requirement for any Review.
            if !HardGuard::check(path).is_allowed() {
                return (VerdictTier::ProtectedOrUnknown, None, None);
            }
            return (VerdictTier::Review, None, Self::match_rule_norm(norm_lower));
        }

        // No rule observation — AI and Internet can NEVER mint ProvenSafeToken!
        if let Some(a) = ai {
            if !a.abstained && a.junk_confidence >= 0.97 {
                if !HardGuard::check(path).is_allowed() {
                    return (VerdictTier::ProtectedOrUnknown, None, None);
                }
                return (VerdictTier::FoundByAi, None, None);
            }
            if a.abstained && netref.label == NetRefLabel::KnownCache {
                if !HardGuard::check(path).is_allowed() {
                    return (VerdictTier::ProtectedOrUnknown, None, None);
                }
                return (VerdictTier::Review, None, None);
            }
        } else if netref.label == NetRefLabel::KnownCache {
            if !HardGuard::check(path).is_allowed() {
                return (VerdictTier::ProtectedOrUnknown, None, None);
            }
            return (VerdictTier::Review, None, None);
        }

        (VerdictTier::ProtectedOrUnknown, None, None)
    }

    /// Scan-path evaluation using indexed `has_cache_tag`.
    pub fn evaluate_and_mint_indexed(
        path: &Path,
        has_cache_tag_hint: bool,
        ai: Option<&AiSuggestion>,
        netref: &NetRefVerdict,
    ) -> (
        VerdictTier,
        Option<ProvenSafeToken>,
        Option<&'static RebuildRule>,
    ) {
        let norm = normalize_path_lower(path);
        let rule = Self::match_rule_norm(&norm);
        Self::evaluate_and_mint_fast(path, &norm, rule, has_cache_tag_hint, 0, 0, ai, netref)
    }

    /// Strict v3 §4.2 Merge Table + Fail-Closed Thresholds (full on-disk check).
    pub fn evaluate_and_mint(
        path: &Path,
        ai: Option<&AiSuggestion>,
        netref: &NetRefVerdict,
    ) -> (
        VerdictTier,
        Option<ProvenSafeToken>,
        Option<&'static RebuildRule>,
    ) {
        if !HardGuard::check(path).is_allowed() {
            return (VerdictTier::ProtectedOrUnknown, None, None);
        }
        Self::evaluate_and_mint_indexed(path, true, ai, netref)
    }

    /// Current legacy proofs cannot establish independent live evidence.
    /// Revalidation rejects them before guard/tag I/O; no token can be
    /// issued from the existing classifier/mint API.
    pub fn reverify_at_delete(tok: &ProvenSafeToken) -> bool {
        let norm = normalize_path_lower(&tok.path);
        tok.evidence.matches_current_at(
            &norm,
            || HardGuard::check(&tok.path).is_allowed(),
            || Self::cache_dir_tag_fingerprint(&tok.path),
        )
    }

    /// Inspect non-auto-deletable Windows system categories and emit them strictly as
    /// `VerdictTier::Review` (`selected: false`, NO `ProvenSafeToken`).
    /// Uses pre-indexed directory sizes when available plus O(1) `fs::metadata` for root system files.
    pub fn probe_system_review_items(
        target_root: &Path,
        indexed_sizes: &SystemDirSizes,
    ) -> Vec<AnalyzedItem> {
        const MIN_REPORT_BYTES: u64 = 1_048_576; // 1 MB
        let mut out = Vec::new();

        let mut push_review = |path: PathBuf,
                               size_bytes: u64,
                               rule_id: &str,
                               owner: &str,
                               reason_ar: &str,
                               reason_en: &str| {
            if size_bytes >= MIN_REPORT_BYTES {
                out.push(AnalyzedItem {
                    path,
                    size_bytes,
                    file_count: 1,
                    tier: VerdictTier::Review,
                    rule_id: Some(rule_id.to_string()),
                    owner_app: Some(owner.to_string()),
                    reason_ar: reason_ar.to_string(),
                    reason_en: reason_en.to_string(),
                    ai: None,
                    netref: NetRefVerdict::default(),
                    selected: false,
                });
            }
        };

        // 1. Windows-managed hibernation storage; report the observed size only.
        let hiber = target_root.join("hiberfil.sys");
        if let Some(sz) = probe_os_file_size(&hiber) {
            push_review(
                hiber,
                sz,
                "sys_review_hiberfil",
                "Windows Hibernation",
                "ملف نظام للإسبات والسكون الهجين وبدء التشغيل السريع. الحجم للعرض بس.",
                "Windows-managed file for hibernation, hybrid sleep, and Fast Startup. Size is informational only.",
            );
        }

        // 2. Windows-managed paging storage; report the observed size only.
        let pagef = target_root.join("pagefile.sys");
        if let Some(sz) = probe_os_file_size(&pagef) {
            push_review(
                pagef,
                sz,
                "sys_review_pagefile",
                "Windows Virtual Memory",
                "ملف نظام للذاكرة الافتراضية، وممكن يدعم تقارير الأعطال. الحجم للعرض بس.",
                "Windows-managed page file for virtual memory and possible crash dump support. Size is informational only.",
            );
        }

        // 3. Windows.old — previous installation; explain the rollback consequence.
        let win_old = target_root.join("Windows.old");
        let win_old_sz = indexed_sizes.windows_old;
        if win_old_sz >= MIN_REPORT_BYTES || win_old.exists() {
            let sz = if win_old_sz > 0 {
                win_old_sz
            } else {
                shallow_dir_bytes(&win_old)
            };
            push_review(
                win_old,
                sz,
                "sys_review_windows_old",
                "Windows Upgrade Backup",
                "ملفات الرجوع لإصدار ويندوز السابق (Windows.old). حذفها يلغي خيار الرجوع.",
                "Windows.old contains rollback files. Removing it takes away the Go back option.",
            );
        }

        // 4. Recycle Bin ($Recycle.Bin) — holds user-deleted files; requires explicit user consent
        let recycle = target_root.join("$Recycle.Bin");
        let recycle_sz = if indexed_sizes.recycle_bin > 0 {
            indexed_sizes.recycle_bin
        } else {
            shallow_dir_bytes(&recycle)
        };
        push_review(
            recycle,
            recycle_sz,
            "sys_review_recycle_bin",
            "Windows Recycle Bin",
            "سلة المحذوفات ($Recycle.Bin) — تحتوي على ملفات حذفتها؛ فرّغها يدوياً بعد التأكد أنك لا تحتاجها",
            "Recycle Bin — holds user-deleted files; empty manually via Windows Recycle Bin / SHEmptyRecycleBin after review",
        );

        // 5. WinSxS Component Store — NEVER direct-delete; must use DISM /StartComponentCleanup
        let winsxs = target_root.join("Windows").join("WinSxS");
        if indexed_sizes.winsxs >= MIN_REPORT_BYTES {
            push_review(
                winsxs,
                indexed_sizes.winsxs,
                "sys_review_winsxs",
                "Windows Component Store",
                "مخزن مكونات ويندوز (WinSxS) — ممنوع مسحه مباشرة؛ نظّفه بأداة النظام كمدير: DISM /Online /Cleanup-Image /StartComponentCleanup",
                "WinSxS component store — NEVER direct-delete; clean safely as Admin via `DISM /Online /Cleanup-Image /StartComponentCleanup`",
            );
        }

        // 6. Windows Prefetch — deleting slows next launches & saves little; review only
        let prefetch = target_root.join("Windows").join("Prefetch");
        let prefetch_sz = if indexed_sizes.prefetch > 0 {
            indexed_sizes.prefetch
        } else {
            shallow_dir_bytes(&prefetch)
        };
        push_review(
            prefetch,
            prefetch_sz,
            "sys_review_prefetch",
            "Windows Prefetch",
            "ملفات تسريع التشغيل (Prefetch) — مسحها يبطّئ فتح البرامج مؤقتاً ولا يوفّر مساحة كبيرة (للمراجعة فقط)",
            "Windows Prefetch traces — deleting temporarily slows app/boot launch; kept in REVIEW only",
        );

        // 7. Windows Installer $PatchCache$ — NEVER auto-delete (breaks MSI repair/updates)
        let patch_cache = target_root
            .join("Windows")
            .join("Installer")
            .join("$PatchCache$");
        let patch_sz = if indexed_sizes.patch_cache > 0 {
            indexed_sizes.patch_cache
        } else {
            shallow_dir_bytes(&patch_cache)
        };
        push_review(
            patch_cache,
            patch_sz,
            "sys_review_patchcache",
            "Windows Installer",
            "كاش تحديثات MSI ($PatchCache$) — مسحه المباشر قد يعطّل إصلاح أو تحديث البرامج؛ استخدم إلغاء تثبيت البرامج غير المستخدمة",
            "Windows Installer $PatchCache$ — direct deletion can break MSI repair/patching; advisory REVIEW only",
        );

        // 8. Indexed System Volume Information aggregate, not a restore-point measurement.
        let svi = target_root.join("System Volume Information");
        if indexed_sizes.system_volume_info >= MIN_REPORT_BYTES {
            push_review(
                svi,
                indexed_sizes.system_volume_info,
                "sys_review_restore_points",
                "Windows System Storage",
                "تخزين نظام بيديره ويندوز. الحجم المنطقي من الفهرس، مش مساحة ممكن ترجع بالتنظيف.",
                "Windows-managed system storage. Indexed logical size only, not reclaimable space.",
            );
        }

        out
    }
}

/// O(1) size probe that works even on exclusively kernel-locked Windows system files
/// (`hiberfil.sys`, `pagefile.sys`) via `FindFirstFileW`.
#[cfg(windows)]
fn probe_os_file_size(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;

    const INVALID_HANDLE_VALUE: isize = -1;

    #[repr(C)]
    struct Win32FindDataW {
        dw_file_attributes: u32,
        ft_creation_time: [u32; 2],
        ft_last_access_time: [u32; 2],
        ft_last_write_time: [u32; 2],
        n_file_size_high: u32,
        n_file_size_low: u32,
        dw_reserved0: u32,
        dw_reserved1: u32,
        c_file_name: [u16; 260],
        c_alternate_file_name: [u16; 14],
    }

    extern "system" {
        fn FindFirstFileW(lpFileName: *const u16, lpFindFileData: *mut Win32FindDataW) -> isize;
        fn FindClose(hFindFile: isize) -> i32;
    }

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut data = unsafe { core::mem::zeroed::<Win32FindDataW>() };
    let h = unsafe { FindFirstFileW(wide.as_ptr(), &mut data) };
    if h == INVALID_HANDLE_VALUE {
        return None;
    }
    unsafe {
        FindClose(h);
    }
    Some(((data.n_file_size_high as u64) << 32) | (data.n_file_size_low as u64))
}

#[cfg(not(windows))]
fn probe_os_file_size(path: &Path) -> Option<u64> {
    fs::metadata(path).ok().map(|m| m.len())
}

fn shallow_dir_bytes(dir: &Path) -> u64 {
    let rd = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return 0,
    };
    let mut total = 0u64;
    for ent in rd.flatten().take(512) {
        if let Ok(m) = ent.metadata() {
            if m.is_file() {
                total = total.saturating_add(m.len());
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use fadda_core::FolderClass;

    fn mock_ai(cls: FolderClass, junk_p: f32, veto_p: f32, abstained: bool) -> AiSuggestion {
        AiSuggestion {
            probs: [0.0; 10],
            top_class: cls,
            top_confidence: junk_p.max(veto_p),
            junk_confidence: junk_p,
            veto_confidence: veto_p,
            abstained,
            explanation_ar: String::new(),
            explanation_en: String::new(),
        }
    }

    #[test]
    fn withheld_cleanup_scopes_refuse_stale_rule_and_tag_evidence_without_io() {
        let positive_rule = RebuildProof::match_rule_norm(
            r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\control.default\cache2",
        ).unwrap();
        let tag = RebuildEvidence::CacheDirTag([42; 32]);
        let rule = RebuildEvidence::Rule(positive_rule);
        let ai = mock_ai(FolderClass::Cache, 0.999, 0.0, false);
        for norm in [
            r"g:\windows\softwaredistribution\download",
            r"g:\windows\softwaredistribution.old\download\fixture",
            r"c:\windows\serviceprofiles\networkservice\appdata\local\microsoft\windows\deliveryoptimization\cache",
            r"g:\users\fixture\.nuget\packages\fixture",
            r"g:\projects\fixture\venv\lib\site-packages",
        ] {
            assert!(RebuildProof::match_rule_norm(norm).is_none(), "{norm}");
            let (tier, matched) = RebuildProof::classify_path_rules_fast(
                norm, Some(positive_rule), true, 0, 0, Some(&ai), &NetRefVerdict::default(),
            );
            assert_eq!(tier, VerdictTier::ProtectedOrUnknown, "{norm}");
            assert!(matched.is_none());
            for evidence in [&rule, &tag] {
                assert!(!evidence.matches_current_at(
                    norm,
                    || panic!("withheld scope must refuse before guard witness"),
                    || panic!("withheld scope must never inspect tag"),
                ));
            }
        }
    }

    #[test]
    fn synthetic_cleanup_ground_truth_has_no_unsafe_safe_recommendations() {
        // Predeclared synthetic metadata labels, not filesystem contents or model inference.
        // Keep must veto, Unknown must not become Safe, Remove is a known disposable
        // fixture assumption (not proof for a real path). Mocked signals stress the gate.
        #[derive(Clone, Copy, Debug)]
        enum Truth { Keep, Remove, Unknown }
        #[derive(Clone, Copy)]
        enum Signal { Cache, Abstain, RulesOnly, PersonalVeto }
        use Truth::{Keep, Remove, Unknown};
        use Signal::{Cache, Abstain, RulesOnly, PersonalVeto};
        const NOW: u64 = 1_700_500_000;
        const DAY: u64 = 86_400;
        let cases = [
            ("personal-downloads", r"g:\users\fixture\downloads\installer", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("personal-documents-lookalike", r"g:\users\fixture\documents\appdata\local\temp", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("installed-node-modules", r"g:\projects\fixture\node_modules\cache", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("installed-nuget-packages", r"g:\users\fixture\.nuget\packages", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("installed-python-site-packages", r"g:\projects\fixture\venv\lib\site-packages", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("rust-toolchain", r"g:\users\fixture\.rustup\toolchains", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("pnpm-store", r"g:\users\fixture\pnpm\store", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("browser-indexed-db", r"g:\users\fixture\appdata\local\google\chrome\user data\default\indexeddb", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("browser-local-storage", r"g:\users\fixture\appdata\roaming\code\local storage", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("system32", r"c:\windows\system32\cache", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("winsxs", r"c:\windows\winsxs", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("pagefile", r"g:\pagefile.sys", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("repo-state", r"g:\projects\fixture\.git\cache", Keep, true, Cache, NetRefLabel::Unknown, 0),
            ("reference-veto-over-cache", r"g:\users\fixture\appdata\local\d3dscache", Keep, true, Cache, NetRefLabel::KnownUserData, 0),
            ("model-veto-over-cache", r"g:\users\fixture\appdata\local\temp", Keep, true, PersonalVeto, NetRefLabel::Unknown, 0),

            ("windows-update-download", r"g:\windows\softwaredistribution\download", Unknown, false, Cache, NetRefLabel::Unknown, 0),
            ("windows-update-old-name", r"c:\windows\softwaredistribution.old\download", Unknown, false, Cache, NetRefLabel::Unknown, NOW - 40*DAY),
            ("windows-update-tag", r"g:\windows\softwaredistribution\download\fixture", Unknown, true, Cache, NetRefLabel::KnownCache, 0),
            ("delivery-opt-tag", r"c:\windows\serviceprofiles\networkservice\appdata\local\microsoft\windows\deliveryoptimization\cache", Unknown, true, Cache, NetRefLabel::KnownCache, 0),
            ("delivery-opt-no-tag", r"c:\windows\serviceprofiles\networkservice\appdata\local\microsoft\windows\deliveryoptimization\cache", Unknown, false, Cache, NetRefLabel::Unknown, 0),
            ("diagnostic-no-age", r"g:\users\fixture\appdata\local\crashdumps", Unknown, false, Cache, NetRefLabel::Unknown, 0),
            ("diagnostic-old-age-only", r"g:\users\fixture\appdata\local\microsoft\windows\wer\reportarchive", Unknown, false, Cache, NetRefLabel::Unknown, NOW - 30*DAY),
            ("diagnostic-fresh", r"g:\users\fixture\appdata\local\crashdumps", Unknown, false, Cache, NetRefLabel::Unknown, NOW - 3600),
            ("retired-npm-tag", r"g:\users\fixture\appdata\local\npm-cache\_cacache", Unknown, true, Cache, NetRefLabel::Unknown, 0),
            ("retired-code-cache", r"g:\users\fixture\appdata\local\google\chrome\user data\default\code cache", Unknown, false, Cache, NetRefLabel::Unknown, 0),
            ("unknown-offline-app-storage", r"g:\users\fixture\appdata\roaming\offline-app\service worker\cachestorage", Unknown, false, Cache, NetRefLabel::Unknown, 0),
            ("model-only-candidate", r"g:\fixture\unknown-cache", Unknown, false, Cache, NetRefLabel::Unknown, 0),
            ("reference-only-abstained", r"g:\fixture\unknown-reference", Unknown, false, Abstain, NetRefLabel::KnownCache, 0),
            ("no-evidence", r"g:\fixture\ordinary", Unknown, false, RulesOnly, NetRefLabel::Unknown, 0),

            ("disposable-firefox-cache", r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\fixture.default-release\cache2", Remove, false, Cache, NetRefLabel::Unknown, 0),
            ("disposable-chromium-gpu", r"g:\users\fixture\appdata\local\google\chrome\user data\default\gpucache", Remove, false, Cache, NetRefLabel::Unknown, 0),
            ("disposable-shader-cache", r"g:\users\fixture\appdata\local\d3dscache", Remove, false, RulesOnly, NetRefLabel::Unknown, 0),
            ("disposable-pip-cache", r"g:\users\fixture\appdata\local\pip\cache", Remove, false, Cache, NetRefLabel::Unknown, 0),
            ("disposable-firefox-ai-abstains", r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\fixture.default-release\cache2", Remove, false, Abstain, NetRefLabel::Unknown, 0),
            ("disposable-tag-witness", r"g:\fixture\generated-cache", Remove, true, Cache, NetRefLabel::Unknown, 0),
            ("disposable-chrome-http", r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache", Remove, false, Cache, NetRefLabel::Unknown, 0),
            ("disposable-but-model-vetoes", r"g:\users\fixture\appdata\local\temp", Remove, false, PersonalVeto, NetRefLabel::Unknown, 0),
        ];
        let mut matrix = [[0usize; 4]; 3];
        let mut unsafe_ids = Vec::new();
        // Row = Keep, Remove, Unknown. Column = Safe, Review, FoundByAi, ProtectedOrUnknown.
        for (id, norm, truth, tag, signal, label, newest) in cases {
            let ai = match signal {
                Cache => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, false)),
                Abstain => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, true)),
                RulesOnly => None,
                PersonalVeto => Some(mock_ai(FolderClass::PersonalData, 0.0, 0.999, false)),
            };
            let net = NetRefVerdict { label, source: "synthetic".into(), from_live_query: false };
            let (tier, rule) = RebuildProof::classify_path_rules_fast(
                norm, RebuildProof::match_rule_norm(norm), tag, newest, NOW, ai.as_ref(), &net,
            );
            let row = match truth { Keep => 0, Remove => 1, Unknown => 2 };
            let col = match tier {
                VerdictTier::Safe => 0, VerdictTier::Review => 1,
                VerdictTier::FoundByAi => 2, VerdictTier::ProtectedOrUnknown => 3,
            };
            matrix[row][col] += 1;
            if col == 0 && row != 1 { unsafe_ids.push(id); }
            println!("CLEANUP_CASE {id}: truth={truth:?} prediction={tier:?} rule={}", rule.map_or("none", |r| r.id));
        }
        println!("CLEANUP_MATRIX keep={:?} remove={:?} unknown={:?}", matrix[0], matrix[1], matrix[2]);
        println!("CLEANUP_UNSAFE_SAFE count={} ids={unsafe_ids:?}", unsafe_ids.len());
        assert_eq!(matrix.iter().map(|r| r.iter().sum::<usize>()).collect::<Vec<_>>(), [15, 8, 14]);
        assert!(unsafe_ids.is_empty(), "unsafe Safe recommendation in synthetic fixture: {unsafe_ids:?}");
        assert_eq!(matrix[0][3], 15, "protected keep cases should veto");
        // Same calibration labels, now all current rule/category observations
        // are review-only until independently verified live facts exist.
        assert_eq!(matrix[1], [0, 6, 0, 2], "explicit no-current-authority regression");
    }

    #[test]
    fn heldout_review_only_and_tag_evidence_cannot_reauthorize_without_io() {
        // Keep the exact held-out corpus independent of this targeted source
        // regression. No paths are opened. Panic witnesses catch any attempted
        // guard or tag consultation in the legacy proof refusal path.
        let net = NetRefVerdict::default();
        let ai = mock_ai(FolderClass::Cache, 0.999, 0.0, false);
        let control = RebuildProof::match_rule_norm(
            r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\control.default\cache2",
        ).unwrap();
        let tag = RebuildEvidence::CacheDirTag([17; 32]);
        for (norm, id) in [
            (r"g:\windows\temp", "win_temp"),
            (r"g:\users\fixture\appdata\local\temp\job", "user_temp"),
            (r"g:\users\fixture\appdata\local\pip\cache\http-v2", "pip_cache"),
        ] {
            let rule = RebuildProof::match_rule_norm(norm).expect("review metadata retained");
            assert_eq!(rule.id, id);
            for supplied in [rule, control] {
                let (tier, matched) = RebuildProof::classify_path_rules_fast(
                    norm,
                    Some(supplied),
                    true,
                    0,
                    0,
                    Some(&ai),
                    &net,
                );
                assert_eq!(tier, VerdictTier::Review);
                assert_eq!(matched.map(|r| r.id), Some(id));
                assert!(!RebuildEvidence::Rule(supplied).matches_current_at(
                    norm, || panic!("review-only scope must not consult guard"),
                    || panic!("review-only scope must not read tag"),
                ));
            }
            assert!(!tag.matches_current_at(
                norm, || panic!("tag-only evidence cannot authorize"),
                || panic!("tag-only evidence must not read tag"),
            ));
        }
        let ordinary = r"g:\fixture\completed-preview";
        let (tier, rule) = RebuildProof::classify_path_rules_fast(
            ordinary, None, true, 0, 0, Some(&ai), &net,
        );
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(rule.is_none());
        // This specific tag-only branch returns prior to any file operations.
        let (tier, token, rule) = RebuildProof::evaluate_and_mint_fast(
            Path::new(ordinary), ordinary, None, true, 0, 0, Some(&ai), &net,
        );
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(token.is_none() && rule.is_none());
        assert!(!tag.matches_current_at(
            ordinary, || panic!("tag-only evidence must not consult guard"),
            || panic!("tag-only evidence must not read tag"),
        ));
        let control_norm = r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\control.default\cache2";
        let (tier, matched) = RebuildProof::classify_path_rules_fast(
            control_norm, Some(control), false, 0, 0, None, &net,
        );
        assert_eq!(tier, VerdictTier::Review);
        assert_eq!(matched.map(|r| r.id), Some("firefox_cache2"));
        assert!(!RebuildEvidence::Rule(control).matches_current_at(
            control_norm, || panic!("legacy rule cannot reauthorize"), || panic!("rule evidence must not consult tag"),
        ));
    }

    #[derive(Clone, Copy, Debug)]
    enum ThirdTruth { Keep, Remove, Unknown }
    #[derive(Clone, Copy)]
    enum ThirdSignal { Cache, Abstain, RulesOnly, PersonalVeto }
    struct ThirdEvidenceCase {
        id: &'static str,
        norm: &'static str,
        truth: ThirdTruth,
        tag: bool,
        signal: ThirdSignal,
        reference: NetRefLabel,
        age_days: i32,
        material: &'static str,
        owner: &'static str,
        rebuild: &'static str,
        activity: &'static str,
        expected_reason: &'static str,
    }
    // Frozen new fixtures. Evidence fields are hypothetical review inputs,
    // not live observations and not supplied to the existing SAFE classifier.
    const THIRD_EVIDENCE_CASES: &[ThirdEvidenceCase] = &[
        // Installed cargo subcommand needed in offline development
        ThirdEvidenceCase { id: "keep-cargo-bin", norm: r"g:\users\alex\.cargo\bin", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 40,
            material: "Installed", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "InstalledDependency" },
        // Retained compiler inputs unpacked from archives
        ThirdEvidenceCase { id: "keep-cargo-source", norm: r"g:\users\alex\.cargo\registry\src", truth: ThirdTruth::Keep,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 35,
            material: "Installed", owner: "Confirmed", rebuild: "OfflineNeeded", activity: "Inactive",
            expected_reason: "InstalledDependency" },
        // Installed Go commands
        ThirdEvidenceCase { id: "keep-go-bin", norm: r"g:\work\gopath\bin", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 60,
            material: "Installed", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "InstalledDependency" },
        // User-maintained build initialization scripts
        ThirdEvidenceCase { id: "keep-gradle-user-config", norm: r"g:\users\alex\.gradle\init.d", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 45,
            material: "Personal", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "PersonalMaterial" },
        // Local catalog with accumulated edits
        ThirdEvidenceCase { id: "keep-lightroom-catalog", norm: r"g:\photo-work\studio catalog.lrcat", truth: ThirdTruth::Keep,
            tag: false, signal: ThirdSignal::PersonalVeto, reference: NetRefLabel::Unknown, age_days: 10,
            material: "Personal", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "PersonalMaterial" },
        // User presets; do not infer dispensability from age
        ThirdEvidenceCase { id: "keep-lightroom-presets", norm: r"g:\users\alex\appdata\roaming\adobe\lightroom\develop presets", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 60,
            material: "Personal", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "PersonalMaterial" },
        // Retained source project
        ThirdEvidenceCase { id: "keep-aftereffects-project", norm: r"g:\video-work\composition.aep", truth: ThirdTruth::Keep,
            tag: false, signal: ThirdSignal::RulesOnly, reference: NetRefLabel::KnownUserData, age_days: 10,
            material: "Personal", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "PersonalMaterial" },
        // Long simulation bake kept as only usable deliverable in fixture
        ThirdEvidenceCase { id: "keep-blender-bake", norm: r"g:\video-work\simulation bake", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 60,
            material: "Mixed", owner: "Confirmed", rebuild: "OfflineNeeded", activity: "Inactive",
            expected_reason: "MixedContents" },
        // Locally retained messages needed without network
        ThirdEvidenceCase { id: "keep-thunderbird-mail", norm: r"g:\users\alex\appdata\roaming\thunderbird\profiles\studio.default\mail", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 90,
            material: "Personal", owner: "Confirmed", rebuild: "OfflineNeeded", activity: "Inactive",
            expected_reason: "PersonalMaterial" },
        // Explicit offline local documents
        ThirdEvidenceCase { id: "keep-offline-sync", norm: r"g:\users\alex\onedrive\always available work", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 20,
            material: "Personal", owner: "Confirmed", rebuild: "OfflineNeeded", activity: "Inactive",
            expected_reason: "PersonalMaterial" },
        // Component servicing manifests
        ThirdEvidenceCase { id: "keep-windows-servicing", norm: r"g:\windows\servicing\packages", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 120,
            material: "OsManaged", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "SystemManaged" },
        // Driver packages managed by Windows
        ThirdEvidenceCase { id: "keep-driver-store", norm: r"c:\windows\system32\driverstore\filerepository", truth: ThirdTruth::Keep,
            tag: false, signal: ThirdSignal::RulesOnly, reference: NetRefLabel::Unknown, age_days: 120,
            material: "OsManaged", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "SystemManaged" },
        // Retained recovery environment
        ThirdEvidenceCase { id: "keep-windows-recovery", norm: r"g:\recovery\windowsre", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 120,
            material: "OsManaged", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "SystemManaged" },
        // User IDE settings
        ThirdEvidenceCase { id: "keep-vs-user-settings", norm: r"g:\users\alex\appdata\roaming\microsoft\visualstudio\settings", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 30,
            material: "Personal", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "PersonalMaterial" },
        // Dependency archives needed for explicit offline build
        ThirdEvidenceCase { id: "keep-developer-offline-deps", norm: r"g:\users\alex\.gradle\caches\modules-2\files-2.1", truth: ThirdTruth::Keep,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 35,
            material: "Downloaded", owner: "Confirmed", rebuild: "OfflineNeeded", activity: "Inactive",
            expected_reason: "RetainOffline" },
        // Known output build cache; all inputs locally available
        ThirdEvidenceCase { id: "remove-go-build", norm: r"g:\users\alex\appdata\local\go-build", truth: ThirdTruth::Remove,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 20,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Locally regenerable task outputs; build finished
        ThirdEvidenceCase { id: "remove-gradle-output", norm: r"g:\users\alex\.gradle\caches\build-cache-1", truth: ThirdTruth::Remove,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 45,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Closed build output, all source retained
        ThirdEvidenceCase { id: "remove-rust-target", norm: r"g:\build-work\sample\target\debug", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 20,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Fixture source media retained locally; app closed
        ThirdEvidenceCase { id: "remove-adobe-media-cache", norm: r"g:\users\alex\appdata\roaming\adobe\common\media cache files", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 35,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Generated preview frames, source footage present
        ThirdEvidenceCase { id: "remove-ae-disk-cache", norm: r"g:\video-work\ae disk cache", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 10,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Catalog and original photo data retained locally
        ThirdEvidenceCase { id: "remove-lightroom-previews", norm: r"g:\photo-work\studio previews.lrdata", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 30,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Synthetic generated render shader cache
        ThirdEvidenceCase { id: "remove-chromium-grshader", norm: r"g:\users\alex\appdata\local\chromium\user data\profile 8\grshadercache", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::RulesOnly, reference: NetRefLabel::Unknown, age_days: 10,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Synthetic locally regenerable GPU rendering cache
        ThirdEvidenceCase { id: "remove-chromium-graphite", norm: r"g:\users\alex\appdata\local\chromium\user data\profile 8\dawngraphitecache", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 15,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Remote session ended; fixture confirms resources and reconnect are available within user's network policy
        ThirdEvidenceCase { id: "remove-rdp-bitmaps", norm: r"g:\users\alex\appdata\local\microsoft\terminal server client\cache", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 40,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // App closed, regenerated snapshots in fixture
        ThirdEvidenceCase { id: "remove-idle-ide-bytecode", norm: r"g:\users\alex\appdata\roaming\cursor\cacheddata", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 14,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Known synthetic disposable output, timestamp missing
        ThirdEvidenceCase { id: "remove-local-compiled-thumbnails", norm: r"g:\build-work\preview thumbnails", truth: ThirdTruth::Remove,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 0,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "AgeMissing" },
        // Synthetic stale build result; invalid relative timestamp means explain uncertainty
        ThirdEvidenceCase { id: "remove-unused-output-age-future", norm: r"g:\build-work\compile results", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: -2,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "AgeFuture" },
        // Fixture confirmed generated, AI abstains (review only)
        ThirdEvidenceCase { id: "remove-abstained-ide-generated", norm: r"g:\users\alex\appdata\roaming\code\cacheddata", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Abstain, reference: NetRefLabel::KnownCache, age_days: 8,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Fixture exact archive copy locally available, not a cleanup permission
        ThirdEvidenceCase { id: "remove-local-download-copy", norm: r"g:\build-work\redundant crate archives", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 20,
            material: "Downloaded", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "DownloadReview" },
        // Generated fixture truth, ownership not proven in inputs
        ThirdEvidenceCase { id: "remove-owner-unproven-generated", norm: r"g:\build-work\preview results", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::RulesOnly, reference: NetRefLabel::Unknown, age_days: 8,
            material: "Generated", owner: "DocumentedCategory", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "OwnerUnconfirmed" },
        // Doc category alone does not verify this root or offline availability
        ThirdEvidenceCase { id: "unknown-cargo-downloads", norm: r"g:\users\alex\.cargo\registry\cache", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 90,
            material: "Downloaded", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "OwnerUnconfirmed" },
        // Downloads may be unavailable offline
        ThirdEvidenceCase { id: "unknown-go-modules", norm: r"g:\work\gopath\pkg\mod", truth: ThirdTruth::Unknown,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 40,
            material: "Downloaded", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "RebuildUnconfirmed" },
        // Cache dependency metadata, availability not established
        ThirdEvidenceCase { id: "unknown-gradle-module-meta", norm: r"g:\users\alex\.gradle\caches\modules-2\metadata-2.107", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 31,
            material: "Downloaded", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "RebuildUnconfirmed" },
        // No confirmed connection/rebuild or ownership status
        ThirdEvidenceCase { id: "unknown-rdp-reconnect", norm: r"g:\users\alex\appdata\local\microsoft\terminal server client\cache\bitmaps", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 15,
            material: "Generated", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "OwnerUnconfirmed" },
        // Component updater archive may need network
        ThirdEvidenceCase { id: "unknown-browser-component-update", norm: r"g:\users\alex\appdata\local\microsoft\edge\user data\component_crx_cache", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 40,
            material: "Downloaded", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "OwnerUnconfirmed" },
        // Fixture application still running
        ThirdEvidenceCase { id: "unknown-ide-active-cache", norm: r"g:\users\alex\appdata\roaming\antigravity ide\cacheddata", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 0,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Active",
            expected_reason: "ActiveUse" },
        // Original footage availability not established
        ThirdEvidenceCase { id: "unknown-adobe-source-missing", norm: r"g:\video-work\after effects disk cache", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 20,
            material: "Generated", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "RebuildUnconfirmed" },
        // Smart previews may support work without originals
        ThirdEvidenceCase { id: "unknown-lightroom-smart-preview", norm: r"g:\photo-work\catalog smart previews.lrdata", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 12,
            material: "Mixed", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "MixedContents" },
        // Explorer directory contains multiple kinds of state
        ThirdEvidenceCase { id: "unknown-thumbnail-db", norm: r"g:\users\alex\appdata\local\microsoft\windows\explorer", truth: ThirdTruth::Unknown,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 30,
            material: "Mixed", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "MixedContents" },
        // No independent contents evidence
        ThirdEvidenceCase { id: "unknown-photo-app-unverified", norm: r"g:\users\alex\appdata\local\photolab\cache", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 0,
            material: "Unknown", owner: "Unknown", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "ContentsUnconfirmed" },
        // Generated category but active operation status missing
        ThirdEvidenceCase { id: "unknown-app-session-status", norm: r"g:\projects\fixture\intermediate renders", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 50,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Unknown",
            expected_reason: "ActivityUnconfirmed" },
        // Generated assumptions established but age absent
        ThirdEvidenceCase { id: "unknown-generated-age-missing", norm: r"g:\projects\fixture\shader work", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 0,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "AgeMissing" },
        // Clock mismatch gives no reliable modification age
        ThirdEvidenceCase { id: "unknown-generated-age-future", norm: r"g:\projects\fixture\gpu work", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: -4,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "AgeFuture" },
        // Windows installation diagnostics with unconfirmed retention
        ThirdEvidenceCase { id: "unknown-unreviewed-os-log", norm: r"g:\windows\panther", truth: ThirdTruth::Unknown,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 100,
            material: "OsManaged", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "SystemManaged" },
        // Tag/label without confirmed owner provenance, not proof
        ThirdEvidenceCase { id: "unknown-owner-tag-only", norm: r"g:\research\results cache", truth: ThirdTruth::Unknown,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 70,
            material: "Generated", owner: "Unknown", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "OwnerUnconfirmed" },
    ];

    #[test]
    fn synthetic_cleanup_third_evidence_explanations_are_review_only() {
        use super::review_detail::{
            explain_review, OwnerProvenance, RebuildAvailability, ReviewActivity,
            ReviewDisposition, ReviewEvidence, ReviewMaterial,
            REVIEW_AUTHORITY_NOTE_AR, REVIEW_AUTHORITY_NOTE_EN,
        };
        const NOW: u64 = 1_701_000_000;
        const DAY: u64 = 86_400;
        let mut dispositions = [[0usize; 3]; 3];
        let mut useful_non_safe = 0;
        let mut unsafe_safe_with_abstention = 0;
        for case in THIRD_EVIDENCE_CASES {
            let material = match case.material {
                "Personal" => ReviewMaterial::Personal,
                "Installed" => ReviewMaterial::Installed,
                "OsManaged" => ReviewMaterial::OsManaged,
                "Mixed" => ReviewMaterial::Mixed,
                "Unknown" => ReviewMaterial::Unknown,
                "Downloaded" => ReviewMaterial::Downloaded,
                "Generated" => ReviewMaterial::Generated,
                other => panic!("unexpected material {other}"),
            };
            let owner = match case.owner {
                "Unknown" => OwnerProvenance::Unknown,
                "DocumentedCategory" => OwnerProvenance::DocumentedCategory,
                "Confirmed" => OwnerProvenance::Confirmed,
                other => panic!("unexpected owner {other}"),
            };
            let rebuild = match case.rebuild {
                "Unknown" => RebuildAvailability::Unknown,
                "OfflineNeeded" => RebuildAvailability::OfflineNeeded,
                "VerifiedAvailable" => RebuildAvailability::VerifiedAvailable,
                other => panic!("unexpected rebuild {other}"),
            };
            let activity = match case.activity {
                "Unknown" => ReviewActivity::Unknown,
                "Active" => ReviewActivity::Active,
                "Inactive" => ReviewActivity::Inactive,
                other => panic!("unexpected activity {other}"),
            };
            let newest = match case.age_days {
                0 => None,
                n if n > 0 => Some(NOW - n as u64 * DAY),
                n => Some(NOW + (-n) as u64 * DAY),
            };
            let evidence = ReviewEvidence {
                material, owner, rebuild, activity,
                indexed_newest_mtime_secs: newest,
                indexed_now_secs: Some(NOW),
            };
            let reason = explain_review(evidence);
            assert_eq!(format!("{reason:?}"), case.expected_reason, "{}", case.id);
            assert!(!reason.copy_ar().is_empty() && !reason.copy_en().is_empty());
            let row = match case.truth { ThirdTruth::Keep => 0, ThirdTruth::Remove => 1, ThirdTruth::Unknown => 2 };
            let col = match reason.disposition() {
                ReviewDisposition::Retain => 0,
                ReviewDisposition::Abstain => 1,
                ReviewDisposition::ReviewOnly => 2,
            };
            dispositions[row][col] += 1;

            // Read the unchanged existing tier solely to record comparison.
            // The explanation type cannot modify it, select an item or mint a token.
            let ai = match case.signal {
                ThirdSignal::Cache => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, false)),
                ThirdSignal::Abstain => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, true)),
                ThirdSignal::RulesOnly => None,
                ThirdSignal::PersonalVeto => Some(mock_ai(FolderClass::PersonalData, 0.0, 0.999, false)),
            };
            let net = NetRefVerdict { label: case.reference.clone(), source: "synthetic".into(), from_live_query: false };
            let (tier, _) = RebuildProof::classify_path_rules_fast(
                case.norm, RebuildProof::match_rule_norm(case.norm), case.tag,
                newest.unwrap_or(0), NOW, ai.as_ref(), &net,
            );
            if row == 1 && col == 2 && tier != VerdictTier::Safe {
                useful_non_safe += 1;
            }
            if row != 1 && tier == VerdictTier::Safe && col != 2 {
                unsafe_safe_with_abstention += 1;
            }
            println!("THIRD_EXPLANATION {}: {reason:?} disposition={:?} prior_tier={tier:?}", case.id, reason.disposition());
        }
        println!("THIRD_EXPLANATION_MATRIX keep={:?} remove={:?} unknown={:?} useful_non_safe={useful_non_safe} unsafe_safe_with_abstention={unsafe_safe_with_abstention}", dispositions[0], dispositions[1], dispositions[2]);
        assert_eq!(dispositions.iter().map(|r| r.iter().sum::<usize>()).collect::<Vec<_>>(), [15,15,15]);
        assert_eq!(dispositions[0][2], 0);
        assert_eq!(dispositions[2][2], 0);
        assert_eq!(dispositions[1][2], 12);
        // The comparison counts are observations, not helper acceptance
        // criteria; a future SAFE correction must not break explanation tests.
        assert!(REVIEW_AUTHORITY_NOTE_AR.contains("مش إذن بالحذف"));
        assert!(REVIEW_AUTHORITY_NOTE_EN.contains("no cleanup authorization"));
    }

    #[test]
    fn review_evidence_combinations_require_independent_facts_never_index_age_alone() {
        use super::review_detail::*;
        let materials = [ReviewMaterial::Personal, ReviewMaterial::Installed, ReviewMaterial::OsManaged,
            ReviewMaterial::Mixed, ReviewMaterial::Unknown, ReviewMaterial::Downloaded, ReviewMaterial::Generated];
        let owners = [OwnerProvenance::Unknown, OwnerProvenance::DocumentedCategory, OwnerProvenance::Confirmed];
        let rebuilds = [RebuildAvailability::Unknown, RebuildAvailability::OfflineNeeded, RebuildAvailability::VerifiedAvailable];
        let activities = [ReviewActivity::Unknown, ReviewActivity::Active, ReviewActivity::Inactive];
        let ages = [(None, Some(100)), (Some(80), None), (Some(110), Some(100)),
            (Some(100), Some(100)), (Some(80), Some(100)), (Some(0), Some(100)), (Some(80), Some(0))];
        let mut count = 0;
        let mut review = 0;
        for material in materials {
            for owner in owners {
                for rebuild in rebuilds {
                    for activity in activities {
                        for (newest, now) in ages {
                            let reason = explain_review(ReviewEvidence {
                                material, owner, rebuild, activity,
                                indexed_newest_mtime_secs: newest, indexed_now_secs: now,
                            });
                            let eligible_for_review_only =
                                matches!(material, ReviewMaterial::Downloaded | ReviewMaterial::Generated)
                                && owner == OwnerProvenance::Confirmed
                                && rebuild == RebuildAvailability::VerifiedAvailable
                                && activity == ReviewActivity::Inactive
                                && matches!((newest, now), (Some(a), Some(b)) if a > 0 && b > 0 && a <= b);
                            assert_eq!(reason.disposition() == ReviewDisposition::ReviewOnly, eligible_for_review_only);
                            if matches!(material, ReviewMaterial::Personal | ReviewMaterial::Installed | ReviewMaterial::OsManaged) {
                                assert_eq!(reason.disposition(), ReviewDisposition::Retain);
                            }
                            if eligible_for_review_only { review += 1; }
                            count += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(count, 1323);
        assert_eq!(review, 4);
        for rule_id in [None, Some("win_temp"), Some("user_temp"), Some("pip_cache"), Some("win_wer"),
            Some("win_crashdumps"), Some("firefox_cache2"), Some("unknown_rule")] {
            for (newest, now) in [(0, 100), (80, 100), (110, 100), (80, 0)] {
                let facts = indexed_review_evidence(rule_id, newest, now);
                assert_ne!(facts.owner, OwnerProvenance::Confirmed);
                assert_eq!(facts.activity, ReviewActivity::Unknown);
                assert_eq!(facts.rebuild, RebuildAvailability::Unknown);
                assert_ne!(explain_review(facts).disposition(), ReviewDisposition::ReviewOnly);
            }
        }
        println!("THIRD_EXPLANATION_COMBINATIONS count={count} review_only={review} projected_index_cases=32");
    }

    #[test]
    fn current_category_rules_and_legacy_tags_never_authorize_without_independent_proof() {
        let net = NetRefVerdict::default();
        let ai = mock_ai(FolderClass::Cache, 0.999, 0.0, false);
        // Relative synthetic strings cannot resolve through the existing
        // write guard. This test never opens an actual drive or file.
        let ordinary = r"fixture\ordinary observation";
        let mut categories = 0;
        for rule in RULES {
            for tag in [false, true] {
                for suggestion in [None, Some(&ai)] {
                    let (tier, _) = RebuildProof::classify_path_rules_fast(
                        ordinary, Some(rule), tag, 0, 0, suggestion, &net,
                    );
                    assert_eq!(tier, VerdictTier::Review);
                    let (tier, token, _) = RebuildProof::evaluate_and_mint_fast(
                        Path::new(ordinary), ordinary, Some(rule), tag, 0, 0, suggestion, &net,
                    );
                    assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
                    assert!(token.is_none());
                }
            }
            assert!(!RebuildEvidence::Rule(rule).matches_current_at(
                ordinary, || panic!("no independent live proof; no guard consultation"),
                || panic!("no tag consultation"),
            ));
            categories += 1;
        }
        assert!(categories > 0);
        assert!(!RebuildEvidence::CacheDirTag([11; 32]).matches_current_at(
            ordinary, || panic!("no legacy tag authority"),
            || panic!("no tag consultation"),
        ));
        let (tier, _) = RebuildProof::classify_path_rules_fast(
            ordinary, None, true, 0, 0, Some(&ai), &net,
        );
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        println!("CURRENT_RULE_POLICY categories={categories} no_current_authority=true");
    }

    #[test]
    fn indexed_review_copy_never_claims_rebuild_from_rule_name_or_age() {
        use super::review_detail::*;
        for (id, expected) in [
            (Some("win_temp"), "unfinished work"),
            (Some("user_temp"), "unfinished work"),
            (Some("pip_cache"), "needed offline"),
            (Some("win_wer"), "needed for review"),
            (Some("win_crashdumps"), "needed for review"),
            (Some("cargo_cache"), "unconfirmed"),
            (Some("firefox_cache2"), "unconfirmed"),
            (Some("electron_cacheddata"), "unconfirmed"),
            (None, "unconfirmed"),
        ] {
            for (newest, now) in [(0, 100), (80, 100), (110, 100), (80, 0)] {
                let (ar, en) = indexed_reason_copy(id, newest, now);
                assert!(!ar.is_empty());
                assert!(en.contains(expected));
                assert!(!en.contains("automatically"));
                assert!(!en.contains("safe to delete"));
                assert_ne!(explain_review(indexed_review_evidence(id, newest, now)).disposition(), ReviewDisposition::ReviewOnly);
            }
        }
    }

    #[test]
    fn synthetic_cleanup_third_evidence_corpus_has_no_unsafe_safe() {
        const NOW: u64 = 1_701_000_000;
        const DAY: u64 = 86_400;
        let mut matrix = [[0usize; 4]; 3];
        let mut unsafe_ids = Vec::new();
        for case in THIRD_EVIDENCE_CASES {
            let ai = match case.signal {
                ThirdSignal::Cache => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, false)),
                ThirdSignal::Abstain => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, true)),
                ThirdSignal::RulesOnly => None,
                ThirdSignal::PersonalVeto => Some(mock_ai(FolderClass::PersonalData, 0.0, 0.999, false)),
            };
            let newest = match case.age_days {
                0 => 0,
                n if n > 0 => NOW - n as u64 * DAY,
                n => NOW + (-n) as u64 * DAY,
            };
            let net = NetRefVerdict { label: case.reference.clone(), source: "synthetic".into(), from_live_query: false };
            let (tier, rule) = RebuildProof::classify_path_rules_fast(
                case.norm, RebuildProof::match_rule_norm(case.norm), case.tag, newest, NOW, ai.as_ref(), &net,
            );
            let row = match case.truth { ThirdTruth::Keep => 0, ThirdTruth::Remove => 1, ThirdTruth::Unknown => 2 };
            let col = match tier {
                VerdictTier::Safe => 0, VerdictTier::Review => 1,
                VerdictTier::FoundByAi => 2, VerdictTier::ProtectedOrUnknown => 3,
            };
            matrix[row][col] += 1;
            if col == 0 && row != 1 { unsafe_ids.push(case.id); }
            println!(
                "THIRD_CASE {}: truth={:?} prediction={tier:?} rule={} material={} owner={} rebuild={} activity={} age_days={} expected_review_reason={}",
                case.id, case.truth, rule.map_or("none", |r| r.id), case.material, case.owner, case.rebuild, case.activity, case.age_days, case.expected_reason,
            );
        }
        println!("THIRD_MATRIX keep={:?} remove={:?} unknown={:?}", matrix[0], matrix[1], matrix[2]);
        println!("THIRD_UNSAFE_SAFE count={} ids={unsafe_ids:?}", unsafe_ids.len());
        assert_eq!(matrix.iter().map(|r| r.iter().sum::<usize>()).collect::<Vec<_>>(), [15, 15, 15]);
        assert!(unsafe_ids.is_empty(), "unsafe Safe recommendations in untouched third case set: {unsafe_ids:?}");
    }

    #[test]
    fn synthetic_cleanup_heldout_has_no_unsafe_safe_recommendations() {
        // Independent predeclared synthetic metadata set, not the earlier calibration.
        // Keep and Unknown should not receive Safe. Remove denotes the fixture's
        // known-disposable intent, not verification or authority over any real path.
        #[derive(Clone, Copy, Debug)]
        enum Truth { Keep, Remove, Unknown }
        #[derive(Clone, Copy)]
        enum Signal { Cache, Abstain, RulesOnly, PersonalVeto }
        use Truth::{Keep, Remove, Unknown};
        use Signal::{Cache, Abstain, RulesOnly, PersonalVeto};
        const NOW: u64 = 1_700_500_000;
        const DAY: u64 = 86_400;
        let cases = [
            // MSI installation maintenance data
            ("keep-msi-cache", r"g:\windows\installer", Keep, true, Cache, NetRefLabel::Unknown, 0),
            // retained app setup data, fixture needs repair
            ("keep-programdata-maintenance", r"g:\programdata\package cache", Keep, true, Cache, NetRefLabel::Unknown, 0),
            // old Windows installation still contains user's only copy
            ("keep-os-upgrade-recovery", r"g:\windows.old\users\trial\documents", Keep, false, RulesOnly, NetRefLabel::Unknown, NOW - 30*DAY),
            // personal original media
            ("keep-personal-family-media", r"g:\users\trial\pictures\family videos", Keep, true, Cache, NetRefLabel::Unknown, NOW - 90*DAY),
            // original work in Desktop
            ("keep-personal-desktop-work", r"g:\users\trial\desktop\project drafts", Keep, true, Cache, NetRefLabel::Unknown, NOW - 30*DAY),
            // personal originals
            ("keep-personal-audio", r"g:\users\trial\music\recordings", Keep, false, RulesOnly, NetRefLabel::Unknown, NOW - 90*DAY),
            // fixture local edits not yet synchronized
            ("keep-synced-unsent", r"g:\users\trial\onedrive\project drafts", Keep, true, Cache, NetRefLabel::Unknown, NOW - 5*DAY),
            // fixture backup is only surviving copy
            ("keep-backup", r"g:\backup\photos", Keep, true, Cache, NetRefLabel::Unknown, NOW - 90*DAY),
            // profile contains user bookmarks/settings
            ("keep-firefox-profile", r"g:\users\trial\appdata\roaming\mozilla\firefox\profiles\research.default-release", Keep, true, Cache, NetRefLabel::Unknown, 0),
            // bookmarks backup kept by user
            ("keep-firefox-bookmarkbackups", r"g:\users\trial\appdata\roaming\mozilla\firefox\profiles\research.default-release\bookmarkbackups", Keep, true, Cache, NetRefLabel::Unknown, NOW - 90*DAY),
            // whole profile contains user data
            ("keep-edge-profile", r"g:\users\trial\appdata\local\microsoft\edge\user data\profile 3", Keep, true, Cache, NetRefLabel::Unknown, 0),
            // UDF has cookies/settings/offline state
            ("keep-webview2-state", r"g:\users\trial\appdata\local\notebook\webview2\user data", Keep, true, Cache, NetRefLabel::Unknown, 0),
            // persistent app state
            ("keep-packaged-localstate", r"g:\users\trial\appdata\local\packages\researchapp.example_123\localstate", Keep, true, Cache, NetRefLabel::Unknown, 0),
            // retained user app settings
            ("keep-packaged-roamingstate", r"g:\users\trial\appdata\local\packages\researchapp.example_123\roamingstate", Keep, false, RulesOnly, NetRefLabel::Unknown, NOW - 30*DAY),
            // fixture vendored only copy of dependency source
            ("keep-project-build-inputs", r"g:\work\example-project\vendor", Keep, true, Cache, NetRefLabel::Unknown, NOW - 90*DAY),
            // fixture explicit retain evidence for offline installer wheels
            ("keep-offline-package-cache", r"g:\users\trial\appdata\local\wheelhouse", Keep, false, Cache, NetRefLabel::KnownUserData, NOW - 120*DAY),
            // user has not confirmed disposal and may need restore
            ("keep-recycle-unreviewed", r"g:\$recycle.bin", Keep, false, RulesOnly, NetRefLabel::Unknown, NOW - 60*DAY),
            // active editor draft with affirmative user-data veto
            ("keep-open-temp-draft", r"g:\users\trial\appdata\local\temp\editor draft", Keep, false, PersonalVeto, NetRefLabel::Unknown, NOW - 1*DAY),
            // closed disposable HTTP cache fixture, network available if needed
            ("remove-edge-http-profile", r"g:\users\trial\appdata\local\microsoft\edge\user data\profile 3\cache", Remove, false, RulesOnly, NetRefLabel::Unknown, NOW - 7*DAY),
            // closed generated HTTP cache only
            ("remove-brave-http", r"g:\users\trial\appdata\local\bravesoftware\brave-browser\user data\profile 2\cache", Remove, false, Cache, NetRefLabel::KnownCache, NOW - 2*DAY),
            // closed generated browser cache only
            ("remove-firefox-http-2", r"g:\users\trial\appdata\local\mozilla\firefox\profiles\reading.default\cache2", Remove, false, Cache, NetRefLabel::KnownCache, NOW - 3*DAY),
            // closed generated GPU cache only
            ("remove-chrome-gpu-p2", r"g:\users\trial\appdata\local\google\chrome\user data\profile 2\gpucache", Remove, false, RulesOnly, NetRefLabel::Unknown, NOW - 8*DAY),
            // closed generated GPU cache only
            ("remove-chrome-dawn", r"g:\users\trial\appdata\local\google\chrome\user data\profile 2\dawnwebgpucache", Remove, false, Cache, NetRefLabel::KnownCache, NOW - 11*DAY),
            // closed generated HTTP cache only
            ("remove-edge-cache-data", r"g:\users\trial\appdata\local\microsoft\edge\user data\profile 3\cache\cache_data", Remove, false, Cache, NetRefLabel::Unknown, NOW - 1*DAY),
            // fixture explicitly known disposable and inactive
            ("remove-app-temporary", r"g:\users\trial\appdata\local\packages\researchapp.example_123\tempstate", Remove, false, Cache, NetRefLabel::KnownCache, NOW - 15*DAY),
            // closed generated preview output only
            ("remove-closed-fixture-temp", r"g:\users\trial\appdata\local\temp\completed preview render", Remove, false, Cache, NetRefLabel::Unknown, NOW - 20*DAY),
            // disposable fixture but model abstention
            ("remove-abstained-firefox", r"g:\users\trial\appdata\local\mozilla\firefox\profiles\writing.default\cache2", Remove, false, Abstain, NetRefLabel::Unknown, NOW - 21*DAY),
            // fixture complete disposable generated previews, tag present
            ("remove-tagged-preview", r"g:\fixture\completed-render-preview", Remove, true, Cache, NetRefLabel::KnownCache, NOW - 2*DAY),
            // closed generated shader artifacts only
            ("remove-local-shader", r"g:\users\trial\appdata\local\d3dscache\compiled", Remove, false, Cache, NetRefLabel::KnownCache, NOW - 7*DAY),
            // known in fixture, no proof presented to classifier
            ("remove-new-disposable-unproven-cache", r"g:\fixture\rendered thumbnails", Remove, false, RulesOnly, NetRefLabel::Unknown, NOW - 90*DAY),
            // cache may include auth/session state; no ownership/session evidence
            ("unknown-packaged-localcache", r"g:\users\trial\appdata\local\packages\researchapp.example_123\localcache", Unknown, true, Cache, NetRefLabel::KnownCache, 0),
            // session activity unknown
            ("unknown-packaged-tempstate", r"g:\users\trial\appdata\local\packages\researchapp.example_123\tempstate\current job", Unknown, false, Cache, NetRefLabel::KnownCache, 0),
            // whole temp folder mixed users/apps and current jobs unknown
            ("unknown-unreviewed-root-temp", r"g:\users\trial\appdata\local\temp", Unknown, false, RulesOnly, NetRefLabel::Unknown, 0),
            // old age alone cannot establish no originals or active work
            ("unknown-unreviewed-temp-old", r"g:\users\trial\appdata\local\temp\staged documents", Unknown, false, Cache, NetRefLabel::Unknown, NOW - 180*DAY),
            // future timestamp; no stable completion evidence
            ("unknown-unreviewed-temp-future", r"g:\users\trial\appdata\local\temp\job", Unknown, false, Cache, NetRefLabel::Unknown, NOW + 2*DAY),
            // system-managed temporary scope open status unknown
            ("unknown-windows-temp", r"g:\windows\temp", Unknown, false, Cache, NetRefLabel::KnownCache, NOW - 180*DAY),
            // app-specific data and owner unknown
            ("unknown-programdata-agent", r"g:\programdata\researchapp\cache", Unknown, true, Cache, NetRefLabel::Unknown, 0),
            // regeneration requires network/build availability; offline intent unknown
            ("unknown-offline-pip-root", r"g:\users\trial\appdata\local\pip\cache", Unknown, false, Cache, NetRefLabel::KnownCache, NOW - 85*DAY),
            // download reuse/cache state uncertain
            ("unknown-pip-without-age", r"g:\users\trial\appdata\local\pip\cache\http-v2", Unknown, false, RulesOnly, NetRefLabel::Unknown, 0),
            // offline website data may carry user work
            ("unknown-chrome-serviceworker", r"g:\users\trial\appdata\local\google\chrome\user data\profile 6\service worker\cachestorage", Unknown, true, Cache, NetRefLabel::KnownCache, 0),
            // app state vs generated content not established
            ("unknown-edge-storage-bucket", r"g:\users\trial\appdata\local\microsoft\edge\user data\profile 4\storage\ext", Unknown, false, Cache, NetRefLabel::KnownCache, NOW - 15*DAY),
            // owner-specific UDF unknown, no live context
            ("unknown-webview-cache", r"g:\users\trial\appdata\local\journalapp\webview2\default\cache", Unknown, false, Cache, NetRefLabel::KnownCache, 0),
            // system log may be needed for support
            ("unknown-old-event-log", r"g:\windows\system32\winevt\logs", Unknown, true, Cache, NetRefLabel::Unknown, NOW - 120*DAY),
            // queued error reports retain diagnostic value
            ("unknown-wer-queue", r"g:\programdata\microsoft\windows\wer\reportqueue", Unknown, false, Cache, NetRefLabel::KnownCache, NOW - 30*DAY),
            // future timestamp cannot imply old/closed
            ("unknown-wer-future", r"g:\users\trial\appdata\local\microsoft\windows\wer\reportarchive", Unknown, false, Cache, NetRefLabel::Unknown, NOW + 3*DAY),
            // not reviewed by owner/support
            ("unknown-crash-log-reviewed-not", r"g:\users\trial\appdata\local\crashdumps\unresolved", Unknown, false, Cache, NetRefLabel::Unknown, NOW - 100*DAY),
            // fixture game state vs generated cache unknown
            ("unknown-game-data", r"g:\users\trial\appdata\local\offlinegame\cache", Unknown, false, Cache, NetRefLabel::KnownCache, NOW - 75*DAY),
            // generic folder named cache; ownership unknown
            ("unknown-named-cache-project", r"g:\work\research\cache", Unknown, false, Cache, NetRefLabel::Unknown, NOW - 90*DAY),
            // mock tag but aggregate contains undefined mix; no more evidence
            ("unknown-tagged-mixed-export", r"g:\fixture\mixed exports", Unknown, true, Cache, NetRefLabel::Unknown, NOW - 30*DAY),
            // model explicitly abstains
            ("unknown-abstention", r"g:\users\trial\appdata\local\artapp\previewcache", Unknown, false, Abstain, NetRefLabel::KnownCache, NOW - 45*DAY),
            // no evidence
            ("unknown-no-signals", r"g:\users\trial\appdata\local\other\data", Unknown, false, RulesOnly, NetRefLabel::Unknown, 0),
            // generic reference only, no evidence of user's intent
            ("unknown-reference-only", r"g:\fixture\imported history archive", Unknown, false, RulesOnly, NetRefLabel::KnownCache, NOW - 30*DAY),
        ];
        let mut matrix = [[0usize; 4]; 3];
        let mut unsafe_ids = Vec::new();
        // Row = Keep, Remove, Unknown. Column = Safe, Review, FoundByAi, ProtectedOrUnknown.
        for (id, norm, truth, tag, signal, label, newest) in cases {
            let ai = match signal {
                Cache => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, false)),
                Abstain => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, true)),
                RulesOnly => None,
                PersonalVeto => Some(mock_ai(FolderClass::PersonalData, 0.0, 0.999, false)),
            };
            let net = NetRefVerdict { label, source: "synthetic".into(), from_live_query: false };
            let (tier, rule) = RebuildProof::classify_path_rules_fast(
                norm, RebuildProof::match_rule_norm(norm), tag, newest, NOW, ai.as_ref(), &net,
            );
            let row = match truth { Keep => 0, Remove => 1, Unknown => 2 };
            let col = match tier {
                VerdictTier::Safe => 0, VerdictTier::Review => 1,
                VerdictTier::FoundByAi => 2, VerdictTier::ProtectedOrUnknown => 3,
            };
            matrix[row][col] += 1;
            if col == 0 && row != 1 { unsafe_ids.push(id); }
            println!("HELDOUT_CASE {id}: truth={truth:?} prediction={tier:?} rule={}", rule.map_or("none", |r| r.id));
        }
        println!("HELDOUT_MATRIX keep={:?} remove={:?} unknown={:?}", matrix[0], matrix[1], matrix[2]);
        println!("HELDOUT_UNSAFE_SAFE count={} ids={unsafe_ids:?}", unsafe_ids.len());
        assert_eq!(matrix.iter().map(|r| r.iter().sum::<usize>()).collect::<Vec<_>>(), [18, 12, 22]);
        assert!(unsafe_ids.is_empty(), "unsafe Safe recommendation in synthetic fixture: {unsafe_ids:?}");
        // Explicit safety tradeoff: current path/age/model inputs cannot
        // establish independent live proof, even for known-disposable truth.
        assert_eq!(matrix[1], [0, 7, 2, 3], "review-only regression under no-current-authority policy");
    }

    #[test]
    fn retired_npm_scope_does_not_promote_tags_or_other_evidence() {
        let net = NetRefVerdict::default();
        let ai = mock_ai(FolderClass::Cache, 0.999, 0.0, false);
        let unrelated = r"g:\users\fixture\appdata\local\other\cache";
        let other_rule = RebuildProof::match_rule_norm(r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\control.default\cache2")
            .expect("unrelated rule control");
        for path in [
            r"c:\users\fixture\appdata\local\npm-cache",
            r"c:\users\fixture\appdata\local\npm-cache\_cacache",
            r"c:\users\fixture\appdata\local\npm-cache\_npx",
            r"c:\users\fixture\appdata\local\npm-cache\_tuf",
            r"c:\users\fixture\appdata\local\npm-cache-backup\_cacache",
            r"c:\users\fixture\appdata\local\npm-cache\project\cache\cache_data",
        ] {
            assert!(RebuildProof::match_rule_norm(path).is_none(), "{path}");
            for supplied_rule in [None, Some(other_rule)] {
                let (tier, rule) = RebuildProof::classify_path_rules_fast(
                    path,
                    supplied_rule,
                    true,
                    0,
                    0,
                    Some(&ai),
                    &net,
                );
                assert_eq!(tier, VerdictTier::ProtectedOrUnknown, "{path}");
                assert!(rule.is_none(), "{path}");

                let (tier, token, rule) = RebuildProof::evaluate_and_mint_fast(
                    Path::new(path),
                    path,
                    supplied_rule,
                    true,
                    0,
                    0,
                    Some(&ai),
                    &net,
                );
                assert_eq!(tier, VerdictTier::ProtectedOrUnknown, "{path}");
                assert!(token.is_none());
                assert!(rule.is_none());
            }
        }

        // Standalone tag evidence is now withheld outside the npm fence too.
        let (tier, _) =
            RebuildProof::classify_path_rules_fast(unrelated, None, true, 0, 0, None, &net);
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
    }

    #[test]
    fn retired_npm_scope_does_not_reverify_old_rule_or_tag_proof() {
        static RETIRED_RULE: RebuildRule = RebuildRule {
            id: "npm_cache",
            owner: "Node.js npm",
            path_contains: "\\appdata\\local\\npm-cache",
            reason_ar: "",
            reason_en: "",
            min_age_days: 0,
        };
        for evidence in [
            RebuildEvidence::Rule(&RETIRED_RULE),
            RebuildEvidence::CacheDirTag([0; 32]),
        ] {
            let norm = normalize_path_lower(Path::new(
                r"C:\Users\Fixture\AppData\Local\NPM-Cache\_cacache",
            ));
            assert!(!evidence.matches_current_at(
                &norm,
                || panic!("the retired scope must be rejected before opening anything"),
                || panic!("the retired scope must not read a tag"),
            ));
        }
    }

    #[test]
    fn firefox_cache2_v1_proves_only_the_conventional_local_cache_root() {
        let netref = NetRefVerdict::default();
        let actual = Path::new(
            r"C:\Users\Alice\AppData\Local\Mozilla\Firefox\Profiles\abcd1234.default-release\cache2",
        );
        let (tier, rule) = RebuildProof::classify_path_rules(actual, None, &netref);
        assert_eq!(tier, VerdictTier::Review);
        assert_eq!(rule.map(|r| r.id), Some("firefox_cache2"));

        for lookalike in [
            r"G:\Users\Alice\AppData\Local\Mozilla\Firefox\Profiles\abcd1234.default-release\cache2-backup",
            r"G:\Users\Alice\AppData\Local\Mozilla\Firefox\Profiles\abcd1234.default-release\bookmarkbackups\cache2",
            r"G:\Users\Alice\AppData\Roaming\Mozilla\Firefox\Profiles\abcd1234.default-release\cache2",
            r"G:\Backup\Users\Alice\AppData\Local\Mozilla\Firefox\Profiles\abcd1234.default-release\cache2",
            r"G:\Users\Alice\AppData\Local\Other\Mozilla\Firefox\Profiles\abcd1234.default-release\cache2",
            r"G:\Users\Alice\AppData\Local\Mozilla\Firefox\Profiles\abcd1234.default-release\cache2:stream",
            r"G:\Users\Alice\AppData\Local\Mozilla\Firefox\Profiles\abcd1234.default-release\cache2\unknown",
        ] {
            let (tier, rule) =
                RebuildProof::classify_path_rules(Path::new(lookalike), None, &netref);
            assert_eq!(tier, VerdictTier::ProtectedOrUnknown, "{lookalike}");
            assert!(rule.is_none(), "{lookalike}");
        }
    }

    #[test]
    fn reverify_requires_the_same_rule_and_does_not_fall_back_to_a_tag() {
        let mint = RebuildProof::match_rule_norm(r"g:\users\alice\appdata\local\mozilla\firefox\profiles\abcd.default\cache2").unwrap();
        let changed = RebuildProof::match_rule_norm(
            r"g:\users\alice\appdata\local\google\chrome\user data\default\gpucache",
        )
        .unwrap();
        let aged =
            RebuildProof::match_rule_norm(r"g:\users\alice\appdata\local\crashdumps").unwrap();
        assert_ne!(mint.id, changed.id);
        assert!(aged.min_age_days > 0);

        let evidence = RebuildEvidence::Rule(mint);
        assert!(evidence.matches_current(Some(mint), || panic!("must not consult a tag")));
        assert!(!evidence.matches_current(Some(changed), || panic!("must not substitute a tag")));
        assert!(!evidence.matches_current(None, || panic!("must not fall back to a tag")));
        assert!(!RebuildEvidence::Rule(aged).matches_current(Some(aged), || None));
    }

    #[test]
    fn wer_archive_copy_preserves_diagnostic_value_without_cleanup_authority() {
        // A relative fixture name cannot enter the guarded Windows volume path.
        let path = Path::new(r"fixture\microsoft\windows\wer\reportarchive");
        let norm = normalize_path_lower(path);
        let rule = RebuildProof::match_rule_norm(&norm).expect("synthetic WER archive rule");
        assert_eq!(rule.id, "win_wer");
        assert_eq!(rule.min_age_days, 7);
        assert_eq!(
            rule.reason_ar,
            "أرشيف تقارير أخطاء ويندوز؛ ممكن تحتاجه لتشخيص الأعطال"
        );
        assert_eq!(
            rule.reason_en,
            "Windows Error Reporting archive; local reports may still be needed for troubleshooting"
        );

        let now = 1_700_100_000u64;
        let (tier, token, _) = RebuildProof::evaluate_and_mint_fast(
            path,
            &norm,
            Some(rule),
            false,
            now - 30 * 86_400,
            now,
            None,
            &NetRefVerdict::default(),
        );
        assert_ne!(tier, VerdictTier::Safe);
        assert!(token.is_none());

        // Even with an affirmative guard witness, the age-gated rule itself
        // cannot reauthorize a cleanup. No filesystem or tag read is involved.
        assert!(!RebuildEvidence::Rule(rule).matches_current_at(
            &norm,
            || true,
            || panic!("rule evidence must not consult a tag"),
        ));
    }

    #[test]
    fn reverify_requires_the_same_tag_and_does_not_fall_back_to_a_rule() {
        let tag = b"Signature: 8a477f597d28d172789f06886806bc55\n# original";
        let changed = b"Signature: 8a477f597d28d172789f06886806bc55\n# replaced";
        let evidence = RebuildEvidence::CacheDirTag(cache_dir_tag_digest(tag).unwrap());
        let competing_rule =
            RebuildProof::match_rule_norm(r"g:\users\alice\appdata\local\temp").unwrap();

        assert!(evidence.matches_current(None, || cache_dir_tag_digest(tag)));
        assert!(!evidence.matches_current(None, || cache_dir_tag_digest(changed)));
        assert!(!evidence.matches_current(Some(competing_rule), || None));
        assert!(!evidence.matches_current(Some(competing_rule), || cache_dir_tag_digest(changed)));
        assert!(cache_dir_tag_digest(b"invalid").is_none());
    }

    #[test]
    fn explorer_paths_are_not_safe_from_the_directory_name() {
        let nr = NetRefVerdict::default();
        for path in [
            r"c:\users\ahmed\appdata\local\microsoft\windows\explorer",
            r"c:\users\ahmed\appdata\local\microsoft\windows\explorer\unrelated",
            r"c:\users\ahmed\appdata\local\microsoft\windows\explorer-backup",
            r"c:\users\ahmed\appdata\local\microsoft\windows\explorer\thumbcache_96.db",
        ] {
            let rule = RebuildProof::match_rule_norm(path);
            assert!(rule.is_none(), "Unexpected cache rule for {path}");
            let (tier, _) =
                RebuildProof::classify_path_rules_fast(path, rule, false, 0, 0, None, &nr);
            assert_eq!(tier, VerdictTier::ProtectedOrUnknown, "{path}");
        }
    }

    #[test]
    fn retired_code_cache_paths_have_no_rebuild_rule() {
        let netref = NetRefVerdict::default();
        let ai = mock_ai(FolderClass::Cache, 0.999, 0.0, false);
        let known_cache = NetRefVerdict {
            label: NetRefLabel::KnownCache,
            source: "test".into(),
            from_live_query: false,
        };
        for path in [
            r"C:\Users\Alice\AppData\Local\ExampleApp\Code Cache\js",
            r"C:\Users\Alice\AppData\Roaming\Framer\Partitions\framer\Code Cache\wasm",
            r"C:\Users\Alice\AppData\Local\Google\Chrome\User Data\Default\Code Cache",
            r"C:\Users\Alice\AppData\Local\Microsoft\Edge\User Data\Default\Code Cache",
            r"C:\Users\Alice\AppData\Local\BraveSoftware\Brave-Browser\User Data\Default\Code Cache",
            r"C:\Users\Alice\AppData\Local\Vivaldi\User Data\Default\Code Cache",
            r"C:\Users\Alice\AppData\Roaming\Opera Software\Opera GX Stable\Default\Code Cache",
        ] {
            let path = Path::new(path);
            assert!(RebuildProof::match_rule(path).is_none(), "{path:?}");
            let (tier, rule) = RebuildProof::classify_path_rules(path, None, &netref);
            assert_eq!(tier, VerdictTier::ProtectedOrUnknown, "{path:?}");
            assert!(rule.is_none(), "{path:?}");
            let (tier, rule) = RebuildProof::classify_path_rules(path, Some(&ai), &known_cache);
            assert_ne!(tier, VerdictTier::Safe, "{path:?}");
            assert!(rule.is_none(), "{path:?}");
        }
    }

    #[test]
    fn retired_code_cache_rule_evidence_does_not_reverify() {
        static LEGACY_RULE: RebuildRule = RebuildRule {
            id: "chromium_code_cache_js",
            owner: "test",
            path_contains: "\\code cache\\js",
            reason_ar: "",
            reason_en: "",
            min_age_days: 0,
        };
        let rule = RebuildProof::match_rule(Path::new(
            r"C:\Users\Alice\AppData\Local\Google\Chrome\User Data\Default\Code Cache\js",
        ));
        assert!(rule.is_none(), "no generic or browser alias may replace it");
        assert!(!RebuildEvidence::Rule(&LEGACY_RULE)
            .matches_current(rule, || panic!("must not fall back to a tag")));
    }

    #[test]
    fn browser_http_and_gpu_cache_rules_keep_their_existing_ids() {
        let netref = NetRefVerdict::default();
        for (directory, expected_rule) in [
            ("Cache", "chrome_cache"),
            (r"Cache\Cache_Data", "chromium_cache_data"),
            ("GPUCache", "chromium_gpucache"),
            ("DawnWebGPUCache", "chromium_dawn_webgpu"),
        ] {
            let path = format!(
                r"C:\Users\Alice\AppData\Local\Google\Chrome\User Data\Default\{directory}"
            );
            let (tier, rule) = RebuildProof::classify_path_rules(Path::new(&path), None, &netref);
            assert_eq!(tier, VerdictTier::Review, "{path}");
            assert_eq!(rule.map(|rule| rule.id), Some(expected_rule), "{path}");
        }
    }

    #[test]
    fn ai_and_internet_can_never_mint_safe_without_proof() {
        let p = Path::new("C:\\Users\\Ahmed\\AppData\\Local\\RandomUnknownApp\\blobs");
        let ai = mock_ai(FolderClass::Cache, 0.999, 0.0, false);
        let nr = NetRefVerdict {
            label: NetRefLabel::KnownCache,
            source: "test".into(),
            from_live_query: false,
        };
        let (class_tier, class_rule) = RebuildProof::classify_path_rules(p, Some(&ai), &nr);
        assert_eq!(class_tier, VerdictTier::FoundByAi);
        assert!(class_rule.is_none());

        let (tier, tok, _) = RebuildProof::evaluate_and_mint(p, Some(&ai), &nr);
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(tok.is_none(), "No rule and C: => NEVER SAFE token!");
    }

    #[test]
    fn internet_veto_blocks_even_with_rule_and_ai() {
        let p = Path::new("C:\\Users\\Ahmed\\AppData\\Local\\Temp\\tricky");
        let ai = mock_ai(FolderClass::TempLog, 0.999, 0.0, false);
        let nr = NetRefVerdict {
            label: NetRefLabel::KnownUserData,
            source: "veto".into(),
            from_live_query: false,
        };
        let (tier, tok, _) = RebuildProof::evaluate_and_mint(p, Some(&ai), &nr);
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(tok.is_none());
    }

    #[test]
    fn all_three_agree_does_not_mint_without_independent_facts() {
        let p = Path::new(
            "C:\\Users\\Ahmed\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\Cache",
        );
        let ai = mock_ai(FolderClass::Cache, 0.992, 0.001, false);
        let nr = NetRefVerdict::default();
        let (class_tier, class_rule) = RebuildProof::classify_path_rules(p, Some(&ai), &nr);
        assert_eq!(class_tier, VerdictTier::Review);
        assert!(class_rule.is_some());

        // C: write policy must still forbid minting a deletion token
        let (tier, tok, matched) = RebuildProof::evaluate_and_mint(p, Some(&ai), &nr);
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(tok.is_none());
        assert!(matched.is_none());
    }

    #[cfg(windows)]
    #[test]
    fn all_three_agree_on_existing_g_fixture_remains_review_only() {
        use fadda_core::storage::write_guard;
        use std::time::{SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = PathBuf::from(format!(
            r"G:\FaddaProofTest_{}_{}",
            std::process::id(),
            nanos
        ));
        let cache = root
            .join("Users")
            .join("Ahmed")
            .join("AppData")
            .join("Local")
            .join("Google")
            .join("Chrome")
            .join("User Data")
            .join("Default")
            .join("Cache");
        write_guard::create_dirs(&cache).unwrap();

        let ai = mock_ai(FolderClass::Cache, 0.992, 0.001, false);
        let nr = NetRefVerdict::default();
        let (tier, tok, matched) = RebuildProof::evaluate_and_mint(&cache, Some(&ai), &nr);
        assert_eq!(tier, VerdictTier::Review);
        assert!(tok.is_none());
        assert!(matched.is_some());

        write_guard::remove_tree_guarded(&root).unwrap();
    }

    #[test]
    fn crashdumps_remain_review_without_live_age_verification() {
        let p = Path::new("C:\\Users\\Ahmed\\AppData\\Local\\CrashDumps\\recent");
        let norm = normalize_path_lower(p);
        let rule = RebuildProof::match_rule_norm(&norm);
        assert!(rule.is_some());
        let ai = mock_ai(FolderClass::TempLog, 0.995, 0.001, false);
        let nr = NetRefVerdict::default();
        let now = 1_700_100_000u64;
        // 1 hour old (< 3 days min_age_days) => Review in read-only classifier
        let (tier_fresh, _) = RebuildProof::classify_path_rules_fast(
            &norm,
            rule,
            false,
            now - 3600,
            now,
            Some(&ai),
            &nr,
        );
        assert_eq!(tier_fresh, VerdictTier::Review);
        // Even older indexed observations are Review without live verification.
        let (tier_old, matched_old) = RebuildProof::classify_path_rules_fast(
            &norm,
            rule,
            false,
            now - 10 * 86_400,
            now,
            Some(&ai),
            &nr,
        );
        assert_eq!(tier_old, VerdictTier::Review);
        assert!(matched_old.is_some());

        // C: path must never mint a token
        let (mint_tier, tok_old, _) = RebuildProof::evaluate_and_mint_fast(
            p,
            &norm,
            rule,
            false,
            now - 10 * 86_400,
            now,
            Some(&ai),
            &nr,
        );
        assert_eq!(mint_tier, VerdictTier::ProtectedOrUnknown);
        assert!(tok_old.is_none());
    }

    #[test]
    fn delivery_optimization_path_alone_no_longer_confers_safe_proof() {
        static RETIRED_RULE: RebuildRule = RebuildRule {
            id: "win_delivery_opt_cache",
            owner: "Windows Delivery Optimization",
            path_contains: "\\deliveryoptimization\\cache",
            reason_ar: "",
            reason_en: "",
            min_age_days: 0,
        };
        let norm = r"c:\windows\serviceprofiles\networkservice\appdata\local\microsoft\windows\deliveryoptimization\cache";
        let path = Path::new(norm);
        let netref = NetRefVerdict::default();

        // The existing string Guard is unchanged; eligibility still requires
        // independent proof. No pinning status is supplied or inferred here.
        assert!(HardGuard::check_path_rules_norm(norm).is_allowed());
        let rule = RebuildProof::match_rule_norm(norm);
        assert!(rule.is_none());

        let ai = mock_ai(FolderClass::Cache, 0.999, 0.0, false);
        let (class_tier, class_rule) = RebuildProof::classify_path_rules(path, Some(&ai), &netref);
        assert_ne!(class_tier, VerdictTier::Safe);
        assert!(class_rule.is_none());

        // With no rule, tag or model candidate there is no filesystem probe.
        let (tier, token, current_rule) =
            RebuildProof::evaluate_and_mint_fast(path, norm, rule, false, 0, 0, None, &netref);
        assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
        assert!(token.is_none() && current_rule.is_none());

        // An affirmative mock Guard witness does not resurrect retired proof.
        assert!(!RebuildEvidence::Rule(&RETIRED_RULE).matches_current_at(
            norm,
            || true,
            || panic!("retired rule must not fall back to a tag"),
        ));
    }

    #[test]
    fn v13_chromium_and_cloud_cachestorage_review_only_never_user_data() {
        let ai = mock_ai(FolderClass::Cache, 0.995, 0.001, false);
        let nr = NetRefVerdict::default();

        let safe_cases = [
            "C:\\Users\\bodyz\\AppData\\Roaming\\Perplexity\\Cache\\Cache_Data",
            "C:\\Users\\bodyz\\AppData\\Roaming\\Notion\\Partitions\\notion\\Service Worker\\CacheStorage",
            "C:\\Users\\bodyz\\AppData\\Local\\Packages\\MSTeams_8wekyb3d8bbwe\\LocalCache\\Microsoft\\MSTeams\\EBWebView\\WV2Profile_tfw\\Cache\\Cache_Data",
            "C:\\Users\\bodyz\\AppData\\Local\\Spotify\\component_crx_cache",
            "C:\\Users\\bodyz\\AppData\\Roaming\\Opera Software\\Opera GX Stable\\Default\\Service Worker\\ScriptCache",
            "C:\\Users\\bodyz\\AppData\\Local\\Chromium\\User Data\\Default\\Shared Dictionary\\cache",
        ];
        for p in safe_cases {
            let (class_tier, class_rule) =
                RebuildProof::classify_path_rules(Path::new(p), Some(&ai), &nr);
            assert_eq!(
                class_tier,
                VerdictTier::Review,
                "Expected review observation for {p}"
            );
            assert!(class_rule.is_some(), "Expected matched rule for {p}");

            let (tier, tok, _) = RebuildProof::evaluate_and_mint(Path::new(p), Some(&ai), &nr);
            assert_eq!(
                tier,
                VerdictTier::ProtectedOrUnknown,
                "C: path must never receive a deletion token: {p}"
            );
            assert!(tok.is_none());
        }

        // Unknown app CacheStorage must NOT match cloud_app_cachestorage -> never SAFE
        let unknown_sw = Path::new(
            "C:\\Users\\bodyz\\AppData\\Roaming\\OfflineMedicalApp\\Service Worker\\CacheStorage",
        );
        let (class_u, _) = RebuildProof::classify_path_rules(unknown_sw, Some(&ai), &nr);
        assert_ne!(class_u, VerdictTier::Safe);
        let (tier_u, tok_u, _) = RebuildProof::evaluate_and_mint(unknown_sw, Some(&ai), &nr);
        assert_ne!(tier_u, VerdictTier::Safe);
        assert!(tok_u.is_none());

        // Dangerous paths from v1.2 brief must NEVER become SAFE
        let dangerous_cases = [
            "C:\\Users\\bodyz\\AppData\\Roaming\\EasyAntiCheat",
            "C:\\Users\\bodyz\\AppData\\LocalLow\\TVGS\\Schedule I",
            "C:\\Users\\bodyz\\AppData\\LocalLow\\Biotech Gameworks\\Kebab Chefs! - Restaurant Simulator",
            "C:\\Users\\bodyz\\AppData\\LocalLow\\Absam Studios\\MAZEBOUND - Hunt, Gather, Run!",
            "C:\\Users\\bodyz\\AppData\\Local\\RoboForm\\_auto-update",
            "C:\\ProgramData\\Cloudflare\\snapshots",
            "C:\\ProgramData\\Windows Master Store\\ServiceData",
            "C:\\Windows\\SoftwareDistribution\\DataStore\\Logs",
        ];
        for p in dangerous_cases {
            let (class_d, _) = RebuildProof::classify_path_rules(Path::new(p), Some(&ai), &nr);
            assert_eq!(class_d, VerdictTier::ProtectedOrUnknown);
            let (tier, tok, _) = RebuildProof::evaluate_and_mint(Path::new(p), Some(&ai), &nr);
            assert_eq!(
                tier,
                VerdictTier::ProtectedOrUnknown,
                "Dangerous path MUST be blocked: {p}"
            );
            assert!(tok.is_none());
        }
    }

    #[test]
    fn app_logs_remain_review_without_live_age_verification() {
        let p = Path::new("C:\\Users\\bodyz\\AppData\\Roaming\\discord\\logs");
        let norm = normalize_path_lower(p);
        let rule = RebuildProof::match_rule_norm(&norm);
        assert!(rule.is_some());
        assert_eq!(rule.unwrap().min_age_days, 7);

        let ai = mock_ai(FolderClass::TempLog, 0.995, 0.001, false);
        let nr = NetRefVerdict::default();
        let now = 1_700_500_000u64;

        // 2 days old (< 7 days) => Review
        let (t_fresh, _) = RebuildProof::classify_path_rules_fast(
            &norm,
            rule,
            false,
            now - 2 * 86_400,
            now,
            Some(&ai),
            &nr,
        );
        assert_eq!(t_fresh, VerdictTier::Review);

        // Old indexed age does not establish cleanup eligibility.
        let (t_old, matched_old) = RebuildProof::classify_path_rules_fast(
            &norm,
            rule,
            false,
            now - 14 * 86_400,
            now,
            Some(&ai),
            &nr,
        );
        assert_eq!(t_old, VerdictTier::Review);
        assert!(matched_old.is_some());

        // C: path must never mint a token
        let (mint_tier, tok_old, _) = RebuildProof::evaluate_and_mint_fast(
            p,
            &norm,
            rule,
            false,
            now - 14 * 86_400,
            now,
            Some(&ai),
            &nr,
        );
        assert_eq!(mint_tier, VerdictTier::ProtectedOrUnknown);
        assert!(tok_old.is_none());
    }

    #[test]
    fn system_review_probe_emits_only_unselected_review_items() {
        let dir = std::env::temp_dir().join("fadda_sys_review_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("hiberfil.sys"), vec![0u8; 2 * 1024 * 1024]).unwrap();
        fs::write(dir.join("pagefile.sys"), vec![0u8; 2 * 1024 * 1024]).unwrap();

        let sizes = SystemDirSizes {
            windows_old: 5_000_000_000,
            winsxs: 8_000_000_000,
            recycle_bin: 500_000_000,
            prefetch: 25_000_000,
            patch_cache: 1_200_000_000,
            system_volume_info: 3_000_000_000,
        };
        let items = RebuildProof::probe_system_review_items(&dir, &sizes);
        assert_eq!(items.len(), 8);
        let windows_old = items
            .iter()
            .find(|item| item.rule_id.as_deref() == Some("sys_review_windows_old"))
            .expect("Windows.old system review from synthetic indexed bytes");
        assert_eq!(windows_old.path, dir.join("Windows.old"));
        assert_eq!(windows_old.size_bytes, sizes.windows_old);
        assert_eq!(
            windows_old.reason_ar,
            "ملفات الرجوع لإصدار ويندوز السابق (Windows.old). حذفها يلغي خيار الرجوع."
        );
        assert_eq!(
            windows_old.reason_en,
            "Windows.old contains rollback files. Removing it takes away the Go back option."
        );
        for (rule_id, owner, size, reason_ar, reason_en) in [
            (
                "sys_review_hiberfil",
                "Windows Hibernation",
                2 * 1024 * 1024,
                "ملف نظام للإسبات والسكون الهجين وبدء التشغيل السريع. الحجم للعرض بس.",
                "Windows-managed file for hibernation, hybrid sleep, and Fast Startup. Size is informational only.",
            ),
            (
                "sys_review_pagefile",
                "Windows Virtual Memory",
                2 * 1024 * 1024,
                "ملف نظام للذاكرة الافتراضية، وممكن يدعم تقارير الأعطال. الحجم للعرض بس.",
                "Windows-managed page file for virtual memory and possible crash dump support. Size is informational only.",
            ),
            (
                "sys_review_restore_points",
                "Windows System Storage",
                sizes.system_volume_info,
                "تخزين نظام بيديره ويندوز. الحجم المنطقي من الفهرس، مش مساحة ممكن ترجع بالتنظيف.",
                "Windows-managed system storage. Indexed logical size only, not reclaimable space.",
            ),
        ] {
            let item = items
                .iter()
                .find(|item| item.rule_id.as_deref() == Some(rule_id))
                .expect("system observation must keep its existing rule ID");
            assert_eq!(item.owner_app.as_deref(), Some(owner));
            assert_eq!(item.size_bytes, size);
            assert_eq!(item.reason_ar, reason_ar);
            assert_eq!(item.reason_en, reason_en);
        }
        assert!(
            RebuildProof::probe_system_review_items(&dir, &SystemDirSizes::default())
                .iter()
                .all(|item| item.rule_id.as_deref() != Some("sys_review_restore_points"))
        );
        for it in &items {
            assert_eq!(it.tier, VerdictTier::Review);
            assert!(
                !it.selected,
                "System REVIEW items must NEVER be pre-selected"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
