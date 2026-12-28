import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useGSAP } from "@gsap/react";
import { gsap } from "gsap";
import {
  CheckCircle2,
  ChevronDown,
  Copy,
  FolderOpen,
  FolderSearch,
  Lock,
  Minus,
  Moon,
  Package,
  RefreshCw,
  Search,
  ShieldAlert,
  ShieldCheck,
  ShieldOff,
  SlidersHorizontal,
  Sparkles,
  Square,
  Sun,
  Trash2,
  X,
} from "lucide-react";

import { DriveStrip } from "@/components/drive-strip";
import { CleaningSettingsDrawer } from "@/components/cleaning-settings-drawer";
import "@/styles/disk-cleaner.css";
import {
  DEFAULT_SETTINGS,
  PRESET_OPTIONS,
  SHORT_HINTS,
  categoriesLabel,
  countNonDefaultSettings,
  filesLabel,
  formatBytes,
  inTauri,
  scanOptionsSignature,
  skipSummary,
  statusLabel,
  toRustCleanOptions,
  type CategoryScan,
  type CleanReport,
  type CleaningProfileId,
  type CleaningSettings,
  type DiskAnalysis,
  type DriveInfo,
  type DriveSelection,
  type FolderEntry,
  type InstalledApp,
  type MaintenanceResult,
  type OpProgress,
  type PrivilegeState,
  type ScanReport,
} from "@/types/cleaner";

gsap.registerPlugin(useGSAP);

export interface DiskCleanerDashboardProps {
  backgroundImage?: string;
  panelFrost?: number;
  initialTheme?: "light" | "dark";
}

type TabId = "clean" | "folders" | "apps";

type ConfirmState = {
  title: string;
  text: string;
  items: string[];
  warn: string;
  confirmLabel: string;
  action: () => Promise<void>;
};

const SETTINGS_STORAGE_KEY = "diskcleaner.settings.v2";

const TABS = [
  { id: "clean" as const, label: "Очистка", icon: Sparkles },
  { id: "folders" as const, label: "Крупные папки", icon: FolderSearch },
  { id: "apps" as const, label: "Программы", icon: Package },
] as const;

const PROFILES: Array<{ id: Exclude<CleaningProfileId, "custom">; label: string; title: string }> = [
  { id: "basic", label: "Базовая", title: "Безопасная очистка Temp (>1 ч), кэшей, дампов и игр" },
  { id: "extended", label: "Расширенная", title: "Добавляет кэши разработчика, IDE, 3D и Telegram" },
  { id: "maximum", label: "Максимум", title: "Включает Корзину, Temp без задержки, следы и Prefetch" },
];

const FOLDER_SIZE_FILTERS = [
  { value: 0, label: "Любой" },
  { value: 100 * 1024 * 1024, label: "> 100 МБ" },
  { value: 500 * 1024 * 1024, label: "> 500 МБ" },
  { value: 1024 * 1024 * 1024, label: "> 1 ГБ" },
];

function loadSavedSettings(): CleaningSettings {
  try {
    const raw = localStorage.getItem(SETTINGS_STORAGE_KEY);
    if (!raw) return DEFAULT_SETTINGS;
    const parsed = JSON.parse(raw) as Partial<CleaningSettings>;
    return {
      ...DEFAULT_SETTINGS,
      ...parsed,
      customPaths: Array.isArray(parsed.customPaths) ? parsed.customPaths : [],
      excludedPaths: Array.isArray(parsed.excludedPaths) ? parsed.excludedPaths : [],
    };
  } catch {
    return DEFAULT_SETTINGS;
  }
}

function useReducedMotion() {
  const [reduced, setReduced] = useState(
    () => typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches,
  );
  useEffect(() => {
    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    const update = () => setReduced(media.matches);
    media.addEventListener("change", update);
    update();
    return () => media.removeEventListener("change", update);
  }, []);
  return reduced;
}

function skipChips(item: {
  skippedLocked: number;
  skippedDenied: number;
  skippedRecent: number;
  skippedReparse: number;
  skippedExcluded?: number;
  skippedOther: number;
}): string[] {
  const chips: string[] = [];
  if (item.skippedRecent) chips.push(`Свежие: ${item.skippedRecent.toLocaleString("ru-RU")}`);
  if (item.skippedLocked) chips.push(`Занято: ${item.skippedLocked.toLocaleString("ru-RU")}`);
  if (item.skippedDenied) chips.push(`Нет доступа: ${item.skippedDenied.toLocaleString("ru-RU")}`);
  if (item.skippedReparse) chips.push(`Симлинки: ${item.skippedReparse.toLocaleString("ru-RU")}`);
  if (item.skippedExcluded) chips.push(`Исключено: ${item.skippedExcluded.toLocaleString("ru-RU")}`);
  if (item.skippedOther) chips.push(`Прочее: ${item.skippedOther.toLocaleString("ru-RU")}`);
  return chips;
}

function ConfirmDialog({
  modal,
  close,
  onError,
}: {
  modal: ConfirmState;
  close: () => void;
  onError: (msg: string) => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const pointerDownOnBackdrop = useRef(false);
  const previousFocus = useRef<HTMLElement | null>(null);
  const ignoreCloseRef = useRef(false);
  const labelId = useId();

  useEffect(() => {
    ignoreCloseRef.current = false;
    previousFocus.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
    dialog?.querySelector<HTMLElement>("[data-autofocus]")?.focus();
    return () => {
      ignoreCloseRef.current = true;
      if (dialog?.open) dialog.close();
      previousFocus.current?.focus();
    };
  }, []);

  const handleClose = () => {
    if (ignoreCloseRef.current) return;
    if (!ref.current?.open) close();
  };

  return (
    <dialog
      className="dc-dialog"
      ref={ref}
      aria-labelledby={labelId}
      onClose={handleClose}
      onPointerDown={(event) => {
        pointerDownOnBackdrop.current = event.target === event.currentTarget;
      }}
      onClick={(event) => {
        if (pointerDownOnBackdrop.current && event.target === event.currentTarget) {
          event.currentTarget.close();
        }
        pointerDownOnBackdrop.current = false;
      }}
    >
      <section className="dc-dialog-inner">
        <header className="dc-dialog-head">
          <h2 id={labelId}>{modal.title}</h2>
          <button
            type="button"
            className="dc-icon-btn"
            aria-label="Закрыть окно"
            onClick={() => ref.current?.close()}
          >
            <X aria-hidden="true" />
          </button>
        </header>
        <p className="dc-dialog-text">{modal.text}</p>
        <ul className="dc-dialog-list">
          {modal.items.map((line, index) => (
            <li key={`${line}-${index}`}>{line}</li>
          ))}
        </ul>
        <p className="dc-dialog-warn">{modal.warn}</p>
        <div className="dc-dialog-actions">
          <button
            type="button"
            className="dc-btn-secondary"
            data-autofocus
            onClick={() => ref.current?.close()}
          >
            Отмена
          </button>
          <button
            type="button"
            className="dc-btn-primary"
            onClick={() => {
              const run = modal.action;
              close();
              void run().catch((error) => {
                onError(String(error));
              });
            }}
          >
            {modal.confirmLabel}
          </button>
        </div>
      </section>
    </dialog>
  );
}

function SegmentedTabs({
  active,
  onSelect,
  cleanBadge,
}: {
  active: TabId;
  onSelect: (tab: TabId) => void;
  cleanBadge?: string;
}) {
  const navRef = useRef<HTMLDivElement>(null);
  const indicatorRef = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    const container = navRef.current;
    const indicator = indicatorRef.current;
    if (!container || !indicator) return;
    const adjust = () => {
      const current = container.querySelector<HTMLElement>('[aria-selected="true"]');
      if (!current) return;
      indicator.style.width = `${current.offsetWidth}px`;
      indicator.style.height = `${current.offsetHeight}px`;
      indicator.style.transform = `translate(${current.offsetLeft}px, ${current.offsetTop}px)`;
      indicator.dataset.ready = "true";
    };
    const observer = new ResizeObserver(adjust);
    observer.observe(container);
    container.querySelectorAll("button").forEach((btn) => observer.observe(btn));
    adjust();
    return () => observer.disconnect();
  }, [active, cleanBadge]);

  return (
    <div ref={navRef} className="dc-tabs" role="tablist" aria-label="Разделы">
      <span ref={indicatorRef} className="dc-tab-indicator" aria-hidden="true" />
      {TABS.map(({ id, label, icon: Icon }) => (
        <button
          key={id}
          type="button"
          role="tab"
          className="dc-tab"
          aria-selected={active === id}
          onClick={() => onSelect(id)}
        >
          <Icon aria-hidden="true" />
          <span>{label}</span>
          {id === "clean" && cleanBadge && <span className="dc-tab-badge">{cleanBadge}</span>}
        </button>
      ))}
    </div>
  );
}

