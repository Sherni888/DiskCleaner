export type PrivilegeState = {
  elevated: boolean;
};

export type DiskUsage = {
  drive: string;
  totalBytes: number;
  freeBytes: number;
  usedBytes: number;
};

export type DriveInfo = DiskUsage & {
  root: string;
  label: string;
  filesystem: string;
  driveType: "fixed" | "removable" | "ramdisk" | string;
  isSystem: boolean;
};

export type DriveSelection = "ALL" | string;

export type SafetyLevel = "safe" | "rebuild" | "caution";
export type CleaningProfileId = "basic" | "extended" | "maximum" | "custom";
export type TempAgeMinutes = 0 | 60 | 1440;

export type CleanOptions = {
  tempMinAgeMinutes: TempAgeMinutes;
  includeDevCaches: boolean;
  includeIdeCreativeCaches: boolean;
  includeGameCaches: boolean;
  includeMessengerCaches: boolean;
  includeDeepSystem: boolean;
  includeRecycleBin: boolean;
  includeTraces: boolean;
  includePrefetch: boolean;
  customPaths: string[];
  excludedPaths: string[];
};

export type CleaningSettings = CleanOptions & {
  profile: CleaningProfileId;
  hideEmpty: boolean;
  analyzerMinBytes: number;
};

export type MaintenanceResult = {
  ok: boolean;
  message: string;
  freedBytes: number;
};

export type CategoryScan = {
  id: string;
  title: string;
  description: string;
  group: string;
  safety?: SafetyLevel;
  drives?: string[];
  defaultOn: boolean;
  requiresAdmin: boolean;
  available: boolean;
  needsAdmin: boolean;
  bytes: number;
  files: number;
  status: string;
  detail: string;
  roots: string[];
  skippedLocked: number;
  skippedDenied: number;
  skippedRecent: number;
  skippedReparse: number;
  skippedExcluded?: number;
  skippedOther: number;
};

export type ScanReport = {
  elevated: boolean;
  drive?: string;
  isSystemDrive?: boolean;
  categories: CategoryScan[];
  totalBytes: number;
  totalFiles: number;
};

export type CategoryClean = {
  id: string;
  title: string;
  deletedBytes: number;
  deletedFiles: number;
  skippedLocked: number;
  skippedDenied: number;
  skippedRecent: number;
  skippedReparse: number;
  skippedExcluded?: number;
  skippedOther: number;
  status: string;
  detail: string;
};

export type CleanReport = {
  drive?: string;
  deletedBytes: number;
  deletedFiles: number;
  categories: CategoryClean[];
};

export type FolderEntry = {
  id: string;
  path: string;
  name: string;
  parentLabel?: string;
  drive?: string;
  bytes: number;
  files: number;
  protected: boolean;
};

export type DiskAnalysis = {
  drive?: string;
  isSystemDrive?: boolean;
  folders: FolderEntry[];
  scannedRoots: string[];
};

export type InstalledApp = {
  id: string;
  name: string;
  publisher: string;
  version: string;
  sizeBytes: number;
};

export type OpProgress = {
  phase: string;
  categoryId: string;
  categoryTitle: string;
  current: number;
  total: number;
  fraction: number;
};

export const SHORT_HINTS: Record<string, string> = {
  user_temp: "Временные файлы пользователя и выбранного диска",
  thumbnails: "Эскизы файлов в Проводнике",
  crash_dumps: "Отчёты об ошибках программ и WER",
  recycle_bin: "Файлы в корзине выбранного диска",
  app_traces: "Списки недавних документов, сами файлы остаются",
  browser_cache: "Chrome, Edge, Brave, Yandex, Opera, Vivaldi, Arc, Firefox",
  inet_cache: "Временные интернет-файлы Windows",
  app_caches: "Discord, VS Code, Cursor, Slack, Teams, Spotify (браузер), OBS, CapCut",
  messenger_cache: "Кэш фото и видео Telegram Desktop (сессия сохраняется)",
  shader_cache: "DirectX, NVIDIA (в т.ч. LocalLow), AMD, Intel, Mesa",
  game_launcher_caches: "Steam, Epic, Battle.net, Riot, EA, Ubisoft, GOG",
  game_shader_downloads: "Steam shadercache/temp/downloading, Unity и Unreal DDC",
  dev_pkg_caches: "npm, pnpm, Yarn, Bun, pip, uv, Cargo, Go, NuGet, Gradle, vcpkg",
  ide_creative_caches: "JetBrains, Android Studio, Visual Studio, Adobe, Blender",
  windows_temp: "Системная папка C:\\Windows\\Temp",
  delivery_opt: "Кэш оптимизации доставки обновлений Windows",
  system_dumps: "Минидампы, LiveKernelReports и C:\\Windows\\MEMORY.DMP",
  system_logs: "Логи CBS/DISM/MoSetup, Panther, setupapi, WER и Defender",
  windows_update: "Уже скачанные файлы обновлений Windows",
  driver_installers: "Старые установщики и кэш NVIDIA / AMD",
  font_cache: "Служебные *.dat файлы кэша шрифтов",
  prefetch: "Файлы *.pf кэша ускорения запуска программ",
  custom_paths: "Папки, добавленные вами вручную в настройках",
};

