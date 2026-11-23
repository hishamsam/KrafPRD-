/**
 * Bilingual (Bahasa Melayu & English) server-side prompt builders for the full SpecKraf workflow.
 */

const isEn = (l) => l === "en";

function techLine(techStack = {}, language = "ms") {
  const entries = Object.entries(techStack).filter(([, v]) => v && v !== "ai-pilih");
  if (!entries.length) {
    return isEn(language)
      ? "Let the AI recommend the most suitable modern stack."
      : "Biarkan AI mencadangkan timbunan teknologi moden yang paling sesuai.";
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
      return `- ${q.question} => ${formatted}`;
    })
    .filter(Boolean);
  return rows.length ? rows.join("\n") : isEn(language) ? "(none answered yet)" : "(tiada jawapan lagi)";
}

/** 1. Clarifying questions (max 5), mirrors POST /api/plan/questions. */
export function questionsPrompt(plan) {
  const en = isEn(plan.language);
  const langRule = en
    ? "Output language MUST be English."
    : "Bahasa soalan MESTI Bahasa Melayu Malaysia yang kemas dan profesional (elakkan Bahasa Indonesia).";
  const system = `Kamu product analyst. Hasilkan maksimal 5 pertanyaan klarifikasi yang RINGKAS untuk memperjelas idea aplikasi sebelum menulis PRD.
Balas HANYA JSON valid, tanpa penjelasan, dengan bentuk:
{"questions":[{"id":"kebab-case","question":"teks soalan","type":"text|single_choice|multi_choice","options":["..."],"required":false}]}
Aturan:
- Jenis "text" tidak perlukan options. "single_choice"/"multi_choice" WAJIB ada 2-5 options ringkas.
- id unik, kebab-case, tanpa ruang.
- ${langRule}
- Utamakan: pengguna sasaran, skala, pengewangan, platform, aliran kerja utama.
- Jangan tanya perkara yang sudah jelas daripada idea atau tech stack.`;

  const user = `IDE:\n${plan.idea}\n\nTECH STACK:\n${techLine(plan.techStack, plan.language)}\n\nLAMPIRAN: ${plan.extras?.length ? plan.extras.join(", ") : "tiada"}`;
  return [
    { role: "system", content: system },
    { role: "user", content: user },
  ];
}

/** 2. Roadmap: feature tree (features + sub-features), mirrors POST /api/plan/roadmap/generate. */
export function roadmapPrompt(plan) {
  const en = isEn(plan.language);
  const langRule = en
    ? "Output language MUST be English."
    : "Bahasa MESTI Bahasa Melayu Malaysia yang kemas dan profesional (elakkan Bahasa Indonesia).";
  const system = `Kamu senior product manager. Susun peta fitur (roadmap MVP) untuk aplikasi daripada idea + jawapan berikut.
Balas HANYA JSON valid:
{"title":"Judul produk ringkas","features":[{"name":"Nama ciri","summary":"1 ayat ringkas"}],"subFeatures":[{"name":"Sub-ciri","summary":"1 ayat ringkas","parentName":"nama ciri induk"}]}
Aturan:
- 4-8 ciri utama, setiap ciri 1-4 sub-ciri.
- "parentName" pada subFeatures MESTI sepadan tepat dengan salah satu features[].name.
- ${langRule} Ringkas dan boleh dilaksanakan, fokus MVP.`;

  const user = `IDE:\n${plan.idea}\n\nTECH STACK:\n${techLine(plan.techStack, plan.language)}\n\nJAWABAN PERTANYAAN:\n${qaBlock(plan.questionAnswers, plan.language)}`;
  return [
    { role: "system", content: system },
    { role: "user", content: user },
  ];
}

