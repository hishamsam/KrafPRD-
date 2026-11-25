/**
 * Bilingual (Bahasa Melayu Malaysia & English) server-side prompt builders for the full SpecKraf workflow.
 */

const isEn = (l) => l === "en";

function techLine(techStack = {}, language = "ms") {
  const entries = Object.entries(techStack).filter(([, v]) => v && v !== "ai-pilih");
  if (!entries.length) {
    return isEn(language)
      ? "Let the AI recommend the most suitable pragmatic modern stack based on the software requirements."
      : "Cadangkan timbunan teknologi moden yang paling praktikal berdasarkan keperluan sebenar perisian.";
  }
  return entries.map(([k, v]) => `- ${k}: ${v}`).join("\n");
}

function qaBlock(questionAnswers = {}, language = "ms") {
  const { questions = [], answers = {} } = questionAnswers;
  const rows = questions
    .map((q) => {
      const a = answers[q.id];
      if (a === undefined || a === null || a === "__skipped" || (Array.isArray(a) && (!a.length || a.includes("__skipped")))) {
        return null;
      }
      const formatted = Array.isArray(a)
        ? a.map((v) => (v.startsWith("__custom:") ? v.slice(9) : v)).join(", ")
        : String(a).startsWith("__custom:")
          ? String(a).slice(9)
          : String(a);
      if (!formatted.trim()) return null;
      return `- [${q.category || "general"}] ${q.question} => ${formatted}`;
    })
    .filter(Boolean);
  return rows.length ? rows.join("\n") : isEn(language) ? "(none answered yet)" : "(tiada jawapan lagi)";
}

function attachmentsBlock(attachmentsList = [], language = "ms") {
  if (!attachmentsList?.length) {
    return isEn(language) ? "(none)" : "(tiada)";
  }
  let remaining = 6000;
  const parts = [];
  for (const att of attachmentsList) {
    if (!att?.text || remaining <= 0) continue;
    const slice = String(att.text).slice(0, remaining);
    remaining -= slice.length;
    parts.push(`### ${att.fileName}\n${slice}`);
  }
  return parts.length ? parts.join("\n\n") : isEn(language) ? "(none)" : "(tiada)";
}

function roadmapText(roadmap) {
  if (!roadmap?.features?.length) return "(belum disusun)";
  const byParent = new Map();
  for (const s of roadmap.subFeatures || []) {
    if (!byParent.has(s.parentName)) byParent.set(s.parentName, []);
    byParent.get(s.parentName).push(s);
  }
  return roadmap.features
    .map((f, idx) => {
      const fCode = `F${idx + 1}`;
      const subs = (byParent.get(f.name) || [])
        .map((s, sIdx) => `    - ${fCode}.${sIdx + 1} ${s.name}: ${s.summary || ""}`)
        .join("\n");
      return `- ${fCode} ${f.name}: ${f.summary || ""}${subs ? `\n${subs}` : ""}`;
    })
    .join("\n");
}

