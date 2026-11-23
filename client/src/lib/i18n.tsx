import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import type { AppLanguage } from "./types";

const STORAGE_KEY = "speckraf_lang";

export const dictionaries = {
  ms: {
    brand: {
      tagline: "Open Source · BYOM",
      ossBadge: "MIT Open Source",
    },
    nav: {
      savedPlans: "Pelan Disimpan",
      configureModel: "Model AI",
      themeLight: "Mod Cerah",
      themeDark: "Mod Gelap",
      stepIdea: "Idea",
      stepPrd: "PRD",
      stepTasks: "Tugas",
      stepsAria: "Peringkat aliran kerja",
      back: "Kembali",
      next: "Teruskan",
      done: "Selesai",
    },
    home: {
      heading: "Apa yang ingin anda bina?",
      subtitle:
        "Tukarkan idea kasar kepada pelan ciri, dokumen PRD dan senarai tugas berstruktur untuk ejen pengekodan AI menggunakan model pilihan anda sendiri.",
      placeholder:
        'Contoh: "Aplikasi pengurusan perbelanjaan harian dengan input WhatsApp, pengkategorian automatik dan papan pemuka ringkasan bulanan..."',
      minCharsHint: "Minimum {min} aksara",
      submitAria: "Mulakan pelan",
      outputLangLabel: "Bahasa output:",
      byomReady: "Model aktif:",
      byomMissing: "Tiada kunci API ditetapkan — klik untuk pilih Claude, ChatGPT, DeepSeek, Gemini atau Ollama.",
      byomConfigureBtn: "Tetapkan Model",
      startersTitle: "Atau cuba templat idea pantas",
      starters: [
        {
          label: "Sistem Invois PKS",
          idea: "Aplikasi web pengurusan invois dan sebut harga untuk perniagaan PKS Malaysia, sokong PDF, peringatan WhatsApp/emel, pengiraan cukai SST, dan laporan aliran tunai bulanan.",
        },
        {
          label: "Portal Tempahan Klinik",
          idea: "Portal tempahan janji temu klinik pergigian dengan kalendar doktor masa nyata, notifikasi SMS, rekod pesakit ringkas dan integrasi pembayaran deposit.",
        },
        {
          label: "Penjejak Inventori Kedai",
          idea: "Sistem inventori berbilang cawangan untuk kedai runcit dengan imbasan kod bar mudah alih, amaran stok rendah dan eksport laporan jualan harian.",
        },
      ],
      recentTitle: "Pelan terkini",
      recentCount: "{count} pelan",
      viewAllHistory: "Lihat semua",
      deleteConfirm: "Padam pelan ini?",
      createError: "Gagal mencipta pelan",
    },
    wizard: {
      notFoundTitle: "Pelan tidak ditemui",
      notFoundAction: "Cipta pelan baharu",
      loading: "Memuatkan ruang kerja...",
    },
    tech: {
      title: "Pilihan teknologi",
      subtitle: "Sudah ada timbunan teknologi pilihan, atau mahu model AI mencadangkan yang paling sesuai?",
      aiTitle: "Biarkan AI cadangkan",
      aiDesc: "Model akan memilih timbunan moden yang paling praktikal mengikut keperluan idea anda.",
      manualTitle: "Pilih sendiri",
      manualDesc: "Tentukan rangka kerja frontend, backend, pangkalan data dan pengehosan anda.",
      layerHeading: "Konfigurasi setiap lapisan",
      chosenCount: "{count}/4 dipilih",
      placeholderPrefix: "Pilih",
      searchPrefix: "Cari atau taip",
      useCustomPrefix: "Guna",
      notFound: "Tiada padanan ditemui.",
      generatingQuestions: "Menjana soalan...",
      generateQuestionsError: "Gagal menjana soalan penjelasan",
      layers: {
        frontend: { label: "Frontend", desc: "Antara muka & pengalaman pengguna" },
        backend: { label: "Backend", desc: "Logik pelayan & API" },
        database: { label: "Pangkalan Data", desc: "Penyimpanan & skema data" },
        deployment: { label: "Deployment", desc: "Pengehosan & infrastruktur" },
      },
    },
    questions: {
      title: "Soalan penjelasan",
      subtitle: "Jawab beberapa soalan ringkas supaya PRD yang dijana lebih tepat dengan konteks anda.",
      saving: "Menyimpan...",
      saved: "Disimpan",
      saveError: "Gagal simpan",
      multiHint: "(boleh pilih lebih daripada satu)",
      answerAction: "Jawab",
      skipAction: "Langkau",
      skippedState: "Dilangkau",
      textPlaceholder: "Taip jawapan anda di sini...",
      otherChip: "+ Lain-lain",
      otherPlaceholder: "Nyatakan...",
      otherAddPlaceholder: "Tambah...",
      nextAction: "Bina Peta Ciri",
      nextReadOnly: "Teruskan",
      processing: "Memproses...",
      saveAnswersError: "Gagal menyimpan jawapan",
    },
    roadmap: {
      breadcrumb: "Pelan",
      drafting: "Menyusun peta ciri...",
      proceed: "Jana PRD",
      processing: "Memproses...",
      retry: "Cuba lagi",
      regenerate: "Jana semula",
      loadingTree: "Menjana ciri utama & sub-ciri...",
      rootSubtitle: "Pelan Induk PRD",
      featuresCount: "{features} ciri utama · {subs} sub-ciri",
      emptyTree: "Belum ada peta ciri.",
      generateError: "Gagal menyusun peta ciri",
      viewGraph: "Graf",
      viewList: "Senarai",
    },
    prd: {
      untitled: "Dokumen PRD",
      versionsBtn: "v{n}",
      versionsLabel: "Versi:",
      downloadMd: ".md",
      copyBtn: "Salin",
      copiedToast: "PRD disalin ke papan keratan",
      editBtn: "Sunting",
      finishEditBtn: "Simpan Versi",
      savedToast: "PRD disimpan sebagai versi baharu",
      saveError: "Gagal menyimpan PRD",
      reviseBtn: "Semak AI",
      generateTasksBtn: "Jana Tugas",
      generatingTasksBtn: "Menjana...",
      outlineTitle: "Kandungan",
      generatingPrd: "Menjana dokumen PRD secara langsung...",
      emptyPrd: "Dokumen PRD belum dijana lagi.",
      generateNow: "Jana PRD Sekarang",
      generateError: "Gagal menjana PRD",
      chatTitle: "Semakan melalui perbualan",
      chatSubtitle: "Minta sebarang perubahan dan PRD akan dikemas kini terus.",
      chatEmpty: "Contoh: “Tambah keperluan keselamatan, kawalan akses peranan dan had kadar API.”",
      chatPlaceholder: "Nyatakan perubahan yang diperlukan...",
      chatUpdating: "Mengemas kini PRD...",
      chatError: "Gagal memproses semakan",
      chatSendAria: "Hantar semakan",
      tasksTitle: "Senarai tugas pelaksanaan",
      tasksGenerating: "Menjana tugas...",
      tasksProgress: "{done}/{total} selesai",
      tasksExportMd: "Eksport Tugas .md",
      tasksCopied: "Senarai tugas disalin",
      tasksError: "Gagal memulakan penjanaan tugas",
      tasksOtherGroup: "Tugas Umum",
      openTasksTab: "Tab Tugas ({count})",
    },
    tasksPage: {
      pageTitle: "Ruang Kerja Tugas",
      backToPrd: "Kembali ke PRD",
      regenerate: "Jana Semula Tugas",
      generating: "Menjana senarai tugas daripada PRD...",
      emptyTitle: "Belum ada tugas dijana lagi",
      emptySubtitle: "Jana senarai tugas pelaksanaan terperinci daripada PRD dan peta ciri anda.",
      generateNow: "Jana Tugas Sekarang",
      colTodo: "Senarai Tugas",
      colInProgress: "Sedang Berjalan",
      colDone: "Selesai",
      moveToTodo: "Senarai",
      moveToProgress: "Mula",
      moveToDone: "Selesai",
      agentLabel: "Ejen Pengekodan:",
      context7Auto: "Auto Context7 Skill",
      context7Hint: "Arahan `use context7` dimasukkan secara automatik ke dalam setiap prompt & CLI.",
      setupContext7Btn: "Pasang MCP Context7",
      copyAllPrompt: "Salin Semua Prompt",
      copyConnectedCli: "Salin CLI Terhubung",
      downloadTasksMd: "Muat Turun .md",
      copyTaskPrompt: "Salin Prompt",
      copyTaskCli: "Salin CLI",
      copiedPromptToast: "Prompt tugas (+ Context7) disalin",
      copiedCliToast: "Arahan CLI ejen disalin ke papan keratan",
      copiedBatchToast: "Semua tugas & arahan Context7 disalin",
      copiedConnectedCliToast: "Arahan CLI terhubung (live sync) disalin",
      allFeatures: "Semua Ciri",
      generalFeature: "Tugas Umum",
      viewBoard: "Papan",
      viewList: "Senarai",
      mcpConfigTitle: "Pemasangan Context7 MCP untuk {agent}",
      mcpJsonLabel: "Konfigurasi MCP JSON Universal:",
      connectedCliTitle: "Arahan CLI Terhubung Langsung ke SpecKraf",
      connectedCliDesc: "Ejen akan menarik PRD, senarai tugas & skill Context7 terus daripada pelayan SpecKraf serta mengemas kini status tugas.",
      statusUpdated: "Status tugas dikemas kini",
    },
    history: {
      title: "Pelan Disimpan",
      subtitle: "Sambung semula atau urus pelan PRD sedia ada anda",
      closeAria: "Tutup",
      empty: "Tiada pelan disimpan lagi.",
      stepLabel: "Langkah {step}",
      deleteAria: "Padam pelan",
      statuses: {
        completed: "Selesai",
        generating: "Sedang dijana",
        ready: "Sedia",
        error: "Ralat",
        draft: "Draf",
      },
    },
    byom: {
      title: "Bring Your Own Model (BYOM)",
      subtitle: "Pilih mana-mana pembekal AI atau model tempatan. Kunci API anda disimpan secara tempatan di pelayar sahaja.",
      modeByom: "Guna Model & Kunci Sendiri",
      modeServer: "Guna Lalai Pelayan (.env)",
      serverConfigured: "Pelayan lalai tersedia",
      serverNotConfigured: "Tiada kunci lalai pada pelayan",
      providerLabel: "Pembekal Model",
      modelLabel: "Model Utama (Soalan, Peta Ciri, Tugas)",
      prdModelLabel: "Model Penulis PRD (Pilihan — guna model lebih kuat)",
      sameAsMain: "Sama seperti model utama",
      customModelPlaceholder: "Atau taip ID model tersuai (cth. claude-sonnet-4-5)",
      baseUrlLabel: "Base URL API",
      apiKeyLabel: "Kunci API",
      apiKeyOptional: "(pilihan untuk model tempatan)",
      getKeyLink: "Dapatkan kunci",
      privacyNote:
        "Projek Open Source: Kunci API disimpan hanya dalam localStorage pelayar anda dan tidak pernah disimpan ke dalam pangkalan data SQLite.",
      testBtn: "Uji Sambungan",
      testingBtn: "Menguji...",
      testSuccess: "Berjaya disambungkan ({ms} ms)",
      testFailed: "Sambungan gagal",
      saveBtn: "Simpan & Guna",
      savedToast: "Tetapan model BYOM dikemas kini",
      tierLabels: {
        flagship: "Utama",
        fast: "Pantas",
        reasoning: "Penaakulan",
        local: "Tempatan",
      },
    },
  },
  en: {
    brand: {
      tagline: "Open Source · BYOM",
      ossBadge: "MIT Open Source",
    },
    nav: {
      savedPlans: "Saved Plans",
      configureModel: "AI Model",
      themeLight: "Light Mode",
      themeDark: "Dark Mode",
      stepIdea: "Idea",
      stepPrd: "PRD",
      stepTasks: "Tasks",
      stepsAria: "Workflow stages",
      back: "Back",
      next: "Continue",
      done: "Done",
    },
    home: {
      heading: "What are you building?",
      subtitle:
        "Turn a rough idea into a structured feature blueprint, implementation-ready PRD, and task list using your own preferred AI model.",
      placeholder:
        'Example: "A daily expense tracker with WhatsApp receipt capture, automatic categorization, and a monthly cashflow dashboard..."',
      minCharsHint: "Minimum {min} characters",
      submitAria: "Create plan",
      outputLangLabel: "Output language:",
      byomReady: "Active model:",
      byomMissing: "No API key configured — click to connect Claude, ChatGPT, DeepSeek, Gemini, or Ollama.",
      byomConfigureBtn: "Configure Model",
      startersTitle: "Or start from a quick example",
      starters: [
        {
          label: "SME Invoice Suite",
          idea: "Web invoicing and quotation app for small businesses with PDF export, WhatsApp/email payment reminders, tax calculations, and a monthly cashflow summary.",
        },
        {
          label: "Clinic Booking Portal",
          idea: "Dental clinic appointment portal with real-time doctor availability, SMS reminders, concise patient profiles, and deposit checkout.",
        },
        {
          label: "Multi-Store Inventory",
          idea: "Multi-branch retail inventory tracker with mobile barcode scanning, low-stock alerts, and daily sales summary exports.",
        },
      ],
      recentTitle: "Recent plans",
      recentCount: "{count} plans",
      viewAllHistory: "View all",
      deleteConfirm: "Delete this plan?",
      createError: "Failed to create plan",
    },
    wizard: {
      notFoundTitle: "Plan not found",
      notFoundAction: "Create a new plan",
      loading: "Loading workspace...",
    },
    tech: {
      title: "Technology stack",
      subtitle: "Already have a preferred tech stack, or want the AI model to recommend the best fit?",
      aiTitle: "Let AI recommend",
      aiDesc: "Your model will pick the most pragmatic modern stack for your product scope.",
      manualTitle: "Choose manually",
      manualDesc: "Specify your frontend, backend, database, and deployment stack.",
      layerHeading: "Configure each layer",
      chosenCount: "{count}/4 selected",
      placeholderPrefix: "Select",
      searchPrefix: "Search or type",
      useCustomPrefix: "Use",
      notFound: "No matches found.",
      generatingQuestions: "Generating questions...",
      generateQuestionsError: "Failed to generate clarifying questions",
      layers: {
        frontend: { label: "Frontend", desc: "User interface & client app" },
        backend: { label: "Backend", desc: "Server logic & APIs" },
        database: { label: "Database", desc: "Data storage & schema" },
        deployment: { label: "Deployment", desc: "Hosting & infrastructure" },
      },
    },
    questions: {
      title: "Clarifying questions",
      subtitle: "Answer a few focused questions so the generated PRD reflects your exact product goals.",
      saving: "Saving...",
      saved: "Saved",
      saveError: "Save failed",
      multiHint: "(select all that apply)",
      answerAction: "Answer",
      skipAction: "Skip",
      skippedState: "Skipped",
      textPlaceholder: "Type your answer here...",
      otherChip: "+ Other",
      otherPlaceholder: "Specify...",
      otherAddPlaceholder: "Add...",
      nextAction: "Build Feature Map",
      nextReadOnly: "Continue",
      processing: "Processing...",
      saveAnswersError: "Failed to save answers",
    },
    roadmap: {
      breadcrumb: "Plan",
      drafting: "Drafting feature blueprint...",
      proceed: "Generate PRD",
      processing: "Processing...",
      retry: "Retry",
      regenerate: "Regenerate",
      loadingTree: "Mapping core features & sub-features...",
      rootSubtitle: "PRD Blueprint",
      featuresCount: "{features} features · {subs} sub-features",
      emptyTree: "No feature map generated yet.",
      generateError: "Failed to generate feature map",
      viewGraph: "Graph",
      viewList: "List",
    },
    prd: {
      untitled: "PRD Document",
      versionsBtn: "v{n}",
      versionsLabel: "Versions:",
      downloadMd: ".md",
      copyBtn: "Copy",
      copiedToast: "PRD copied to clipboard",
      editBtn: "Edit",
      finishEditBtn: "Save Version",
      savedToast: "PRD saved as a new version",
      saveError: "Failed to save PRD",
      reviseBtn: "AI Revise",
      generateTasksBtn: "Generate Tasks",
      generatingTasksBtn: "Generating...",
      outlineTitle: "Outline",
      generatingPrd: "Streaming PRD document...",
      emptyPrd: "No PRD has been generated yet.",
      generateNow: "Generate PRD Now",
      generateError: "Failed to generate PRD",
      chatTitle: "Revise via chat",
      chatSubtitle: "Request any changes and the PRD updates live.",
      chatEmpty: "Example: “Add role-based access control, audit logs, and rate limiting.”",
      chatPlaceholder: "Describe the revision...",
      chatUpdating: "Updating PRD...",
      chatError: "Failed to process revision",
      chatSendAria: "Send revision",
      tasksTitle: "Implementation tasks",
      tasksGenerating: "Generating tasks...",
      tasksProgress: "{done}/{total} done",
      tasksExportMd: "Export Tasks .md",
      tasksCopied: "Task list copied",
      tasksError: "Failed to start task generation",
      tasksOtherGroup: "General Tasks",
      openTasksTab: "Tasks Tab ({count})",
    },
    tasksPage: {
      pageTitle: "Tasks Workspace",
      backToPrd: "Back to PRD",
      regenerate: "Regenerate Tasks",
      generating: "Generating technical tasks from PRD...",
      emptyTitle: "No tasks generated yet",
      emptySubtitle: "Generate concrete implementation tasks directly from your PRD and feature blueprint.",
      generateNow: "Generate Tasks Now",
      colTodo: "List Task",
      colInProgress: "On Progress",
      colDone: "Done",
      moveToTodo: "To Do",
      moveToProgress: "Start",
      moveToDone: "Done",
      agentLabel: "Coding Agent:",
      context7Auto: "Auto Context7 Skill",
      context7Hint: "`use context7` skill instructions are automatically injected into every prompt & CLI command.",
      setupContext7Btn: "Setup Context7 MCP",
      copyAllPrompt: "Copy All Prompts",
      copyConnectedCli: "Copy Connected CLI",
      downloadTasksMd: "Download .md",
      copyTaskPrompt: "Copy Prompt",
      copyTaskCli: "Copy CLI",
      copiedPromptToast: "Task prompt (+ Context7) copied",
      copiedCliToast: "Agent CLI command copied to clipboard",
      copiedBatchToast: "Full task backlog & Context7 instructions copied",
      copiedConnectedCliToast: "Connected live-sync CLI command copied",
      allFeatures: "All Features",
      generalFeature: "General Tasks",
      viewBoard: "Board",
      viewList: "List",
      mcpConfigTitle: "Context7 MCP Setup for {agent}",
      mcpJsonLabel: "Universal MCP JSON Config:",
      connectedCliTitle: "Live-Connected Agent CLI Command",
      connectedCliDesc: "Your agent pulls the live PRD, task backlog, and Context7 skill from SpecKraf and updates task statuses in real time.",
      statusUpdated: "Task status updated",
    },
    history: {
      title: "Saved Plans",
      subtitle: "Resume or manage your existing PRD projects",
      closeAria: "Close",
      empty: "No saved plans yet.",
      stepLabel: "Step {step}",
      deleteAria: "Delete plan",
      statuses: {
        completed: "Completed",
        generating: "Generating",
        ready: "Ready",
        error: "Error",
        draft: "Draft",
      },
    },
    byom: {
      title: "Bring Your Own Model (BYOM)",
      subtitle: "Connect any major AI provider or local model. API keys stay strictly in your browser.",
      modeByom: "Use Own Model & Key",
      modeServer: "Use Server Default (.env)",
      serverConfigured: "Server default available",
      serverNotConfigured: "No default key on server",
      providerLabel: "Model Provider",
      modelLabel: "Primary Model (Questions, Blueprint, Tasks)",
      prdModelLabel: "PRD Writer Model (Optional — stronger model)",
      sameAsMain: "Same as primary model",
      customModelPlaceholder: "Or enter custom model ID (e.g. claude-sonnet-4-5)",
      baseUrlLabel: "API Base URL",
      apiKeyLabel: "API Key",
      apiKeyOptional: "(optional for local models)",
      getKeyLink: "Get API key",
      privacyNote:
        "Open Source Privacy: Your API key is stored only in browser localStorage and is never written to SQLite.",
      testBtn: "Test Connection",
      testingBtn: "Testing...",
      testSuccess: "Connected ({ms} ms)",
      testFailed: "Connection failed",
      saveBtn: "Save & Apply",
      savedToast: "BYOM model configuration updated",
      tierLabels: {
        flagship: "Flagship",
        fast: "Fast",
        reasoning: "Reasoning",
        local: "Local",
      },
    },
  },
} as const;

