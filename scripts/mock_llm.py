#!/usr/bin/env python3
"""Minimal OpenAI-compatible mock model server for end-to-end testing.

Answers every /v1/chat/completions call with a valid JSON payload or a
Markdown PRD depending on what the KrafPRD prompt asks for.
"""
import json
import time
import os
import re
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

QUESTIONS = {
    "questions": [
        {
            "id": "primary-users",
            "category": "users",
            "question": "Siapa pengguna utama sistem ini?",
            "rationale": "Menentukan peranan & kawalan akses.",
            "type": "single_choice",
            "options": ["Staf kaunter", "Pemilik klinik", "Pesakit"],
            "required": True,
        },
        {
            "id": "workflow-core",
            "category": "workflow",
            "question": "Apakah aliran kerja paling kritikal?",
            "rationale": "Menentukan modul teras.",
            "type": "multi_choice",
            "options": ["Tempahan janji temu", "Pembayaran deposit", "Rekod pesakit"],
            "required": True,
        },
        {
            "id": "data-compliance",
            "category": "data",
            "question": "Adakah data perubatan perlu mematuhi PDPA?",
            "rationale": "Mempengaruhi reka bentuk audit & penyulitan.",
            "type": "text",
            "required": False,
        },
    ]
}

ROADMAP = {
    "title": "Tempahan Klinik Pergigian",
    "features": [
        {"name": "Tempahan Janji Temu", "summary": "Pengurusan slot doktor dan tempahan pesakit."},
        {"name": "Rekod Pesakit", "summary": "Profil dan sejarah rawatan ringkas."},
        {"name": "Notifikasi", "summary": "Peringatan SMS dan emel."},
        {"name": "Pembayaran Deposit", "summary": "Bayaran pendahuluan dalam talian."},
    ],
    "subFeatures": [
        {"name": "Kalendar Doktor", "summary": "Paparan slot masa nyata.", "parentName": "Tempahan Janji Temu"},
        {"name": "Pembatalan", "summary": "Pembatalan dan penyusunan semula.", "parentName": "Tempahan Janji Temu"},
        {"name": "Profil Pesakit", "summary": "Maklumat asas pesakit.", "parentName": "Rekod Pesakit"},
        {"name": "Sejarah Rawatan", "summary": "Log rawatan terdahulu.", "parentName": "Rekod Pesakit"},
        {"name": "Peringatan SMS", "summary": "Peringatan 24 jam awal.", "parentName": "Notifikasi"},
        {"name": "Deposit FPX", "summary": "Bayaran melalui FPX.", "parentName": "Pembayaran Deposit"},
    ],
}

TASKS = {
    "tasks": [
        {"featureName": "Tempahan Janji Temu", "subFeatureName": "Kalendar Doktor", "title": "Bina API slot kalendar", "description": "Skema slot_doktor, endpoint GET /slots, ujian unit."},
        {"featureName": "Tempahan Janji Temu", "subFeatureName": "Kalendar Doktor", "title": "Paparan kalendar UI", "description": "Komponen kalendar responsif."},
        {"featureName": "Rekod Pesakit", "subFeatureName": "Profil Pesakit", "title": "CRUD profil pesakit", "description": "Endpoint /pesakit dengan pengesahan."},
        {"featureName": "Notifikasi", "subFeatureName": "Peringatan SMS", "title": "Kerja berjadual peringatan", "description": "Cron penghantaran SMS."},
        {"featureName": "Pembayaran Deposit", "subFeatureName": "Deposit FPX", "title": "Integrasi gerbang FPX", "description": "Webhook pengesahan bayaran."},
    ]
}

TECH = {
    "frontend": "Next.js",
    "backend": "Node.js (Fastify)",
    "database": "PostgreSQL",
    "auth": "Better Auth",
    "deployment": "Railway",
    "rationale": "Next.js mempercepat UI, Postgres untuk data transaksi, Railway mudah dioperasi.",
}