/** 3. Comprehensive, implementation-ready PRD markdown document, mirrors POST /api/plan/generate (streamed). */
export function prdPrompt(plan) {
  const en = isEn(plan.language);
  const system = en
    ? `Kamu senior product manager + software architect. Tulis PRD (Product Requirements Document) yang SANGAT TERPERINCI, lengkap, dan sedia untuk diserahkan terus kepada pasukan pembangunan serta ejen pengekodan AI.
Language rule: Output language MUST be English.

Required structure (use ## headings and include thorough technical + product details under EVERY section — never summarize with vague placeholders):
## 1. Executive Summary & Product Vision
- Product overview, core value proposition, primary problem solved, and measurable success metrics / KPIs (table with Metric, Target, Measurement Method).
## 2. Problem Statement & Business Objectives
- Pain points, business/user objectives, constraints, and key assumptions.
## 3. Target Users, Personas & RBAC Permissions
- Detailed personas and a Role-Based Access Control (RBAC) table (Role, Capabilities, Restricted Actions, Auth Level).
## 4. Project Scope (In Scope / Out of Scope / Future Roadmap)
- Explicit MVP inclusions, explicit non-goals/exclusions, and Phase 2 backlog items.
## 5. Detailed Functional Requirements & User Stories
- Cover EVERY feature and sub-feature from the roadmap. For each feature include:
  - User story: "As a <role>, I want <action>, so that <benefit>."
  - Business rules, input validation rules, edge cases, and error handling behavior.
  - Testable acceptance criteria checklist (Given/When/Then or bulleted assertions).
## 6. Core User Flows & UI/UX State Specifications
- Step-by-step end-to-end user journeys, screen inventory, and explicit Empty, Loading, Error, and Offline/Retry UI states.
## 7. System Architecture, Tech Stack & Project Structure
- Exact selected tech stack (or recommended pragmatic modern stack where "ai-pilih" is set) with justification.
- Proposed repository/folder structure, client-server boundaries, state management, background jobs, and external integrations.
## 8. Database Schema & Data Model
- Concrete table/collection definitions (Markdown tables or SQL/Prisma-style schemas) including column names, data types, nullability, defaults, primary/foreign keys, and indexes.
## 9. API Contracts & Endpoints
- Complete endpoint specification table/blocks covering Method, Path, Auth/Role, Request Payload/Query Params, Success Response JSON shape, and HTTP Error Codes (400/401/403/404/409/429/500).
## 10. Security, Performance & Non-Functional Requirements
- Authentication/JWT/session security, input validation & sanitization, rate limiting, CORS/secrets handling, latency/throughput SLAs, logging/monitoring, accessibility (WCAG 2.1 AA), and backup/recovery.
## 11. Development Plan, Environment Setup & Testing Strategy
- Required environment variables table, phased implementation milestones, and concrete testing plan (Unit, Integration, E2E Playwright, CI/CD release checklist).
## 12. Risks, Dependencies & Mitigation Plan
- Technical, operational, and product risks table (Risk, Likelihood, Impact, Concrete Mitigation).`
    : `Kamu senior product manager + software architect. Tulis PRD (Product Requirements Document) yang SANGAT TERPERINCI, menyeluruh dari aspek perancangan produk hingga kejuruteraan teknikal, dan sedia diserahkan terus kepada pembangun serta ejen pengekodan AI.
Peraturan bahasa: Bahasa MESTI Bahasa Melayu Malaysia yang kemas, tepat dan profesional (jangan guna Bahasa Indonesia).

Struktur wajib (gunakan tajuk ## dan sertakan perincian teknikal + perancangan yang konkrit di bawah SETIAP bahagian — elakkan ringkasan umum atau "dan lain-lain"):
## 1. Ringkasan Eksekutif & Visi Produk
- Gambaran keseluruhan produk, cadangan nilai utama, masalah teras yang diselesaikan, serta jadual KPI / metrik kejayaan yang boleh diukur (Metrik, Sasaran, Kaedah Pengukuran).
## 2. Penyataan Masalah & Objektif Perniagaan
- Titik kesakitan pengguna, objektif produk & perniagaan, kekangan projek, dan kriteria kejayaan MVP.
## 3. Pengguna Sasaran, Persona & Matriks Kawalan Akses (RBAC)
- Profil persona pengguna dan jadual kebenaran peranan (Peranan, Keupayaan, Sekatan Akses, Tahap Pengesahan).
## 4. Skop Projek (Dalam Skop / Luar Skop / Fasa Seterusnya)
- Senarai tepat ciri MVP dalam skop, perkara yang dikecualikan secara eksplisit, dan pelan Fasa 2.
## 5. Keperluan Fungsian Terperinci & Cerita Pengguna
- Perincikan SETIAP ciri dan sub-ciri daripada peta ciri. Bagi setiap ciri sertakan:
  - Cerita pengguna: "Sebagai <peranan>, saya mahu <tindakan>, supaya <manfaat>."
  - Peraturan perniagaan, peraturan pengesahan input, kes pinggir (edge cases), dan pengendalian ralat.
  - Kriteria penerimaan yang boleh diuji (senarai semak / Given-When-Then).
## 6. Aliran Pengguna Utama & Spesifikasi Keadaan UI/UX
- Langkah demi langkah perjalanan pengguna hujung-ke-hujung, inventori skrin, serta spesifikasi keadaan UI (Kosong, Memuatkan, Ralat, Berjaya, Luar Talian).
## 7. Seni Bina Sistem, Timbunan Teknologi & Struktur Projek
- Timbunan teknologi tepat yang dipilih (atau cadangan moden yang praktikal jika ditetapkan "ai-pilih") berserta justifikasi teknikal.
- Cadangan struktur folder/modul kod, sempadan klien-pelayan, pengurusan keadaan, tugas latar belakang, dan integrasi pihak ketiga.
## 8. Skema Pangkalan Data & Model Data
- Definisi penuh setiap jadual/koleksi data (jadual Markdown atau skema SQL) merangkumi nama lajur, jenis data, kekangan NOT NULL/UNIQUE, kunci utama/asing, dan indeks prestasi.
## 9. Kontrak API & Senarai Titik Akhir (Endpoints)
- Spesifikasi lengkap setiap titik akhir API: Kaedah HTTP, Laluan, Pengesahan/Peranan, Parameter/Badan Permintaan JSON, Format Respons Berjaya, dan Kod Ralat HTTP (400/401/403/404/409/429/500).
## 10. Keselamatan, Prestasi & Keperluan Bukan Fungsian
- Strategi pengesahan/sesi/JWT, sanitasi input & perlindungan suntikan, had kadar (rate limit), pengurusan rahsia .env, sasaran kependaman API, pemantauan/log, kebolehcapaian (WCAG 2.1 AA), dan sandaran data.
## 11. Pelan Pembangunan, Persekitaran & Strategi Pengujian
- Jadual pemboleh ubah persekitaran (.env), pecahan fasa/pencapaian pembangunan, serta pelan pengujian menyeluruh (Ujian Unit, Integrasi, E2E Playwright, dan senarai semak pelancaran CI/CD).
## 12. Risiko, Kebergantungan & Pelan Mitigasi
- Jadual risiko teknikal & produk (Risiko, Kebarangkalian, Impak, Pelan Mitigasi Konkrit).`;

  const user = `IDE:\n${plan.idea}\n\nFITUR (dari roadmap):\n${roadmapText(plan.roadmap)}\n\nTECH STACK:\n${techLine(plan.techStack, plan.language)}\n\nJAWABAN PERTANYAAN:\n${qaBlock(plan.questionAnswers, plan.language)}`;
  return [
    { role: "system", content: system },
    { role: "user", content: user },
  ];
}