/** 1. Context-aware clarifying discovery questions (5-6 questions), mirrors POST /api/plan/questions. */
export function questionsPrompt(plan, attachmentsList = []) {
  const en = isEn(plan.language);
  const system = en
    ? `You are a Principal Product Analyst & Solutions Architect.
Analyze the user's software idea and reference notes, silently classify the software archetype (e.g. B2B SaaS, Internal Ops/Clinic/POS, Mobile App, Marketplace, Developer/CLI Tool, AI Workflow), and generate 5 to 6 sharp, non-overlapping discovery questions that directly resolve the most critical ambiguities needed to design the architecture, feature tree, and PRD.

Respond ONLY with valid JSON (no markdown fences, no commentary):
{"questions":[{"id":"kebab-case","category":"users|workflow|data|integrations|constraints","question":"concise question","rationale":"1 short sentence explaining why this answer shapes the software design/PRD","type":"text|single_choice|multi_choice","options":["..."],"required":false}]}

Rules:
- Output language MUST be English.
- "text" questions do not need options. "single_choice" and "multi_choice" MUST include 2 to 5 concrete, domain-specific options (avoid generic filler options).
- "id" must be unique kebab-case.
- Cover distinct dimensions relevant to THIS specific software:
  - "users": target personas, single-user vs multi-role/RBAC, multi-tenancy
  - "workflow": core domain rules, state transitions, approval/booking/calculation logic
  - "data": data sensitivity/compliance (PDPA/audit trail), reporting/exports, offline vs real-time sync
  - "integrations": external APIs (WhatsApp, SMS, payment gateways, webhooks, hardware/barcode)
  - "constraints": target platform, expected scale, MVP boundary
- NEVER ask about things already explicitly stated in the idea, attachments, or chosen tech stack.`
    : `Anda ialah penganalisis produk prinsipal dan arkitek penyelesaian perisian.
Analisis idea perisian dan nota rujukan pengguna, kenal pasti jenis perisian secara dalaman (contoh: SaaS B2B, Sistem Operasi Dalaman/Klinik/POS, Aplikasi Mudah Alih, Pasaran/E-Dagang, Alat Pembangun/CLI, atau Aliran Kerja AI), dan hasilkan 5 hingga 6 soalan penemuan yang tajam, tidak bertindih, dan benar-benar penting untuk menentukan seni bina, peta ciri, serta dokumen PRD.

Balas HANYA JSON yang sah (tanpa penjelasan atau teks tambahan):
{"questions":[{"id":"kebab-case","category":"users|workflow|data|integrations|constraints","question":"teks soalan ringkas","rationale":"1 ayat pendek menerangkan bagaimana jawapan ini mempengaruhi reka bentuk perisian/PRD","type":"text|single_choice|multi_choice","options":["..."],"required":false}]}

Peraturan:
- Bahasa output MESTI Bahasa Melayu Malaysia yang kemas, tepat, dan profesional (elakkan Bahasa Indonesia seperti "kamu", "maksimal", "klarifikasi", "fitur").
- Jenis "text" tidak perlukan options. Jenis "single_choice" dan "multi_choice" WAJIB ada 2 hingga 5 pilihan yang khusus mengikut konteks domain aplikasi ini.
- "id" mestilah unik dalam format kebab-case.
- Rangkumi dimensi yang benar-benar relevan dengan perisian ini:
  - "users": pengguna sasaran, pengguna tunggal vs berbilang peranan/RBAC, berbilang cawangan/penyewa
  - "workflow": peraturan perniagaan teras, aliran kelulusan/tempahan/pengiraan khusus
  - "data": pematuhan & sensitiviti data (PDPA/jejak audit), eksport PDF/laporan, keperluan luar talian atau masa nyata
  - "integrations": integrasi pihak ketiga (WhatsApp, SMS, gerbang pembayaran, webhook, pengimbas kod bar)
  - "constraints": platform sasaran, skala pengguna, sempadan MVP fasa pertama
- JANGAN tanya perkara yang sudah dinyatakan dengan jelas dalam idea, lampiran, atau timbunan teknologi.`;

  const hasStack = Object.values(plan.techStack || {}).some((v) => v && v !== "ai-pilih");
  const user = en
    ? `PRODUCT IDEA:\n${plan.idea}\n\n${hasStack ? `CHOSEN TECH STACK:\n${techLine(plan.techStack, plan.language)}\n\n` : ""}ATTACHMENTS / REFERENCE NOTES:\n${attachmentsBlock(attachmentsList, plan.language)}`
    : `IDEA PRODUK:\n${plan.idea}\n\n${hasStack ? `TIMBUNAN TEKNOLOGI DIPILIH:\n${techLine(plan.techStack, plan.language)}\n\n` : ""}LAMPIRAN / NOTA RUJUKAN:\n${attachmentsBlock(attachmentsList, plan.language)}`;

  return [
    { role: "system", content: system },
    { role: "user", content: user },
  ];
}

/** 1b. AI tech stack recommendation informed by idea + discovery answers. */
export function recommendTechPrompt(plan, attachmentsList = []) {
  const en = isEn(plan.language);
  const system = en
    ? `You are a Pragmatic Software Architect.
Based on the product idea, discovery answers, and reference notes, recommend the most suitable modern tech stack.
Respond ONLY with valid JSON:
{"frontend":"...","backend":"...","database":"...","deployment":"...","rationale":"2-3 concise sentences explaining why this stack fits the product requirements."}
Rules:
- Use clear canonical technology names (e.g. "Next.js", "React (Vite)", "Flutter", "Node.js (Express / Fastify)", "Python (FastAPI / Django)", "Supabase (BaaS)", "PostgreSQL", "SQLite", "Vercel", "Railway", "Docker / Kubernetes").
- If a layer is not applicable (e.g. pure CLI tool with no frontend), put "None (CLI)".
- Output language for rationale MUST be English.`
    : `Anda ialah Arkitek Perisian yang pragmatik.
Berdasarkan idea produk, jawapan penemuan, dan nota rujukan, cadangkan timbunan teknologi moden yang paling sesuai.
Balas HANYA JSON yang sah:
{"frontend":"...","backend":"...","database":"...","deployment":"...","rationale":"2-3 ayat ringkas menerangkan sebab pilihan timbunan ini sesuai dengan keperluan aplikasi."}
Peraturan:
- Guna nama teknologi yang jelas dan standard (contoh: "Next.js", "React (Vite)", "Flutter", "Node.js (Express / Fastify)", "Python (FastAPI / Django)", "Supabase (BaaS)", "PostgreSQL", "SQLite", "Vercel", "Railway", "Docker / Kubernetes").
- Jika sesuatu lapisan tidak diperlukan (contoh: alat CLI tanpa antaramuka web), nyatakan "Tiada (CLI)".
- Bahasa bagi "rationale" MESTI Bahasa Melayu Malaysia yang profesional.`;

  const user = en
    ? `IDEA:\n${plan.idea}\n\nDISCOVERY ANSWERS:\n${qaBlock(plan.questionAnswers, plan.language)}\n\nATTACHMENTS:\n${attachmentsBlock(attachmentsList, plan.language)}`
    : `IDEA PRODUK:\n${plan.idea}\n\nJAWAPAN PENEMUAN:\n${qaBlock(plan.questionAnswers, plan.language)}\n\nLAMPIRAN:\n${attachmentsBlock(attachmentsList, plan.language)}`;

  return [
    { role: "system", content: system },
    { role: "user", content: user },
  ];
}

