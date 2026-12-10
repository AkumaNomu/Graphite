import { fetchUiPreferences, updateUiPreferences } from "../lib/ipc/storage.ts";
import type {
  DocumentWidthPreference,
  TypesetTypographyPreferences,
  UiPreferences,
  UiPreferencesPatch,
} from "../lib/ipc/types.ts";

const UI_SCALE_KEY = "graphite:ui-scale";
const DOCUMENT_WIDTH_KEY = "graphite:document-width";
const TYPESET_TYPOGRAPHY_KEY = "graphite:typeset-typography";

export const DEFAULT_TYPESET_FONT_FAMILY = "Cantarell";

const DEFAULT_TYPOGRAPHY: TypesetTypographyPreferences = {
  fontFamily: DEFAULT_TYPESET_FONT_FAMILY,
  fontSize: 16,
  lineHeight: 1.65,
};

const DEFAULT_UI_PREFERENCES: UiPreferences = {
  schemaVersion: 1,
  uiScale: 100,
  documentWidth: "standard",
  typesetTypography: DEFAULT_TYPOGRAPHY,
};

export function isWindowsUiBridgePlatform(): boolean {
  if (typeof navigator === "undefined") {
    return false;
  }
  const platform = navigator.platform ?? "";
  const ua = navigator.userAgent ?? "";
  return /^win/i.test(platform) || /windows/i.test(ua);
}

function validateUiScale(raw: unknown): number | undefined {
  const scale = typeof raw === "string" ? Number(raw) : raw;
  return typeof scale === "number" && [90, 100, 110, 120].includes(scale)
    ? scale
    : undefined;
}

function validateDocumentWidth(
  raw: unknown,
): DocumentWidthPreference | undefined {
  return raw === "narrow" ||
    raw === "standard" ||
    raw === "wide" ||
    raw === "full"
    ? raw
    : undefined;
}

