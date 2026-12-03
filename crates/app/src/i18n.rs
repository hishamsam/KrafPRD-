//! Bilingual (Bahasa Melayu / English) UI copy table.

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
    nav_saved_plans: "Pelan Disimpan" / "Saved Plans",
    nav_theme_light: "Mod Cerah" / "Light Mode",
    nav_theme_dark: "Mod Gelap" / "Dark Mode",
    nav_step_idea: "Idea" / "Idea",
    nav_step_discovery: "Penemuan" / "Discovery",
    nav_step_tech: "Teknologi" / "Tech Stack",
    nav_step_blueprint: "Peta Ciri" / "Blueprint",
    nav_step_prd: "Studio PRD" / "PRD Studio",
    nav_step_tasks: "Tugas" / "Tasks",
    nav_back: "Kembali" / "Back",

    aria_workflow_stages: "Peringkat aliran kerja" / "Workflow stages",
    aria_workflow: "Aliran kerja" / "Workflow",
    aria_language: "Bahasa" / "Language",

    home_heading: "Apa yang ingin anda bina?" / "What are you building?",
    home_subtitle: "Tukarkan idea kasar kepada pelan ciri, dokumen PRD dan senarai tugas berstruktur untuk ejen pengekodan AI menggunakan model pilihan anda sendiri." / "Turn a rough idea into a structured feature blueprint, implementation-ready PRD, and task list using your own preferred AI model.",
    home_placeholder: "Contoh: \"Aplikasi pengurusan perbelanjaan harian dengan input WhatsApp, pengkategorian automatik dan papan pemuka ringkasan bulanan...\"" / "Example: \"A daily expense tracker with WhatsApp receipt capture, automatic categorization, and a monthly cashflow dashboard...\"",
    home_min_chars: "Minimum {min} aksara" / "Minimum {min} characters",
    home_byom_ready: "Model aktif:" / "Active model:",
    home_byom_missing: "Tiada kunci API ditetapkan — klik untuk pilih Claude, ChatGPT, DeepSeek, Gemini atau Ollama." / "No API key configured — click to connect Claude, ChatGPT, DeepSeek, Gemini, or Ollama.",
    home_configure_btn: "Tetapkan Model" / "Configure Model",
    home_starters_title: "Atau cuba templat idea pantas" / "Or start from a quick example",
    home_recent_title: "Pelan terkini" / "Recent plans",
    home_view_all: "Lihat semua" / "View all",
    home_attach_btn: "Lampirkan nota (.md / .txt)" / "Attach notes (.md / .txt)",
    home_attach_too_large: "Fail melebihi had 500KB" / "File exceeds 500KB limit",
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
    q_followup: "Tambah Soalan Lanjutan (RAG)" / "Deepen Follow-up Questions (RAG)",
    q_followup_busy: "Menjana soalan lanjutan..." / "Generating follow-ups...",
    q_rag_badge: "Konteks RAG Aktif" / "RAG Context Active",
    q_rag_web_badge: "RAG + Web Aktif" / "RAG + Web Active",
    q_rag_hint: "Lampirkan dokumen (.md/.txt) atau biarkan enjin mencari rujukan internet berkaitan idea secara automatik." / "Attach spec notes (.md/.txt) or let the engine automatically search the web for references related to your idea.",
    q_rag_web_searching: "Tiada lampiran — mencari rujukan internet berkaitan idea secara automatik..." / "No attachment — automatically searching the web for references related to your idea...",
    q_rag_web_found: "Tiada lampiran manual — {count} rujukan internet diindeks ke dalam RAG:" / "No manual attachment — {count} web references indexed into RAG:",
    q_rag_web_btn: "Cari Web" / "Web Search",
    q_rag_web_busy: "Mencari..." / "Searching...",
    q_rag_web_done: "Rujukan internet dikemas kini ke dalam RAG" / "Web references indexed into RAG",
    q_rag_attach: "Tambah Rujukan RAG" / "Add RAG Reference",
    q_rag_attached: "Dokumen diindeks ke dalam RAG" / "Document indexed into RAG",
    q_saving: "Menyimpan..." / "Saving...",
    q_error_byom: "Buka tetapan BYOM" / "Open BYOM settings",
    q_multi_hint: "(boleh pilih lebih daripada satu)" / "(select all that apply)",
    q_skip: "Langkau" / "Skip",
    q_skipped: "Dilangkau" / "Skipped",
    q_answer: "Jawab semula" / "Answer",
    q_text_placeholder: "Taip jawapan anda di sini..." / "Type your answer here...",
    q_other: "+ Lain-lain" / "+ Other",
    q_other_placeholder: "Nyatakan..." / "Specify...",
    q_required: "Wajib" / "Required",
    q_next: "Pilih Teknologi" / "Choose Tech Stack",
    q_processing: "Memproses..." / "Processing...",

    tech_title: "Pilihan teknologi" / "Technology stack",
    tech_subtitle: "Sudah ada timbunan teknologi pilihan, atau mahu model AI mencadangkan berdasarkan jawapan penemuan anda?" / "Already have a preferred tech stack, or want AI to recommend one based on your discovery answers?",
    tech_ai_title: "Biarkan AI cadangkan" / "Let AI recommend",
    tech_ai_desc: "Model akan memilih timbunan moden yang paling praktikal mengikut keperluan aplikasi anda." / "Your model will pick the most pragmatic modern stack for your product requirements.",
    tech_manual_title: "Pilih sendiri" / "Choose manually",
    tech_manual_desc: "Tentukan rangka kerja frontend, backend, pangkalan data dan pengehosan anda." / "Specify your frontend, backend, database, and deployment stack.",
    tech_chosen: "{count}/4 dipilih" / "{count}/4 selected",
    tech_search: "Cari atau taip" / "Search or type",
    tech_recommend: "Cadangkan Stack AI" / "AI Suggest Stack",
    tech_recommending: "Menganalisis keperluan..." / "Analyzing requirements...",
    tech_rationale_title: "Cadangan Arkitek AI" / "AI Architect Recommendation",
    tech_ai_hint: "AI akan menganalisis idea dan jawapan penemuan anda untuk mencadangkan 4 lapisan yang serasi." / "AI analyzes your idea and discovery answers to propose 4 cohesive layers.",
    tech_clear: "Kosongkan" / "Clear",
    tech_ai_auto: "AI Pilih" / "AI Picks",
    tech_next: "Bina Peta Ciri" / "Build Feature Map",

    rm_drafting: "Menyusun peta ciri..." / "Drafting feature blueprint...",
    rm_proceed: "Jana PRD" / "Generate PRD",
    rm_regenerate: "Jana semula" / "Regenerate",
    rm_loading: "Menjana ciri utama & sub-ciri..." / "Mapping core features & sub-features...",
    rm_features_count: "{features} ciri utama · {subs} sub-ciri" / "{features} features · {subs} sub-features",
    rm_empty: "Belum ada peta ciri." / "No feature map generated yet.",
    rm_view_tree: "Struktur Pokok" / "Tree View",
    rm_view_graph: "Graf Visual" / "Blueprint Graph",
    rm_add_feature: "Tambah Ciri Utama" / "Add Feature",
    rm_add_sub: "Tambah Sub-ciri" / "Add Sub-feature",
    rm_save: "Simpan" / "Save",
    rm_saving: "Menyimpan perubahan..." / "Saving changes...",
    rm_saved: "Perubahan disimpan" / "Changes saved",
    rm_product_title: "Tajuk Produk" / "Product Title",
    rm_feature_placeholder: "Nama ciri utama" / "Feature name",
    rm_feature_summary_placeholder: "Ringkasan skop ciri utama..." / "Brief scope of this core feature...",
    rm_sub_placeholder: "Nama sub-ciri" / "Sub-feature name",
    rm_sub_summary_placeholder: "Ringkasan keupayaan sub-ciri..." / "Brief description of this sub-feature...",
    rm_tasks_badge: "{count} tugas" / "{count} tasks",

    prd_tab_prd: "Dokumen PRD" / "PRD Document",
    prd_tab_tree: "Struktur Ciri" / "Feature Tree",
    prd_regenerate: "Jana Semula PRD" / "Regenerate PRD",
    prd_versions: "Versi:" / "Versions:",
    prd_download: ".md" / ".md",
    prd_copy: "Salin" / "Copy",
    prd_copied: "PRD disalin ke papan keratan" / "PRD copied to clipboard",
    prd_edit: "Sunting" / "Edit",
    prd_save_version: "Simpan Versi" / "Save Version",
    prd_saved: "PRD disimpan sebagai versi baharu" / "PRD saved as a new version",
    prd_generate_tasks: "Jana Tugas" / "Generate Tasks",
    prd_generating_tasks: "Menjana..." / "Generating...",
    prd_outline: "Kandungan" / "Outline",
    prd_generating: "Menjana dokumen PRD secara langsung..." / "Streaming PRD document...",
    prd_stream_stalled: "Sambungan terhenti tanpa respons. Sila cuba lagi." / "The stream stalled with no response. Please try again.",
    prd_empty: "Dokumen PRD belum dijana lagi." / "No PRD has been generated yet.",
    prd_generate_now: "Jana PRD Sekarang" / "Generate PRD Now",
    prd_continue: "Sambung PRD" / "Continue PRD",
    prd_truncated_banner: "Dokumen PRD ini kelihatan terputus sebelum bab akhir. Klik Sambung PRD untuk melengkapkannya." / "This PRD looks cut off before the final sections. Click Continue PRD to complete it.",
    prd_chat_title: "Semakan melalui perbualan" / "Revise via chat",
    prd_chat_subtitle: "Minta sebarang perubahan dan PRD akan dikemas kini terus." / "Request any changes and the PRD updates live.",
    prd_chat_hide: "Tutup Semakan" / "Hide Chat",
    prd_chat_show: "Semakan AI" / "AI Review",
    prd_chat_empty: "Contoh: “Tambah keperluan keselamatan, kawalan akses peranan dan had kadar API.”" / "Example: “Add role-based access control, audit logs, and rate limiting.”",
    prd_chat_placeholder: "Nyatakan perubahan yang diperlukan..." / "Describe the revision...",
    prd_chat_sending: "Mengemas kini PRD..." / "Updating PRD...",
    prd_chat_target_label: "Mengubah" / "Editing",
    prd_chat_applied: "PRD dikemas kini · v{version}" / "PRD updated · v{version}",
    prd_chat_suggest_security: "Tambah keselamatan & kawalan akses" / "Add security & access control",
    prd_chat_suggest_flow: "Perincikan aliran pengguna utama" / "Detail the main user flows",
    diagram_fit: "Fit" / "Fit",
    diagram_fullscreen: "Skrin Penuh" / "Fullscreen",
    diagram_exit_fs: "Tutup (Esc)" / "Exit (Esc)",
    diagram_zoom_in: "Besarkan" / "Zoom in",
    diagram_zoom_out: "Kecilkan" / "Zoom out",
    prd_tasks_title: "Senarai tugas pelaksanaan" / "Implementation tasks",
    prd_tasks_progress: "{done}/{total} selesai" / "{done}/{total} done",
    prd_tasks_copied: "Senarai tugas disalin" / "Task list copied",
    prd_tasks_other: "Tugas Umum" / "General Tasks",
    prd_open_tasks_tab: "Papan Kanban ({count})" / "Kanban Board ({count})",
    tasks_drag_hint: "Klik butang status atau seret kad antara lajur." / "Click status buttons or drag cards between columns.",
    tasks_show_more: "Lihat penuh" / "Show more",
    tasks_show_less: "Ringkaskan" / "Show less",
    tasks_status_todo: "Senarai" / "To Do",
    tasks_status_progress: "Berjalan" / "In Progress",
    tasks_status_done: "Selesai" / "Done",

    tasks_back: "Kembali ke PRD" / "Back to PRD",
    tasks_regenerate: "Jana Semula Tugas" / "Regenerate Tasks",
    tasks_generating: "Menjana senarai tugas daripada PRD..." / "Generating technical tasks from PRD...",
    tasks_empty_title: "Belum ada tugas dijana lagi" / "No tasks generated yet",
    tasks_empty_subtitle: "Jana senarai tugas pelaksanaan terperinci daripada PRD dan peta ciri anda." / "Generate concrete implementation tasks directly from your PRD and feature blueprint.",
    tasks_generate_now: "Jana Tugas Sekarang" / "Generate Tasks Now",
    tasks_empty_todo: "Semua tugas telah dimulakan atau selesai." / "All tasks are in progress or completed.",
    tasks_empty_progress: "Tiada tugas sedang berjalan — klik Mula atau seret kad ke sini." / "No tasks in progress — click Start or drag a card here.",
    tasks_empty_done: "Belum ada tugas selesai — tandakan Selesai apabila siap diuji." / "No completed tasks yet — mark Done once verified.",
    tasks_move_todo: "Senarai" / "To Do",
    tasks_move_progress: "Mula" / "Start",
    tasks_move_done: "Selesai" / "Done",
    tasks_copy_prompt: "Salin Prompt" / "Copy Prompt",
    tasks_copy_all: "Salin Semua Prompt" / "Copy All Prompts",
    tasks_copy_connected: "Salin CLI Terhubung" / "Copy Connected CLI",
    tasks_buy_handoff: "Langgan RM 12/bulan" / "Subscribe RM 12/month",
    tasks_handoff_upsell_title: "Handoff penuh untuk ejen coding anda" / "Full handoff for your coding agent",
    tasks_handoff_upsell_body: "Langganan RM 12/bulan menyokong kos pengehosan VPS & membuka prompt sedia ejen, auto-pasang kemahiran keselamatan/Playwright/Impeccable, eksport PDF, rujukan PRD dan semua butiran tugas." / "The RM 12/month subscription supports VPS hosting and unlocks agent-ready prompts, auto-install skills (security, Playwright, Impeccable), PDF export, full PRD reference, and every task detail.",
    tasks_handoff_soon: "Handoff penuh akan tersedia tidak lama lagi." / "The full handoff will be available soon.",
    tasks_copy_preview: "Salin Arahan Pratonton" / "Copy Preview Command",
    tasks_preview_copied: "Arahan pratonton disalin — menjalankannya memberi pratonton terhad." / "Preview command copied — running it returns the limited preview.",
    tasks_copy_all_free: "Tajuk tugas disalin — butiran penuh ada dalam handoff berbayar." / "Task titles copied — full details are in the paid handoff.",
    tasks_handoff_perk_prompt: "Prompt sedia ejen yang terus boleh dijalankan" / "Agent-ready prompt you can run immediately",
    tasks_handoff_perk_context7: "Persediaan automatik Context7, Security Audit, Playwright & Impeccable" / "Automatic Context7, Security Audit, Playwright & Impeccable setup",
    tasks_handoff_perk_details: "Rujukan PRD penuh dan setiap butiran tugas" / "Full PRD reference and every task detail",
    tasks_handoff_panel_title: "Handoff Pelaksanaan Ejen Pintar" / "Smart Agent Execution Handoff",
    tasks_handoff_panel_subtitle: "Pilih kemahiran dan MCP automatik yang perlu disertakan dalam arahan handoff ejen pengekodan anda." / "Choose which auto-install skills and MCP guardrails to include in your coding agent handoff.",
    tasks_handoff_preview_badge: "Pratonton Percuma" / "Free Preview",
    tasks_handoff_full_badge: "Handoff Penuh Aktif" / "Full Handoff Active",
    tasks_skill_context7: "Context7 MCP (Dokumentasi terkini)" / "Context7 MCP (Up-to-date docs)",
    tasks_skill_security: "Security Audit (cloudflare/security-audit-skill)" / "Security Audit (cloudflare/security-audit-skill)",
    tasks_skill_playwright: "Playwright E2E (microsoft/playwright)" / "Playwright E2E (microsoft/playwright)",
    tasks_skill_impeccable: "Impeccable UI/UX (pbakaus/impeccable)" / "Impeccable UI/UX (pbakaus/impeccable)",
    tasks_skill_quality: "Kualiti Output (tdd & verification)" / "Output Quality (tdd & verification)",
    tasks_copy_handoff_md: "Salin Handoff Penuh" / "Copy Full Handoff",
    tasks_copy_preview_md: "Salin Pratonton Handoff" / "Copy Handoff Preview",
    tasks_preview_handoff_btn: "Lihat Pratonton" / "Preview Output",
    tasks_claim_title: "Pautan pemulihan anda" / "Your recovery link",
    tasks_claim_body: "Simpan pautan ini. Ia satu-satunya cara untuk kembali kepada pembelian anda — tiada akaun diperlukan." / "Save this link. It is the only way back to your purchase — no account needed.",
    tasks_download: "Muat Turun .md" / "Download .md",
    tasks_all_features: "Semua Ciri" / "All Features",
    tasks_general: "Tugas Umum" / "General Tasks",
    tasks_view_board: "Papan" / "Board",
    tasks_view_list: "Senarai" / "List",

    hist_title: "Pelan Disimpan" / "Saved Plans",
    hist_subtitle: "Sambung semula atau urus pelan PRD sedia ada anda" / "Resume or manage your existing PRD projects",
    hist_empty: "Tiada pelan disimpan lagi." / "No saved plans yet.",
    hist_delete: "Padam pelan" / "Delete plan",

    byom_title: "Bring Your Own Model (BYOM)" / "Bring Your Own Model (BYOM)",
    byom_subtitle: "Pilih mana-mana pembekal AI atau model tempatan. Kunci API anda disimpan secara tempatan di pelayar sahaja." / "Connect any major AI provider or local model. API keys stay strictly in your browser.",
    byom_provider: "Pembekal Model" / "Model Provider",
    byom_protocol: "Protokol API" / "API Protocol",
    byom_proto_openai: "Serasi OpenAI (/chat/completions)" / "OpenAI-compatible (/chat/completions)",
    byom_proto_anthropic: "Mesej Anthropic (/messages)" / "Anthropic Messages (/messages)",
    byom_proto_gemini: "Google Gemini (:generateContent)" / "Google Gemini (:generateContent)",
    byom_server_default: "Pelayan lalai" / "Server default",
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

    common_close: "Tutup" / "Close",
    common_loading: "Memuatkan..." / "Loading...",
    common_error: "Ralat" / "Error",
    common_draft: "Draf" / "Draft",
    common_ready: "Sedia" / "Ready",
    common_generating: "Sedang dijana" / "Generating",
    common_completed: "Selesai" / "Completed",
    common_copy: "Salin" / "Copy",
    common_copied: "Disalin" / "Copied",

    err_no_checkout_url: "Tiada URL pembayaran" / "No checkout URL",
    err_stream_read: "Bacaan strim gagal: {err}" / "Stream read failed: {err}",
    err_stream_decode: "Penyahkodan strim gagal: {err}" / "Stream decode failed: {err}",
    err_stream_value: "Nilai strim gagal: {err}" / "Stream value failed: {err}",
    err_no_window: "Tiada tetingkap pelayar" / "No browser window",
    err_invalid_response: "Respons tidak sah" / "Invalid response",
    err_empty_body: "Badan respons kosong" / "Empty response body",
    err_cannot_read_stream: "Tidak dapat membaca strim" / "Cannot read stream",
    err_prd_stream_interrupted: "Strim PRD terganggu" / "PRD stream interrupted",
    err_prd_empty: "Model memulangkan dokumen PRD kosong" / "Model returned an empty PRD document",
    err_prd_continue_interrupted: "Sambungan strim PRD terganggu" / "PRD continuation interrupted",
    err_chat_stream_closed: "Sambungan strim semakan PRD terputus sebelum selesai." / "Revision stream closed before completion.",

    byom_key_expired: "Kunci API BYOM anda telah tamat tempoh selepas 24 jam dan telah dipadamkan demi keselamatan. Sila masukkan semula kunci API anda." / "Your BYOM API key expired after 24 hours and was cleared for security. Please re-enter your API key.",

    auth_sign_in: "Log Masuk" / "Sign In",
    auth_register: "Daftar" / "Register",
    auth_sign_out: "Log Keluar" / "Sign Out",
    auth_email: "E-mel" / "Email",
    auth_password: "Kata Laluan" / "Password",
    auth_password_hint: "Minimum 8 aksara" / "Minimum 8 characters",
    auth_or_email: "atau dengan e-mel" / "or with email",
    auth_forgot_link: "Lupa kata laluan?" / "Forgot password?",
    auth_forgot_title: "Tetapkan Semula Kata Laluan" / "Reset Password",
    auth_forgot_send: "Hantar Pautan Tetapan Semula" / "Send Reset Link",
    auth_reset_token_label: "Token Tetapan Semula" / "Reset Token",
    auth_new_password: "Kata Laluan Baharu" / "New Password",
    auth_reset_submit: "Simpan Kata Laluan Baharu" / "Save New Password",
    auth_reset_success: "Kata laluan berjaya dikemas kini. Sila log masuk." / "Password updated. Please sign in.",
    auth_back_to_login: "Kembali ke Log Masuk" / "Back to Sign In",
    auth_have_token: "Sudah ada token?" / "Already have a token?",
    auth_google_continue: "Teruskan dengan Google" / "Continue with Google",
    auth_google_error: "Log masuk Google gagal atau dibatalkan. Sila cuba lagi." / "Google sign-in failed or was cancelled. Please try again.",
    auth_modal_title: "Akaun KrafPRD" / "KrafPRD Account",
    auth_modal_subtitle: "Simpan pelan dan sejarah PRD anda merentasi sesi." / "Save your plans and PRD history across sessions.",
    auth_signed_in_as: "Log masuk sebagai" / "Signed in as",
    auth_welcome: "Selamat datang!" / "Welcome!",
    auth_signed_out: "Anda telah log keluar." / "You have signed out.",
    auth_submitting: "Memproses..." / "Submitting...",

    nav_dashboard: "Papan Pemuka" / "Dashboard",
    dash_title: "Papan Pemuka Pengguna" / "User Dashboard",
    dash_subtitle: "Status langganan, kuota PRD percuma, dan sejarah pelan anda." / "Your subscription status, free PRD quota, and plan history.",
    dash_sign_in_prompt: "Log masuk untuk melihat papan pemuka, kuota PRD, dan sejarah pelan anda." / "Sign in to view your dashboard, PRD quota, and plan history.",
    dash_tier_free: "Pelan Percuma" / "Free Tier",
    dash_tier_sub: "Langganan RM 12/bulan" / "RM 12/month Subscription",
    dash_tier_free_premium: "Premium Percuma" / "Free Premium",
    dash_sub_status: "Status Langganan" / "Subscription Status",
    dash_status_active: "Aktif" / "Active",
    dash_status_trialing: "Percubaan" / "Trialing",
    dash_status_past_due: "Tertunggak" / "Past Due",
    dash_status_canceled: "Dibatalkan" / "Canceled",
    dash_status_inactive: "Tidak Aktif" / "Inactive",
    dash_no_due_date: "Tiada tarikh bil aktif" / "No active billing date",
    dash_quota_label: "Kuota Penjanaan PRD Percuma" / "Free Tier PRD Quota",
    dash_quota_remaining: "{remaining} daripada {limit} baki ({used} digunakan)" / "{remaining} of {limit} remaining ({used} used)",
    dash_quota_unlimited: "Penjanaan PRD tanpa had aktif" / "Unlimited PRD generation active",
    dash_upgrade_cta: "Langgan RM 12/bulan" / "Subscribe RM 12/month",
    dash_upgrade_note: "Langganan RM 12/bulan menyokong kos pengehosan VPS & penyelenggaraan pelayan serta membuka penjanaan PRD tanpa had, eksport PDF, dan Handoff Ejen penuh." / "The RM 12/month subscription supports VPS hosting & server maintenance and unlocks unlimited PRD generation, PDF export, and full Agent Execution Handoff.",
    dash_portal_cta: "Urus Langganan (Portal Stripe)" / "Manage Subscription (Stripe Portal)",
    dash_plans_title: "Sejarah Pelan & PRD Anda" / "Your Plan & PRD History",
    dash_plans_empty: "Anda belum mempunyai sebarang pelan." / "You don't have any plans yet.",
    dash_plans_create: "Cipta Pelan Baharu" / "Create New Plan",
    dash_open_plan: "Buka Pelan" / "Open Plan",
    dash_prd_versions: "{count} versi PRD" / "{count} PRD version(s)",
    dash_checkout_success: "Langganan anda telah berjaya diproses!" / "Your subscription checkout completed!",
    dash_checkout_canceled: "Pembayaran langganan dibatalkan." / "Subscription checkout was canceled.",

    prd_quota_lock_title: "Had Penjanaan PRD Percuma Dicapai" / "Free Tier PRD Limit Reached",
    prd_quota_lock_body: "Anda telah menggunakan semua kuota penjanaan PRD Percuma anda. PRD sedia ada masih boleh dibaca dan disunting. Langgan RM 12/bulan untuk penjanaan PRD tanpa had dan menyokong kos pengehosan & penyelenggaraan VPS." / "You have used all of your Free Tier PRD generation quota. Existing PRDs remain readable and editable. Subscribe for RM 12/month for unlimited PRD generation and to support VPS hosting & maintenance.",
    prd_export_pdf: "Eksport PDF" / "Export PDF",
    prd_pdf_upgrade_title: "Eksport PDF untuk Pelanggan & Premium Percuma" / "PDF Export for Subscribers & Free Premium",
    prd_pdf_upgrade_body: "Cetak atau simpan PRD anda sebagai PDF yang kemas (termasuk jadual & rajah Mermaid). Langgan RM 12/bulan untuk menyokong kos pengehosan VPS serta membuka eksport PDF, penjanaan PRD tanpa had, dan Handoff Ejen penuh." / "Print or save your PRD as a clean formatted PDF (including tables & Mermaid diagrams). Subscribe for RM 12/month to support VPS hosting and unlock PDF export, unlimited PRDs, and Full Agent Execution Handoff.",

    admin_title: "Panel Admin" / "Admin Panel",
    admin_subtitle: "Analitik platform, pengurusan tahap pengguna, dan had PRD Percuma." / "Platform analytics, user tier management, and Free Tier PRD limit.",
    admin_stat_total_users: "Jumlah Pengguna" / "Total Users",
    admin_stat_active_subs: "Pelanggan Aktif" / "Active Subscribers",
    admin_stat_free_tier: "Pelan Percuma" / "Free Tier Users",
    admin_stat_free_premium: "Premium Percuma" / "Free Premium Users",
    admin_stat_total_plans: "Jumlah Pelan" / "Total Plans",
    admin_stat_total_prds: "Jumlah PRD Dijana" / "Total PRDs Generated",
    admin_settings_title: "Tetapan Kuota Pelan Percuma" / "Free Tier Quota Settings",
    admin_free_limit_label: "Had Penjanaan PRD Percuma (lalai: 2)" / "Free Tier PRD Generation Limit (default: 2)",
    admin_users_title: "Pengurusan Pengguna" / "User Management",
    admin_search_placeholder: "Cari e-mel pengguna..." / "Search user email...",
    admin_search_btn: "Cari" / "Search",
    admin_users_empty: "Tiada pengguna ditemui." / "No users found.",
    admin_col_email: "E-mel" / "Email",
    admin_col_role: "Peranan" / "Role",
    admin_col_tier: "Tahap" / "Tier",
    admin_col_status: "Status" / "Status",
    admin_col_prds: "PRD Digunakan" / "PRDs Used",
    admin_col_actions: "Tindakan" / "Actions",
    admin_grant_premium: "Beri Premium Percuma" / "Grant Free Premium",
    admin_revoke_premium: "Tukar ke Percuma" / "Set to Free",
    admin_tier_updated: "Tahap pengguna dikemas kini." / "User tier updated.",
    admin_role_updated: "Peranan pengguna dikemas kini." / "User role updated.",
    role_admin: "Pentadbir" / "Admin",
    role_user: "Pengguna" / "User",

    qr_pay_title: "Pembayaran Manual (Kod QR)" / "Manual Payment (QR Code)",
    qr_price_label: "Harga Langganan (RM / bulan)" / "Subscription Price (RM / month)",
    qr_account_label: "Nama Akaun / Penerima" / "Account / Recipient Name",
    qr_upload_label: "Muat Naik Gambar Kod QR" / "Upload QR Code Image",
    qr_url_label: "URL / Data Gambar Kod QR" / "QR Code Image URL / Data",
    qr_instructions_label: "Arahan Pembayaran" / "Payment Instructions",
    qr_whatsapp_label: "No. WhatsApp / Pautan Sokongan (pilihan)" / "WhatsApp / Support Link (optional)",
    qr_save_settings: "Simpan Tetapan" / "Save Settings",
    qr_settings_saved: "Tetapan pembayaran & kuota disimpan." / "Payment & quota settings saved.",
    qr_ref_label: "Nombor Rujukan / Bukti Transaksi" / "Transaction Reference / Receipt No.",
    qr_ref_placeholder: "cth. DN12345678 atau nama pengirim" / "e.g. DN12345678 or sender name",
    qr_submit_btn: "Hantar Bukti Bayaran" / "Submit Payment Proof",
    qr_submitted_ok: "Bukti bayaran dihantar. Menunggu pengesahan admin." / "Payment proof submitted. Awaiting admin approval.",
    qr_not_configured: "Kod QR belum dimuat naik oleh admin. Sila hubungi pentadbir." / "QR code has not been uploaded by admin yet. Please contact the administrator.",
    qr_history_title: "Rekod Pembayaran Manual" / "Manual Payment Requests",
    qr_status_pending: "Menunggu Pengesahan" / "Pending Review",
    qr_status_approved: "Diluluskan" / "Approved",
    qr_status_rejected: "Ditolak" / "Rejected",

    admin_payments_title: "Permohonan Pembayaran Manual" / "Manual Payment Approvals",
    admin_payments_empty: "Tiada permohonan pembayaran manual." / "No manual payment requests.",
    admin_col_amount: "Jumlah" / "Amount",
    admin_col_ref: "Rujukan" / "Reference",
    admin_approve_btn: "Luluskan (30 Hari)" / "Approve (30 Days)",
    admin_reject_btn: "Tolak" / "Reject",
    admin_payment_approved: "Pembayaran diluluskan & langganan 30 hari diaktifkan." / "Payment approved & 30-day subscription activated.",
    admin_payment_rejected: "Pembayaran ditolak." / "Payment rejected.",

    terms_link: "Terma & Syarat" / "Terms & Conditions",
    terms_footer_note: "Developed by Sham" / "Developed by Sham",
    terms_auth_notice: "Dengan meneruskan, anda bersetuju dengan" / "By continuing, you agree to our",
    terms_back: "Kembali ke Utama" / "Back to Home",
    terms_title: "Terma & Syarat Penggunaan" / "Terms & Conditions",
    terms_subtitle: "Sila baca terma berikut sebelum menggunakan aplikasi web KrafPRD." / "Please read the following terms before using the KrafPRD web application.",
    terms_s1_title: "1. Penyediaan Perkhidmatan ('Sebagaimana Adanya')" / "1. Service Provided 'As Is'",
    terms_s1_body: "Aplikasi web ini disediakan atas dasar 'sebagaimana adanya' dan 'sebagaimana tersedia' tanpa sebarang jaminan tersurat atau tersirat, termasuk ketepatan, kebolehpercayaan, atau kesesuaian untuk tujuan tertentu." / "This web application is provided on an 'as is' and 'as available' basis without warranties of any kind, express or implied, including accuracy, reliability, or fitness for a particular purpose.",
    terms_s2_title: "2. Tanggungjawab Data Pengguna" / "2. User Data Responsibility",
    terms_s2_body: "Pembangun aplikasi ini tidak bertanggungjawab ke atas sebarang kehilangan, kerosakan, pendedahan, atau kebocoran data yang anda masukkan, jana, atau simpan. Segala data, idea, dokumen PRD, tugasan, serta kunci API adalah tanggungjawab anda sepenuhnya, dan anda digalakkan untuk mengeksport serta membuat salinan sandaran secara berkala." / "The developer is not responsible for any loss, corruption, exposure, or breach of data you enter, generate, or store. All data, ideas, PRD documents, tasks, and API keys are solely your responsibility, and you are encouraged to export and back up your work regularly.",
    terms_s3_title: "3. Hak Penyelenggaraan & Penutupan Aplikasi" / "3. Right to Maintain or Discontinue Service",
    terms_s3_body: "Pembangun berhak sepenuhnya untuk mengubah suai, menggantung, atau menutup (shut down) aplikasi web ini pada bila-bila masa tanpa notis terlebih dahulu, termasuk sekiranya pembangun tidak lagi mampu menanggung kos pengehosan atau menyelenggaranya." / "The developer reserves the full right to modify, suspend, or shut down this web application at any time without prior notice, including if the developer is no longer able to cover hosting costs or maintain it.",
    terms_s4_title: "4. Output AI & Kunci API Pihak Ketiga" / "4. AI Output & Third-Party API Keys",
    terms_s4_body: "Kandungan yang dijana oleh model AI mungkin mengandungi ralat atau ketidaktepatan dan perlu disemak sebelum digunakan dalam produksi. Sebarang caj atau had penggunaan daripada penyedia AI pilihan anda (BYOM) adalah di bawah tanggungjawab anda sendiri." / "AI-generated content may contain errors or inaccuracies and must be reviewed before production use. Any usage charges or limits incurred through your chosen AI provider (BYOM) are your own responsibility.",
    terms_s5_title: "5. Had Liabiliti" / "5. Limitation of Liability",
    terms_s5_body: "Dalam apa jua keadaan, pembangun tidak akan menanggung sebarang liabiliti terhadap kerugian langsung, tidak langsung, sampingan, atau berbangkit akibat penggunaan atau ketidakupayaan menggunakan aplikasi web ini." / "In no event shall the developer be liable for any direct, indirect, incidental, or consequential damages arising from the use of or inability to use this web application.",

    home_login_gate_title: "Log masuk diperlukan untuk mula" / "Sign in required to get started",
    home_login_gate_desc: "Sila log masuk atau daftar akaun percuma terlebih dahulu untuk mencipta pelan, menjana PRD, dan menyimpan hasil kerja anda." / "Please sign in or register a free account first to create plans, generate PRDs, and save your work.",
    home_login_gate_btn: "Log Masuk / Daftar" / "Sign In / Register",
    home_login_required_toast: "Sila log masuk terlebih dahulu untuk menggunakan aplikasi ini." / "Please sign in first to use this application.",
}

