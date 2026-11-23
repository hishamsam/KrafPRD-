import type { AppLanguage, GeneratedTask, TechStack } from "./types";

export type CodingAgentId = "claude" | "codex" | "gemini" | "opencode" | "cursor" | "aider";

export interface CodingAgentMeta {
  id: CodingAgentId;
  name: string;
  cliBinary: string;
  context7InstallCmd: string;
  supportsCli: boolean;
}

export const CODING_AGENTS: CodingAgentMeta[] = [
  {
    id: "claude",
    name: "Claude Code",
    cliBinary: "claude",
    context7InstallCmd: "claude mcp add context7 -- npx -y @upstash/context7-mcp",
    supportsCli: true,
  },
  {
    id: "codex",
    name: "Codex CLI",
    cliBinary: "codex",
    context7InstallCmd: "codex mcp add context7 -- npx -y @upstash/context7-mcp",
    supportsCli: true,
  },
  {
    id: "gemini",
    name: "Gemini CLI",
    cliBinary: "gemini",
    context7InstallCmd: "gemini mcp add context7 npx -y @upstash/context7-mcp",
    supportsCli: true,
  },
  {
    id: "opencode",
    name: "OpenCode",
    cliBinary: "opencode",
    context7InstallCmd: 'Add "context7": { "type": "local", "command": ["npx", "-y", "@upstash/context7-mcp"] } to opencode.json',
    supportsCli: true,
  },
  {
    id: "cursor",
    name: "Cursor / IDE Agent",
    cliBinary: "agent",
    context7InstallCmd: 'Add { "mcpServers": { "context7": { "command": "npx", "args": ["-y", "@upstash/context7-mcp"] } } } to .cursor/mcp.json',
    supportsCli: false,
  },
  {
    id: "aider",
    name: "Aider",
    cliBinary: "aider",
    context7InstallCmd: "Use --read or MCP bridge with npx -y @upstash/context7-mcp",
    supportsCli: true,
  },
];

export const CONTEXT7_MCP_JSON = JSON.stringify(
  {
    mcpServers: {
      context7: {
        command: "npx",
        args: ["-y", "@upstash/context7-mcp"],
      },
    },
  },
  null,
  2,
);

function stackSummary(techStack?: TechStack): string[] {
  if (!techStack) return [];
  return Object.entries(techStack)
    .filter(([, v]) => v && v !== "ai-pilih")
    .map(([k, v]) => `${k}: ${v}`);
}

function context7Block(techStack: TechStack | undefined, lang: AppLanguage): string {
  const libs = stackSummary(techStack);
  const libList = libs.length ? libs.join(", ") : "project dependencies";
  if (lang === "en") {
    return [
      "## Context7 Skill (Auto-Included)",
      `Before writing code, ALWAYS use the \`context7\` skill / MCP (\`resolve-library-id\` -> \`query-docs\`) to verify current APIs and best practices for: ${libList}.`,
      "use context7",
    ].join("\n");
  }
  return [
    "## Kemahiran Context7 (Dimasukkan Secara Automatik)",
    `Sebelum menulis kod, SENTIASA gunakan skill / MCP \`context7\` (\`resolve-library-id\` -> \`query-docs\`) untuk menyemak dokumentasi rasmi terkini bagi: ${libList}.`,
    "use context7",
  ].join("\n");
}

function shellEscapeDoubleQuotes(input: string): string {
  return input.replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\$/g, "\\$").replace(/`/g, "\\`");
}

export function buildTaskPrompt({
  task,
  featureName,
  planTitle,
  techStack,
  includeContext7,
  lang,
  origin,
}: {
  task: GeneratedTask;
  featureName?: string | null;
  planTitle?: string | null;
  techStack?: TechStack;
  includeContext7: boolean;
  lang: AppLanguage;
  origin?: string;
}): string {
  const libs = stackSummary(techStack);
  const lines = [
    lang === "en"
      ? `# Implement Task: ${task.title}`
      : `# Laksanakan Tugas: ${task.title}`,
    planTitle ? `${lang === "en" ? "Project" : "Projek"}: ${planTitle}` : null,
    featureName ? `${lang === "en" ? "Feature" : "Ciri"}: ${featureName}` : null,
    libs.length ? `Tech Stack: ${libs.join(" | ")}` : null,
    "",
    task.description ? `${lang === "en" ? "### Technical Scope" : "### Skop Teknikal"}\n${task.description}` : null,
    "",
    includeContext7 ? context7Block(techStack, lang) : null,
    origin
      ? `\n${
          lang === "en" ? "### Sync Task Status (Optional)" : "### Kemas Kini Status Tugas (Pilihan)"
        }\n- Mark in progress: \`curl -s -X PATCH ${origin}/api/plan/tasks/${task.id}/status -H "Content-Type: application/json" -d '{"status":"in_progress"}'\`\n- Mark done: \`curl -s -X PATCH ${origin}/api/plan/tasks/${task.id}/status -H "Content-Type: application/json" -d '{"status":"done"}'\``
      : null,
  ].filter((x) => x !== null);

  return lines.join("\n");
}

