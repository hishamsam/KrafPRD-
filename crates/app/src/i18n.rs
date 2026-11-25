//! Bilingual (Bahasa Melayu / English) UI copy table.
#![allow(dead_code)]

use crate::utils::Lang;

macro_rules! define_strings {
    (
        $(
            $field:ident : $ms:literal / $en:literal
        ),* $(,)?
    ) => {
        #[derive(Debug, Clone, Copy)]
        pub struct T {
            $(pub $field: &'static str,)*
        }

        pub static MS: T = T {
            $($field: $ms,)*
        };

        pub static EN: T = T {
            $($field: $en,)*
        };
    };
}

define_strings! {
    brand_tagline: "Open Source · BYOM" / "Open Source · BYOM",
    oss_badge: "MIT Open Source" / "MIT Open Source",
    nav_saved_plans: "Pelan Disimpan" / "Saved Plans",
    nav_configure_model: "Model AI" / "AI Model",
    nav_theme_light: "Mod Cerah" / "Light Mode",
    nav_theme_dark: "Mod Gelap" / "Dark Mode",
    nav_step_idea: "Idea" / "Idea",
    nav_step_discovery: "Penemuan" / "Discovery",
    nav_step_tech: "Teknologi" / "Tech Stack",
    nav_step_blueprint: "Peta Ciri" / "Blueprint",
    nav_step_prd: "Studio PRD" / "PRD Studio",
    nav_step_tasks: "Tugas" / "Tasks",
    nav_back: "Kembali" / "Back",
    nav_next: "Teruskan" / "Continue",

    home_heading: "Apa yang ingin anda bina?" / "What are you building?",
    home_subtitle: "Tukarkan idea kasar kepada pelan ciri, dokumen PRD dan senarai tugas berstruktur untuk ejen pengekodan AI menggunakan model pilihan anda sendiri." / "Turn a rough idea into a structured feature blueprint, implementation-ready PRD, and task list using your own preferred AI model.",
    home_placeholder: "Contoh: \"Aplikasi pengurusan perbelanjaan harian dengan input WhatsApp, pengkategorian automatik dan papan pemuka ringkasan bulanan...\"" / "Example: \"A daily expense tracker with WhatsApp receipt capture, automatic categorization, and a monthly cashflow dashboard...\"",
    home_min_chars: "Minimum {min} aksara" / "Minimum {min} characters",
    home_output_lang: "Bahasa output:" / "Output language:",
    home_byom_ready: "Model aktif:" / "Active model:",
    home_byom_missing: "Tiada kunci API ditetapkan — klik untuk pilih Claude, ChatGPT, DeepSeek, Gemini atau Ollama." / "No API key configured — click to connect Claude, ChatGPT, DeepSeek, Gemini, or Ollama.",
    home_configure_btn: "Tetapkan Model" / "Configure Model",
    home_starters_title: "Atau cuba templat idea pantas" / "Or start from a quick example",
    home_recent_title: "Pelan terkini" / "Recent plans",
    home_view_all: "Lihat semua" / "View all",
    home_delete_confirm: "Padam pelan ini?" / "Delete this plan?",
    home_create_error: "Gagal mencipta pelan" / "Failed to create plan",
    home_attach_btn: "Lampirkan nota (.md / .txt)" / "Attach notes (.md / .txt)",
    home_attach_hint: "Pilihan — masukkan spesifikasi atau nota sedia ada" / "Optional — add existing specs or reference notes",
    home_attach_too_large: "Fail melebihi had 200KB" / "File exceeds 200KB limit",
    home_start: "Mulakan pelan" / "Create plan",
    home_no_plans: "Tiada pelan disimpan lagi." / "No saved plans yet.",

    wizard_loading: "Memuatkan ruang kerja..." / "Loading workspace...",
    wizard_not_found: "Pelan tidak ditemui" / "Plan not found",
    wizard_create_new: "Cipta pelan baharu" / "Create a new plan",

    q_title: "Soalan penemuan" / "Discovery questions",
    q_subtitle: "Jawab beberapa soalan berfokus supaya timbunan teknologi, peta ciri dan PRD tepat dengan keperluan sebenar perisian anda." / "Answer a few focused questions so the tech stack, feature tree, and PRD match your exact software needs.",
    q_loading: "Menganalisis idea dan menyusun soalan penemuan..." / "Analyzing your idea and crafting discovery questions...",
    q_empty: "Tiada soalan dijana lagi." / "No questions generated yet.",
    q_retry: "Jana Soalan" / "Generate Questions",
    q_regenerate: "Jana Semula Soalan" / "Regenerate Questions",
    q_regenerating: "Menjana semula..." / "Regenerating...",
    q_saving: "Menyimpan..." / "Saving...",
    q_saved: "Disimpan" / "Saved",
    q_save_error: "Gagal simpan" / "Save failed",
    q_multi_hint: "(boleh pilih lebih daripada satu)" / "(select all that apply)",
    q_skip: "Langkau" / "Skip",
    q_skipped: "Dilangkau" / "Skipped",
    q_text_placeholder: "Taip jawapan anda di sini..." / "Type your answer here...",
    q_other: "+ Lain-lain" / "+ Other",
    q_other_placeholder: "Nyatakan..." / "Specify...",
    q_next: "Pilih Teknologi" / "Choose Tech Stack",
    q_processing: "Memproses..." / "Processing...",
    q_generate_error: "Gagal menjana soalan penjelasan" / "Failed to generate clarifying questions",

    tech_title: "Pilihan teknologi" / "Technology stack",
    tech_subtitle: "Sudah ada timbunan teknologi pilihan, atau mahu model AI mencadangkan berdasarkan jawapan penemuan anda?" / "Already have a preferred tech stack, or want AI to recommend one based on your discovery answers?",
    tech_ai_title: "Biarkan AI cadangkan" / "Let AI recommend",
    tech_ai_desc: "Model akan memilih timbunan moden yang paling praktikal mengikut keperluan aplikasi anda." / "Your model will pick the most pragmatic modern stack for your product requirements.",
    tech_manual_title: "Pilih sendiri" / "Choose manually",
    tech_manual_desc: "Tentukan rangka kerja frontend, backend, pangkalan data dan pengehosan anda." / "Specify your frontend, backend, database, and deployment stack.",
    tech_layer_heading: "Konfigurasi setiap lapisan" / "Configure each layer",
    tech_chosen: "{count}/4 dipilih" / "{count}/4 selected",
    tech_placeholder: "Pilih" / "Select",
    tech_search: "Cari atau taip" / "Search or type",
    tech_use_custom: "Guna" / "Use",
    tech_not_found: "Tiada padanan ditemui." / "No matches found.",
    tech_recommend: "Cadangkan Stack AI" / "AI Suggest Stack",
    tech_recommending: "Menganalisis keperluan..." / "Analyzing requirements...",
    tech_recommend_error: "Gagal mendapatkan cadangan teknologi" / "Failed to recommend tech stack",
    tech_next: "Bina Peta Ciri" / "Build Feature Map",
    tech_frontend: "Frontend" / "Frontend",
    tech_backend: "Backend" / "Backend",
    tech_database: "Pangkalan Data" / "Database",
    tech_deployment: "Deployment" / "Deployment",

    rm_drafting: "Menyusun peta ciri..." / "Drafting feature blueprint...",
    rm_proceed: "Jana PRD" / "Generate PRD",
    rm_processing: "Memproses..." / "Processing...",
    rm_retry: "Cuba lagi" / "Retry",
    rm_regenerate: "Jana semula" / "Regenerate",
    rm_loading: "Menjana ciri utama & sub-ciri..." / "Mapping core features & sub-features...",
    rm_root_subtitle: "Pelan Induk PRD" / "PRD Blueprint",
    rm_features_count: "{features} ciri utama · {subs} sub-ciri" / "{features} features · {subs} sub-features",
    rm_empty: "Belum ada peta ciri." / "No feature map generated yet.",
    rm_error: "Gagal menyusun peta ciri" / "Failed to generate feature map",
    rm_view_tree: "Struktur Pokok" / "Tree View",
    rm_view_graph: "Graf Visual" / "Blueprint Graph",
    rm_view_list: "Senarai" / "List",
    rm_add_feature: "Tambah Ciri Utama" / "Add Feature",
    rm_add_sub: "Tambah Sub-ciri" / "Add Sub-feature",
    rm_edit: "Sunting" / "Edit",
    rm_delete: "Padam" / "Delete",
    rm_save: "Simpan" / "Save",
    rm_cancel: "Batal" / "Cancel",
    rm_saving: "Menyimpan perubahan..." / "Saving changes...",
    rm_saved: "Perubahan disimpan" / "Changes saved",
    rm_save_error: "Gagal menyimpan peta ciri" / "Failed to save feature tree",
    rm_product_title: "Tajuk Produk" / "Product Title",
    rm_empty_sub: "Tiada sub-ciri — klik '+ Sub-ciri' untuk menambah." / "No sub-features yet — click '+ Add Sub-feature' to add one.",
    rm_feature_placeholder: "Nama ciri utama" / "Feature name",
    rm_feature_summary_placeholder: "Ringkasan skop ciri utama..." / "Brief scope of this core feature...",
    rm_sub_placeholder: "Nama sub-ciri" / "Sub-feature name",
    rm_sub_summary_placeholder: "Ringkasan keupayaan sub-ciri..." / "Brief description of this sub-feature...",
    rm_tasks_badge: "{count} tugas" / "{count} tasks",

    prd_untitled: "Dokumen PRD" / "PRD Document",
    prd_tab_prd: "Dokumen PRD" / "PRD Document",
    prd_tab_tree: "Struktur Ciri" / "Feature Tree",
    prd_tab_tasks: "Senarai Tugasan" / "Task List",
    prd_regenerate: "Jana Semula PRD" / "Regenerate PRD",
    prd_versions: "Versi:" / "Versions:",
    prd_download: ".md" / ".md",
    prd_copy: "Salin" / "Copy",
    prd_copied: "PRD disalin ke papan keratan" / "PRD copied to clipboard",
    prd_edit: "Sunting" / "Edit",
    prd_save_version: "Simpan Versi" / "Save Version",
    prd_saved: "PRD disimpan sebagai versi baharu" / "PRD saved as a new version",
    prd_save_error: "Gagal menyimpan PRD" / "Failed to save PRD",
    prd_revise: "Semak AI" / "AI Revise",
    prd_generate_tasks: "Jana Tugas" / "Generate Tasks",
    prd_generating_tasks: "Menjana..." / "Generating...",
    prd_outline: "Kandungan" / "Outline",
    prd_generating: "Menjana dokumen PRD secara langsung..." / "Streaming PRD document...",
    prd_empty: "Dokumen PRD belum dijana lagi." / "No PRD has been generated yet.",
    prd_generate_now: "Jana PRD Sekarang" / "Generate PRD Now",
    prd_generate_error: "Gagal menjana PRD" / "Failed to generate PRD",
    prd_chat_title: "Semakan melalui perbualan" / "Revise via chat",
    prd_chat_subtitle: "Minta sebarang perubahan dan PRD akan dikemas kini terus." / "Request any changes and the PRD updates live.",
    prd_chat_empty: "Contoh: “Tambah keperluan keselamatan, kawalan akses peranan dan had kadar API.”" / "Example: “Add role-based access control, audit logs, and rate limiting.”",
    prd_chat_placeholder: "Nyatakan perubahan yang diperlukan..." / "Describe the revision...",
    prd_chat_sending: "Mengemas kini PRD..." / "Updating PRD...",
    prd_chat_error: "Gagal memproses semakan" / "Failed to process revision",
    prd_tasks_title: "Senarai tugas pelaksanaan" / "Implementation tasks",
    prd_tasks_progress: "{done}/{total} selesai" / "{done}/{total} done",
    prd_tasks_export: "Eksport Tugas .md" / "Export Tasks .md",
    prd_tasks_copied: "Senarai tugas disalin" / "Task list copied",
    prd_tasks_error: "Gagal memulakan penjanaan tugas" / "Failed to start task generation",
    prd_tasks_other: "Tugas Umum" / "General Tasks",
    prd_open_tasks_tab: "Tab Tugas ({count})" / "Tasks Tab ({count})",
    prd_streaming_hint: "Strim langsung" / "Live stream",

    tasks_title: "Ruang Kerja Tugas" / "Tasks Workspace",
    tasks_back: "Kembali ke PRD" / "Back to PRD",
    tasks_regenerate: "Jana Semula Tugas" / "Regenerate Tasks",
    tasks_generating: "Menjana senarai tugas daripada PRD..." / "Generating technical tasks from PRD...",
    tasks_empty_title: "Belum ada tugas dijana lagi" / "No tasks generated yet",
    tasks_empty_subtitle: "Jana senarai tugas pelaksanaan terperinci daripada PRD dan peta ciri anda." / "Generate concrete implementation tasks directly from your PRD and feature blueprint.",
    tasks_generate_now: "Jana Tugas Sekarang" / "Generate Tasks Now",
    tasks_col_todo: "Senarai Tugas" / "List Task",
    tasks_col_progress: "Sedang Berjalan" / "On Progress",
    tasks_col_done: "Selesai" / "Done",
    tasks_move_todo: "Senarai" / "To Do",
    tasks_move_progress: "Mula" / "Start",
    tasks_move_done: "Selesai" / "Done",
    tasks_copy_prompt: "Salin Prompt" / "Copy Prompt",
    tasks_copy_cli: "Salin CLI" / "Copy CLI",
    tasks_copy_all: "Salin Semua Prompt" / "Copy All Prompts",
    tasks_copy_connected: "Salin CLI Terhubung" / "Copy Connected CLI",
    tasks_download: "Muat Turun .md" / "Download .md",
    tasks_all_features: "Semua Ciri" / "All Features",
    tasks_general: "Tugas Umum" / "General Tasks",
    tasks_view_board: "Papan" / "Board",
    tasks_view_list: "Senarai" / "List",
    tasks_status_updated: "Status tugas dikemas kini" / "Task status updated",
    tasks_context7: "Auto Context7 Skill" / "Auto Context7 Skill",
    tasks_context7_hint: "Arahan `use context7` dimasukkan secara automatik ke dalam setiap prompt & CLI." / "`use context7` skill instructions are automatically injected into every prompt & CLI command.",

    hist_title: "Pelan Disimpan" / "Saved Plans",
    hist_subtitle: "Sambung semula atau urus pelan PRD sedia ada anda" / "Resume or manage your existing PRD projects",
    hist_empty: "Tiada pelan disimpan lagi." / "No saved plans yet.",
    hist_step: "Langkah {step}" / "Step {step}",
    hist_delete: "Padam pelan" / "Delete plan",

    byom_title: "Bring Your Own Model (BYOM)" / "Bring Your Own Model (BYOM)",
    byom_subtitle: "Pilih mana-mana pembekal AI atau model tempatan. Kunci API anda disimpan secara tempatan di pelayar sahaja." / "Connect any major AI provider or local model. API keys stay strictly in your browser.",
    byom_provider: "Pembekal Model" / "Model Provider",
    byom_model: "Model Utama (Soalan, Peta Ciri, Tugas)" / "Primary Model (Questions, Blueprint, Tasks)",
    byom_prd_model: "Model Penulis PRD (Pilihan — guna model lebih kuat)" / "PRD Writer Model (Optional — stronger model)",
    byom_same_as_main: "Sama seperti model utama" / "Same as primary model",
    byom_custom_model: "Atau taip ID model tersuai" / "Or enter custom model ID",
    byom_base_url: "Base URL API" / "API Base URL",
    byom_api_key: "Kunci API" / "API Key",
    byom_optional: "(pilihan untuk model tempatan)" / "(optional for local models)",
    byom_get_key: "Dapatkan kunci" / "Get API key",
    byom_privacy: "Projek Open Source: Kunci API disimpan hanya dalam localStorage pelayar anda dan tidak pernah disimpan ke dalam pangkalan data SQLite." / "Open Source Privacy: Your API key is stored only in browser localStorage and is never written to SQLite.",
    byom_test: "Uji Sambungan" / "Test Connection",
    byom_testing: "Menguji..." / "Testing...",
    byom_test_ok: "Berjaya disambungkan ({ms} ms)" / "Connected ({ms} ms)",
    byom_test_fail: "Sambungan gagal" / "Connection failed",
    byom_save: "Simpan & Guna" / "Save & Apply",
    byom_saved: "Tetapan model BYOM dikemas kini" / "BYOM model configuration updated",
    byom_tier_flagship: "Utama" / "Flagship",
    byom_tier_fast: "Pantas" / "Fast",
    byom_tier_reasoning: "Penaakulan" / "Reasoning",
    byom_tier_local: "Tempatan" / "Local",

    common_close: "Tutup" / "Close",
    common_cancel: "Batal" / "Cancel",
    common_delete: "Padam" / "Delete",
    common_save: "Simpan" / "Save",
    common_loading: "Memuatkan..." / "Loading...",
    common_error: "Ralat" / "Error",
    common_retry: "Cuba lagi" / "Retry",
    common_optional: "pilihan" / "optional",
    common_generate: "Jana" / "Generate",
    common_status: "Status" / "Status",
    common_draft: "Draf" / "Draft",
    common_ready: "Sedia" / "Ready",
    common_generating: "Sedang dijana" / "Generating",
    common_completed: "Selesai" / "Completed",
    common_copy: "Salin" / "Copy",
    common_copied: "Disalin" / "Copied",
}

pub fn strings(lang: Lang) -> &'static T {
    match lang {
        Lang::Ms => &MS,
        Lang::En => &EN,
    }
}

/// Replaces `{name}` placeholders in a template.
pub fn fill(template: &str, vars: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in vars {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

pub fn category_label(lang: Lang, category: Option<&str>) -> String {
    let (ms, en) = match category.unwrap_or("") {
        "users" => ("Pengguna & Akses", "Users & Access"),
        "workflow" => ("Aliran Kerja", "Core Workflow"),
        "data" => ("Data & Pematuhan", "Data & Compliance"),
        "integrations" => ("Integrasi", "Integrations"),
        "constraints" => ("Skala & Platform", "Scale & Platform"),
        _ => ("Umum", "General"),
    };
    lang.pick(ms, en).to_string()
}
