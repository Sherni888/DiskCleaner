import { HardDrive, Layers } from "lucide-react";
import { formatBytes, filesLabel, type DriveInfo, type DriveSelection } from "@/types/cleaner";

export interface DriveStripProps {
  drives: DriveInfo[];
  selected: DriveSelection;
  onSelect: (drive: DriveSelection) => void;
  disabled?: boolean;
  showAllOption?: boolean;
  reclaim?: {
    hasReport: boolean;
    bytes: number;
    files: number;
    scopeLabel: string;
  };
  emptyHint?: string;
}

function meterTone(pct: number): "teal" | "ochre" | "coral" {
  if (pct >= 92) return "coral";
  if (pct >= 80) return "ochre";
  return "teal";
}

export function DriveStrip({
  drives,
  selected,
  onSelect,
  disabled = false,
  showAllOption = false,
  reclaim,
  emptyHint = "Нет данных вне Tauri",
}: DriveStripProps) {
  const fixedDrives = drives.filter((d) => d.driveType === "fixed");
  const canShowAll = showAllOption && fixedDrives.length >= 2;
  const totalFixedFree = fixedDrives.reduce((sum, d) => sum + d.freeBytes, 0);
  const totalFixedBytes = fixedDrives.reduce((sum, d) => sum + d.totalBytes, 0);
  const totalFixedUsed = fixedDrives.reduce((sum, d) => sum + d.usedBytes, 0);
  const allUsedPct = totalFixedBytes > 0 ? Math.min(100, (totalFixedUsed / totalFixedBytes) * 100) : 0;

  // Fallback / single-drive mode renders cleanly as the wide disk bar
  if (drives.length <= 1) {
    const drive = drives[0] ?? null;
    const pct = drive && drive.totalBytes > 0 ? Math.min(100, (drive.usedBytes / drive.totalBytes) * 100) : 0;
    return (
      <section
        className={`dc-disk-card${reclaim ? "" : " dc-disk-card-full"}`}
        aria-label="Системный диск"
      >
        <div className="dc-disk-main">
          <div className="dc-disk-headline">
            <span className="dc-disk-title-wrap">
              <strong>
                Диск {drive?.drive ?? "C:"}
                {drive?.label ? ` · ${drive.label}` : ""}
              </strong>
              {drive?.isSystem && <span className="dc-drive-badge">Системный</span>}
            </span>
            <span>
              {drive
                ? `Занято ${formatBytes(drive.usedBytes)} из ${formatBytes(drive.totalBytes)} (${pct.toFixed(0)}%) · Свободно ${formatBytes(drive.freeBytes)}`
                : emptyHint}
            </span>
          </div>
          <div
            className="dc-meter-track"
            role="meter"
            aria-label="Занятость диска"
            aria-valuenow={Math.round(pct)}
            aria-valuemin={0}
            aria-valuemax={100}
          >
            <span className="dc-meter-fill" data-tone={meterTone(pct)} style={{ width: `${pct}%` }} />
          </div>
        </div>

        {reclaim && (
          <div className="dc-reclaim-pill">
            <small>Можно освободить</small>
            <strong>{reclaim.hasReport ? formatBytes(reclaim.bytes) : "—"}</strong>
            <span>
              {reclaim.hasReport ? `${reclaim.scopeLabel} · ${filesLabel(reclaim.files)}` : "ожидает сканирования"}
            </span>
          </div>
        )}
      </section>
    );
  }

  return (
    <section
      className={`dc-drive-strip${reclaim ? "" : " dc-drive-strip-full"}`}
      aria-label="Выбор диска"
    >
      <div className="dc-drive-rail" role="radiogroup" aria-label="Диски">
        {drives.map((drive) => {
          const pct = drive.totalBytes > 0 ? Math.min(100, (drive.usedBytes / drive.totalBytes) * 100) : 0;
          const active = selected.toUpperCase() === drive.drive.toUpperCase();
          return (
            <button
              key={drive.drive}
              type="button"
              role="radio"
              aria-checked={active}
              className="dc-drive-tile"
              disabled={disabled}
              onClick={() => onSelect(drive.drive)}
              title={`${drive.drive} ${drive.label || ""} — ${drive.filesystem || "Локальный"} (${formatBytes(drive.freeBytes)} свободно)`}
            >
              <div className="dc-drive-tile-top">
                <span className="dc-drive-tile-name">
                  <HardDrive aria-hidden="true" />
                  <strong>{drive.drive}</strong>
                  {drive.label && <span className="dc-drive-label">{drive.label}</span>}
                </span>
                {drive.isSystem ? (
                  <span className="dc-drive-badge">Система</span>
                ) : drive.driveType === "removable" ? (
                  <span className="dc-drive-badge dc-drive-badge-muted">USB</span>
                ) : null}
              </div>
              <div className="dc-meter-track dc-meter-thin" aria-hidden="true">
                <span className="dc-meter-fill" data-tone={meterTone(pct)} style={{ width: `${pct}%` }} />
              </div>
              <div className="dc-drive-tile-bottom">
                <span>Свободно {formatBytes(drive.freeBytes)}</span>
                <small>
                  {formatBytes(drive.usedBytes)} / {formatBytes(drive.totalBytes)}
                </small>
              </div>
            </button>
          );
        })}

        {canShowAll && (
          <button
            type="button"
            role="radio"
            aria-checked={selected === "ALL"}
            className="dc-drive-tile"
            disabled={disabled}
            onClick={() => onSelect("ALL")}
            title="Сканировать и очистить все постоянные локальные диски"
          >
            <div className="dc-drive-tile-top">
              <span className="dc-drive-tile-name">
                <Layers aria-hidden="true" />
                <strong>Все диски</strong>
              </span>
              <span className="dc-drive-badge dc-drive-badge-muted">{fixedDrives.length}</span>
            </div>
            <div className="dc-meter-track dc-meter-thin" aria-hidden="true">
              <span
                className="dc-meter-fill"
                data-tone={meterTone(allUsedPct)}
                style={{ width: `${allUsedPct}%` }}
              />
            </div>
            <div className="dc-drive-tile-bottom">
              <span>Свободно {formatBytes(totalFixedFree)}</span>
              <small>{formatBytes(totalFixedBytes)} всего</small>
            </div>
          </button>
        )}
      </div>

      {reclaim && (
        <div className="dc-reclaim-pill">
          <small>Можно освободить</small>
          <strong>{reclaim.hasReport ? formatBytes(reclaim.bytes) : "—"}</strong>
          <span>
            {reclaim.hasReport ? `${reclaim.scopeLabel} · ${filesLabel(reclaim.files)}` : "ожидает сканирования"}
          </span>
        </div>
      )}
    </section>
  );
}