export function buildBatchPrompt({
  tasks,
  featureById,
  planTitle,
  techStack,
  includeContext7,
  lang,
}: {
  tasks: GeneratedTask[];
  featureById: Map<string, string>;
  planTitle?: string | null;
  techStack?: TechStack;
  includeContext7: boolean;
  lang: AppLanguage;
}): string {
  const libs = stackSummary(techStack);
  const active = tasks.filter((t) => t.status !== "done");
  const list = active.length ? active : tasks;

  return [
    `# SpecKraf Task Backlog — ${planTitle || "Project"}`,
    libs.length ? `Tech Stack: ${libs.join(" | ")}` : null,
    "",
    includeContext7 ? context7Block(techStack, lang) : null,
    "",
    lang === "en" ? "## Tasks to Implement" : "## Senarai Tugas Untuk Dilaksanakan",
    ...list.map((t, i) => {
      const feat = t.featureId ? featureById.get(t.featureId) : null;
      const statusTag = t.status === "in_progress" ? "[IN PROGRESS]" : t.status === "done" ? "[DONE]" : "[TODO]";
      return `${i + 1}. ${statusTag} **${t.title}**${feat ? ` (${feat})` : ""}${t.description ? `\n   ${t.description}` : ""}`;
    }),
  ]
    .filter((x) => x !== null)
    .join("\n");
}

export function buildTaskCliCommand({
  agentId,
  task,
  featureName,
  planTitle,
  techStack,
  includeContext7,
  lang,
  origin,
}: {
  agentId: CodingAgentId;
  task: GeneratedTask;
  featureName?: string | null;
  planTitle?: string | null;
  techStack?: TechStack;
  includeContext7: boolean;
  lang: AppLanguage;
  origin?: string;
}): string {
  const prompt = buildTaskPrompt({ task, featureName, planTitle, techStack, includeContext7, lang, origin });
  const escaped = shellEscapeDoubleQuotes(prompt);
  switch (agentId) {
    case "claude":
      return `claude "${escaped}"`;
    case "codex":
      return `codex "${escaped}"`;
    case "gemini":
      return `gemini -p "${escaped}"`;
    case "opencode":
      return `opencode run "${escaped}"`;
    case "aider":
      return `aider --message "${escaped}"`;
    case "cursor":
    default:
      return prompt;
  }
}

export function buildConnectedCliCommand({
  agentId,
  planId,
  origin,
  includeContext7,
}: {
  agentId: CodingAgentId;
  planId: string;
  origin: string;
  includeContext7: boolean;
}): string {
  const handoffUrl = `${origin}/api/plan/${planId}/agent-handoff?agent=${agentId}&context7=${includeContext7 ? "1" : "0"}`;
  const instruction = includeContext7
    ? `Follow the SpecKraf handoff from ${handoffUrl} using context7 MCP for all library docs and update each task status via the PATCH endpoints listed.`
    : `Follow the SpecKraf handoff from ${handoffUrl} and update each task status via the PATCH endpoints listed.`;

  switch (agentId) {
    case "claude":
      return `claude "$(curl -fsSL '${handoffUrl}')"`;
    case "codex":
      return `codex "$(curl -fsSL '${handoffUrl}')"`;
    case "gemini":
      return `gemini -p "$(curl -fsSL '${handoffUrl}')"`;
    case "opencode":
      return `opencode run "$(curl -fsSL '${handoffUrl}')"`;
    case "aider":
      return `aider --message "${instruction}"`;
    case "cursor":
    default:
      return `curl -fsSL '${handoffUrl}' -o SPECKRAF_TASKS.md`;
  }
}
