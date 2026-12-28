import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Lock, Plus, RotateCcw, ShieldCheck, Trash2, Wrench, X } from "lucide-react";
import {
  DEFAULT_SETTINGS,
  type CleaningSettings,
  type TempAgeMinutes,
} from "@/types/cleaner";

export interface CleaningSettingsDrawerProps {
  open: boolean;
  settings: CleaningSettings;
  dirtyScan: boolean;
  elevated: boolean;
  tauri: boolean;
  busy: boolean;
  onChange: (next: CleaningSettings) => void;
  onReset: () => void;
  onClose: () => void;
  onApplyAndScan: () => void;
  onRelaunchAdmin: () => void;
  onRunComponentCleanup: () => void;
}

const TEMP_AGES: Array<{ value: TempAgeMinutes; label: string }> = [
  { value: 0, label: "Сразу (0 мин)" },
  { value: 60, label: "1 час" },
  { value: 1440, label: "24 часа" },
];

const ANALYZER_THRESHOLDS = [
  { value: 0, label: "Любой" },
  { value: 100 * 1024 * 1024, label: "> 100 МБ" },
  { value: 500 * 1024 * 1024, label: "> 500 МБ" },
  { value: 1024 * 1024 * 1024, label: "> 1 ГБ" },
];

function SwitchRow({
  title,
  description,
  checked,
  badge,
  disabled,
  onToggle,
}: {
  title: string;
  description: string;
  checked: boolean;
  badge?: string;
  disabled?: boolean;
  onToggle: (next: boolean) => void;
}) {
  return (
    <div className="dc-switch-row" style={disabled ? { opacity: 0.62 } : undefined}>
      <div className="dc-switch-copy">
        <div className="dc-switch-title">
          <strong>{title}</strong>
          {badge && <span className="dc-safety-pill" data-safety="caution">{badge}</span>}
        </div>
        <span>{description}</span>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={title}
        disabled={disabled}
        className="dc-switch"
        onClick={() => onToggle(!checked)}
      >
        <span className="dc-switch-thumb" aria-hidden="true" />
      </button>
    </div>
  );
}