function validateTypography(
  raw: unknown,
): Partial<TypesetTypographyPreferences> | undefined {
  if (typeof raw !== "object" || raw === null) return undefined;
  const obj = raw as Record<string, unknown>;
  const patch: {
    fontFamily?: string;
    fontSize?: number;
    lineHeight?: number;
  } = {};
  if (typeof obj.fontFamily === "string") {
    const family = obj.fontFamily.replace(/[\\"\r\n]/g, " ").trim();
    if (family.length > 0 && family.length <= 128) {
      patch.fontFamily = family;
    }
  }
  if (
    typeof obj.fontSize === "number" &&
    Number.isFinite(obj.fontSize) &&
    obj.fontSize >= 12 &&
    obj.fontSize <= 24
  ) {
    patch.fontSize = obj.fontSize;
  }
  if (
    typeof obj.lineHeight === "number" &&
    Number.isFinite(obj.lineHeight) &&
    obj.lineHeight >= 1.3 &&
    obj.lineHeight <= 2
  ) {
    patch.lineHeight = obj.lineHeight;
  }
  return Object.keys(patch).length > 0 ? patch : undefined;
}

function readLegacyBrowserPreferences(): UiPreferencesPatch {
  if (typeof localStorage === "undefined") {
    return {};
  }
  const patch: {
    uiScale?: number;
    documentWidth?: DocumentWidthPreference;
    typesetTypography?: Partial<TypesetTypographyPreferences>;
  } = {};
  try {
    const scale = validateUiScale(localStorage.getItem(UI_SCALE_KEY));
    if (scale !== undefined) {
      patch.uiScale = scale;
    }
    const width = validateDocumentWidth(
      localStorage.getItem(DOCUMENT_WIDTH_KEY),
    );
    if (width !== undefined) {
      patch.documentWidth = width;
    }
    const rawTypo = localStorage.getItem(TYPESET_TYPOGRAPHY_KEY);
    if (rawTypo) {
      const parsed: unknown = JSON.parse(rawTypo);
      const typo = validateTypography(parsed);
      if (typo) {
        patch.typesetTypography = typo;
      }
    }
  } catch {
    // Legacy browser storage is optional during migration.
  }
  return patch;
}

function createUiPreferencesBridge() {
  let preferences = $state<UiPreferences>(DEFAULT_UI_PREFERENCES);
  let loaded = $state(false);
  let loadPromise: Promise<UiPreferences> | null = null;

  function applyScaleToDocument(scale: number): void {
    if (typeof document === "undefined") return;
    document.documentElement.style.zoom = `${scale}%`;
  }

  async function ensureLoaded(): Promise<UiPreferences> {
    if (loaded) {
      return preferences;
    }
    if (loadPromise) {
      return loadPromise;
    }
    loadPromise = (async () => {
      if (!isWindowsUiBridgePlatform()) {
        loaded = true;
        return preferences;
      }
      try {
        let snapshot = await fetchUiPreferences();
        if (snapshot?.importAvailable) {
          const legacyPatch = readLegacyBrowserPreferences();
          snapshot = await updateUiPreferences(legacyPatch, true);
        }
        if (snapshot?.preferences?.typesetTypography) {
          preferences = snapshot.preferences;
        }
        applyScaleToDocument(preferences.uiScale);
      } catch {
        // Fall back to defaults if IPC is unavailable.
      } finally {
        loaded = true;
        loadPromise = null;
      }
      return preferences;
    })();
    return loadPromise;
  }

  async function persistPatch(patch: UiPreferencesPatch): Promise<void> {
    if (!isWindowsUiBridgePlatform()) {
      return;
    }
    try {
      const snapshot = await updateUiPreferences(patch, false);
      if (snapshot?.preferences?.typesetTypography) {
        preferences = snapshot.preferences;
      }
    } catch {
      // Callers keep local reactive state if IPC write fails.
    }
  }

  return {
    get loaded() {
      return loaded;
    },
    get preferences() {
      return preferences;
    },
    get uiScale() {
      return preferences.uiScale;
    },
    get documentWidth() {
      return preferences.documentWidth;
    },
    get typesetTypography() {
      return preferences.typesetTypography;
    },
    ensureLoaded,
    async setUiScale(scale: number): Promise<void> {
      const valid = validateUiScale(scale) ?? 100;
      preferences = { ...preferences, uiScale: valid };
      applyScaleToDocument(valid);
      if (isWindowsUiBridgePlatform()) {
        await persistPatch({ uiScale: valid });
      }
    },
    async setDocumentWidth(width: DocumentWidthPreference): Promise<void> {
      const valid = validateDocumentWidth(width) ?? "standard";
      preferences = { ...preferences, documentWidth: valid };
      if (isWindowsUiBridgePlatform()) {
        await persistPatch({ documentWidth: valid });
      }
    },
    async setTypesetTypography(
      typo: TypesetTypographyPreferences,
    ): Promise<void> {
      const valid = validateTypography(typo);
      const next: TypesetTypographyPreferences = {
        fontFamily: valid?.fontFamily ?? DEFAULT_TYPOGRAPHY.fontFamily,
        fontSize: valid?.fontSize ?? DEFAULT_TYPOGRAPHY.fontSize,
        lineHeight: valid?.lineHeight ?? DEFAULT_TYPOGRAPHY.lineHeight,
      };
      preferences = { ...preferences, typesetTypography: next };
      if (isWindowsUiBridgePlatform()) {
        await persistPatch({ typesetTypography: next });
      }
    },
  };
}

export const uiPreferencesBridge = createUiPreferencesBridge();

export async function readDocumentWidth(): Promise<DocumentWidthPreference> {
  if (isWindowsUiBridgePlatform()) {
    return (await uiPreferencesBridge.ensureLoaded()).documentWidth;
  }
  return readLegacyBrowserPreferences().documentWidth ?? "standard";
}
