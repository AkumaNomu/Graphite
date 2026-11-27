/**
 * Lightweight app-level intent handoff so features can trigger cross-feature workflows
 * (such as opening a file in Documents) without importing another feature's internals.
 */
export type DocumentIntentAction = "new" | "open_dialog";

export interface DocumentDraftPayload {
  readonly title: string;
  readonly content: string;
}

export interface StudioArtifactHandoff {
  readonly kind:
    | "template_definition"
    | "diagram_spec"
    | "mermaid"
    | "visualization_spec"
    | "algorithm_config"
    | "trace";
  readonly rawText: string;
  readonly title: string;
}

function createWorkspaceIntentStore() {
  let pendingDocumentPath = $state<string | null>(null);
  let pendingDocumentAction = $state<DocumentIntentAction | null>(null);
  let pendingDraftPayload = $state<DocumentDraftPayload | null>(null);
  let pendingProjectId = $state<string | null>(null);
  let pendingStudioArtifact = $state<StudioArtifactHandoff | null>(null);

  return {
    get pendingDocumentPath() {
      return pendingDocumentPath;
    },
    get pendingDocumentAction() {
      return pendingDocumentAction;
    },
    get pendingDraftPayload() {
      return pendingDraftPayload;
    },
    get pendingProjectId() {
      return pendingProjectId;
    },
    get pendingStudioArtifact() {
      return pendingStudioArtifact;
    },
    requestOpenDocument(path: string): void {
      pendingDocumentPath = path;
    },
    consumeOpenDocument(): string | null {
      const next = pendingDocumentPath;
      pendingDocumentPath = null;
      return next;
    },
    requestDocumentAction(action: DocumentIntentAction): void {
      pendingDocumentAction = action;
    },
    consumeDocumentAction(): DocumentIntentAction | null {
      const next = pendingDocumentAction;
      pendingDocumentAction = null;
      return next;
    },
    requestNewDraftDocument(title: string, content: string): void {
      pendingDraftPayload = { title, content };
    },
    consumeDraftDocument(): DocumentDraftPayload | null {
      const next = pendingDraftPayload;
      pendingDraftPayload = null;
      return next;
    },
    requestSelectProject(projectId: string): void {
      pendingProjectId = projectId;
    },
    consumeSelectProject(): string | null {
      const next = pendingProjectId;
      pendingProjectId = null;
      return next;
    },
    requestOpenStudioArtifact(handoff: StudioArtifactHandoff): void {
      pendingStudioArtifact = handoff;
    },
    consumeStudioArtifact(): StudioArtifactHandoff | null {
      const next = pendingStudioArtifact;
      pendingStudioArtifact = null;
      return next;
    },
  };
}

export const workspaceIntent = createWorkspaceIntentStore();