export type Dictionary = (typeof dictionaries)["ms"];

interface I18nValue {
  lang: AppLanguage;
  setLang: (lang: AppLanguage) => void;
  t: Dictionary;
  formatDate: (iso: string) => string;
}

const I18nContext = createContext<I18nValue | null>(null);

export function I18nProvider({ children }: { children: ReactNode }) {
  const [lang, setLangState] = useState<AppLanguage>(() => {
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      return saved === "en" ? "en" : "ms";
    } catch {
      return "ms";
    }
  });

  const setLang = useCallback((next: AppLanguage) => {
    const clean: AppLanguage = next === "en" ? "en" : "ms";
    setLangState(clean);
    try {
      localStorage.setItem(STORAGE_KEY, clean);
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  const formatDate = useCallback(
    (iso: string) => {
      try {
        return new Intl.DateTimeFormat(lang === "en" ? "en-US" : "ms-MY", {
          day: "2-digit",
          month: "short",
          hour: "2-digit",
          minute: "2-digit",
        }).format(new Date(iso));
      } catch {
        return iso;
      }
    },
    [lang],
  );

  const value = useMemo<I18nValue>(
    () => ({
      lang,
      setLang,
      t: dictionaries[lang] as unknown as Dictionary,
      formatDate,
    }),
    [lang, setLang, formatDate],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n() {
  const ctx = useContext(I18nContext);
  if (!ctx) throw new Error("useI18n must be used within I18nProvider");
  return ctx;
}

export function interpolate(template: string, vars: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (_, k) => String(vars[k] ?? ""));
}
