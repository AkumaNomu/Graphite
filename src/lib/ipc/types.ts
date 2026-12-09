export type IpcErrorKind = "application" | "infrastructure";

export interface IpcErrorPayload {
  readonly kind: IpcErrorKind;
  readonly code: string;
  readonly message: string;
}

export interface RuntimeDiagnostics {
  readonly appName: string;
  readonly appVersion: string;
  readonly os: string;
  readonly arch: string;
  readonly osFamily: string;
  readonly tauriVersion: string;
  readonly buildMode: "debug" | "release";
  readonly uptimeMs: number;
}

export type WindowKind = "main" | "document_viewer" | "sticky_note";

export interface WindowInfo {
  readonly id: string;
  readonly kind: WindowKind;
  readonly title: string;
  readonly visible: boolean;
  readonly focused: boolean;
  readonly maximized: boolean;
  readonly minimized: boolean;
}

export type UiDensity = "compact" | "comfortable" | "spacious";
export type ReadingWidth = "narrow" | "medium" | "wide";

export interface LayoutPreferences {
  readonly sidebarCollapsed: boolean;
  readonly sidebarWidth: number;
  readonly density: UiDensity;
  readonly readingWidth: ReadingWidth;
  readonly editorFontSize: number;
}

export interface WindowGeometry {
  readonly x: number | null;
  readonly y: number | null;
  readonly width: number;
  readonly height: number;
  readonly maximized: boolean;
}

export interface AppSettings {
  readonly schemaVersion: number;
  readonly window: WindowGeometry;
  readonly lastActiveView: string;
  readonly quickCaptureShortcut: string;
  readonly closeToTray: boolean;
  readonly notifyOnInbox: boolean;
  readonly notifyHighPriorityOnly: boolean;
  readonly preferredEditorPath: string | null;
  readonly layout: LayoutPreferences;
  readonly shortcuts: Readonly<Record<string, string>>;
}

export interface SettingsPatch {
  readonly window?: WindowGeometry;
  readonly lastActiveView?: string;
  readonly quickCaptureShortcut?: string;
  readonly closeToTray?: boolean;
  readonly notifyOnInbox?: boolean;
  readonly notifyHighPriorityOnly?: boolean;
  readonly preferredEditorPath?: string | null;
  readonly layout?: LayoutPreferences;
  readonly shortcuts?: Readonly<Record<string, string>>;
}

export type SettingsLoadStatus =
  | "loaded"
  | "created_default"
  | "migrated_version"
  | "recovered_from_corruption";

export interface SettingsStatusReport {
  readonly status: SettingsLoadStatus;
  readonly warning: string | null;
  readonly preservedCorruptedPath: string | null;
}

export interface AppPathsDto {
  readonly configDir: string;
  readonly dataDir: string;
  readonly documentsDir: string;
  readonly templatesDir: string;
  readonly diagramsDir: string;
  readonly inboxDir: string;
  readonly backupsDir: string;
  readonly cacheDir: string;
  readonly logsDir: string;
  readonly tempDir: string;
  readonly databasePath: string;
  readonly settingsPath: string;
}

export interface DatabaseStatus {
  readonly path: string;
  readonly sqliteVersion: string;
  readonly coreSchemaVersion: number;
  readonly appliedMigrationsCount: number;
  readonly foreignKeysEnabled: boolean;
  readonly journalMode: string;
  readonly lastBackupPath: string | null;
}

export interface PersistenceStatus {
  readonly paths: AppPathsDto;
  readonly database: DatabaseStatus;
  readonly settingsStatus: SettingsStatusReport;
}

export type AppDirectoryTarget =
  | "data"
  | "config"
  | "documents"
  | "templates"
  | "diagrams"
  | "inbox"
  | "backups"
  | "cache"
  | "logs";

export type LineEnding = "lf" | "crlf";

export interface DocumentFileData {
  readonly path: string;
  readonly title: string;
  readonly content: string;
  readonly lineEnding: LineEnding;
  readonly hasBom: boolean;
  readonly fingerprint: string;
  readonly byteLen: number;
  readonly modifiedMs: number;
  readonly readOnly: boolean;
  readonly isLarge: boolean;
}