PRD = """# Tempahan Klinik Pergigian

**STATUS: DRAF SEMENTARA**

## 1. Ringkasan Produk (Overview)

Klinik pergigian menguruskan tempahan secara manual melalui telefon, menyebabkan pertindihan slot dan pesakit tidak hadir.

Sistem ini menyediakan portal tempahan dengan kalendar doktor masa nyata, rekod pesakit ringkas, peringatan SMS dan bayaran deposit dalam talian.

```mermaid
flowchart LR
  PESAKIT["Pesakit"] --> PORTAL["Portal Tempahan"]
  STAF["Staf Klinik"] --> PORTAL
  PORTAL --> API["Pelayan API (Fastify)"]
  API --> DB[("PostgreSQL")]
  API --> SMS["Gerbang SMS"]
```

## 2. Tujuan & Sasaran (Goals)

- Memusatkan semua tempahan dalam satu kalendar.
- Mengurangkan pesakit tidak hadir.
- Menyediakan rekod audit.

## 3. Pengguna & Peranan (Users & Roles)

- **Staf Klinik :** mengurus tempahan dan rekod pesakit.
- **Pesakit :** menempah dan membayar deposit.

## 6. Keperluan Fungsian (Functional Requirements)

### 6.1 Staf Klinik — Tempahan Janji Temu

| **ID** | **Keperluan Fungsional** | **Keutamaan** |
| --- | --- | --- |
| **BOOK-1** | Staf dapat mencipta tempahan baharu. | **Wajib** |
| **BOOK-2** | Sistem memaparkan kalendar doktor masa nyata. | **Wajib** |

**Peraturan Perniagaan:** slot bertindih ditolak dengan ralat 409.

## 7. Aliran Pengguna Utama (Key User Flows)

### 7.1 Tempahan Baharu

1. Pesakit memilih slot.
2. Sistem menahan slot (`"Pending Payment"`).
3. Pesakit membayar deposit.
4. Sistem mengesahkan tempahan (`"Confirmed"`).

```mermaid
sequenceDiagram
  Pesakit->>API: POST /tempahan
  API->>DB: simpan tempahan
  API-->>Pesakit: status Pending Payment
  Pesakit->>API: bayar deposit
  API-->>Pesakit: status Confirmed
```

## 8. Model Data (High-Level)

```mermaid
erDiagram
  PESAKIT ||--o{ TEMPAHAN : membuat
  DOKTOR ||--o{ TEMPAHAN : melayan
```

| **Entiti** | **Medan Utama** | **Keterangan** |
| --- | --- | --- |
| **pesakit** | `id`, `nama`, `telefon` | Profil asas pesakit |
| **tempahan** | `id`, `pesakit_id`, `doktor_id`, `masa_mula`, `status` | Slot yang ditempah |

## 12. Soalan Terbuka / TBD

- Nama jenama rasmi klinik.
- Kadar deposit.

## 13. Glosarium

- **Slot :** tempoh masa temu janji.
"""

