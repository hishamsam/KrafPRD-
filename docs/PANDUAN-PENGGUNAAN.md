# Panduan Pengguna KrafPRD (Bahasa Melayu)

KrafPRD menukar idea produk kasar kepada susunan teknologi, jawapan penemuan, peta ciri, dokumen PRD, dan senarai tugas kejuruteraan yang boleh dilaksanakan. Antara muka dan hasil janaan hanya menyokong **Bahasa Melayu** dan **English**.

## 1. Sebelum Bermula

- Pelayar moden (Chrome, Edge, Firefox, Safari).
- Kredential pembekal model atau model tempatan:
  - Kunci API daripada OpenAI, Anthropic Claude, DeepSeek, Google Gemini, OpenRouter, Groq, xAI Grok atau Mistral, **atau**
  - pelayan Ollama tempatan atau mana-mana endpoint serasi OpenAI.
- Pilihan: akaun tempatan (e-mel/kata laluan atau Google OAuth) untuk menyimpan pelan merentasi sesi dan peranti. Ruang kerja boleh digunakan tanpa akaun.

Kunci API anda disimpan dalam `localStorage` pelayar dan tamat tempoh automatik selepas 24 jam. Ia tidak pernah ditulis ke pangkalan data pelayan atau log.

## 2. Tetapkan Model Anda (BYOM)

1. Buka **tetapan BYOM** (`Bring Your Own Model`).
2. Pilih **Pembekal Model** dan sahkan **Protokol API** (serasi OpenAI, Mesej Anthropic atau Google Gemini).
3. Pilih **Model Utama** (untuk soalan, peta ciri dan tugas). Secara pilihan pilih **Model Penulis PRD** yang lebih kuat.
4. Untuk endpoint tersuai atau tempatan, masukkan **Base URL API** (contohnya `http://localhost:11434/v1` untuk Ollama) dan ID model.
5. Tampal **Kunci API** (biarkan kosong untuk model tempatan yang tidak memerlukan kunci).
6. Klik **Uji Sambungan**, kemudian **Simpan & Guna**.

Jika kunci tamat selepas 24 jam, masukkan semula apabila diminta.

## 3. Cipta Pelan

1. Di skrin utama, terangkan apa yang anda ingin bina. Anda juga boleh pilih idea permulaan atau lampirkan fail rujukan `.md` / `.txt` (had 500 KB setiap fail).
2. Hantar idea. KrafPRD menyimpan pelan dan bergerak ke **Penemuan**.

## 4. Langkah Aliran Kerja

Navigasi atas menunjukkan enam langkah:

1. **Idea** — masukkan atau sunting idea produk dan lampiran.
2. **Penemuan** — semak dan jawab soalan penjelasan yang dijana. Anda boleh jana semula soalan, tambah dokumen rujukan RAG, atau biarkan KrafPRD mencari rujukan internet berkaitan.
3. **Teknologi** — semak cadangan susunan teknologi dan jana semula jika perlu.
4. **Peta Ciri** — sunting peta ciri (ciri, keutamaan dan skop), kemudian simpan perubahan.
5. **Studio PRD** — jana PRD sebagai dokumen streaming langsung; guna sembang semakan AI untuk menambah baik; simpan dan tukar antara versi PRD; salin Markdown atau eksport PDF.
6. **Tugas** — jana tugas pelaksanaan daripada PRD dan peta ciri; jejak status di papan tugas; salin prompt individu atau semua prompt; buka **Handoff Pelaksanaan Ejen Pintar** untuk memilih kemahiran/garis panduan dan salin prompt handoff penuh.

## 5. Pelan Disimpan, Dashboard dan Admin

- **Pelan Disimpan** menyenaraikan semua pelan anda dengan status dan membolehkan anda membuka mana-mana pelan pada langkah tertentu.
- **Dashboard** memaparkan pelan, versi PRD, peta ciri dan tugas untuk pengguna yang log masuk.
- **Admin** (terikat peranan) memaparkan penggunaan agregat dan pengurusan pengguna (seperti langganan dan tarikh bil untuk deployment hosted).
- Guna bar atas untuk menukar **bahasa (MS / EN)** dan **tema cerah / gelap**.

## 6. Hosted vs. Self-Hosted

- **Mod self-hosted / sumber terbuka (lalai):** penjanaan PRD tanpa had, eksport PDF dan Handoff Pelaksanaan Ejen Penuh tersedia tanpa langganan.
- **Mod SaaS hosted:** pengendali perlu tetapkan `KRAFPRD_SELF_HOSTED=false` dan konfigurasi Stripe/bil. Untuk host awam, tetapkan juga `ALLOW_LOCAL_LLM=0` untuk menghalang permintaan ke URL model privat/tempatan.

Lihat `README.md` dan `docs/deploy-dokploy.md` untuk konfigurasi deployment.

## 7. Penyelesaian Masalah

| Gejala | Penyelesaian |
| --- | --- |
| "Tiada kunci API ditetapkan" | Buka tetapan BYOM, masukkan kunci dan klik **Uji Sambungan** |
| Kunci dipadam selepas sehari | Kunci BYOM tamat selepas 24 jam secara reka bentuk; masukkan semula |
| Lampiran ditolak | Hanya `.md` dan `.txt` sehingga 500 KB diterima |
| Ollama tempatan gagal | Sahkan Base URL (`http://localhost:11434/v1`) dan pelayan Ollama sedang berjalan |
| Streaming berhenti separuh PRD | Kekalkan tab terbuka; guna **Jana Semula PRD** atau sambung penjanaan jika diminta |
| Gelung log masuk atau OAuth | Sahkan `APP_ORIGIN` aplikasi sepadan dengan domain HTTPS sebenar (tiada `/` di hujung) |

## 8. Data & Privasi

- Pelan, soalan, peta ciri, PRD dan tugas disimpan dalam pangkalan data SQLite pelayan di bawah `DATA_DIR` (`data/prd.sqlite` secara lalai).
- Kunci API BYOM kekal dalam pelayar anda sahaja.
- Sandarkan `data/` secara berkala, atau eksport PRD sebagai Markdown/PDF.
- Kandungan janaan AI mungkin mengandungi kesilapan; semak sebelum pelaksanaan produksi.