export function DiskCleanerDashboard({
  backgroundImage,
  panelFrost = 26,
  initialTheme = "dark",
}: DiskCleanerDashboardProps = {}) {
  const tauri = inTauri();
  const [tab, setTab] = useState<TabId>("clean");
  const [theme, setTheme] = useState<"light" | "dark">(initialTheme);
  const [maximized, setMaximized] = useState(false);

  const [elevated, setElevated] = useState(false);
  const [drives, setDrives] = useState<DriveInfo[]>([]);
  const [cleanDrive, setCleanDrive] = useState<DriveSelection>("C:");
  const [folderDrive, setFolderDrive] = useState<string>("C:");

  const [settings, setSettings] = useState<CleaningSettings>(loadSavedSettings);
  const [lastScannedSig, setLastScannedSig] = useState<string>(() => scanOptionsSignature(loadSavedSettings()));
  const [settingsOpen, setSettingsOpen] = useState(false);
  const settingsBtnRef = useRef<HTMLButtonElement>(null);

  const [scanByDrive, setScanByDrive] = useState<Record<string, ScanReport>>({});
  const [selectedByDrive, setSelectedByDrive] = useState<Record<string, string[]>>({});
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const [catQuery, setCatQuery] = useState("");
  const [catGroupFilter, setCatGroupFilter] = useState<string>("ALL");

  const [diskOpBusy, setDiskOpBusy] = useState(false);
  const [analyzing, setAnalyzing] = useState(false);
  const [progress, setProgress] = useState<OpProgress | null>(null);
  const [cleanStatus, setCleanStatus] = useState<string>(
    "Безопасная очистка Temp, кэшей, игр, пакетов и системных логов.",
  );
  const [cleanResult, setCleanResult] = useState<CleanReport | null>(null);
  const [maintenanceNote, setMaintenanceNote] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const [analysisByDrive, setAnalysisByDrive] = useState<Record<string, DiskAnalysis>>({});
  const [folderQuery, setFolderQuery] = useState("");
  const [folderFilter, setFolderFilter] = useState<"all" | "recyclable" | "protected">("all");
  const [folderMinBytes, setFolderMinBytes] = useState<number>(settings.analyzerMinBytes);
  const [pendingAutoAnalyzeDrive, setPendingAutoAnalyzeDrive] = useState<string | null>(null);

  const [apps, setApps] = useState<InstalledApp[]>([]);
  const [appsLoading, setAppsLoading] = useState(false);
  const [appsLoaded, setAppsLoaded] = useState(false);
  const [appQuery, setAppQuery] = useState("");
  const [appSort, setAppSort] = useState<"name" | "size">("name");
  const [uninstallNotice, setUninstallNotice] = useState<string | null>(null);

  const [leftoversApp, setLeftoversApp] = useState<string | null>(null);
  const [leftovers, setLeftovers] = useState<FolderEntry[] | null>(null);
  const [leftoversLoading, setLeftoversLoading] = useState(false);
  const [leftoversError, setLeftoversError] = useState<string | null>(null);

  const [confirmModal, setConfirmModal] = useState<ConfirmState | null>(null);

  const scrollRef = useRef<HTMLDivElement>(null);
  const viewContentRef = useRef<HTMLDivElement>(null);
  const diskOpBusyRef = useRef(false);
  const appsLoadingRef = useRef(false);
  const settingsRef = useRef(settings);
  const cleanDriveRef = useRef(cleanDrive);
  const folderDriveRef = useRef(folderDrive);
  const didAutoAppsRef = useRef(false);
  const leftoversReqIdRef = useRef(0);
  const reduced = useReducedMotion();

  useEffect(() => {
    settingsRef.current = settings;
    try {
      localStorage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(settings));
    } catch {
      // ignore storage errors
    }
  }, [settings]);

  useEffect(() => {
    setFolderMinBytes(settings.analyzerMinBytes);
  }, [settings.analyzerMinBytes]);

  useEffect(() => {
    cleanDriveRef.current = cleanDrive;
  }, [cleanDrive]);

  useEffect(() => {
    folderDriveRef.current = folderDrive;
  }, [folderDrive]);

  useEffect(() => {
    setTheme(initialTheme);
  }, [initialTheme]);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
  }, [tab]);

  useGSAP(
    () => {
      const el = viewContentRef.current;
      if (!el || reduced) return;
      gsap.fromTo(
        el,
        { opacity: 0.65, y: 8 },
        { opacity: 1, y: 0, duration: 0.22, ease: "power2.out", clearProps: "opacity,transform" },
      );
    },
    { scope: viewContentRef, dependencies: [tab, reduced], revertOnUpdate: true },
  );

  const setGlobalDiskBusy = useCallback((next: boolean) => {
    diskOpBusyRef.current = next;
    setDiskOpBusy(next);
  }, []);

  const syncMaximizeButton = useCallback(async () => {
    if (!tauri) return;
    try {
      setMaximized(await invoke<boolean>("window_maximized"));
    } catch {
      try {
        setMaximized(await getCurrentWindow().isMaximized());
      } catch {
        // ignore outside window context
      }
    }
  }, [tauri]);

  const toggleMaximize = useCallback(async () => {
    if (!tauri) return;
    try {
      setMaximized(await invoke<boolean>("toggle_maximize"));
    } catch (error) {
      setErrorBanner(String(error));
    }
  }, [tauri]);

  const refreshDrives = useCallback(async (): Promise<string> => {
    if (!tauri) return "C:";
    const list = await invoke<DriveInfo[]>("list_drives");
    if (list.length > 0) {
      setDrives(list);
      const sys = list.find((d) => d.isSystem) ?? list[0];
      return sys.drive;
    }
    const single = await invoke<{ drive: string; totalBytes: number; freeBytes: number; usedBytes: number }>(
      "disk_usage",
    );
    const wrapped: DriveInfo = {
      ...single,
      root: `${single.drive}\\`,
      label: "",
      filesystem: "NTFS",
      driveType: "fixed",
      isSystem: true,
    };
    setDrives([wrapped]);
    return wrapped.drive;
  }, [tauri]);

  const refreshPrivilege = useCallback(async () => {
    if (!tauri) return;
    const state = await invoke<PrivilegeState>("privilege_state");
    setElevated(state.elevated);
  }, [tauri]);

  const invokeScanWithRetry = useCallback(
    async (targetDrive: DriveSelection, opts: CleaningSettings): Promise<ScanReport> => {
      const payload = { drive: targetDrive, options: toRustCleanOptions(opts) };
      for (let attempt = 0; attempt < 24; attempt += 1) {
        try {
          return await invoke<ScanReport>("scan", payload);
        } catch (error) {
          if (!String(error).includes("Дождитесь") || attempt === 23) throw error;
          await new Promise((resolve) => setTimeout(resolve, 250));
        }
      }
      throw new Error("Не удалось начать сканирование.");
    },
    [],
  );

  // Must be called while diskOpBusyRef.current === true
  const executeScanLocked = useCallback(
    async (targetDrive: DriveSelection, opts: CleaningSettings): Promise<boolean> => {
      setCleanStatus(
        targetDrive === "ALL"
          ? "Сканирую все локальные диски…"
          : `Сканирую диск ${targetDrive}…`,
      );
      setProgress({
        phase: "scan",
        categoryId: "",
        categoryTitle: "Подготовка",
        current: 0,
        total: 1,
        fraction: 0,
      });
      try {
        const next = await invokeScanWithRetry(targetDrive, opts);
        setScanByDrive((prev) => ({ ...prev, [targetDrive]: next }));
        setElevated(next.elevated);
        setLastScannedSig(scanOptionsSignature(opts));
        const defaults = next.categories
          .filter((item) => item.available && item.bytes > 0 && item.defaultOn && !item.needsAdmin)
          .map((item) => item.id);
        setSelectedByDrive((prev) => ({ ...prev, [targetDrive]: defaults }));
        setCleanStatus("Безопасная очистка Temp, кэшей, игр, пакетов и системных логов.");
        return true;
      } catch (error) {
        const msg = String(error);
        setCleanStatus(msg);
        setErrorBanner(msg);
        return false;
      } finally {
        setProgress(null);
      }
    },
    [invokeScanWithRetry],
  );

  const runScan = useCallback(
    async (overrideDrive?: DriveSelection, overrideSettings?: CleaningSettings) => {
      if (!tauri || diskOpBusyRef.current) return;
      const target = overrideDrive ?? cleanDriveRef.current;
      const opts = overrideSettings ?? settingsRef.current;
      setGlobalDiskBusy(true);
      setErrorBanner(null);
      try {
        await executeScanLocked(target, opts);
      } finally {
        setGlobalDiskBusy(false);
      }
    },
    [tauri, setGlobalDiskBusy, executeScanLocked],
  );

  const runAnalyzeDisk = useCallback(
    async (overrideDrive?: string) => {
      if (!tauri || diskOpBusyRef.current) return;
      const target = overrideDrive ?? folderDriveRef.current;
      const opts = settingsRef.current;
      setGlobalDiskBusy(true);
      setAnalyzing(true);
      setErrorBanner(null);
      setProgress({
        phase: "analyze",
        categoryId: "",
        categoryTitle: `Анализ диска ${target}`,
        current: 0,
        total: 1,
        fraction: 0,
      });
      try {
        const payload = {
          drive: target,
          options: {
            minSizeBytes: 10 * 1024 * 1024,
            maxResults: 80,
            expandContainers: true,
            excludedPaths: opts.excludedPaths,
          },
        };
        const result = await invoke<DiskAnalysis>("analyze_disk", payload);
        setAnalysisByDrive((prev) => ({ ...prev, [target]: result }));
      } catch (error) {
        setErrorBanner(String(error));
      } finally {
        setProgress(null);
        setAnalyzing(false);
        setGlobalDiskBusy(false);
      }
    },
    [tauri, setGlobalDiskBusy],
  );

  const runLoadApps = useCallback(async () => {
    if (!tauri || appsLoadingRef.current) return;
    appsLoadingRef.current = true;
    setAppsLoading(true);
    setErrorBanner(null);
    try {
      const list = await invoke<InstalledApp[]>("list_apps");
      setApps(list);
      setAppsLoaded(true);
      setUninstallNotice(null);
    } catch (error) {
      setErrorBanner(String(error));
    } finally {
      appsLoadingRef.current = false;
      setAppsLoading(false);
    }
  }, [tauri]);

  const loadLeftovers = useCallback(
    async (appName: string) => {
      if (!tauri) return;
      const reqId = leftoversReqIdRef.current + 1;
      leftoversReqIdRef.current = reqId;
      setLeftoversApp(appName);
      setLeftovers(null);
      setLeftoversError(null);
      setLeftoversLoading(true);
      try {
        const items = await invoke<FolderEntry[]>("app_leftovers", { appName });
        if (leftoversReqIdRef.current !== reqId) return;
        setLeftovers(items);
      } catch (error) {
        if (leftoversReqIdRef.current !== reqId) return;
        setLeftoversError(String(error));
      } finally {
        if (leftoversReqIdRef.current === reqId) setLeftoversLoading(false);
      }
    },
    [tauri],
  );

  const hideLeftovers = () => {
    leftoversReqIdRef.current += 1;
    setLeftoversApp(null);
    setLeftovers(null);
    setLeftoversError(null);
    setLeftoversLoading(false);
  };

  const relaunchAdmin = useCallback(async () => {
    if (!tauri) return;
    try {
      await invoke("relaunch_elevated");
    } catch (error) {
      setErrorBanner(String(error));
    }
  }, [tauri]);

  const openFolder = async (folderPath: string) => {
    if (!tauri) return;
    try {
      await invoke("open_folder", { path: folderPath });
    } catch (error) {
      setErrorBanner(String(error));
    }
  };

  const addQuickExclusion = (folderPath: string) => {
    setSettings((prev) => {
      if (prev.excludedPaths.some((p) => p.toLowerCase() === folderPath.toLowerCase())) {
        return prev;
      }
      return {
        ...prev,
        profile: "custom",
        excludedPaths: [...prev.excludedPaths, folderPath],
      };
    });
    setMaintenanceNote(`Добавлено в исключения: ${folderPath}`);
  };

  const applyProfile = (profileId: Exclude<CleaningProfileId, "custom">) => {
    const patch = PRESET_OPTIONS[profileId];
    const next: CleaningSettings = {
      ...settingsRef.current,
      ...patch,
      profile: profileId,
    };
    setSettings(next);
    setScanByDrive({});
    setSelectedByDrive({});
    if (tauri && !diskOpBusyRef.current) {
      void runScan(cleanDriveRef.current, next);
    }
  };

  const handleSelectCleanDrive = (nextDrive: DriveSelection) => {
    if (nextDrive === cleanDrive || diskOpBusyRef.current) return;
    setCleanDrive(nextDrive);
    setCatGroupFilter("ALL");
    if (nextDrive !== "ALL") {
      setFolderDrive(nextDrive);
    }
    if (tauri && !scanByDrive[nextDrive]) {
      void runScan(nextDrive, settingsRef.current);
    }
  };

  const handleSelectFolderDrive = (nextDrive: DriveSelection) => {
    if (nextDrive === "ALL" || nextDrive === folderDrive || diskOpBusyRef.current) return;
    setFolderDrive(nextDrive);
    setCleanDrive(nextDrive);
    if (tauri && !analysisByDrive[nextDrive]) {
      void runAnalyzeDisk(nextDrive);
    }
  };

  // Startup Tauri listeners + initial scan
  useEffect(() => {
    if (!tauri) return;
    let disposed = false;
    let unlistenResize: (() => void) | null = null;
    let unlistenProgress: (() => void) | null = null;

    (async () => {
      try {
        const appWindow = getCurrentWindow();
        const resizeFn = await appWindow.onResized(() => {
          void syncMaximizeButton();
        });
        if (disposed) {
          resizeFn();
          return;
        }
        unlistenResize = resizeFn;
        await syncMaximizeButton();

        const progressFn = await listen<OpProgress>("op-progress", (event) => {
          if (!diskOpBusyRef.current) return;
          setProgress(event.payload);
          if (event.payload.phase === "scan") {
            setCleanStatus(`Сканирую: ${event.payload.categoryTitle}`);
          } else if (event.payload.phase === "clean") {
            setCleanStatus(`Очищаю: ${event.payload.categoryTitle}`);
          }
        });
        if (disposed) {
          progressFn();
          return;
        }
        unlistenProgress = progressFn;
      } catch (error) {
        if (!disposed) setErrorBanner(String(error));
      }

      if (disposed) return;

      try {
        await refreshPrivilege();
        const sysDrive = await refreshDrives();
        setCleanDrive(sysDrive);
        setFolderDrive(sysDrive);
        await runScan(sysDrive, settingsRef.current);
      } catch (error) {
        if (!disposed) setErrorBanner(String(error));
      }
    })();

    return () => {
      disposed = true;
      if (unlistenResize) {
        unlistenResize();
        unlistenResize = null;
      }
      if (unlistenProgress) {
        unlistenProgress();
        unlistenProgress = null;
      }
    };
  }, [tauri, syncMaximizeButton, refreshPrivilege, refreshDrives, runScan]);

  // Auto-load folders & apps cleanly without colliding with AppState.busy
  useEffect(() => {
    if (!tauri) return;
    if (tab === "folders" && !analysisByDrive[folderDrive]) {
      if (diskOpBusyRef.current) {
        setPendingAutoAnalyzeDrive(folderDrive);
      } else {
        void runAnalyzeDisk(folderDrive);
      }
    }
    if (tab === "apps" && !didAutoAppsRef.current) {
      didAutoAppsRef.current = true;
      void runLoadApps();
    }
  }, [tauri, tab, folderDrive, analysisByDrive, runAnalyzeDisk, runLoadApps]);

  useEffect(() => {
    if (!tauri || !pendingAutoAnalyzeDrive || diskOpBusy) return;
    const nextDrive = pendingAutoAnalyzeDrive;
    setPendingAutoAnalyzeDrive(null);
    if (!analysisByDrive[nextDrive]) {
      void runAnalyzeDisk(nextDrive);
    }
  }, [tauri, pendingAutoAnalyzeDrive, diskOpBusy, analysisByDrive, runAnalyzeDisk]);

  const currentReport = scanByDrive[cleanDrive] ?? null;
  const selectedIds = useMemo(() => new Set(selectedByDrive[cleanDrive] ?? []), [selectedByDrive, cleanDrive]);
  const selectedItems = useMemo(
    () => (currentReport?.categories ?? []).filter((item) => selectedIds.has(item.id)),
    [currentReport, selectedIds],
  );
  const selectedBytes = useMemo(
    () => selectedItems.reduce((sum, item) => sum + item.bytes, 0),
    [selectedItems],
  );

  const visibleCategories = useMemo(() => {
    const q = catQuery.trim().toLowerCase();
    return (currentReport?.categories ?? []).filter((item) => {
      if (catGroupFilter !== "ALL" && item.group !== catGroupFilter) return false;
      if (settings.hideEmpty && !expanded.has(item.id) && (!item.available ? !item.needsAdmin : item.bytes === 0)) {
        return false;
      }
      if (!q) return true;
      const hint = SHORT_HINTS[item.id] ?? "";
      return `${item.title} ${hint} ${item.description} ${item.group} ${item.roots.join(" ")}`
        .toLowerCase()
        .includes(q);
    });
  }, [currentReport, catQuery, catGroupFilter, settings.hideEmpty, expanded]);

  const hiddenEmptyCount = useMemo(() => {
    if (!settings.hideEmpty || !currentReport) return 0;
    return currentReport.categories.filter(
      (item) =>
        (catGroupFilter === "ALL" || item.group === catGroupFilter) &&
        !expanded.has(item.id) &&
        (item.available ? item.bytes === 0 : !item.needsAdmin),
    ).length;
  }, [settings.hideEmpty, currentReport, catGroupFilter, expanded]);

  const availableGroups = useMemo(() => {
    const set = new Set<string>();
    for (const item of currentReport?.categories ?? []) {
      set.add(item.group);
    }
    return Array.from(set);
  }, [currentReport]);

  const groupedCategories = useMemo(() => {
    const map = new Map<string, CategoryScan[]>();
    for (const item of visibleCategories) {
      const list = map.get(item.group) ?? [];
      list.push(item);
      map.set(item.group, list);
    }
    return Array.from(map.entries()).map(([group, items]) => {
      const sorted = [...items].sort((a, b) => {
        const aScore = a.available && a.bytes > 0 ? 1 : 0;
        const bScore = b.available && b.bytes > 0 ? 1 : 0;
        if (aScore !== bScore) return bScore - aScore;
        return b.bytes - a.bytes;
      });
      const groupBytes = sorted.reduce((sum, i) => sum + (i.available ? i.bytes : 0), 0);
      return { group, items: sorted, groupBytes };
    });
  }, [visibleCategories]);

  const currentAnalysis = analysisByDrive[folderDrive] ?? null;
  const folders = currentAnalysis?.folders ?? [];
  const activeFolderDriveInfo = drives.find((d) => d.drive === folderDrive) ?? null;
  const recyclableCount = useMemo(() => folders.filter((f) => !f.protected).length, [folders]);
  const protectedCount = useMemo(() => folders.filter((f) => f.protected).length, [folders]);
  const maxFolderBytes = useMemo(() => Math.max(...folders.map((f) => f.bytes), 1), [folders]);

  const visibleFolders = useMemo(() => {
    const q = folderQuery.trim().toLowerCase();
    return folders.filter((item) => {
      if (item.bytes < folderMinBytes) return false;
      if (folderFilter === "recyclable" && item.protected) return false;
      if (folderFilter === "protected" && !item.protected) return false;
      if (!q) return true;
      return `${item.name} ${item.path} ${item.parentLabel ?? ""}`.toLowerCase().includes(q);
    });
  }, [folders, folderMinBytes, folderQuery, folderFilter]);
  const visibleFoldersBytes = useMemo(
    () => visibleFolders.reduce((sum, f) => sum + f.bytes, 0),
    [visibleFolders],
  );

  const visibleApps = useMemo(() => {
    const q = appQuery.trim().toLowerCase();
    const filtered = apps.filter(
      (app) => app.name.toLowerCase().includes(q) || app.publisher.toLowerCase().includes(q),
    );
    if (appSort === "size") {
      return [...filtered].sort((a, b) => b.sizeBytes - a.sizeBytes || a.name.localeCompare(b.name));
    }
    return filtered;
  }, [apps, appQuery, appSort]);

  const runClean = useCallback(async () => {
    if (!tauri || diskOpBusyRef.current) return;
    const ids = selectedItems.map((item) => item.id);
    if (!ids.length) return;
    const target = cleanDriveRef.current;
    const opts = settingsRef.current;
    setGlobalDiskBusy(true);
    setErrorBanner(null);
    setCleanStatus("Очищаю выбранные категории…");
    setProgress({
      phase: "clean",
      categoryId: "",
      categoryTitle: "Подготовка",
      current: 0,
      total: Math.max(ids.length, 1),
      fraction: 0,
    });
    try {
      const payload = { categoryIds: ids, drive: target, options: toRustCleanOptions(opts) };
      const result = await invoke<CleanReport>("clean", payload);
      setCleanResult(result);
      await refreshDrives();
      const scanOk = await executeScanLocked(target, opts);
      if (scanOk) {
        setCleanStatus(`Очистка завершена: освобождено ${formatBytes(result.deletedBytes)}.`);
      }
    } catch (error) {
      const msg = String(error);
      setCleanStatus(msg);
      setErrorBanner(msg);
      setProgress(null);
    } finally {
      setGlobalDiskBusy(false);
    }
  }, [tauri, selectedItems, setGlobalDiskBusy, refreshDrives, executeScanLocked]);

  const recycleAnalyzedFolder = useCallback(
    async (folderPath: string) => {
      if (!tauri || diskOpBusyRef.current) {
        throw new Error("Дождитесь окончания текущей операции.");
      }
      const target = folderDriveRef.current;
      const opts = settingsRef.current;
      setGlobalDiskBusy(true);
      setAnalyzing(true);
      setErrorBanner(null);
      try {
        await invoke("recycle_analyzed_folder", { path: folderPath });
        const payload = {
          drive: target,
          options: {
            minSizeBytes: 10 * 1024 * 1024,
            maxResults: 80,
            expandContainers: true,
            excludedPaths: opts.excludedPaths,
          },
        };
        const result = await invoke<DiskAnalysis>("analyze_disk", payload);
        setAnalysisByDrive((prev) => ({ ...prev, [target]: result }));
        await refreshDrives();
      } finally {
        setAnalyzing(false);
        setGlobalDiskBusy(false);
      }
    },
    [tauri, setGlobalDiskBusy, refreshDrives],
  );

  const runComponentCleanup = useCallback(async () => {
    if (!tauri || diskOpBusyRef.current) return;
    setGlobalDiskBusy(true);
    setErrorBanner(null);
    setMaintenanceNote("Запущена очистка хранилища компонентов WinSxS (DISM)…");
    try {
      const res = await invoke<MaintenanceResult>("run_component_cleanup");
      await refreshDrives();
      setMaintenanceNote(
        `${res.message}${res.freedBytes > 0 ? ` Освобождено: ${formatBytes(res.freedBytes)}.` : ""}`,
      );
    } catch (error) {
      setMaintenanceNote(null);
      setErrorBanner(String(error));
    } finally {
      setGlobalDiskBusy(false);
    }
  }, [tauri, setGlobalDiskBusy, refreshDrives]);

  const confirmClean = () => {
    if (!selectedItems.length) return;
    const hasCaution = selectedItems.some(
      (i) => i.safety === "caution" || i.id === "recycle_bin" || i.id === "custom_paths",
    );
    const hasZeroTemp = settings.tempMinAgeMinutes === 0 && selectedItems.some((i) => i.id.includes("temp"));
    const warnParts: string[] = [
      "Кэш и временные файлы удаляются сразу.",
    ];
    if (selectedItems.some((i) => i.id === "recycle_bin")) {
      warnParts.push("Корзина очищается без возможности восстановления!");
    }
    if (hasZeroTemp) {
      warnParts.push("Выбран возраст Temp 0 мин — закройте активные установщики.");
    }
    if (hasCaution && !selectedItems.some((i) => i.id === "recycle_bin")) {
      warnParts.push("Выбраны категории с уровнем «Осторожно» — проверьте список.");
    }
    setConfirmModal({
      title: `Очистить ${cleanDrive === "ALL" ? "все диски" : `диск ${cleanDrive}`}?`,
      text: `Будет освобождено примерно ${formatBytes(selectedBytes)}.`,
      items: selectedItems.map((item) => `${item.title}: ${formatBytes(item.bytes)}`),
      warn: warnParts.join(" "),
      confirmLabel: "Очистить",
      action: runClean,
    });
  };

  const confirmWinSxS = () => {
    setSettingsOpen(false);
    setConfirmModal({
      title: "Очистить хранилище компонентов WinSxS?",
      text: "Будет выполнена официальная команда dism.exe /Online /Cleanup-Image /StartComponentCleanup.",
      items: ["Устаревшие версии системных обновлений Windows", "Обычно освобождает 1–6 ГБ за 1–3 минуты"],
      warn: "Операция безопасна для ОС, но занимает несколько минут. Не закрывайте приложение до завершения.",
      confirmLabel: "Запустить DISM",
      action: runComponentCleanup,
    });
  };

  const confirmRecycleFolder = (item: FolderEntry) => {
    setConfirmModal({
      title: "Переместить папку в корзину?",
      text: item.path,
      items: [`${item.name}: ${formatBytes(item.bytes)}`],
      warn: "Папка попадёт в корзину. Документы, рабочий стол и системные каталоги защищены.",
      confirmLabel: "В корзину",
      action: () => recycleAnalyzedFolder(item.path),
    });
  };

  const confirmRecycleLeftover = (item: FolderEntry) => {
    setConfirmModal({
      title: "Удалить кэш программы?",
      text: item.path,
      items: [`${item.name}: ${formatBytes(item.bytes)}`],
      warn: "Проверьте путь. Папка будет перемещена в корзину.",
      confirmLabel: "В корзину",
      action: async () => {
        if (diskOpBusyRef.current) {
          throw new Error("Дождитесь окончания текущей операции.");
        }
        setGlobalDiskBusy(true);
        try {
          await invoke("recycle_leftover_folder", { path: item.path });
          await refreshDrives();
          if (leftoversApp) await loadLeftovers(leftoversApp);
        } finally {
          setGlobalDiskBusy(false);
        }
      },
    });
  };

  const confirmUninstall = (item: InstalledApp) => {
    setConfirmModal({
      title: "Запустить удаление программы?",
      text: item.name,
      items: [item.publisher || "Издатель не указан", item.version || "Версия не указана"],
      warn: "Откроется официальный деинсталлятор Windows. DiskCleaner сам не стирает Program Files.",
      confirmLabel: "Запустить удаление",
      action: async () => {
        await invoke("uninstall_app", { appId: item.id });
        setUninstallNotice(`Запущено удаление: ${item.name}. После завершения обновите список.`);
      },
    });
  };

  const toggleSelected = (id: string, checked: boolean) => {
    setSelectedByDrive((prev) => {
      const nextSet = new Set(prev[cleanDrive] ?? []);
      if (checked) nextSet.add(id);
      else nextSet.delete(id);
      return { ...prev, [cleanDrive]: Array.from(nextSet) };
    });
  };

  const toggleGroupSelection = (items: CategoryScan[]) => {
    const selectable = items.filter((i) => i.available && i.bytes > 0 && !i.needsAdmin);
    if (!selectable.length) return;
    const allChosen = selectable.every((i) => selectedIds.has(i.id));
    setSelectedByDrive((prev) => {
      const nextSet = new Set(prev[cleanDrive] ?? []);
      for (const item of selectable) {
        if (allChosen) nextSet.delete(item.id);
        else nextSet.add(item.id);
      }
      return { ...prev, [cleanDrive]: Array.from(nextSet) };
    });
  };

  const toggleExpanded = (id: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const visibleSelectableItems = visibleCategories.filter(
    (item) => item.available && item.bytes > 0 && !item.needsAdmin,
  );
  const selectAllVisible = () => {
    setSelectedByDrive((prev) => {
      const nextSet = new Set(prev[cleanDrive] ?? []);
      for (const item of visibleSelectableItems) nextSet.add(item.id);
      return { ...prev, [cleanDrive]: Array.from(nextSet) };
    });
  };

  const clearSelection = () => {
    const isFiltered = catGroupFilter !== "ALL" || catQuery.trim().length > 0;
    if (!isFiltered) {
      setSelectedByDrive((prev) => ({ ...prev, [cleanDrive]: [] }));
      return;
    }
    const visibleIds = new Set(visibleSelectableItems.map((i) => i.id));
    setSelectedByDrive((prev) => ({
      ...prev,
      [cleanDrive]: (prev[cleanDrive] ?? []).filter((id) => !visibleIds.has(id)),
    }));
  };

  const closeSettings = () => {
    setSettingsOpen(false);
    settingsBtnRef.current?.focus();
  };

  const dirtyScan = scanOptionsSignature(settings) !== lastScannedSig;
  const nonDefaultCount = countNonDefaultSettings(settings);
  const cleanBadge =
    currentReport && currentReport.totalBytes > 0 ? formatBytes(currentReport.totalBytes) : undefined;
  const allSelectableChosen =
    visibleSelectableItems.length > 0 &&
    visibleSelectableItems.every((i) => selectedIds.has(i.id));
  const scopeLabel = cleanDrive === "ALL" ? "Все диски" : `Диск ${cleanDrive}`;
  const isSecondaryDrive =
    cleanDrive !== "ALL" && drives.some((d) => d.drive === cleanDrive && !d.isSystem);
  const systemDriveLetter = drives.find((d) => d.isSystem)?.drive ?? "C:";

  const renderCategoryRow = (item: CategoryScan): ReactNode => {
    const isExpanded = expanded.has(item.id);
    const isSelected = selectedIds.has(item.id);
    const isEmpty = item.available && item.bytes === 0;
    const hint = SHORT_HINTS[item.id] || item.description;
    const showFullDescInDetails = Boolean(SHORT_HINTS[item.id] && item.description !== SHORT_HINTS[item.id]);
    const status = statusLabel(item);
    const metaText = item.needsAdmin
      ? "Нужен админ"
      : !item.available
        ? status || "Недоступно"
        : isEmpty
          ? "пусто"
          : status
            ? `${filesLabel(item.files)} · ${status}`
            : filesLabel(item.files);
    const chips = skipChips(item);

    return (
      <div
        className="dc-cat-item"
        key={item.id}
        data-expanded={isExpanded}
        data-empty={isEmpty || item.needsAdmin || !item.available}
      >
        <div className="dc-cat-row">
          <input
            type="checkbox"
            className="dc-checkbox"
            disabled={!item.available || item.bytes === 0 || diskOpBusy}
            checked={isSelected}
            aria-label={`Выбрать ${item.title}`}
            onChange={(event) => toggleSelected(item.id, event.target.checked)}
          />
          <button
            type="button"
            className="dc-row-toggle"
            aria-expanded={isExpanded}
            onClick={() => toggleExpanded(item.id)}
          >
            <div className="dc-cat-copy">
              <div className="dc-cat-title-line">
                <span>{item.title}</span>
                {item.needsAdmin && <Lock aria-hidden="true" />}
                {item.safety === "rebuild" && (
                  <span className="dc-safety-pill" data-safety="rebuild">
                    Пересоберётся
                  </span>
                )}
                {item.safety === "caution" && (
                  <span className="dc-safety-pill" data-safety="caution">
                    Осторожно
                  </span>
                )}
              </div>
              {(!isEmpty || isExpanded) && <p className="dc-cat-hint">{hint}</p>}
            </div>
            <div className="dc-cat-size">
              <strong>{item.available ? formatBytes(item.bytes) : "—"}</strong>
              <small>{metaText}</small>
            </div>
            <ChevronDown className="dc-chevron" aria-hidden="true" />
          </button>
        </div>

        {isExpanded && (
          <div className="dc-details dc-selectable">
            {showFullDescInDetails && <p>{item.description}</p>}
            <div className="dc-skip-chips">
              {item.safety === "safe" && <span className="dc-chip dc-chip-teal">Безопасно</span>}
              {item.drives && item.drives.length > 0 && cleanDrive === "ALL" && (
                <span className="dc-chip">Диски: {item.drives.join(", ")}</span>
              )}
              {chips.length > 0 ? (
                chips.map((chip) => (
                  <span className="dc-chip" key={chip}>
                    {chip}
                  </span>
                ))
              ) : (
                <span className="dc-chip">Пропусков нет</span>
              )}
            </div>
            <ul className="dc-path-list">
              {item.roots.length === 0 ? (
                <li className="dc-path-chip">Пути для этой категории не заданы.</li>
              ) : (
                item.roots.map((entryPath) => {
                  const isRecycleLabel = entryPath.startsWith("Корзина ");
                  return (
                    <li className="dc-path-row" key={entryPath}>
                      <span className="dc-path-chip">{entryPath}</span>
                      {!isRecycleLabel && tauri && (
                        <div className="dc-path-actions">
                          <button
                            type="button"
                            className="dc-mini-icon-btn"
                            title="Открыть в Проводнике"
                            aria-label={`Открыть ${entryPath}`}
                            onClick={() => void openFolder(entryPath)}
                          >
                            <FolderOpen aria-hidden="true" />
                          </button>
                          <button
                            type="button"
                            className="dc-mini-icon-btn"
                            title="Добавить в исключения"
                            aria-label={`Исключить ${entryPath}`}
                            onClick={() => addQuickExclusion(entryPath)}
                          >
                            <ShieldOff aria-hidden="true" />
                          </button>
                        </div>
                      )}
                    </li>
                  );
                })
              )}
            </ul>
          </div>
        )}
      </div>
    );
  };

  return (
    <div
      className="dc-app"
      data-theme={theme}
      style={{ "--dc-frost": `${Math.max(0, Math.min(36, panelFrost))}px` } as CSSProperties}
    >
      <div className="dc-backdrop" aria-hidden="true">
        {backgroundImage && (
          <img className="dc-bg-photo" src={backgroundImage} alt="" fetchPriority="high" />
        )}
        <span className="dc-aurora dc-aurora-1" />
        <span className="dc-aurora dc-aurora-2" />
        <span className="dc-aurora dc-aurora-3" />
        <span className="dc-aurora dc-aurora-4" />
        <span className="dc-aurora dc-aurora-5" />
        <span className="dc-bg-vignette" />
        <span className="dc-bg-grain" />
      </div>

      <div className="dc-shell">
        <header className="dc-topbar" data-tauri-drag-region>
          <div className="dc-brand" data-tauri-drag-region>
            <span className="dc-logo" data-tauri-drag-region aria-hidden="true">
              <img src="/favicon.svg" alt="" width={32} height={32} draggable={false} />
            </span>
            <strong data-tauri-drag-region>DiskCleaner</strong>
          </div>

          <SegmentedTabs active={tab} onSelect={setTab} cleanBadge={cleanBadge} />

          <div className="dc-top-actions" data-tauri-drag-region>
            {tauri &&
              (elevated ? (
                <span className="dc-priv-badge" title="Запущено от имени администратора">
                  <ShieldCheck aria-hidden="true" />
                  <span>Админ</span>
                </span>
              ) : (
                <button
                  type="button"
                  className="dc-priv-btn"
                  title="Перезапустить от администратора для системного Temp, обновлений и дампов"
                  onClick={() => void relaunchAdmin()}
                >
                  <Lock aria-hidden="true" />
                  <span>От админа</span>
                </button>
              ))}

            <button
              type="button"
              className="dc-icon-btn"
              title={theme === "light" ? "Тёмная тема" : "Светлая тема"}
              aria-label={theme === "light" ? "Включить тёмную тему" : "Включить светлую тему"}
              onClick={() => setTheme((prev) => (prev === "light" ? "dark" : "light"))}
            >
              {theme === "light" ? <Moon aria-hidden="true" /> : <Sun aria-hidden="true" />}
            </button>

            <span className="dc-win-divider" data-tauri-drag-region aria-hidden="true" />

            <button
              type="button"
              className="dc-win-btn"
              aria-label="Свернуть"
              title="Свернуть"
              onClick={() => tauri && void getCurrentWindow().minimize()}
            >
              <Minus aria-hidden="true" />
            </button>
            <button
              type="button"
              className="dc-win-btn"
              aria-label={maximized ? "Восстановить" : "Развернуть"}
              title={maximized ? "Восстановить" : "Развернуть"}
              onClick={() => void toggleMaximize()}
            >
              {maximized ? <Copy aria-hidden="true" /> : <Square aria-hidden="true" />}
            </button>
            <button
              type="button"
              className="dc-win-btn dc-win-close"
              aria-label="Закрыть"
              title="Закрыть"
              onClick={() => tauri && void getCurrentWindow().close()}
            >
              <X aria-hidden="true" />
            </button>
          </div>
        </header>

        <main className="dc-stage">
          <div className="dc-stage-scroll" ref={scrollRef}>
            {!tauri && (
              <div className="dc-banner" role="status">
                <div className="dc-banner-copy">
                  <ShieldAlert aria-hidden="true" />
                  <span>Откройте приложение DiskCleaner в Tauri, а не вкладку браузера, чтобы получить доступ к диску.</span>
                </div>
              </div>
            )}

            {maintenanceNote && (
              <div className="dc-banner dc-banner-info" role="status">
                <div className="dc-banner-copy">
                  <CheckCircle2 aria-hidden="true" />
                  <span className="dc-selectable">{maintenanceNote}</span>
                </div>
                <button
                  type="button"
                  className="dc-btn-secondary dc-btn-sm"
                  onClick={() => setMaintenanceNote(null)}
                >
                  Скрыть
                </button>
              </div>
            )}

            {errorBanner && (
              <div className="dc-banner dc-banner-error" role="alert">
                <div className="dc-banner-copy">
                  <ShieldAlert aria-hidden="true" />
                  <span className="dc-selectable">{errorBanner}</span>
                </div>
                <button
                  type="button"
                  className="dc-btn-secondary dc-btn-sm"
                  onClick={() => setErrorBanner(null)}
                >
                  Скрыть
                </button>
              </div>
            )}

            <div ref={viewContentRef} key={tab} role="tabpanel">
              {tab === "clean" && (
                <>
                  <header className="dc-view-head">
                    <div>
                      <h1>Очистка</h1>
                      <p>{cleanStatus}</p>
                    </div>
                    <button
                      type="button"
                      className="dc-btn-secondary"
                      disabled={!tauri || diskOpBusy}
                      onClick={() => void runScan()}
                    >
                      <RefreshCw aria-hidden="true" />
                      Сканировать
                    </button>
                  </header>

                  <DriveStrip
                    drives={drives}
                    selected={cleanDrive}
                    onSelect={handleSelectCleanDrive}
                    disabled={diskOpBusy}
                    showAllOption
                    reclaim={{
                      hasReport: Boolean(currentReport),
                      bytes: currentReport?.totalBytes ?? 0,
                      files: currentReport?.totalFiles ?? 0,
                      scopeLabel,
                    }}
                  />

                  {diskOpBusy && progress && (
                    <section className="dc-progress" aria-live="polite">
                      <div className="dc-progress-copy">
                        <strong>{progress.phase === "clean" ? "Очистка" : "Сканирование"}</strong>
                        <span>
                          {progress.categoryTitle
                            ? `${progress.categoryTitle} · ${progress.current} из ${progress.total}`
                            : "Подготовка…"}
                        </span>
                      </div>
                      <div className="dc-meter-track" aria-hidden="true">
                        <span
                          className="dc-meter-fill"
                          style={{
                            width: `${Math.round(Math.min(1, Math.max(0, progress.fraction)) * 100)}%`,
                          }}
                        />
                      </div>
                      <span className="dc-progress-pct">
                        {Math.round(Math.min(1, Math.max(0, progress.fraction)) * 100)}%
                      </span>
                    </section>
                  )}

                  {cleanResult && (
                    <section className="dc-panel" aria-label="Результат последней очистки">
                      <header className="dc-panel-head">
                        <div>
                          <h2>Результат очистки</h2>
                          <p>
                            Освобождено {formatBytes(cleanResult.deletedBytes)} ·{" "}
                            {filesLabel(cleanResult.deletedFiles)} · пропущено{" "}
                            {cleanResult.categories.reduce(
                              (sum, item) =>
                                sum +
                                item.skippedLocked +
                                item.skippedDenied +
                                item.skippedRecent +
                                item.skippedReparse +
                                (item.skippedExcluded ?? 0) +
                                item.skippedOther,
                              0,
                            )}
                          </p>
                        </div>
                        <button
                          type="button"
                          className="dc-btn-secondary dc-btn-sm"
                          onClick={() => setCleanResult(null)}
                        >
                          Скрыть
                        </button>
                      </header>
                      <div className="dc-result-list">
                        {cleanResult.categories.map((item) => (
                          <div className="dc-result-row" key={item.id}>
                            <span>{item.title}</span>
                            <span>
                              {formatBytes(item.deletedBytes)} · {skipSummary(item)}
                            </span>
                          </div>
                        ))}
                      </div>
                    </section>
                  )}

                  <div className="dc-toolbar">
                    <div className="dc-toolbar-left">
                      <div className="dc-pills" role="group" aria-label="Профиль очистки">
                        {PROFILES.map((prof) => (
                          <button
                            key={prof.id}
                            type="button"
                            aria-pressed={settings.profile === prof.id}
                            className="dc-pill"
                            title={prof.title}
                            disabled={diskOpBusy}
                            onClick={() => applyProfile(prof.id)}
                          >
                            {prof.label}
                          </button>
                        ))}
                      </div>

                      <button
                        ref={settingsBtnRef}
                        type="button"
                        className="dc-btn-secondary dc-btn-sm"
                        onClick={() => setSettingsOpen(true)}
                      >
                        <SlidersHorizontal aria-hidden="true" />
                        Настройки
                        {nonDefaultCount > 0 && (
                          <span className="dc-count-pill">{nonDefaultCount}</span>
                        )}
                      </button>
                    </div>

                    <div className="dc-toolbar-right">
                      <label className="dc-search dc-search-compact">
                        <Search aria-hidden="true" />
                        <input
                          type="search"
                          placeholder="Найти категорию…"
                          aria-label="Найти категорию"
                          value={catQuery}
                          onChange={(event) => setCatQuery(event.target.value)}
                        />
                      </label>

                      <button
                        type="button"
                        className="dc-toggle-chip"
                        aria-pressed={settings.hideEmpty}
                        onClick={() =>
                          setSettings((prev) => ({ ...prev, hideEmpty: !prev.hideEmpty }))
                        }
                      >
                        Скрыть пустые
                      </button>

                      <button
                        type="button"
                        className="dc-btn-ghost"
                        disabled={!currentReport || diskOpBusy || visibleSelectableItems.length === 0}
                        onClick={allSelectableChosen ? clearSelection : selectAllVisible}
                      >
                        {allSelectableChosen ? "Снять выбор" : "Выбрать все"}
                      </button>
                    </div>
                  </div>

                  {isSecondaryDrive && (
                    <p className="dc-secondary-note">
                      Показаны категории диска {cleanDrive}. Системные кэши Windows находятся на{" "}
                      <button
                        type="button"
                        className="dc-link-btn"
                        onClick={() => handleSelectCleanDrive(systemDriveLetter)}
                      >
                        {systemDriveLetter}
                      </button>
                      .
                    </p>
                  )}

                  {availableGroups.length >= 2 && (
                    <div className="dc-filter-strip" role="group" aria-label="Фильтр по группе">
                      <button
                        type="button"
                        className="dc-filter-chip"
                        aria-pressed={catGroupFilter === "ALL"}
                        onClick={() => setCatGroupFilter("ALL")}
                      >
                        Все
                      </button>
                      {availableGroups.map((group) => (
                        <button
                          key={group}
                          type="button"
                          className="dc-filter-chip"
                          aria-pressed={catGroupFilter === group}
                          onClick={() => setCatGroupFilter(group)}
                        >
                          {group}
                        </button>
                      ))}
                    </div>
                  )}

                  {!currentReport ? (
                    <div className="dc-group-box">
                      <p className="dc-empty">
                        После сканирования здесь появятся безопасные категории очистки.
                      </p>
                    </div>
                  ) : groupedCategories.length === 0 ? (
                    <div className="dc-group-box">
                      <p className="dc-empty">
                        {catQuery
                          ? "По вашему запросу категории не найдены."
                          : "Все категории в этом разделе пусты или скрыты фильтром."}
                      </p>
                    </div>
                  ) : (
                    groupedCategories.map(({ group, items, groupBytes }) => {
                      const groupSelectable = items.filter(
                        (i) => i.available && i.bytes > 0 && !i.needsAdmin,
                      );
                      const groupAllChosen =
                        groupSelectable.length > 0 &&
                        groupSelectable.every((i) => selectedIds.has(i.id));

                      return (
                        <section className="dc-group" key={group} aria-label={group}>
                          <div className="dc-group-head">
                            <div className="dc-group-head-left">
                              <h2 className="dc-group-title">{group}</h2>
                              {groupBytes > 0 && (
                                <span className="dc-group-total">{formatBytes(groupBytes)}</span>
                              )}
                              {group === "Глубокая очистка" && !elevated && tauri && (
                                <>
                                  <span className="dc-group-hint">— нужны права администратора</span>
                                  <button
                                    type="button"
                                    className="dc-link-btn"
                                    onClick={() => void relaunchAdmin()}
                                  >
                                    Перезапустить
                                  </button>
                                </>
                              )}
                            </div>
                            {groupSelectable.length > 0 && (
                              <button
                                type="button"
                                className="dc-btn-ghost dc-btn-xs"
                                disabled={diskOpBusy}
                                onClick={() => toggleGroupSelection(items)}
                              >
                                {groupAllChosen ? "Снять группу" : "Выбрать группу"}
                              </button>
                            )}
                          </div>
                          <div className="dc-group-box">{items.map(renderCategoryRow)}</div>
                        </section>
                      );
                    })
                  )}

                  {hiddenEmptyCount > 0 && (
                    <div className="dc-empty-reveal">
                      <span>Скрыто пустых или ненайденных категорий: {hiddenEmptyCount}</span>
                      <button
                        type="button"
                        className="dc-btn-ghost"
                        onClick={() => setSettings((prev) => ({ ...prev, hideEmpty: false }))}
                      >
                        Показать все
                      </button>
                    </div>
                  )}
                </>
              )}

              {tab === "folders" && (
                <>
                  <header className="dc-view-head">
                    <div>
                      <h1>Крупные папки</h1>
                      <p>
                        {folderDrive === systemDriveLetter
                          ? `Диск ${folderDrive} · Профиль, AppData, ProgramData и корневые каталоги.`
                          : `Диск ${folderDrive} · Крупнейшие корневые и вложенные папки (Steam, игры, кэши).`}
                      </p>
                    </div>
                    <button
                      type="button"
                      className="dc-btn-secondary"
                      disabled={!tauri || diskOpBusy}
                      onClick={() => void runAnalyzeDisk(folderDrive)}
                    >
                      <RefreshCw aria-hidden="true" />
                      Обновить
                    </button>
                  </header>

                  <DriveStrip
                    drives={drives}
                    selected={folderDrive}
                    onSelect={handleSelectFolderDrive}
                    disabled={diskOpBusy}
                  />

                  {diskOpBusy && progress && progress.phase === "analyze" && (
                    <section className="dc-progress" aria-live="polite">
                      <div className="dc-progress-copy">
                        <strong>Анализ диска {folderDrive}</strong>
                        <span>
                          {progress.categoryTitle
                            ? `${progress.categoryTitle} · ${progress.current} из ${progress.total}`
                            : "Подготовка…"}
                        </span>
                      </div>
                      <div className="dc-meter-track" aria-hidden="true">
                        <span
                          className="dc-meter-fill"
                          style={{
                            width: `${Math.round(Math.min(1, Math.max(0, progress.fraction)) * 100)}%`,
                          }}
                        />
                      </div>
                      <span className="dc-progress-pct">
                        {Math.round(Math.min(1, Math.max(0, progress.fraction)) * 100)}%
                      </span>
                    </section>
                  )}

                  <div className="dc-toolbar">
                    <div className="dc-toolbar-left">
                      <div className="dc-pills" role="group" aria-label="Фильтр папок">
                        <button
                          type="button"
                          className="dc-pill"
                          aria-pressed={folderFilter === "all"}
                          onClick={() => setFolderFilter("all")}
                        >
                          Все ({folders.length})
                        </button>
                        <button
                          type="button"
                          className="dc-pill"
                          aria-pressed={folderFilter === "recyclable"}
                          onClick={() => setFolderFilter("recyclable")}
                        >
                          В корзину ({recyclableCount})
                        </button>
                        <button
                          type="button"
                          className="dc-pill"
                          aria-pressed={folderFilter === "protected"}
                          onClick={() => setFolderFilter("protected")}
                        >
                          Защищено ({protectedCount})
                        </button>
                      </div>

                      <div className="dc-pills" role="group" aria-label="Минимальный размер">
                        {FOLDER_SIZE_FILTERS.map(({ value, label }) => (
                          <button
                            key={value}
                            type="button"
                            className="dc-pill"
                            aria-pressed={folderMinBytes === value}
                            onClick={() => setFolderMinBytes(value)}
                          >
                            {label}
                          </button>
                        ))}
                      </div>
                    </div>

                    <div className="dc-toolbar-right">
                      <label className="dc-search dc-search-compact">
                        <Search aria-hidden="true" />
                        <input
                          type="search"
                          placeholder="Найти папку…"
                          aria-label="Найти папку"
                          value={folderQuery}
                          onChange={(event) => setFolderQuery(event.target.value)}
                        />
                      </label>
                      <span className="dc-toolbar-note">
                        {visibleFolders.length > 0
                          ? `Показано: ${visibleFolders.length} · ${formatBytes(visibleFoldersBytes)}`
                          : ""}
                      </span>
                    </div>
                  </div>

                  <div className="dc-group-box">
                    {analyzing || pendingAutoAnalyzeDrive === folderDrive ? (
                      <p className="dc-empty">
                        {pendingAutoAnalyzeDrive === folderDrive
                          ? "Дожидаюсь завершения сканирования перед анализом…"
                          : `Анализирую размеры папок на ${folderDrive}…`}
                      </p>
                    ) : visibleFolders.length === 0 ? (
                      <p className="dc-empty">
                        {folders.length === 0
                          ? "Нажмите «Обновить», чтобы найти самые крупные папки."
                          : "По текущим фильтрам папки не найдены."}
                      </p>
                    ) : (
                      visibleFolders.map((item) => {
                        const widthPct = Math.max(4, (item.bytes / maxFolderBytes) * 100);
                        const sharePct =
                          activeFolderDriveInfo && activeFolderDriveInfo.totalBytes > 0
                            ? (item.bytes / activeFolderDriveInfo.totalBytes) * 100
                            : null;
                        return (
                          <div
                            className="dc-list-row"
                            key={item.id}
                            data-protected={item.protected}
                          >
                            <div className="dc-list-info">
                              <div className="dc-list-title">
                                <span>{item.name}</span>
                                {item.parentLabel && (
                                  <span className="dc-safety-pill" data-safety="rebuild">
                                    {item.parentLabel}
                                  </span>
                                )}
                                {item.protected && (
                                  <span className="dc-badge">Только просмотр</span>
                                )}
                              </div>
                              <p className="dc-row-path" title={item.path}>
                                {item.path}
                              </p>
                              <div className="dc-folder-bar-row">
                                <div className="dc-folder-bar" aria-hidden="true">
                                  <span style={{ width: `${widthPct}%` }} />
                                </div>
                                <span className="dc-folder-files">{filesLabel(item.files)}</span>
                              </div>
                            </div>

                            <div className="dc-list-actions">
                              <div className="dc-cat-size">
                                <strong>{formatBytes(item.bytes)}</strong>
                                {sharePct !== null && (
                                  <small>{sharePct.toFixed(1)}% диска</small>
                                )}
                              </div>
                              <button
                                type="button"
                                className="dc-btn-secondary dc-btn-sm"
                                onClick={() => void openFolder(item.path)}
                              >
                                <FolderOpen aria-hidden="true" />
                                Открыть
                              </button>
                              {!item.protected && (
                                <button
                                  type="button"
                                  className="dc-btn-secondary dc-btn-sm"
                                  disabled={diskOpBusy}
                                  onClick={() => confirmRecycleFolder(item)}
                                >
                                  <Trash2 aria-hidden="true" />
                                  В корзину
                                </button>
                              )}
                            </div>
                          </div>
                        );
                      })
                    )}
                  </div>
                </>
              )}

              {tab === "apps" && (
                <>
                  <header className="dc-view-head">
                    <div>
                      <h1>Программы</h1>
                      <p>Официальное удаление через Windows и поиск временного кэша в AppData.</p>
                    </div>
                    <button
                      type="button"
                      className="dc-btn-secondary"
                      disabled={!tauri || appsLoading}
                      onClick={() => void runLoadApps()}
                    >
                      <RefreshCw aria-hidden="true" />
                      Обновить
                    </button>
                  </header>

                  {uninstallNotice && (
                    <div className="dc-banner dc-banner-info" role="status">
                      <div className="dc-banner-copy">
                        <CheckCircle2 aria-hidden="true" />
                        <span>{uninstallNotice}</span>
                      </div>
                      <button
                        type="button"
                        className="dc-btn-secondary dc-btn-sm"
                        disabled={appsLoading}
                        onClick={() => void runLoadApps()}
                      >
                        Обновить список
                      </button>
                    </div>
                  )}

                  {leftoversApp && (
                    <section className="dc-panel" aria-label={`Кэш и логи: ${leftoversApp}`}>
                      <header className="dc-panel-head">
                        <div>
                          <h2>Кэш и логи: {leftoversApp}</h2>
                          <p>Временные папки в AppData. Настройки не удаляются.</p>
                        </div>
                        <button
                          type="button"
                          className="dc-btn-secondary dc-btn-sm"
                          onClick={hideLeftovers}
                        >
                          Скрыть
                        </button>
                      </header>
                      {leftoversLoading ? (
                        <p className="dc-empty">Ищу кэш и логи: {leftoversApp}…</p>
                      ) : leftoversError ? (
                        <p className="dc-empty dc-selectable">{leftoversError}</p>
                      ) : !leftovers || leftovers.length === 0 ? (
                        <p className="dc-empty">Кэш и логи этой программы в AppData не найдены.</p>
                      ) : (
                        leftovers.map((item) => (
                          <div className="dc-list-row" key={item.id}>
                            <div className="dc-list-info">
                              <div className="dc-list-title">
                                <span>{item.name}</span>
                                {item.protected && (
                                  <span className="dc-badge">Только просмотр</span>
                                )}
                              </div>
                              <p className="dc-row-path" title={item.path}>
                                {item.path}
                              </p>
                            </div>
                            <div className="dc-list-actions">
                              <strong className="dc-list-size">{formatBytes(item.bytes)}</strong>
                              <button
                                type="button"
                                className="dc-btn-secondary dc-btn-sm"
                                onClick={() => void openFolder(item.path)}
                              >
                                <FolderOpen aria-hidden="true" />
                                Открыть
                              </button>
                              {!item.protected && (
                                <button
                                  type="button"
                                  className="dc-btn-secondary dc-btn-sm"
                                  disabled={diskOpBusy}
                                  onClick={() => confirmRecycleLeftover(item)}
                                >
                                  <Trash2 aria-hidden="true" />
                                  В корзину
                                </button>
                              )}
                            </div>
                          </div>
                        ))
                      )}
                    </section>
                  )}

                  <div className="dc-toolbar">
                    <div className="dc-toolbar-left">
                      <label className="dc-search">
                        <Search aria-hidden="true" />
                        <input
                          type="search"
                          placeholder="Найти программу или издателя…"
                          aria-label="Найти программу"
                          value={appQuery}
                          onChange={(event) => setAppQuery(event.target.value)}
                        />
                      </label>
                      <div className="dc-pills" role="group" aria-label="Сортировка">
                        <button
                          type="button"
                          className="dc-pill"
                          aria-pressed={appSort === "name"}
                          onClick={() => setAppSort("name")}
                        >
                          По имени
                        </button>
                        <button
                          type="button"
                          className="dc-pill"
                          aria-pressed={appSort === "size"}
                          onClick={() => setAppSort("size")}
                        >
                          По размеру
                        </button>
                      </div>
                    </div>
                    <div className="dc-toolbar-right">
                      <span className="dc-toolbar-note">
                        {appsLoaded
                          ? visibleApps.length === apps.length
                            ? `${apps.length} программ`
                            : `${visibleApps.length} из ${apps.length}`
                          : ""}
                      </span>
                    </div>
                  </div>

                  <div className="dc-group-box">
                    {appsLoading ? (
                      <p className="dc-empty">Загружаю список программ…</p>
                    ) : visibleApps.length === 0 ? (
                      <p className="dc-empty">
                        {apps.length === 0
                          ? "Список программ пуст."
                          : "По этому запросу ничего не найдено."}
                      </p>
                    ) : (
                      visibleApps.map((item, index) => (
                        <div className="dc-list-row" key={`${item.id}-${index}`}>
                          <div className="dc-list-info">
                            <div className="dc-list-title">
                              <span>{item.name}</span>
                            </div>
                            <p className="dc-row-path">
                              {[item.publisher, item.version].filter(Boolean).join(" · ") ||
                                "Издатель не указан"}
                            </p>
                          </div>
                          <div className="dc-list-actions">
                            <strong className="dc-list-size">
                              {item.sizeBytes ? formatBytes(item.sizeBytes) : "—"}
                            </strong>
                            <button
                              type="button"
                              className="dc-btn-secondary dc-btn-sm"
                              disabled={leftoversLoading && leftoversApp === item.name}
                              onClick={() => void loadLeftovers(item.name)}
                            >
                              Найти кэш
                            </button>
                            <button
                              type="button"
                              className="dc-btn-secondary dc-btn-sm"
                              onClick={() => confirmUninstall(item)}
                            >
                              Удалить
                            </button>
                          </div>
                        </div>
                      ))
                    )}
                  </div>
                </>
              )}
            </div>
          </div>

          {tab === "clean" && (
            <footer className="dc-stage-footer">
              <div className="dc-footer-meta">
                <span>
                  Выбрано: <strong>{categoriesLabel(selectedItems.length)}</strong>
                  {cleanDrive === "ALL" ? " · все диски" : ""}
                </span>
              </div>
              <button
                type="button"
                className="dc-btn-primary"
                disabled={!tauri || diskOpBusy || selectedItems.length === 0}
                onClick={confirmClean}
              >
                <Trash2 aria-hidden="true" />
                {selectedItems.length ? `Очистить ${formatBytes(selectedBytes)}` : "Очистить"}
              </button>
            </footer>
          )}

          <CleaningSettingsDrawer
            open={settingsOpen}
            settings={settings}
            dirtyScan={dirtyScan}
            elevated={elevated}
            tauri={tauri}
            busy={diskOpBusy}
            onChange={setSettings}
            onReset={() => setSettings(DEFAULT_SETTINGS)}
            onClose={closeSettings}
            onApplyAndScan={() => {
              closeSettings();
              setScanByDrive({});
              setSelectedByDrive({});
              void runScan(cleanDriveRef.current, settingsRef.current);
            }}
            onRelaunchAdmin={() => void relaunchAdmin()}
            onRunComponentCleanup={confirmWinSxS}
          />
        </main>
      </div>

      {confirmModal && (
        <ConfirmDialog
          modal={confirmModal}
          close={() => setConfirmModal(null)}
          onError={(msg) => setErrorBanner(msg)}
        />
      )}
    </div>
  );
}

export default DiskCleanerDashboard;
