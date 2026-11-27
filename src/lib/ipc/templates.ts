import { save } from "@tauri-apps/plugin-dialog";

import { invokeCommand } from "./client.ts";
import type { TemplateDefinition } from "../templates/types.ts";

export interface TemplateRecoveryWarning {
  readonly filePath: string;
  readonly code: string;
  readonly message: string;
  readonly preservedCorruptedPath: string | null;
}

export interface UserTemplateLoadReport {
  readonly templates: readonly TemplateDefinition[];
  readonly warnings: readonly TemplateRecoveryWarning[];
}

export interface TemplatePreferenceRecord {
  readonly templateId: string;
  readonly favorite: boolean;
  readonly archived: boolean;
  readonly lastUsedAt: string | null;
}

export interface StudioDraftRecord {
  readonly draftId: string;
  readonly baseTemplateId: string | null;
  readonly draftJson: string;
  readonly updatedAt: string;
}

export interface TemplateReferenceSummary {
  readonly templateId: string;
  readonly draftReferences: number;
}

export function listUserTemplates(): Promise<UserTemplateLoadReport> {
  return invokeCommand<UserTemplateLoadReport>("list_user_templates");
}

export function getUserTemplate(id: string): Promise<TemplateDefinition> {
  return invokeCommand<TemplateDefinition, { id: string }>(
    "get_user_template",
    { id },
  );
}

export function saveUserTemplate(request: {
  readonly definition: TemplateDefinition;
  readonly expectedRevision?: number;
  readonly createOnly?: boolean;
}): Promise<TemplateDefinition> {
  return invokeCommand<TemplateDefinition, { request: typeof request }>(
    "save_user_template",
    { request },
  );
}

export function deleteUserTemplate(id: string): Promise<void> {
  return invokeCommand<void, { id: string }>("delete_user_template", { id });
}

export function importTemplateJson(
  rawJson: string,
  overrideId?: string,
): Promise<TemplateDefinition> {
  return invokeCommand<
    TemplateDefinition,
    { rawJson: string; overrideId?: string }
  >(
    "import_template_json",
    overrideId === undefined ? { rawJson } : { rawJson, overrideId },
  );
}

export function exportTemplateJson(id: string): Promise<string> {
  return invokeCommand<string, { id: string }>("export_template_json", { id });
}

export function validateTemplateDefinitionRemote(
  definition: TemplateDefinition,
): Promise<TemplateDefinition> {
  return invokeCommand<TemplateDefinition, { definition: TemplateDefinition }>(
    "validate_template_definition_cmd",
    { definition },
  );
}

export function listTemplatePreferences(): Promise<TemplatePreferenceRecord[]> {
  return invokeCommand<TemplatePreferenceRecord[]>("list_template_preferences");
}

export function setTemplatePreference(request: {
  readonly templateId: string;
  readonly favorite?: boolean;
  readonly archived?: boolean;
  readonly markUsed?: boolean;
}): Promise<TemplatePreferenceRecord> {
  return invokeCommand<TemplatePreferenceRecord, { request: typeof request }>(
    "set_template_preference",
    { request },
  );
}

export function listStudioDrafts(): Promise<StudioDraftRecord[]> {
  return invokeCommand<StudioDraftRecord[]>("list_studio_drafts");
}

export function saveStudioDraft(request: {
  readonly draftId: string;
  readonly baseTemplateId?: string | null;
  readonly draftJson: string;
}): Promise<StudioDraftRecord> {
  return invokeCommand<StudioDraftRecord, { request: typeof request }>(
    "save_studio_draft",
    { request },
  );
}

export function deleteStudioDraft(draftId: string): Promise<void> {
  return invokeCommand<void, { draftId: string }>("delete_studio_draft", {
    draftId,
  });
}

export function checkTemplateReferences(
  templateId: string,
): Promise<TemplateReferenceSummary> {
  return invokeCommand<TemplateReferenceSummary, { templateId: string }>(
    "check_template_references",
    { templateId },
  );
}

export async function exportGeneratedSourceWithDialog(
  defaultFileName: string,
  content: string,
): Promise<string | null> {
  const destination = await save({
    title: "Export Generated Template Output",
    defaultPath: defaultFileName,
  });
  if (!destination) {
    return null;
  }
  return invokeCommand<string, { destination: string; content: string }>(
    "export_generated_source_file",
    { destination, content },
  );
}