export const PRESET_OPTIONS: Record<Exclude<CleaningProfileId, "custom">, Partial<CleanOptions>> = {
  basic: {
    tempMinAgeMinutes: 60,
    includeDevCaches: false,
    includeIdeCreativeCaches: false,
    includeGameCaches: true,
    includeMessengerCaches: false,
    includeDeepSystem: true,
    includeRecycleBin: false,
    includeTraces: false,
    includePrefetch: false,
  },
  extended: {
    tempMinAgeMinutes: 60,
    includeDevCaches: true,
    includeIdeCreativeCaches: true,
    includeGameCaches: true,
    includeMessengerCaches: true,
    includeDeepSystem: true,
    includeRecycleBin: false,
    includeTraces: false,
    includePrefetch: false,
  },
  maximum: {
    tempMinAgeMinutes: 0,
    includeDevCaches: true,
    includeIdeCreativeCaches: true,
    includeGameCaches: true,
    includeMessengerCaches: true,
    includeDeepSystem: true,
    includeRecycleBin: true,
    includeTraces: true,
    includePrefetch: true,
  },
};

export const DEFAULT_SETTINGS: CleaningSettings = {
  profile: "basic",
  tempMinAgeMinutes: 60,
  includeDevCaches: false,
  includeIdeCreativeCaches: false,
  includeGameCaches: true,
  includeMessengerCaches: false,
  includeDeepSystem: true,
  includeRecycleBin: false,
  includeTraces: false,
  includePrefetch: false,
  customPaths: [],
  excludedPaths: [],
  hideEmpty: true,
  analyzerMinBytes: 0,
};

export function toRustCleanOptions(settings: CleaningSettings): CleanOptions {
  return {
    tempMinAgeMinutes: settings.tempMinAgeMinutes,
    includeDevCaches: settings.includeDevCaches,
    includeIdeCreativeCaches: settings.includeIdeCreativeCaches,
    includeGameCaches: settings.includeGameCaches,
    includeMessengerCaches: settings.includeMessengerCaches,
    includeDeepSystem: settings.includeDeepSystem,
    includeRecycleBin: settings.includeRecycleBin,
    includeTraces: settings.includeTraces,
    includePrefetch: settings.includePrefetch,
    customPaths: settings.customPaths,
    excludedPaths: settings.excludedPaths,
  };
}

export function scanOptionsSignature(settings: CleaningSettings): string {
  return JSON.stringify(toRustCleanOptions(settings));
}

export function countNonDefaultSettings(settings: CleaningSettings): number {
  let count = 0;
  if (settings.tempMinAgeMinutes !== DEFAULT_SETTINGS.tempMinAgeMinutes) count += 1;
  if (settings.includeDevCaches !== DEFAULT_SETTINGS.includeDevCaches) count += 1;
  if (settings.includeIdeCreativeCaches !== DEFAULT_SETTINGS.includeIdeCreativeCaches) count += 1;
  if (settings.includeGameCaches !== DEFAULT_SETTINGS.includeGameCaches) count += 1;
  if (settings.includeMessengerCaches !== DEFAULT_SETTINGS.includeMessengerCaches) count += 1;
  if (settings.includeDeepSystem !== DEFAULT_SETTINGS.includeDeepSystem) count += 1;
  if (settings.includeRecycleBin !== DEFAULT_SETTINGS.includeRecycleBin) count += 1;
  if (settings.includeTraces !== DEFAULT_SETTINGS.includeTraces) count += 1;
  if (settings.includePrefetch !== DEFAULT_SETTINGS.includePrefetch) count += 1;
  if (settings.customPaths.length > 0) count += 1;
  if (settings.excludedPaths.length > 0) count += 1;
  return count;
}

export function plural(count: number, one: string, few: string, many: string): string {
  const n10 = count % 10;
  const n100 = count % 100;
  const word =
    n10 === 1 && n100 !== 11
      ? one
      : n10 >= 2 && n10 <= 4 && (n100 < 12 || n100 > 14)
        ? few
        : many;
  return `${count.toLocaleString("ru-RU")} ${word}`;
}

export function filesLabel(count: number): string {
  return plural(count, "файл", "файла", "файлов");
}

export function categoriesLabel(count: number): string {
  return plural(count, "категория", "категории", "категорий");
}

export function formatBytes(bytes: number): string {
  const units = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
  let value = Math.max(0, bytes);
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toLocaleString("ru-RU", { maximumFractionDigits: unit === 0 ? 0 : 1 })} ${units[unit]}`;
}

export function statusLabel(item: CategoryScan): string {
  if (item.needsAdmin) return "Нужен администратор";
  switch (item.status) {
    case "ok":
      return item.bytes === 0 ? "Пусто" : "";
    case "partial":
      return "Часть файлов недоступна";
    case "missing":
      return "Папка не найдена";
    case "denied":
      return "Нет доступа";
    case "blocked":
      return "Пропущено из безопасности";
    case "needs_admin":
      return "Нужен администратор";
    case "error":
      return "Ошибка проверки";
    default:
      return item.status;
  }
}

export function skipSummary(
  item: {
    skippedLocked: number;
    skippedDenied: number;
    skippedRecent: number;
    skippedReparse: number;
    skippedExcluded?: number;
    skippedOther: number;
  },
  alwaysCore = false,
): string {
  const parts: string[] = [];
  if (alwaysCore || item.skippedRecent) parts.push(`свежие: ${item.skippedRecent}`);
  if (alwaysCore || item.skippedLocked) parts.push(`занято: ${item.skippedLocked}`);
  if (alwaysCore || item.skippedDenied) parts.push(`нет доступа: ${item.skippedDenied}`);
  if (item.skippedReparse) parts.push(`ярлыки: ${item.skippedReparse}`);
  if (item.skippedExcluded) parts.push(`исключено: ${item.skippedExcluded}`);
  if (item.skippedOther) parts.push(`прочее: ${item.skippedOther}`);
  return parts.join(" · ") || "пропусков нет";
}

export function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}