PRD_CONTINUED = """
## 9. Keperluan Bukan Fungsian (Non-Functional Requirements)

- **Prestasi :** halaman utama dimuat dalam masa 2 saat.

## 10. Integrasi Pihak Ketiga

| **Perkhidmatan** | **Fungsi** | **Catatan** |
| --- | --- | --- |
| Gerbang SMS | Peringatan tempahan | Fasa 1 |

## 11. Ciri Usulan / Fasa Lanjutan

- **Teleperubatan.** Konsultasi video pada fasa akan datang.

## 12. Soalan Terbuka / TBD

- Nama jenama rasmi klinik.
- Kadar deposit.

## 13. Glosarium

- **Slot :** tempoh masa temu janji.
"""


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        # Health probe used by the Playwright webServer config.
        self.send_json({"object": "list", "data": []})

    def do_POST(self):
        length = int(self.headers.get("content-length", "0"))
        body = json.loads(self.rfile.read(length) or b"{}")

        if self.path.endswith("/messages"):
            return self.handle_anthropic(body)

        messages = body.get("messages", [])
        system = " ".join(m.get("content", "") for m in messages if m.get("role") == "system")
        user = " ".join(m.get("content", "") for m in messages if m.get("role") == "user")
        stream = body.get("stream", False)
        lowered_system = system.lower()
        lowered_user = user.lower()
        is_continue = "continue immediately" in lowered_user
        if os.environ.get("MOCK_DEBUG"):
            print(
                "SYSTEM:",
                lowered_system[:100],
                "\n  USER:",
                lowered_user[:140].replace("\n", " "),
                flush=True,
            )
        if "soalan penemuan" in lowered_system or "discovery questions" in lowered_system:
            payload = QUESTIONS
        elif "tugasan pelaksanaan" in lowered_system or "implementation tasks" in lowered_system:
            # Task generation asks one feature at a time. Read the explicit scope
            # line rather than searching the whole prompt: the PRD excerpt in it
            # mentions every feature.
            scope = next(
                (
                    line.split(":", 1)[1].strip()
                    for line in user.splitlines()
                    if line.lower().startswith(("task scope:", "skop tugasan:"))
                ),
                None,
            )
            scoped = [
                t
                for t in TASKS["tasks"]
                if scope and t["featureName"].lower() == scope.lower()
            ]
            if scoped:
                payload = {"tasks": scoped}
            elif "peta ciri diluluskan" in lowered_user or "approved feature" in lowered_user:
                # The workflow falls back to one whole-plan call when the
                # blueprint arrives without the feature list.
                payload = TASKS
            else:
                payload = {"tasks": TASKS["tasks"][:1]}
        elif "arkitek perisian yang pragmatik" in lowered_system or "pragmatic software architect" in lowered_system:
            payload = TECH
        elif "pelan induk ciri" in lowered_system or "feature blueprint" in lowered_system:
            payload = ROADMAP
        else:
            payload = None

        if os.environ.get("MOCK_DEBUG"):
            print("BRANCH:", "json" if payload is not None else "prd", "| system head:", system[:60].replace("\n", " "), flush=True)
        if payload is not None:
            content = json.dumps(payload, ensure_ascii=False)
            return self.send_text(content, stream, body)

        text = PRD_CONTINUED if is_continue else PRD
        self.send_text(text, stream, body)

    def handle_anthropic(self, body):
        self.send_json(
            {
                "content": [{"type": "text", "text": json.dumps(ROADMAP)}],
                "stop_reason": "end_turn",
            }
        )

    def send_text(self, text, stream, body):
        if not stream:
            return self.send_json(
                {
                    "choices": [
                        {"message": {"content": text}, "finish_reason": "stop"}
                    ]
                }
            )
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-cache")
        self.end_headers()
        # Long PRDs are truncated so the client exercises its auto-continue path.
        truncated = len(text) > 1500
        emitted = text[:1500] if truncated else text
        chunk_size = 40
        for i in range(0, len(emitted), chunk_size):
            chunk = {
                "choices": [
                    {"delta": {"content": emitted[i : i + chunk_size]}, "finish_reason": None}
                ]
            }
            self.wfile.write(f"data: {json.dumps(chunk, ensure_ascii=False)}\n\n".encode())
            self.wfile.flush()
        if truncated:
            final = {"choices": [{"delta": {}, "finish_reason": "length"}]}
            self.wfile.write(f"data: {json.dumps(final)}\n\n".encode())
            self.wfile.flush()
        self.wfile.write(b"data: [DONE]\n\n")
        self.wfile.flush()

    def send_json(self, payload):
        # Optional latency so slow-path UI states (progress bars) can be
        # observed; unset in normal runs.
        delay = float(os.environ.get("MOCK_DELAY_MS", "0")) / 1000
        if delay:
            time.sleep(delay)
        raw = json.dumps(payload, ensure_ascii=False).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)


if __name__ == "__main__":
    ThreadingHTTPServer(("127.0.0.1", 8899), Handler).serve_forever()
