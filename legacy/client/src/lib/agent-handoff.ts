import type { AppLanguage, GeneratedTask, Roadmap, TechStack } from "./types";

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

function context7SetupLines(lang: AppLanguage): string[] {
  const header =
    lang === "en"
      ? "### If Context7 Is Not Yet Installed in Your Agent"
      : "### Jika Context7 Belum Terpasang di Ejen Anda";
  const intro =
    lang === "en"
      ? "First check whether `context7` tools (`resolve-library-id`, `query-docs`) are available in your agent. If NOT installed yet, install or configure `@upstash/context7-mcp` before writing code:"
      : "Semak dahulu sama ada alat `context7` (`resolve-library-id`, `query-docs`) sudah tersedia di ejen anda. Jika BELUM terpasang, pasang atau konfigurasikan `@upstash/context7-mcp` terlebih dahulu sebelum menulis kod:";

  const agentCmds = CODING_AGENTS.map((a) => `- ${a.name}: \`${a.context7InstallCmd}\``);

  return [
    header,
    intro,
    ...agentCmds,
    lang === "en" ? "- Universal MCP JSON (`.mcp.json` / `.cursor/mcp.json`):" : "- Konfigurasi MCP JSON Universal (`.mcp.json` / `.cursor/mcp.json`):",
    "```json",
    CONTEXT7_MCP_JSON,
    "```",
  ];
}

function context7Block(techStack: TechStack | undefined, lang: AppLanguage): string {
  const libs = stackSummary(techStack);
  const libList = libs.length ? libs.join(", ") : "project dependencies";
  if (lang === "en") {
    return [
      "## Context7 Skill (Auto-Included)",
      `Before writing code, ALWAYS use the \`context7\` skill / MCP (\`resolve-library-id\` -> \`query-docs\`) to verify current APIs and best practices for: ${libList}.`,
      "use context7",
      "",
      ...context7SetupLines(lang),
    ].join("\n");
  }
  return [
    "## Kemahiran Context7 (Dimasukkan Secara Automatik)",
    `Sebelum menulis kod, SENTIASA gunakan skill / MCP \`context7\` (\`resolve-library-id\` -> \`query-docs\`) untuk menyemak dokumentasi rasmi terkini bagi: ${libList}.`,
    "use context7",
    "",
    ...context7SetupLines(lang),
  ].join("\n");
}

function shellEscapeDoubleQuotes(input: string): string {
  return input.replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\$/g, "\\$").replace(/`/g, "\\`");
}

