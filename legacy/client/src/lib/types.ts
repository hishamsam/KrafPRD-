export type AppLanguage = "ms" | "en";

export type ProviderProtocol = "openai" | "anthropic" | "gemini";

export interface ModelOption {
  id: string;
  label: string;
  tier: "flagship" | "fast" | "reasoning" | "local";
}

export interface ProviderPreset {
  id: string;
  name: string;
  protocol: ProviderProtocol;
  baseUrl: string;
  requiresKey: boolean;
  keyPlaceholder: string;
  docsUrl: string;
  models: ModelOption[];
}

export interface ByomConfig {
  useServerDefault: boolean;
  provider: string;
  protocol: ProviderProtocol;
  baseUrl: string;
  apiKey: string;
  model: string;
  prdModel: string;
  requiresKey: boolean;
}

export interface TestConnectionResult {
  ok: boolean;
  provider: string;
  model: string;
  protocol: ProviderProtocol;
  latencyMs: number;
  reply: string;
}

export type QuestionType = "text" | "single_choice" | "multi_choice";
export type QuestionCategory = "users" | "workflow" | "data" | "integrations" | "constraints";

export interface Question {
  id: string;
  category?: QuestionCategory;
  question: string;
  rationale?: string;
  type: QuestionType;
  options?: string[];
  required?: boolean;
}

export interface TechStack {
  frontend: string;
  backend: string;
  database: string;
  deployment: string;
}

export interface TechRecommendation extends TechStack {
  rationale: string;
}

export interface QuestionAnswers {
  questions: Question[];
  answers: Record<string, string | string[]>;
}

export interface Feature {
  id?: string;
  name: string;
  summary?: string;
}

export interface SubFeature extends Feature {
  parentName: string;
}

export interface Roadmap {
  title: string;
  features: Feature[];
  subFeatures: SubFeature[];
}

export interface GeneratedFeature {
  id: string;
  planId: string;
  parentId: string | null;
  name: string;
  summary: string | null;
}

export interface GeneratedTask {
  id: string;
  planId: string;
  featureId: string | null;
  title: string;
  description: string | null;
  status: string;
}

export interface DocumentVersion {
  id: string;
  planId: string;
  content: string;
  version: number;
  createdAt: string;
}

export interface Attachment {
  id: string;
  planId: string;
  fileName: string;
  mimeType?: string;
  sizeBytes: number;
  status: string;
  error?: string | null;
  committedAt?: string;
  text?: string;
}

export interface ChatMessage {
  id: string;
  planId: string;
  role: "user" | "assistant";
  content: { type: string; text: string }[];
  createdAt: string;
}

export interface Plan {
  id: string;
  idea: string;
  language: AppLanguage;
  title: string | null;
  step: number;
  status: string;
  techStack: TechStack;
  extras: string[];
  questionAnswers: QuestionAnswers;
  experience: string | null;
  budget: string | null;
  planType: string;
  prdAddonReserved: boolean;
  paywallSeen: boolean;
  roadmap: Roadmap | null;
  modelProvider?: string | null;
  modelName?: string | null;
  workspaceId: string | null;
  workspaceName: string | null;
  generatedPrd?: string | null;
  versions?: DocumentVersion[];
  createdAt: string;
  updatedAt: string;
}

export interface PlanPayload {
  plan: Plan;
  documents: DocumentVersion[];
  chatMessages: ChatMessage[];
  features: GeneratedFeature[];
  tasks: GeneratedTask[];
  attachments: Attachment[];
}

export interface GenerateJob {
  id: string;
  planId: string;
  status: "running" | "done" | "error";
  doneFeatures: number;
  totalFeatures: number;
  error: string | null;
  steps: { label: string; state: string }[];
}