export function CleaningSettingsDrawer({
  open,
  settings,
  dirtyScan,
  elevated,
  tauri,
  busy,
  onChange,
  onReset,
  onClose,
  onApplyAndScan,
  onRelaunchAdmin,
  onRunComponentCleanup,
}: CleaningSettingsDrawerProps) {
  const panelRef = useRef<HTMLDivElement>(null);
  const [excludeInput, setExcludeInput] = useState("");
  const [excludeError, setExcludeError] = useState<string | null>(null);
  const [customInput, setCustomInput] = useState("");
  const [customError, setCustomError] = useState<string | null>(null);
  const [validatingCustom, setValidatingCustom] = useState(false);

  useEffect(() => {
    if (!open) return;
    panelRef.current?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const updateField = <K extends keyof CleaningSettings>(key: K, value: CleaningSettings[K]) => {
    onChange({
      ...settings,
      profile: key === "hideEmpty" || key === "analyzerMinBytes" ? settings.profile : "custom",
      [key]: value,
    });
  };

  const addExclusion = () => {
    const trimmed = excludeInput.trim().replace(/^"|"$/g, "");
    if (!trimmed) return;
    if (trimmed.includes("..") || trimmed.startsWith("\\\\") || trimmed.startsWith("//")) {
      setExcludeError("Укажите локальный путь без '..' и сетевых адресов.");
      return;
    }
    setExcludeError(null);
    if (settings.excludedPaths.some((p) => p.toLowerCase() === trimmed.toLowerCase())) {
      setExcludeInput("");
      return;
    }
    updateField("excludedPaths", [...settings.excludedPaths, trimmed]);
    setExcludeInput("");
  };

  const addCustomFolder = async () => {
    const trimmed = customInput.trim().replace(/^"|"$/g, "");
    if (!trimmed) return;
    setCustomError(null);
    let resolved = trimmed;
    if (tauri) {
      setValidatingCustom(true);
      try {
        resolved = await invoke<string>("validate_custom_path", { path: trimmed });
      } catch (err) {
        setCustomError(String(err));
        setValidatingCustom(false);
        return;
      }
      setValidatingCustom(false);
    }
    if (settings.customPaths.some((p) => p.toLowerCase() === resolved.toLowerCase())) {
      setCustomInput("");
      return;
    }
    updateField("customPaths", [...settings.customPaths, resolved]);
    setCustomInput("");
  };

  const isDefault =
    JSON.stringify({ ...settings, profile: "basic" }) ===
    JSON.stringify({ ...DEFAULT_SETTINGS, profile: "basic" });

  return (
    <div className="dc-drawer-backdrop" onClick={onClose}>
      <div
        ref={panelRef}
        className="dc-drawer-panel"
        role="dialog"
        aria-modal="true"
        aria-label="Настройки очистки"
        tabIndex={-1}
        onClick={(event) => event.stopPropagation()}
      >
        <header className="dc-drawer-head">
          <h2>Настройки очистки</h2>
          <div className="dc-drawer-head-actions">
            {!isDefault && (
              <button type="button" className="dc-btn-ghost" onClick={onReset}>
                <RotateCcw aria-hidden="true" />
                Сбросить
              </button>
            )}
            <button
              type="button"
              className="dc-icon-btn"
              aria-label="Закрыть настройки"
              onClick={onClose}
            >
              <X aria-hidden="true" />
            </button>
          </div>
        </header>

        <div className="dc-drawer-scroll">
          <section className="dc-drawer-section">
            <h3>Временные файлы и отображение</h3>
            <div className="dc-setting-block">
              <span className="dc-setting-label">Минимальный возраст файлов Temp</span>
              <div className="dc-pills" role="group" aria-label="Возраст файлов Temp">
                {TEMP_AGES.map(({ value, label }) => (
                  <button
                    key={value}
                    type="button"
                    className="dc-pill"
                    aria-pressed={settings.tempMinAgeMinutes === value}
                    onClick={() => updateField("tempMinAgeMinutes", value)}
                  >
                    {label}
                  </button>
                ))}
              </div>
              {settings.tempMinAgeMinutes === 0 && (
                <p className="dc-setting-warn">
                  Удаляются все незанятые временные файлы, включая только что созданные.
                </p>
              )}
            </div>
            <div className="dc-switch-group">
              <SwitchRow
                title="Скрывать пустые категории"
                description="Прятать строки с размером 0 Б из основного списка."
                checked={settings.hideEmpty}
                onToggle={(v) => updateField("hideEmpty", v)}
              />
            </div>
          </section>

          <section className="dc-drawer-section">
            <h3>Области очистки</h3>
            <div className="dc-switch-group">
              <SwitchRow
                title="Кэши пакетных менеджеров"
                description="npm, pnpm, Yarn, Bun, pip, uv, Cargo, Go, NuGet, Gradle, vcpkg."
                checked={settings.includeDevCaches}
                onToggle={(v) => updateField("includeDevCaches", v)}
              />
              <SwitchRow
                title="IDE, 3D и медиа-кэш"
                description="JetBrains, Android Studio, Visual Studio, Adobe Media, Blender."
                checked={settings.includeIdeCreativeCaches}
                onToggle={(v) => updateField("includeIdeCreativeCaches", v)}
              />
              <SwitchRow
                title="Игры и GPU-кэши"
                description="Steam на всех дисках, Epic, Battle.net, Riot, Unity, Unreal DDC."
                checked={settings.includeGameCaches}
                onToggle={(v) => updateField("includeGameCaches", v)}
              />
              <SwitchRow
                title="Медиа-кэш Telegram"
                description="Фото и видео Telegram Desktop (повторно загрузятся из облака)."
                checked={settings.includeMessengerCaches}
                onToggle={(v) => updateField("includeMessengerCaches", v)}
              />
              <SwitchRow
                title="Глубокая системная очистка"
                description="Windows Update, логи CBS/DISM, WER, драйверы, MEMORY.DMP, шрифты."
                checked={settings.includeDeepSystem}
                onToggle={(v) => updateField("includeDeepSystem", v)}
              />
              <SwitchRow
                title="Корзина диска"
                description="Очистка Корзины на выбранных дисках (без восстановления)."
                checked={settings.includeRecycleBin}
                badge="Осторожно"
                onToggle={(v) => updateField("includeRecycleBin", v)}
              />
              <SwitchRow
                title="Следы приложений"
                description="Списки недавних документов и jump lists (сами файлы остаются)."
                checked={settings.includeTraces}
                badge="Осторожно"
                onToggle={(v) => updateField("includeTraces", v)}
              />
              <SwitchRow
                title="Кэш запуска Prefetch"
                description={
                  settings.includeDeepSystem
                    ? "Файлы *.pf. Первые запуски программ могут чуть замедлиться."
                    : "Доступно при включённой глубокой системной очистке."
                }
                checked={settings.includePrefetch}
                disabled={!settings.includeDeepSystem}
                badge="Осторожно"
                onToggle={(v) => updateField("includePrefetch", v)}
              />
            </div>
          </section>

          <section className="dc-drawer-section">
            <h3>Исключения (никогда не трогать)</h3>
            <div className="dc-add-row">
              <input
                type="text"
                className="dc-text-input"
                placeholder="Например: D:\Games\Important"
                aria-label="Путь исключения"
                value={excludeInput}
                onChange={(event) => {
                  setExcludeInput(event.target.value);
                  if (excludeError) setExcludeError(null);
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter") addExclusion();
                }}
              />
              <button
                type="button"
                className="dc-btn-secondary dc-btn-sm"
                disabled={!excludeInput.trim()}
                onClick={addExclusion}
              >
                <Plus aria-hidden="true" />
                Добавить
              </button>
            </div>
            {excludeError && <p className="dc-setting-error">{excludeError}</p>}
            {settings.excludedPaths.length > 0 && (
              <ul className="dc-chip-list">
                {settings.excludedPaths.map((p) => (
                  <li key={p} className="dc-path-removable">
                    <span title={p}>{p}</span>
                    <button
                      type="button"
                      aria-label={`Удалить исключение ${p}`}
                      onClick={() =>
                        updateField(
                          "excludedPaths",
                          settings.excludedPaths.filter((item) => item !== p),
                        )
                      }
                    >
                      <X aria-hidden="true" />
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>

          <section className="dc-drawer-section">
            <h3>Свои папки кэша</h3>
            <p className="dc-setting-note">
              Очищается только содержимое внутри папки. Системные и личные каталоги заблокированы.
            </p>
            <div className="dc-add-row">
              <input
                type="text"
                className="dc-text-input"
                placeholder="Например: D:\RenderCache"
                aria-label="Путь своей папки кэша"
                value={customInput}
                onChange={(event) => {
                  setCustomInput(event.target.value);
                  if (customError) setCustomError(null);
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter") void addCustomFolder();
                }}
              />
              <button
                type="button"
                className="dc-btn-secondary dc-btn-sm"
                disabled={!customInput.trim() || validatingCustom}
                onClick={() => void addCustomFolder()}
              >
                <Plus aria-hidden="true" />
                Добавить
              </button>
            </div>
            {customError && <p className="dc-setting-error">{customError}</p>}
            {settings.customPaths.length > 0 && (
              <ul className="dc-chip-list">
                {settings.customPaths.map((p) => (
                  <li key={p} className="dc-path-removable">
                    <span title={p}>{p}</span>
                    <button
                      type="button"
                      aria-label={`Удалить папку ${p}`}
                      onClick={() =>
                        updateField(
                          "customPaths",
                          settings.customPaths.filter((item) => item !== p),
                        )
                      }
                    >
                      <Trash2 aria-hidden="true" />
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>

          <section className="dc-drawer-section">
            <h3>Анализ крупных папок</h3>
            <div className="dc-setting-block">
              <span className="dc-setting-label">Минимальный размер по умолчанию</span>
              <div className="dc-pills" role="group" aria-label="Порог размера папок">
                {ANALYZER_THRESHOLDS.map(({ value, label }) => (
                  <button
                    key={value}
                    type="button"
                    className="dc-pill"
                    aria-pressed={settings.analyzerMinBytes === value}
                    onClick={() => updateField("analyzerMinBytes", value)}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>
          </section>

          <section className="dc-drawer-section">
            <h3>Обслуживание Windows</h3>
            <div className="dc-maint-card">
              <div className="dc-maint-copy">
                <div className="dc-switch-title">
                  <Wrench aria-hidden="true" />
                  <strong>Хранилище компонентов (WinSxS)</strong>
                </div>
                <p>
                  Запуск официальной команды <code>DISM /StartComponentCleanup</code>. Безопасно
                  освобождает 1–6 ГБ устаревших обновлений (занимает 1–3 минуты).
                </p>
              </div>
              {elevated ? (
                <button
                  type="button"
                  className="dc-btn-secondary dc-btn-sm"
                  disabled={!tauri || busy}
                  onClick={onRunComponentCleanup}
                >
                  <ShieldCheck aria-hidden="true" />
                  Очистить WinSxS
                </button>
              ) : (
                <button
                  type="button"
                  className="dc-btn-secondary dc-btn-sm"
                  disabled={!tauri}
                  onClick={onRelaunchAdmin}
                >
                  <Lock aria-hidden="true" />
                  От админа
                </button>
              )}
            </div>
          </section>
        </div>

        <footer className="dc-drawer-footer">
          <span>
            {dirtyScan
              ? "Параметры изменены — пересканируйте"
              : "Настройки сохраняются автоматически"}
          </span>
          {dirtyScan ? (
            <button
              type="button"
              className="dc-btn-primary dc-btn-sm"
              disabled={!tauri || busy}
              onClick={onApplyAndScan}
            >
              Применить и сканировать
            </button>
          ) : (
            <button type="button" className="dc-btn-secondary dc-btn-sm" onClick={onClose}>
              Готово
            </button>
          )}
        </footer>
      </div>
    </div>
  );
}