function escapeMermaidLabel(input: string): string {
  return String(input || "")
    .replace(/"/g, "'")
    .replace(/\s+/g, " ")
    .trim();
}

export function buildRoadmapMermaid(planTitle: string | null | undefined, roadmap: Roadmap | null | undefined): string {
  const feats = roadmap?.features ?? [];
  if (!feats.length) return "";
  const subsByParent = new Map<string, Roadmap["subFeatures"]>();
  for (const s of roadmap?.subFeatures ?? []) {
    const list = subsByParent.get(s.parentName) ?? [];
    list.push(s);
    subsByParent.set(s.parentName, list);
  }
  const lines = ["flowchart LR", `  ROOT["${escapeMermaidLabel(planTitle || roadmap?.title || "Product")}"]`];
  feats.forEach((f, idx) => {
    const fId = `F${idx + 1}`;
    lines.push(`  ${fId}["F${idx + 1}: ${escapeMermaidLabel(f.name)}"]`);
    lines.push(`  ROOT --> ${fId}`);
    (subsByParent.get(f.name) ?? []).forEach((s, sIdx) => {
      const sId = `${fId}_${sIdx + 1}`;
      lines.push(`  ${sId}["${escapeMermaidLabel(s.name)}"]`);
      lines.push(`  ${fId} --> ${sId}`);
    });
  });
  return lines.join("\n");
}

function extractMermaidBlocks(prdContent: string | null | undefined): string[] {
  if (!prdContent) return [];
  const matches = prdContent.match(/```mermaid\s*[\s\S]*?```/gi);
  return matches ? matches.slice(0, 4) : [];
}

export function buildTaskPrompt({
  task,
  featureName,
  planId,
  planTitle,
  techStack,
  prdContent,
  includeContext7 = true,
  lang,
  origin,
}: {
  task: GeneratedTask;
  featureName?: string | null;
  planId?: string;
  planTitle?: string | null;
  techStack?: TechStack;
  prdContent?: string | null;
  includeContext7?: boolean;
  lang: AppLanguage;
  origin?: string;
}): string {
  const libs = stackSummary(techStack);
  const mermaidBlocks = extractMermaidBlocks(prdContent);
  const lines = [
    lang === "en"
      ? `# Implement Task: ${task.title}`
      : `# Laksanakan Tugas: ${task.title}`,
    planTitle ? `${lang === "en" ? "Project" : "Projek"}: ${planTitle}` : null,
    featureName ? `${lang === "en" ? "Feature" : "Ciri"}: ${featureName}` : null,
    libs.length ? `Tech Stack: ${libs.join(" | ")}` : null,
    origin && planId
      ? `${lang === "en" ? "Full PRD & Handoff" : "Rujukan PRD Penuh"}: \`curl -fsSL ${origin}/api/plan/${planId}/agent-handoff${includeContext7 ? "?context7=1" : "?context7=0"}\``
      : null,
    "",
    task.description ? `${lang === "en" ? "### Technical Scope" : "### Skop Teknikal"}\n${task.description}` : null,
    mermaidBlocks.length
      ? `\n${lang === "en" ? "### System Diagrams (Mermaid from PRD)" : "### Gambar Rajah Sistem (Mermaid daripada PRD)"}\n${mermaidBlocks.join("\n\n")}`
      : null,
    "",
    includeContext7 ? context7Block(techStack, lang) : null,
    origin
      ? `\n${
          lang === "en"
            ? "### Live Web Board Sync (REQUIRED)"
            : "### Kemas Kini Automatik Papan Web (WAJIB)"
        }\n${
          lang === "en"
            ? "Run these commands as you work so the SpecKraf web board updates automatically:"
            : "Jalankan arahan berikut semasa memproses tugas ini supaya senarai tugas di halaman web SpecKraf dikemas kini secara automatik:"
        }\n- ${lang === "en" ? "Before starting work" : "Sebelum mula bekerja"}: \`curl -s -X PATCH ${origin}/api/plan/tasks/${task.id}/status -H "Content-Type: application/json" -d '{"status":"in_progress"}'\`\n- ${lang === "en" ? "After completing & verifying" : "Selepas selesai & disahkan"}: \`curl -s -X PATCH ${origin}/api/plan/tasks/${task.id}/status -H "Content-Type: application/json" -d '{"status":"done"}'\``
      : null,
  ].filter((x) => x !== null);

  return lines.join("\n");
}

export function buildBatchPrompt({
  tasks,
  featureById,
  planId,
  planTitle,
  techStack,
  roadmap,
  prdContent,
  includeContext7 = true,
  lang,
  origin,
}: {
  tasks: GeneratedTask[];
  featureById: Map<string, string>;
  planId?: string;
  planTitle?: string | null;
  techStack?: TechStack;
  roadmap?: Roadmap | null;
  prdContent?: string | null;
  includeContext7?: boolean;
  lang: AppLanguage;
  origin?: string;
}): string {
  const libs = stackSummary(techStack);
  const active = tasks.filter((t) => t.status !== "done");
  const list = active.length ? active : tasks;
  const blueprintMermaid = buildRoadmapMermaid(planTitle, roadmap);
  const prdMermaidBlocks = extractMermaidBlocks(prdContent);

  return [
    `# SpecKraf Task Backlog — ${planTitle || "Project"}`,
    libs.length ? `Tech Stack: ${libs.join(" | ")}` : null,
    origin && planId
      ? `${lang === "en" ? "Full PRD & Handoff" : "Rujukan PRD Penuh"}: \`curl -fsSL ${origin}/api/plan/${planId}/agent-handoff${includeContext7 ? "?context7=1" : "?context7=0"}\``
      : null,
    "",
    blueprintMermaid
      ? [
          lang === "en" ? "## Feature Blueprint (Mermaid)" : "## Pelan Ciri (Mermaid)",
          "```mermaid",
          blueprintMermaid,
          "```",
          "",
        ].join("\n")
      : null,
    prdMermaidBlocks.length
      ? [
          lang === "en" ? "## PRD Architecture, Flow & Data Diagrams (Mermaid)" : "## Gambar Rajah Seni Bina, Aliran & Data PRD (Mermaid)",
          prdMermaidBlocks.join("\n\n"),
          "",
        ].join("\n")
      : null,
    includeContext7 ? context7Block(techStack, lang) : null,
    origin
      ? [
          "",
          lang === "en"
            ? "## Live Web Board Sync (REQUIRED)"
            : "## Kemas Kini Automatik Papan Web (WAJIB)",
          lang === "en"
            ? "Update each task status in real time (`in_progress` when starting, `done` after verification) using the curl commands below:"
            : "Kemas kini status setiap tugas secara masa nyata (`in_progress` semasa mula, `done` selepas disahkan) menggunakan arahan curl di bawah:",
        ].join("\n")
      : null,
    "",
    lang === "en" ? "## Tasks to Implement" : "## Senarai Tugas Untuk Dilaksanakan",
    ...list.map((t, i) => {
      const feat = t.featureId ? featureById.get(t.featureId) : null;
      const statusTag = t.status === "in_progress" ? "[IN PROGRESS]" : t.status === "done" ? "[DONE]" : "[TODO]";
      return [
        `${i + 1}. ${statusTag} **${t.title}**${feat ? ` (${feat})` : ""}`,
        t.description ? `   ${t.description}` : null,
        origin
          ? `   - Start: \`curl -s -X PATCH ${origin}/api/plan/tasks/${t.id}/status -H "Content-Type: application/json" -d '{"status":"in_progress"}'\` | Done: \`curl -s -X PATCH ${origin}/api/plan/tasks/${t.id}/status -H "Content-Type: application/json" -d '{"status":"done"}'\``
          : null,
      ]
        .filter(Boolean)
        .join("\n");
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
  planId,
  origin,
  includeContext7 = true,
}: {
  planId: string;
  origin: string;
  includeContext7?: boolean;
}): string {
  const handoffUrl = `${origin}/api/plan/${planId}/agent-handoff${includeContext7 ? "?context7=1" : "?context7=0"}`;
  return `curl -fsSL '${handoffUrl}'`;
}