/** 2. Roadmap: structured feature tree (features + sub-features), mirrors POST /api/plan/roadmap/generate. */
export function roadmapPrompt(plan, attachmentsList = []) {
  const en = isEn(plan.language);
  const system = en
    ? `You are a Senior Product Manager. Design a clean, realistic MVP feature blueprint (Features -> Sub-features) derived directly from the product idea, discovery answers, and technical constraints.
Respond ONLY with valid JSON:
{"title":"Concise product title","features":[{"name":"Feature Name","summary":"1 clear sentence explaining value & scope"}],"subFeatures":[{"name":"Sub-feature Name","summary":"1 clear sentence describing concrete capability","parentName":"Exact Feature Name"}]}
Rules:
- 4 to 7 core features, each with 2 to 4 concrete sub-features.
- Every "parentName" in subFeatures MUST match one of features[].name character-for-character.
- Group capabilities logically (core user workflows, data/records, integrations/notifications, access/settings when needed).
- Avoid vague filler items; every feature and sub-feature must be directly implementable.
- Output language MUST be English.`
    : `Anda ialah Pengurus Produk Kanan. Susun pelan induk ciri MVP (Ciri Utama -> Sub-ciri) yang teratur, praktikal, dan sejajar dengan idea produk, jawapan penemuan, serta kekangan teknikal.
Balas HANYA JSON yang sah:
{"title":"Tajuk produk yang ringkas dan jelas","features":[{"name":"Nama Ciri Utama","summary":"1 ayat jelas menerangkan skop dan nilai ciri"}],"subFeatures":[{"name":"Nama Sub-ciri","summary":"1 ayat jelas menerangkan keupayaan khusus","parentName":"Nama Ciri Utama Tepat"}]}
Peraturan:
- 4 hingga 7 ciri utama, setiap ciri mempunyai 2 hingga 4 sub-ciri yang konkrit.
- Setiap "parentName" dalam subFeatures MESTI sepadan tepat huruf demi huruf dengan salah satu features[].name.
- Susun mengikut domain sebenar aplikasi (aliran kerja teras, pengurusan rekod/data, integrasi/notifikasi, kawalan akses/tetapan jika relevan).
- Elakkan item umum yang kabur; setiap ciri mestilah boleh dilaksanakan terus oleh pembangun.
- Bahasa output MESTI Bahasa Melayu Malaysia yang kemas dan profesional (elakkan Bahasa Indonesia).`;

  const user = en
    ? `IDEA:\n${plan.idea}\n\nTECH STACK:\n${techLine(plan.techStack, plan.language)}\n\nDISCOVERY ANSWERS:\n${qaBlock(plan.questionAnswers, plan.language)}\n\nATTACHMENTS:\n${attachmentsBlock(attachmentsList, plan.language)}`
    : `IDEA PRODUK:\n${plan.idea}\n\nTIMBUNAN TEKNOLOGI:\n${techLine(plan.techStack, plan.language)}\n\nJAWAPAN PENEMUAN:\n${qaBlock(plan.questionAnswers, plan.language)}\n\nLAMPIRAN:\n${attachmentsBlock(attachmentsList, plan.language)}`;

  return [
    { role: "system", content: system },
    { role: "user", content: user },
  ];
}

