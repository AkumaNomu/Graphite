import { convertFileSrc } from "@tauri-apps/api/core";
import {
  chooseAndImportFont,
  getFontCatalog,
  type CustomFont,
} from "../lib/ipc/fonts.ts";
import {
  DEFAULT_TYPESET_FONT_FAMILY,
  isWindowsUiBridgePlatform,
  uiPreferencesBridge,
} from "./uiPreferences.svelte.ts";

export type TypesetFontFamily = string;

export function typesetFontStack(family: string): string {
  const safeFamily =
    family.replace(/[\\"\r\n]/g, " ").trim() || DEFAULT_TYPESET_FONT_FAMILY;
  const quotedFamily = `"${safeFamily}"`;
  return safeFamily === "Georgia"
    ? `${quotedFamily}, "Times New Roman", serif`
    : `${quotedFamily}, var(--font-sans), sans-serif`;
}

const STORAGE_KEY = "graphite:typeset-typography";

function createTypesetPreferences() {
  let fontFamily = $state<TypesetFontFamily>(DEFAULT_TYPESET_FONT_FAMILY);
  let fontSize = $state(16);
  let lineHeight = $state(1.65);
  let error = $state<string | null>(null);
  let installedFonts = $state<string[]>([]);
  let customFonts = $state<CustomFont[]>([]);
  let loaded = false;
  let catalogLoaded = false;

  function registerCustomFonts(fonts: readonly CustomFont[]): void {
    if (typeof document === "undefined") return;
    let style = document.getElementById(
      "graphite-custom-font-faces",
    ) as HTMLStyleElement | null;
    if (!style) {
      style = document.createElement("style");
      style.id = "graphite-custom-font-faces";
      document.head.append(style);
    }
    style.textContent = fonts
      .map((font) => {
        const family = JSON.stringify(font.family);
        const url = JSON.stringify(convertFileSrc(font.path));
        const format =
          font.format === "ttf"
            ? "truetype"
            : font.format === "otf"
              ? "opentype"
              : font.format;
        return `@font-face{font-family:${family};src:url(${url}) format('${format}');font-display:swap}`;
      })
      .join("\n");
  }

  async function loadFontCatalog(): Promise<void> {
    if (catalogLoaded) return;
    catalogLoaded = true;
    try {
      const catalog = await getFontCatalog();
      installedFonts = [...catalog.installed];
      customFonts = [...catalog.custom];
      registerCustomFonts(customFonts);
    } catch (cause) {
      catalogLoaded = false;
      error =
        cause instanceof Error
          ? cause.message
          : "Could not read fonts installed on this device.";
    }
  }

  function persist(): void {
    if (isWindowsUiBridgePlatform()) {
      void uiPreferencesBridge.setTypesetTypography({
        fontFamily,
        fontSize,
        lineHeight,
      });
    }
    try {
      localStorage.setItem(
        STORAGE_KEY,
        JSON.stringify({ fontFamily, fontSize, lineHeight }),
      );
      error = null;
    } catch {
      if (!isWindowsUiBridgePlatform()) {
        error = "Could not save Typeset preferences on this device.";
      }
    }
  }

  function load(): void {
    if (loaded) return;
    loaded = true;
    if (isWindowsUiBridgePlatform()) {
      void uiPreferencesBridge.ensureLoaded().then((prefs) => {
        fontFamily = prefs.typesetTypography.fontFamily;
        fontSize = prefs.typesetTypography.fontSize;
        lineHeight = prefs.typesetTypography.lineHeight;
      });
      void loadFontCatalog();
      return;
    }
    if (typeof localStorage === "undefined") return;
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      if (!saved) return;
      const preferences = JSON.parse(saved) as {
        fontFamily?: unknown;
        fontSize?: unknown;
        lineHeight?: unknown;
      };
      if (
        typeof preferences.fontFamily === "string" &&
        preferences.fontFamily.length > 0
      ) {
        fontFamily = preferences.fontFamily as TypesetFontFamily;
      }
      if (
        typeof preferences.fontSize === "number" &&
        preferences.fontSize >= 12 &&
        preferences.fontSize <= 24
      ) {
        fontSize = preferences.fontSize;
      }
      if (
        typeof preferences.lineHeight === "number" &&
        preferences.lineHeight >= 1.3 &&
        preferences.lineHeight <= 2
      ) {
        lineHeight = preferences.lineHeight;
      }
    } catch {
      // Invalid stored preferences fall back to defaults.
    }
    void loadFontCatalog();
  }

  const fontFamilies = $derived(
    [
      ...new Set([
        ...installedFonts,
        ...customFonts.map((font) => font.family),
      ]),
    ].sort((left, right) => left.localeCompare(right)),
  );

  return {
    get fontFamily() {
      return fontFamily;
    },
    get fontSize() {
      return fontSize;
    },
    get lineHeight() {
      return lineHeight;
    },
    get error() {
      return error;
    },
    get fontFamilies() {
      return fontFamilies;
    },
    get customFonts() {
      return customFonts;
    },
    load,
    async addFont() {
      error = null;
      try {
        const font = await chooseAndImportFont();
        if (!font) return false;
        customFonts = [
          ...customFonts.filter((item) => item.path !== font.path),
          font,
        ];
        installedFonts = [...new Set([...installedFonts, font.family])];
        registerCustomFonts(customFonts);
        fontFamily = font.family;
        persist();
        await document.fonts.load(`16px ${JSON.stringify(font.family)}`);
        return true;
      } catch (cause) {
        error =
          cause instanceof Error ? cause.message : "Could not add font file.";
        return false;
      }
    },
    setFontFamily(value: TypesetFontFamily) {
      fontFamily = value;
      persist();
    },
    setFontSize(value: number) {
      fontSize = Math.max(12, Math.min(24, value));
      persist();
    },
    setLineHeight(value: number) {
      lineHeight = Math.max(1.3, Math.min(2, value));
      persist();
    },
  };
}

export const typesetPreferences = createTypesetPreferences();