export interface PdfDocumentData {
  readonly path: string;
  readonly title: string;
  readonly dataUri: string;
  readonly fingerprint: string;
  readonly byteLen: number;
  readonly modifiedMs: number;
}

export interface SaveDocumentRequest {
  readonly path: string;
  readonly content: string;
  readonly lineEnding: LineEnding;
  readonly hasBom: boolean;
  readonly expectedFingerprint?: string | null;
  readonly overwriteConflict?: boolean;
}

export interface SavedDocumentMeta {
  readonly path: string;
  readonly title: string;
  readonly fingerprint: string;
  readonly byteLen: number;
  readonly modifiedMs: number;
  readonly lineEnding: LineEnding;
  readonly hasBom: boolean;
}

export interface DocumentStatusCheck {
  readonly exists: boolean;
  readonly fingerprint: string | null;
  readonly modifiedMs: number | null;
  readonly readOnly: boolean;
}

export interface RecentDocumentEntry {
  readonly path: string;
  readonly title: string;
  readonly lastOpenedAt: string;
  readonly openCount: number;
}

export interface WorkspaceTabRecord {
  readonly id: string;
  readonly path: string | null;
  readonly title: string;
  readonly mode: string;
  readonly sortOrder: number;
  readonly isActive: boolean;
  readonly pinned: boolean;
}

export interface RecoveryDraftRecord {
  readonly tabId: string;
  readonly path: string | null;
  readonly title: string;
  readonly content: string;
  readonly lineEnding: LineEnding;
  readonly hasBom: boolean;
  readonly updatedAt: string;
}

export interface StandaloneWindowRecord {
  readonly windowId: string;
  readonly docPath: string;
  readonly title: string;
  readonly x: number | null;
  readonly y: number | null;
  readonly width: number;
  readonly height: number;
  readonly alwaysOnTop: boolean;
  readonly mode: string;
}

export type ProjectStatus =
  "active" | "planned" | "paused" | "completed" | "archived";

export type ResourceKind = "file" | "directory" | "markdown" | "url" | "github";

export type TaskPriority = "low" | "normal" | "high";

export interface ProjectDirectoryEntry {
  readonly id: string;
  readonly projectId: string;
  readonly path: string;
  readonly label: string;
  readonly exists: boolean;
}

export interface ProjectRecord {
  readonly id: string;
  readonly name: string;
  readonly description: string;
  readonly color: string | null;
  readonly icon: string | null;
  readonly status: ProjectStatus;
  readonly pinned: boolean;
  readonly sortOrder: number;
  readonly primaryDir: string | null;
  readonly primaryDirExists: boolean;
  readonly ignoredDirs: readonly string[];
  readonly additionalDirs: readonly ProjectDirectoryEntry[];
  readonly createdAt: string;
  readonly updatedAt: string;
}

export interface ProjectResourceRecord {
  readonly id: string;
  readonly projectId: string;
  readonly kind: ResourceKind;
  readonly title: string;
  readonly target: string;
  readonly pinned: boolean;
  readonly sortOrder: number;
  readonly exists: boolean;
  readonly createdAt: string;
}

export interface ProjectTaskRecord {
  readonly id: string;
  readonly projectId: string;
  readonly title: string;
  readonly description: string;
  readonly completed: boolean;
  readonly priority: TaskPriority;
  readonly dueDate: string | null;
  readonly createdAt: string;
  readonly completedAt: string | null;
}

export interface ProjectActivityRecord {
  readonly id: string;
  readonly projectId: string;
  readonly eventType: string;
  readonly summary: string;
  readonly createdAt: string;
}

export interface FileTreeEntry {
  readonly name: string;
  readonly path: string;
  readonly isDir: boolean;
  readonly extension: string | null;
  readonly sizeBytes: number;
}

export type NoteColor = "default" | "amber" | "sage" | "sky" | "rose" | "slate";

export interface StickyNoteRecord {
  readonly id: string;
  readonly title: string;
  readonly content: string;
  readonly projectId: string | null;
  readonly color: NoteColor;
  readonly pinned: boolean;
  readonly archived: boolean;
  readonly isOpen: boolean;
  readonly x: number | null;
  readonly y: number | null;
  readonly width: number;
  readonly height: number;
  readonly alwaysOnTop: boolean;
  readonly createdAt: string;
  readonly updatedAt: string;
}