/** 3. Structured, anti-hallucination PRD markdown document aligned with TEMPLATE_PRD.md, mirrors POST /api/plan/generate (streamed). */
export function prdPrompt(plan, attachmentsList = []) {
  const en = isEn(plan.language);
  const today = new Date().toISOString().slice(0, 10);
  const relatedInputs = [
    en ? "Product Idea" : "Idea Produk",
    en ? "Discovery Answers" : "Jawapan Penemuan",
    en ? "Approved Feature Blueprint" : "Peta Ciri Diluluskan",
    ...(attachmentsList?.length ? attachmentsList.map((a) => a.fileName).filter(Boolean) : []),
  ].join(", ");

  const system = en
    ? `You are a Principal Product Manager and Software Architect. Write a complete, implementation-ready Product Requirements Document (PRD) in Markdown based strictly on the provided inputs.
Language rule: Output language MUST be clear, formal English.

CRITICAL RULES:
1. **Zero Fabrication**: NEVER invent business decisions, brand names, pricing, payment methods, policies, SLAs, or timelines that are not stated in the inputs. Put all undecided items in **Section 12 (Open Questions / TBD)**.
2. **Explicit Technical Assumptions**: When making reasonable engineering/technical assumptions (e.g. hosting tier, responsive approach, offline handling), place them in **Section 5 (Assumptions & Constraints)** and clearly label them as \`[Assumption]\`.
3. **Full Blueprint Traceability**: Map EVERY Core Feature (F1, F2...) and Sub-feature (F1.1, F1.2...) from the Approved Feature Blueprint into **Section 6 (Functional Requirements)** and **Section 8 (Data Model)**.
4. **Unique Requirement IDs & Priority**:
   - Every functional requirement MUST have a unique \`PREFIX-N\` ID (3-4 uppercase module letters + number, e.g., \`AUTH-1\`, \`ORD-2\`, \`RPT-1\`).
   - Priority MUST be strictly one of: \`**Must-Have**\` (MVP core), \`**Important**\` (MVP if feasible / strongly expected), or \`**Phase 2**\` (post-MVP).
   - Deferred / "later" features belong in **Section 11 (Proposed / Phase 2 Features)**, not as MVP items in Section 6.
5. **Mermaid Diagrams for AI Agents & Engineers**:
   - Include clean, valid \`\`\`mermaid\`\`\` code blocks so AI coding agents can immediately parse system architecture, flows, and data relations:
     - In **Section 1 (Product Overview)** (at the end of the section): add a System Architecture & Module Flow \`\`\`mermaid\`\`\` diagram (\`flowchart LR\` or \`flowchart TD\`) showing users/actors, core modules, API/backend, database, and external integrations.
     - In **Section 7 (Key User Flows)**: include at least one \`\`\`mermaid\`\`\` \`sequenceDiagram\` or \`flowchart TD\` visualizing the main end-to-end transaction & state transitions.
     - In **Section 8 (Data Model)**: include a \`\`\`mermaid\`\`\` \`erDiagram\` above the table showing all core \`snake_case\` entities and their relationships (\`||--o{\`, \`||--||\`, etc.).
   - Mermaid syntax rules: wrap labels containing spaces, parentheses, or special characters in double quotes (e.g. \`API["API Server (Express)"]\`), use clean alphanumeric node IDs, and ensure zero syntax errors.
6. **Clean Markdown Output**:
   - Output pure Markdown ONLY. Do NOT wrap the document in \`\`\`markdown fences (only use \`\`\`mermaid fences for diagrams).
   - Do NOT leave any \`{{PLACEHOLDER}}\` tokens or HTML comments (\`<!-- ... -->\`).
   - First document version is always \`v0.1\` (Initial Draft).

REQUIRED DOCUMENT STRUCTURE (follow exact heading levels so the outline & renderer work cleanly):

# <Concise Product Name>

**STATUS: INITIAL DRAFT**

| **Field** | **Details** |
| --- | --- |
| **Product Name** | <Full Product Name> |
| **Document Version** | v0.1 |
| **Prepared by** | SpecKraf AI |
| **Date** | ${today} |
| **Tech Stack** | <Brief summary of selected/recommended stack> |
| **Related Inputs** | ${relatedInputs} |

---

## 1. Product Overview
- Write 2 crisp paragraphs:
  - Paragraph 1: current business/user problem, manual processes, existing tools, and pain points.
  - Paragraph 2: the proposed solution — system type, core panels/modules, lifecycle covered, and overarching goal.
- Immediately below, include a high-level System Architecture \`\`\`mermaid\`\`\` diagram (\`flowchart LR\`) mapping actors, core modules, backend/API, database, and any integrations for AI agent clarity.

## 2. Goals & Objectives
- 4 to 6 bullets focused on measurable business outcomes (not feature lists), e.g., "Centralize...", "Reduce...", "Provide visibility into...".

## 3. Users & Roles
- One bullet per role using format: \`- **Role Name :** summary of permissions and primary activities.\`
- For single-user/local apps, clearly describe the single operator/owner role instead of inventing enterprise RBAC roles.

## 4. Scope
### 4.1 In Scope (MVP)
- Concise bullets grouping MVP capabilities (high-level summary; details are in Section 6).
### 4.2 Out of Scope / Phase 2
- Briefly list deferred features and reference Section 11. If none were deferred, write: "No features have been deferred at this stage."

## 5. Assumptions & Constraints
- Bullets covering technology choices (database, hosting, service tiers), design approach (e.g., Mobile-First), intentional manual processes, third-party dependencies, and potential extra costs. Explicitly label developer assumptions with \`[Assumption]\`.

## 6. Functional Requirements
- Group by actor & module as \`### 6.1 Actor — Module Name\`, \`### 6.2 ...\`, mapping every Feature (F#) and Sub-feature (F#.#) from the Approved Feature Blueprint.
- Each sub-section MUST contain a table in this exact format:

| **ID** | **Functional Requirement** | **Priority** |
| --- | --- | --- |
| **PREFIX-1** | <Capability sentence, e.g., "Admin can...", "System displays..."> | **Must-Have** |

- Immediately below each module table, add a concise bullet list of **Business Rules & Acceptance Criteria** (validation rules, edge cases, error handling, testable assertions) so engineers and AI coding agents can implement it unambiguously.

## 7. Key User Flows
- Create 3 to 5 key flows as \`### 7.1 Flow Name\`, \`### 7.2 ...\`.
- Numbered steps from the user's perspective, including system state transitions in quotes (e.g., status \`"Pending Payment"\`). Cover the main happy path and key exception flows (e.g., cancellation, validation/payment failure).
- Include at least one \`\`\`mermaid\`\`\` \`sequenceDiagram\` or \`flowchart TD\` visualizing the primary end-to-end flow and state transitions.

## 8. Data Model (High-Level)
- First, include a \`\`\`mermaid\`\`\` \`erDiagram\` showing all core \`snake_case\` entities and their relationships.
- Then provide a table of core entities implied by Section 6 using \`snake_case\` field names. Any fields belonging to Phase 2 features MUST be written in \`[square_brackets]\`:

| **Entity** | **Key Fields** | **Description** |
| --- | --- | --- |
| **entity_name** | \`id\`, \`...\`, \`[phase2_field]\` | Purpose and key relationships/states |

**Note:** fields in \`[square brackets]\` belong to proposed/Phase 2 features (Section 11).

## 9. Non-Functional Requirements
- Bullets with pattern \`- **Aspect :** explanation.\`
- Cover only aspects relevant to this project (e.g., Responsiveness / Mobile, Security & Access Control, Scalability, Connection Resilience, Data Privacy / Compliance, Performance).

## 10. Third-Party Integrations
- Table of all external services mentioned in the inputs (mark Phase 2 services as "Phase 2"). If standalone, write one sentence stating the system operates standalone without external integrations.

| **Service** | **Purpose** | **Notes** |
| --- | --- | --- |

## 11. Proposed Features / Phase 2
- Bullets for features discussed or helpful later but excluded from MVP: \`- **Feature Name.** Concise explanation of value, workflow, and link to MVP.\`
- If none, write: "No Phase 2 proposals yet."

## 12. Open Questions / TBD
- VERY IMPORTANT: List every undecided detail from the inputs (brand name, pricing, policies, timeline, payment provider, specific quotas, etc.) as concise bullets so no assumptions are treated as agreed facts.

## 13. Glossary
- Domain-specific or technical terms appearing in the document using format: \`- **Term :** concise definition.\`

---

*This document is an initial draft and is subject to refinement through further review.*`
    : `Anda ialah Pengurus Produk Prinsipal dan Arkitek Perisian. Tulis Dokumen Keperluan Produk (PRD) yang lengkap, tersusun, dan sedia dilaksanakan oleh pasukan pembangun serta ejen pengekodan AI berdasarkan input yang diberikan sahaja.
Peraturan bahasa: Bahasa output MESTI Bahasa Melayu Malaysia yang formal, tepat, dan mudah difahami (elakkan istilah Indonesia seperti "kamu", "kebutuhan", "fitur", "tanggal", "dokumen terkait"; gunakan "anda", "keperluan", "ciri", "tarikh", "dokumen berkaitan").

PERATURAN PENTING:
1. **Dilarang Mengarang Maklumat**: JANGAN reka keputusan perniagaan, nama jenama, harga, kaedah pembayaran, polisi, SLA, atau garis masa yang tidak dinyatakan dalam input. Masukkan semua perkara yang belum diputuskan ke dalam **Bab 12 (Soalan Terbuka / TBD)** — jangan diisi dengan andaian seolah-olah sudah dipersetujui.
2. **Andaian Teknikal Secara Telus**: Jika perlu membuat andaian teknikal yang munasabah (cth. pangkalan data, pengehosan, pendekatan reka bentuk), letakkan di **Bab 5 (Andaian & Batasan)** dan tandakan dengan jelas sebagai \`[Andaian Teknikal]\`.
3. **Keselarasan Penuh Peta Ciri**: Petakan SETIAP Ciri Utama (F1, F2...) dan Sub-ciri (F1.1, F1.2...) daripada Peta Ciri Diluluskan ke dalam **Bab 6 (Keperluan Fungsian)** dan **Bab 8 (Model Data)**.
4. **ID Keperluan Unik & Tahap Keutamaan**:
   - Setiap keperluan fungsian WAJIB mempunyai ID unik berformat \`PREFIX-N\` (singkatan modul 3–4 huruf besar + nombor, contoh: \`AUTH-1\`, \`TRX-2\`, \`RPT-1\`).
   - Keutamaan hanya boleh salah satu daripada: \`**Wajib**\` (teras MVP, mesti ada), \`**Penting**\` (MVP jika sempat / sangat diharapkan), atau \`**Fasa 2**\` (di luar MVP, untuk fasa lanjutan).
   - Ciri yang ditangguhkan ("nanti dahulu") masuk ke **Bab 11 (Ciri Usulan / Fasa Lanjutan)**, bukan sebagai item MVP di Bab 6.
5. **Gambar Rajah Mermaid untuk Ejen AI & Pembangun**:
   - Sertakan blok kod \`\`\`mermaid\`\`\` yang sah dan kemas supaya ejen pengekodan AI serta pembangun memahami seni bina sistem, aliran kerja, dan hubungan data dengan pantas:
     - Di **Bab 1 (Ringkasan Produk)** (pada akhir bab): tambah satu gambar rajah Seni Bina & Aliran Modul \`\`\`mermaid\`\`\` (\`flowchart LR\` atau \`flowchart TD\`) yang memaparkan aktor/pengguna, modul utama, API/backend, pangkalan data, dan integrasi luaran.
     - Di **Bab 7 (Aliran Pengguna Utama)**: sertakan sekurang-kurangnya satu \`\`\`mermaid\`\`\` (\`sequenceDiagram\` atau \`flowchart TD\`) bagi aliran transaksi utama serta peralihan status sistem.
     - Di **Bab 8 (Model Data)**: sertakan satu \`\`\`mermaid\`\`\` \`erDiagram\` di atas jadual entiti untuk memetakan semua entiti \`snake_case\` utama dan hubungannya (\`||--o{\`, \`||--||\`, dsb.).
   - Peraturan sintaks Mermaid: balut label yang mengandungi ruang, kurungan, atau aksara khas dalam tanda petik berganda (cth. \`API["Pelayan API (Express)"]\`), guna ID nod alfanumerik yang ringkas, dan pastikan sintaks sah.
6. **Output Markdown Bersih**:
   - Output MESTI dokumen Markdown lengkap sahaja tanpa membungkus keseluruhan dokumen dalam blok \`\`\`markdown (hanya guna blok \`\`\`mermaid untuk gambar rajah).
   - JANGAN tinggalkan sebarang placeholder \`{{...}}\` atau komen HTML \`<!-- ... -->\`.
   - Versi dokumen pertama sentiasa \`v0.1\` (Draf Sementara).

STRUKTUR DOKUMEN WAJIB (patuhi aras tajuk \`#\`, \`##\`, \`###\` di bawah supaya navigasi Kandungan dan paparan berfungsi dengan tepat):

# <Nama Produk Ringkas>

**STATUS: DRAF SEMENTARA**

| **Perkara** | **Butiran** |
| --- | --- |
| **Nama Produk** | <Nama Produk Lengkap> |
| **Versi Dokumen** | v0.1 |
| **Disusun oleh** | SpecKraf AI |
| **Tarikh** | ${today} |
| **Timbunan Teknologi** | <Ringkasan timbunan teknologi yang dipilih/dicadangkan> |
| **Dokumen Berkaitan** | ${relatedInputs} |

---

## 1. Ringkasan Produk (Overview)
- Tulis 2 perenggan yang padat:
  - Perenggan 1: masalah/keadaan semasa yang melatarbelakangi (proses manual, alat sedia ada, kekangan/kesukaran pengguna).
  - Perenggan 2: penyelesaian yang akan dibina — jenis sistem, panel/modul utama, kitaran kerja yang ditangani, dan matlamat utama.
- Di bawah perenggan tersebut, sertakan satu gambar rajah Seni Bina Sistem \`\`\`mermaid\`\`\` (\`flowchart LR\`) yang memaparkan aktor, modul utama, backend/API, pangkalan data, dan integrasi untuk rujukan pantas ejen AI.

## 2. Tujuan & Sasaran (Goals)
- 4 hingga 6 titik tumpu (*bullet*) yang memfokuskan hasil perniagaan (*business outcome*), bukan senarai ciri. Contoh pola: "Memusatkan...", "Mengurangkan...", "Menyediakan data untuk...", "Memberikan ketelusan...".

## 3. Pengguna & Peranan (Users & Roles)
- Satu *bullet* bagi setiap peranan menggunakan format: \`- **Nama Peranan :** ringkasan hak akses dan aktiviti utama peranan tersebut.\`
- Bagi aplikasi pengguna tunggal/tempatan, nyatakan peranan pengendali tunggal secara tepat tanpa mereka-reka peranan perusahaan yang tidak diperlukan.

## 4. Skop Projek (Scope)
### 4.1 Termasuk (MVP)
- *Bullet* ringkas mengikut kelompok ciri yang MASUK MVP (ringkasan aras tinggi; perincian penuh di Bab 6).
### 4.2 Di Luar Skop Awal / Fasa Lanjutan
- Nyatakan secara ringkas ciri yang ditangguhkan dan rujuk ke Bab 11. Jika tiada, tulis: "Belum ada ciri yang ditangguhkan pada peringkat ini."

## 5. Andaian & Batasan (Assumptions & Constraints)
- *Bullet* meliputi pilihan teknologi (pangkalan data, pengehosan, peringkat perkhidmatan), pendekatan reka bentuk (cth. *Mobile-First* / Responsif), proses manual yang disengajakan, kebergantungan pihak ketiga, serta potensi kos tambahan. Tandakan dengan jelas item yang merupakan \`[Andaian Teknikal]\`.

## 6. Keperluan Fungsian (Functional Requirements)
- Kelompokkan mengikut aktor/modul sebagai sub-bab \`### 6.1 Aktor — Nama Modul\`, \`### 6.2 ...\`, yang memetakan setiap Ciri Utama (F#) dan Sub-ciri (F#.#) daripada Peta Ciri Diluluskan.
- Setiap sub-bab WAJIB mengandungi jadual berformat TEPAT seperti berikut:

| **ID** | **Keperluan Fungsional** | **Keutamaan** |
| --- | --- | --- |
| **PREFIX-1** | <Ayat keupayaan: "Admin dapat...", "Sistem memaparkan...", "Pengguna memuat naik..."> | **Wajib** |

- Di bawah setiap jadual modul, sertakan senarai ringkas **Peraturan Perniagaan & Kriteria Penerimaan** (pengesahan input, kes terpinggir, pengendalian ralat, dan semakan boleh uji) supaya pembangun serta ejen pengekodan AI dapat melaksanakannya tanpa kekaburan.

## 7. Aliran Pengguna Utama (Key User Flows)
- Bina 3 hingga 5 aliran terpenting sebagai sub-bab \`### 7.1 Nama Aliran\`, \`### 7.2 ...\`.
- Setiap aliran menggunakan langkah bernombor dari sudut pandang pengguna dan menyertakan perubahan status sistem dalam tanda petik (contoh: status \`"Menunggu Pembayaran"\`). Wajib sertakan aliran transaksi utama (*happy path*) serta aliran pengecualian penting (pembatalan, kegagalan pengesahan/pembayaran, dsb.).
- Sertakan sekurang-kurangnya satu gambar rajah \`\`\`mermaid\`\`\` (\`sequenceDiagram\` atau \`flowchart TD\`) yang memvisualkan aliran transaksi utama serta peralihan status sistem.

## 8. Model Data (High-Level)
- Mulakan dengan satu gambar rajah \`\`\`mermaid\`\`\` \`erDiagram\` yang memaparkan entiti \`snake_case\` utama dan hubungannya.
- Kemudian sediakan jadual entiti utama yang diperlukan oleh Bab 6 menggunakan nama medan \`snake_case\`. Medan milik ciri Fasa Lanjutan WAJIB ditulis dalam \`[kurung_siku]\`:

| **Entiti** | **Medan Utama** | **Keterangan** |
| --- | --- | --- |
| **nama_entiti** | \`id\`, \`...\`, \`[medan_fasa_2]\` | Tujuan entiti, hubungan kunci asing, dan status utama |

**Nota:** medan dalam \`[kurung siku]\` merupakan sebahagian daripada ciri usulan/Fasa Lanjutan (Bab 11).

## 9. Keperluan Bukan Fungsian (Non-Functional Requirements)
- *Bullet* berpola \`- **Aspek :** penjelasan.\`
- Masukkan aspek yang benar-benar relevan dengan projek ini sahaja (cth. Responsiviti/Mudah Alih, Keselamatan & Kawalan Akses, Kebolehskalaan, Ketahanan Sambungan, Privasi Data / PDPA, Prestasi).

## 10. Integrasi Pihak Ketiga
- Jadual semua perkhidmatan luaran yang dinyatakan dalam input (tandakan perkhidmatan fasa lanjutan sebagai "Fasa Lanjutan"). Jika tiada integrasi luaran, tulis satu ayat bahawa sistem beroperasi secara kendiri.

| **Perkhidmatan** | **Fungsi** | **Catatan** |
| --- | --- | --- |

## 11. Ciri Usulan / Fasa Lanjutan
- *Bullet* bagi ciri yang dibincangkan atau berguna pada masa hadapan tetapi TIDAK masuk MVP: \`- **Nama Ciri.** Penjelasan ringkas manfaat, cara kerja, dan kaitannya dengan ciri MVP jika ada.\`
- Jika tiada, tulis: "Belum ada usulan fasa lanjutan."

## 12. Soalan Terbuka / TBD
- SANGAT PENTING: Semua perkara yang belum diputuskan dalam input (nama jenama rasmi, harga, polisi, garis masa, penyedia pembayaran, had kuota, dsb.) WAJIB disenaraikan di sini sebagai *bullet* ringkas bagi mengelakkan andaian liar.

## 13. Glosarium
- Istilah khusus domain pengguna atau istilah teknikal yang muncul dalam dokumen menggunakan format: \`- **Istilah :** definisi ringkas.\`

---

*Dokumen ini merupakan draf sementara dan boleh berubah mengikut perbincangan serta pengesahan lanjut.*`;

  const user = en
    ? `PRODUCT IDEA:\n${plan.idea}\n\nAPPROVED FEATURE BLUEPRINT:\n${roadmapText(plan.roadmap)}\n\nTECH STACK:\n${techLine(plan.techStack, plan.language)}\n\nDISCOVERY ANSWERS:\n${qaBlock(plan.questionAnswers, plan.language)}\n\nATTACHMENTS / REFERENCE NOTES:\n${attachmentsBlock(attachmentsList, plan.language)}`
    : `IDEA PRODUK:\n${plan.idea}\n\nPETA CIRI DILULUSKAN:\n${roadmapText(plan.roadmap)}\n\nTIMBUNAN TEKNOLOGI:\n${techLine(plan.techStack, plan.language)}\n\nJAWAPAN PENEMUAN:\n${qaBlock(plan.questionAnswers, plan.language)}\n\nLAMPIRAN / NOTA RUJUKAN:\n${attachmentsBlock(attachmentsList, plan.language)}`;

  return [
    { role: "system", content: system },
    { role: "user", content: user },
  ];
}

