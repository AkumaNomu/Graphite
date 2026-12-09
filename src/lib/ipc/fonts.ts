import { open } from "@tauri-apps/plugin-dialog";
import { invokeCommand } from "./client.ts";

export interface CustomFont {
  readonly family: string;
  readonly path: string;
  readonly format: "ttf" | "otf" | "woff" | "woff2";
}

export interface FontCatalog {
  readonly installed: readonly string[];
  readonly custom: readonly CustomFont[];
}

export function getFontCatalog(): Promise<FontCatalog> {
  return invokeCommand<FontCatalog>("get_font_catalog");
}

export async function chooseAndImportFont(): Promise<CustomFont | null> {
  const selected = await open({
    title: "Add a font to Typeset",
    multiple: false,
    directory: false,
    filters: [
      { name: "Font files", extensions: ["ttf", "otf", "woff", "woff2"] },
    ],
  });
  if (typeof selected !== "string" || !selected) return null;
  return invokeCommand<CustomFont, { path: string }>("import_font_file", {
    path: selected,
  });
}