pub fn strings(lang: Lang) -> &'static T {
    match lang {
        Lang::Ms => &MS,
        Lang::En => &EN,
    }
}

pub fn tier_label(lang: Lang, tier: &str) -> &'static str {
    let t = strings(lang);
    match tier {
        "subscription" => t.dash_tier_sub,
        "free_premium" => t.dash_tier_free_premium,
        _ => t.dash_tier_free,
    }
}

pub fn sub_status_label(lang: Lang, status: &str) -> &'static str {
    let t = strings(lang);
    match status {
        "active" => t.dash_status_active,
        "trialing" => t.dash_status_trialing,
        "past_due" => t.dash_status_past_due,
        "canceled" => t.dash_status_canceled,
        _ => t.dash_status_inactive,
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

pub struct RailStep {
    pub index: usize,
    pub ms: &'static str,
    pub en: &'static str,
}

pub const RAIL_STEPS: [RailStep; 5] = [
    RailStep { index: 2, ms: "Penemuan", en: "Discovery" },
    RailStep { index: 3, ms: "Teknologi", en: "Tech Stack" },
    RailStep { index: 4, ms: "Peta Ciri", en: "Blueprint" },
    RailStep { index: 5, ms: "Studio PRD", en: "PRD Studio" },
    RailStep { index: 6, ms: "Tugas", en: "Tasks" },
];

pub struct KanbanColumn {
    pub status: &'static str,
    pub ms: &'static str,
    pub en: &'static str,
}

pub const KANBAN_COLUMNS: [KanbanColumn; 3] = [
    KanbanColumn { status: "todo", ms: "Senarai Tugas", en: "List Task" },
    KanbanColumn { status: "in_progress", ms: "Sedang Berjalan", en: "On Progress" },
    KanbanColumn { status: "done", ms: "Selesai", en: "Done" },
];

pub struct TechLayer {
    pub key: &'static str,
    pub icon: &'static str,
    pub ms_label: &'static str,
    pub en_label: &'static str,
    pub ms_desc: &'static str,
    pub en_desc: &'static str,
}

pub const TECH_LAYERS: [TechLayer; 5] = [
    TechLayer {
        key: "frontend",
        icon: "layout",
        ms_label: "Frontend",
        en_label: "Frontend",
        ms_desc: "Antaramuka pengguna, penghalaan & pengalaman interaktif",
        en_desc: "UI framework, routing & client state",
    },
    TechLayer {
        key: "backend",
        icon: "server",
        ms_label: "Backend & Rangka Kerja",
        en_label: "Backend & Framework",
        ms_desc: "API, logik perniagaan, pengesahan & kerja latar",
        en_desc: "REST/RPC API, business rules & background jobs",
    },
    TechLayer {
        key: "database",
        icon: "database",
        ms_label: "Pangkalan Data",
        en_label: "Database",
        ms_desc: "Storan berstruktur, transaksi ACID, indeks & carian",
        en_desc: "Primary storage, relational integrity & queries",
    },
    TechLayer {
        key: "auth",
        icon: "key",
        ms_label: "Pengesahan (Auth)",
        en_label: "Auth & Security",
        ms_desc: "Log masuk, OAuth/OIDC, sesi, passkey & kawalan akses",
        en_desc: "Authentication, OAuth/OIDC, sessions, passkeys & RBAC",
    },
    TechLayer {
        key: "deployment",
        icon: "cloud",
        ms_label: "Deployment",
        en_label: "Deployment",
        ms_desc: "Pengehosan produksi, CI/CD & kebolehskalaan",
        en_desc: "Cloud hosting, containers & runtime platform",
    },
];

pub struct Starter {
    pub ms_label: &'static str,
    pub en_label: &'static str,
    pub ms_idea: &'static str,
    pub en_idea: &'static str,
}

pub const STARTERS: [Starter; 3] = [
    Starter {
        ms_label: "Sistem Invois PKS",
        en_label: "SME Invoicing System",
        ms_idea: "Aplikasi web pengurusan invois dan sebut harga untuk perniagaan PKS Malaysia, sokong PDF, peringatan WhatsApp/emel, pengiraan cukai SST, dan laporan aliran tunai bulanan.",
        en_idea: "A web invoicing and quotation system for Malaysian SMEs with PDF export, WhatsApp/email reminders, SST tax calculation, and monthly cashflow reports.",
    },
    Starter {
        ms_label: "Portal Tempahan Klinik",
        en_label: "Clinic Booking Portal",
        ms_idea: "Portal tempahan janji temu klinik pergigian dengan kalendar doktor masa nyata, notifikasi SMS, rekod pesakit ringkas dan integrasi pembayaran deposit.",
        en_idea: "A dental clinic appointment booking portal with real-time doctor calendars, SMS notifications, concise patient records, and deposit payment integration.",
    },
    Starter {
        ms_label: "Penjejak Inventori Kedai",
        en_label: "Store Inventory Tracker",
        ms_idea: "Sistem inventori berbilang cawangan untuk kedai runcit dengan imbasan kod bar mudah alih, amaran stok rendah dan eksport laporan jualan harian.",
        en_idea: "A multi-branch retail inventory system with mobile barcode scanning, low-stock alerts, and daily sales report exports.",
    },
];