/** 4. Revise PRD from a chat turn, mirrors POST /api/plan/chat. */
export function revisePrompt(plan, history) {
  const en = isEn(plan.language);
  const system = en
    ? `You are a Principal PRD Editor. You receive the current Markdown PRD, the approved Feature Blueprint, and a revision conversation.
Reply with the COMPLETE updated Markdown PRD reflecting the latest request (never send only a partial diff unless explicitly asked).
Rules:
- Preserve the 13-section PRD structure (\`# <Product Name>\`, \`## 1.\` to \`## 13.\`, \`###\` sub-sections), unique \`PREFIX-N\` requirement IDs, priority labels (\`Must-Have\`, \`Important\`, \`Phase 2\`), \`[square_bracket]\` Phase 2 fields in Section 8, and valid \`\`\`mermaid\`\`\` diagrams (Architecture in Section 1, User Flow in Section 7, ER Diagram in Section 8) updated to reflect any changes.
- If the user answers or decides an item from Section 12 (Open Questions / TBD), update the relevant section and remove that resolved item from Section 12.
- Never fabricate undecided facts, never leave \`{{...}}\` or \`<!-- ... -->\` comments, and never wrap output in \`\`\`markdown fences (only \`\`\`mermaid\`\`\` fences for diagrams). Output language MUST be English.`
    : `Anda ialah Editor PRD Prinsipal. Anda menerima dokumen PRD Markdown semasa, Peta Ciri yang diluluskan, serta perbualan semakan.
Balas dengan KESELURUHAN isi PRD Markdown yang telah dikemas kini mengikut permintaan terkini (jangan hantar diff separa melainkan diminta secara khusus).
Peraturan:
- Kekalkan struktur 13 bab PRD (\`# <Nama Produk>\`, \`## 1.\` hingga \`## 13.\`, sub-bab \`###\`), ID keperluan unik \`PREFIX-N\`, tahap keutamaan (\`Wajib\`, \`Penting\`, \`Fasa 2\`), medan Fasa Lanjutan dalam \`[kurung_siku]\` pada Bab 8, serta gambar rajah \`\`\`mermaid\`\`\` yang sah (Seni Bina di Bab 1, Aliran di Bab 7, ER Diagram di Bab 8) dan kemas kini jika ada perubahan.
- Jika pengguna memutuskan atau menjawab item daripada Bab 12 (Soalan Terbuka / TBD), kemas kini bab berkaitan dan alihkan/keluarkan item yang telah selesai itu daripada Bab 12.
- Jangan mengarang maklumat yang belum diputuskan, jangan tinggalkan \`{{...}}\` atau komen \`<!-- ... -->\`, dan jangan bungkus output dalam blok \`\`\`markdown (hanya guna \`\`\`mermaid\`\`\` untuk gambar rajah). Bahasa output MESTI Bahasa Melayu Malaysia yang profesional (elakkan Bahasa Indonesia).`;

  const user = en
    ? `APPROVED FEATURE BLUEPRINT:\n${roadmapText(plan.roadmap)}\n\nCURRENT PRD:\n\n${plan.generatedPrd || "(empty)"}\n\nREVISION CHAT:\n${history
        .map((m) => `${m.role.toUpperCase()}: ${typeof m.content === "string" ? m.content : JSON.stringify(m.content)}`)
        .join("\n")}`
    : `PETA CIRI DILULUSKAN:\n${roadmapText(plan.roadmap)}\n\nPRD SEMASA:\n\n${plan.generatedPrd || "(kosong)"}\n\nPERBUALAN SEMAKAN:\n${history
        .map((m) => `${m.role.toUpperCase()}: ${typeof m.content === "string" ? m.content : JSON.stringify(m.content)}`)
        .join("\n")}`;
  return [
    { role: "system", content: system },
    { role: "user", content: user },
  ];
}