/** 4. Revise PRD from a chat turn, mirrors POST /api/plan/chat. */
export function revisePrompt(plan, history) {
  const en = isEn(plan.language);
  const system = `Kamu editor PRD. Kamu menerima PRD Markdown semasa dan perbualan semakan.
Balas dengan KESELURUHAN isi PRD Markdown yang telah dikemas kini mengikut permintaan terkini (jangan hanya diff melainkan diminta).
Kekalkan struktur tajuk serta perincian teknikal yang lengkap. ${en ? "Output language MUST be English." : "Bahasa MESTI Bahasa Melayu Malaysia yang profesional."}`;

  const user = `PRD SAAT INI:\n\n${plan.generatedPrd || "(kosong)"}\n\nPERCAKAPAN REVISI:\n${history
    .map((m) => `${m.role.toUpperCase()}: ${typeof m.content === "string" ? m.content : JSON.stringify(m.content)}`)
    .join("\n")}`;
  return [
    { role: "system", content: system },
    { role: "user", content: user },
  ];
}

/** 5. Tasks per feature, mirrors POST /api/plan/generation/start. */
export function tasksPrompt(plan) {
  const en = isEn(plan.language);
  const system = `Kamu engineering lead. Pecahkan setiap ciri menjadi task implementasi teknikal yang konkrit, jelas skop fail/API/UI, dan sedia dijalankan oleh ejen pengekodan AI.
Balas HANYA JSON valid:
{"tasks":[{"featureName":"nama ciri tepat","title":"Tajuk tugas","description":"langkah teknikal spesifik: komponen UI, endpoint API, skema DB, dan ujian pengesahan"}]}
Aturan:
- 2-5 task bagi setiap ciri. ${en ? "Output language MUST be English." : "Bahasa MESTI Bahasa Melayu Malaysia yang jelas dan profesional."}`;

  const user = `IDE:\n${plan.idea}\n\nTECH STACK:\n${techLine(plan.techStack, plan.language)}\n\nFITUR:\n${(plan.roadmap?.features || []).map((f) => `- ${f.name}: ${f.summary || ""}`).join("\n")}`;
  return [
    { role: "system", content: system },
    { role: "user", content: user },
  ];
}

function roadmapText(roadmap) {
  if (!roadmap?.features?.length) return "(belum disusun)";
  const byParent = new Map();
  for (const s of roadmap.subFeatures || []) {
    if (!byParent.has(s.parentName)) byParent.set(s.parentName, []);
    byParent.get(s.parentName).push(s);
  }
  return roadmap.features
    .map((f) => {
      const subs = (byParent.get(f.name) || []).map((s) => `    - ${s.name}: ${s.summary || ""}`).join("\n");
      return `- ${f.name}: ${f.summary || ""}${subs ? `\n${subs}` : ""}`;
    })
    .join("\n");
}