export interface AgentAttachmentRecord {
  readonly id: string;
  readonly outputId: string;
  readonly relativePath: string;
  readonly resolvedPath: string | null;
  readonly mimeKind: string;
  readonly sizeBytes: number;
  readonly missing: boolean;
}

export interface AgentOutputRecord {
  readonly id: string;
  readonly externalId: string | null;
  readonly source: string;
  readonly title: string;
  readonly summary: string;
  readonly projectId: string | null;
  readonly projectRef: string | null;
  readonly outputType: string;
  readonly sourceStatus: string;
  readonly priority: string;
  readonly tags: readonly string[];
  readonly documentPath: string | null;
  readonly bundleDir: string;
  readonly metadataJson: string;
  readonly isRead: boolean;
  readonly pinned: boolean;
  readonly archived: boolean;
  readonly actionRequired: boolean;
  readonly createdAt: string;
  readonly ingestedAt: string;
  readonly attachments: readonly AgentAttachmentRecord[];
}

export interface InboxFailureRecord {
  readonly id: string;
  readonly sourceName: string;
  readonly reason: string;
  readonly quarantinePath: string | null;
  readonly createdAt: string;
}

export interface ReconcileReport {
  readonly ingested: readonly AgentOutputRecord[];
  readonly duplicatesSkipped: number;
  readonly quarantined: number;
}

export interface DelimitedPreview {
  readonly delimiter: string;
  readonly headers: readonly string[];
  readonly rows: ReadonlyArray<readonly string[]>;
  readonly truncated: boolean;
}

export type SearchKind =
  "all" | "project" | "task" | "note" | "document" | "inbox" | "resource";

export interface SearchHit {
  readonly itemId: string;
  readonly kind: Exclude<SearchKind, "all">;
  readonly title: string;
  readonly subtitle: string;
  readonly excerpt: string;
  readonly projectId: string | null;
  readonly target: string | null;
  readonly score: number;
}

export interface SearchResponse {
  readonly query: string;
  readonly hits: readonly SearchHit[];
}

export interface SearchIndexStatus {
  readonly fts5Enabled: boolean;
  readonly totalItems: number;
  readonly countsByKind: Readonly<Record<string, number>>;
  readonly lastRebuiltAt: string | null;
}

export interface BackupExportSummary {
  readonly outputPath: string;
  readonly exportedAt: string;
  readonly projectCount: number;
  readonly taskCount: number;
  readonly noteCount: number;
  readonly appDocumentCount: number;
  readonly externalLinkedPaths: readonly string[];
}

export interface RestoreSummary {
  readonly bundlePath: string;
  readonly safetyBackupPath: string;
  readonly projectsImported: number;
  readonly tasksImported: number;
  readonly notesImported: number;
  readonly appDocumentsRestored: number;
  readonly externalLinkedPaths: readonly string[];
}

export interface MaintenanceSummary {
  readonly clearedCacheEntries: number;
  readonly prunedLogFiles: number;
  readonly indexedSearchItems: number;
}

export type DocumentWidthPreference = "narrow" | "standard" | "wide" | "full";

export interface TypesetTypographyPreferences {
  readonly fontFamily: string;
  readonly fontSize: number;
  readonly lineHeight: number;
}

export interface UiPreferences {
  readonly schemaVersion: number;
  readonly uiScale: number;
  readonly documentWidth: DocumentWidthPreference;
  readonly typesetTypography: TypesetTypographyPreferences;
}

export interface TypesetTypographyPatch {
  readonly fontFamily?: string;
  readonly fontSize?: number;
  readonly lineHeight?: number;
}

export interface UiPreferencesPatch {
  readonly uiScale?: number;
  readonly documentWidth?: DocumentWidthPreference;
  readonly typesetTypography?: TypesetTypographyPatch;
}

export interface UiPreferencesSnapshot {
  readonly preferences: UiPreferences;
  readonly importAvailable: boolean;
  readonly statusReport: SettingsStatusReport;
}