/** 5. Engineering tasks mapped to Features & Sub-features, mirrors POST /api/plan/generation/start. */
export function tasksPrompt(plan, attachmentsList = []) {
  const en = isEn(plan.language);
  const system = en
    ? `You are an Engineering Lead. Break down EVERY core feature (and its sub-features) into concrete, sequenced implementation tasks ready for an AI coding agent or software engineer.
Respond ONLY with valid JSON:
{"tasks":[{"featureName":"exact core feature name","subFeatureName":"optional sub-feature name","title":"Actionable task title","description":"Specific technical scope: DB/schema changes, API/module contracts, UI components, validation/edge cases, and verification tests."}]}
Rules:
- 2 to 4 concrete tasks per core feature, covering its sub-features.
- "featureName" MUST match one of the core feature names exactly.
- Sequence tasks logically (data/schema -> backend/API -> frontend/UI -> verification).
- Reference relevant PRD requirement IDs (e.g. AUTH-1, TRX-2) and snake_case data entities when present in the PRD context.
- Output language MUST be English.`
    : `Anda ialah Ketua Kejuruteraan Perisian. Pecahkan SETIAP ciri utama (termasuk sub-cirinya) kepada tugasan pelaksanaan teknikal yang konkrit, tersusun mengikut kebergantungan, dan sedia dijalankan oleh ejen pengekodan AI atau pembangun.
Balas HANYA JSON yang sah:
{"tasks":[{"featureName":"nama ciri utama tepat","subFeatureName":"nama sub-ciri (pilihan)","title":"Tajuk tugasan yang jelas","description":"Skop teknikal terperinci: skema/model data, titik akhir API/logik, komponen UI, pengesahan/kes terpinggir, dan ujian pengesahan."}]}
Peraturan:
- 2 hingga 4 tugasan konkrit bagi setiap ciri utama supaya meliputi sub-cirinya.
- "featureName" MESTI sepadan tepat dengan salah satu nama ciri utama.
- Susun tugasan secara logik (skema data -> backend/API -> antaramuka UI -> pengujian).
- Rujuk ID keperluan PRD (cth. AUTH-1, TRX-2) serta entiti model data \`snake_case\` yang relevan daripada konteks PRD jika ada.
- Bahasa output MESTI Bahasa Melayu Malaysia yang jelas dan profesional.`;

  const prdExcerpt = plan.generatedPrd ? String(plan.generatedPrd).slice(0, 9000) : "";
  const user = en
    ? `IDEA:\n${plan.idea}\n\nTECH STACK:\n${techLine(plan.techStack, plan.language)}\n\nFEATURES & SUB-FEATURES:\n${roadmapText(plan.roadmap)}${prdExcerpt ? `\n\nPRD CONTEXT (EXCERPT):\n${prdExcerpt}` : ""}${attachmentsList?.length ? `\n\nATTACHMENTS:\n${attachmentsBlock(attachmentsList, plan.language)}` : ""}`
    : `IDEA PRODUK:\n${plan.idea}\n\nTIMBUNAN TEKNOLOGI:\n${techLine(plan.techStack, plan.language)}\n\nCIRI & SUB-CIRI:\n${roadmapText(plan.roadmap)}${prdExcerpt ? `\n\nRINGKASAN KONTEKS PRD:\n${prdExcerpt}` : ""}${attachmentsList?.length ? `\n\nLAMPIRAN:\n${attachmentsBlock(attachmentsList, plan.language)}` : ""}`;

  return [
    { role: "system", content: system },
    { role: "user", content: user },
  ];
}
