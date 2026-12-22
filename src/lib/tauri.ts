import type { Peaks } from "./timeline";
import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  DepsStatus,
  ExportOpts,
  ExportResult,
  PreviewResult,
  VideoMeta,
} from "./types";

export const checkDeps = () => invoke<DepsStatus>("check_deps");
export const fetchMetadata = (url: string) => invoke<VideoMeta>("fetch_metadata", { url });
export const previewPeaks = (url: string) => invoke<Peaks | null>("preview_peaks", { url });
export const resolvePreview = (url: string, forceFile?: boolean) =>
  invoke<PreviewResult>("resolve_preview", {
    url,
    forceFile: forceFile ?? null,
  });
export const cancelExport = () => invoke<void>("cancel_export");
export const exportClip = (opts: ExportOpts) => invoke<ExportResult>("export_clip", { opts });
export const loadSettings = () => invoke<AppSettings>("load_settings");
export const saveSettings = (settings: AppSettings) =>
  invoke<void>("save_settings", { settings });
export const defaultSaveDir = () => invoke<string>("default_save_dir");
export const revealInFolder = (path: string) => invoke<void>("reveal_in_folder", { path });

export const openLocal = (path: string) =>
  invoke<{ key: string; meta: VideoMeta; preview: PreviewResult }>("open_local", { path });

export const localProxy = (key: string) => invoke<PreviewResult>("local_proxy", { key });
