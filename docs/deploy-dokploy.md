# Panduan Lengkap Deployment KrafPRD ke VPS Menggunakan Dokploy (Langkah demi Langkah)

Panduan ini disusun **dari sifar hingga berjaya** untuk membantu anda mendeploy aplikasi **KrafPRD** (Backend Rust Axum + Frontend Leptos WASM + Pangkalan Data SQLite) ke VPS anda menggunakan **Dokploy**.

---

## Ringkasan Apa yang Akan Anda Lakukan

Secara ringkas, anda akan melalui 9 fasa berikut:
1. **Prasyarat**: Pastikan VPS, Dokploy, repositori Git, dan domain sudah bersedia.
2. **Sediakan `Dockerfile` & `.dockerignore`**: Tambah dua fail ini di root projek dan *push* ke Git.
3. **Tetapkan DNS Domain**: Arahkan domain anda ke IP VPS.
4. **Cipta Projek & Aplikasi di Dokploy**: Sambungkan repositori Git anda ke Dokploy.
5. **Tetapkan *Environment Variables***: Masukkan tetapan pelayan, admin, dan integrasi pilihan.
6. **Pasang *Persistent Volume***: Pastikan fail pangkalan data SQLite (`prd.sqlite`) tidak hilang apabila *redeploy*.
7. **Tetapkan Domain, HTTPS & Healthcheck**: Aktifkan SSL (Let's Encrypt) dan pemantauan kesihatan pelayan.
8. **Deploy & Semak Log**: Bina container dan pastikan pelayan berjalan pada port `8787`.
9. **Pengesahan, Kemas Kini & Sandaran (*Backup*)**: Uji fungsi utama dan cara menyelenggara aplikasi.

---

## Fasa 0: Prasyarat Sebelum Bermula

Pastikan anda sudah mempunyai perkara berikut sebelum memulakan langkah 1:

1. **VPS dengan Dokploy sudah dipasang**
   - Sekurang-kurangnya **2 vCPU & 4 GB RAM** disyorkan kerana proses kompilasi Rust (`cargo build --release` dan `trunk build --release`) menggunakan RAM yang tinggi.
   - Jika VPS anda hanya mempunyai **2 GB RAM**, pastikan anda sudah menambah **Swap (sekurang-kurangnya 2–4 GB)** di VPS supaya proses *build* Docker tidak terhenti akibat kehabisan memori (*OOM / Exit Code 137*).
2. **Akses ke Panel Dokploy**
   - Biasanya boleh dibuka di `http://<IP-VPS-ANDA>:3000` atau domain panel Dokploy anda.
3. **Akaun Git (GitHub / GitLab)**
   - Kod KrafPRD anda sudah berada dalam repositori Git (sama ada *public* atau *private*).
4. **Satu Nama Domain / Subdomain**
   - Contoh: `krafprd.domainanda.com` (anda perlukan akses ke panel DNS seperti Cloudflare, Namecheap, atau lain-lain).

---

## Fasa 1: Sediakan `Dockerfile` & `.dockerignore` dalam Projek

Secara lalai, repositori ini belum mempunyai `Dockerfile`. Dokploy memerlukan `Dockerfile` di **root projek** untuk membina frontend (WASM) dan backend (Rust) dalam satu *container*.

### Langkah 1.1: Cipta fail `Dockerfile` di root projek

Di komputer anda, buka folder projek KrafPRD dan cipta fail bernama **`Dockerfile`** (tanpa sambungan `.txt`) dengan kandungan tepat seperti di bawah:

```dockerfile
# ---- Peringkat 1: Bina Frontend (Leptos WASM) & Backend (Axum) ----
FROM rust:1-bookworm AS builder

WORKDIR /app

# 1. Pasang sasaran kompilasi WebAssembly dan alat Trunk
RUN rustup target add wasm32-unknown-unknown \
    && cargo install --locked trunk

# 2. Salin semua fail projek ke dalam container
COPY . .

# 3. Bina frontend ke dalam folder crates/app/dist
RUN cd crates/app && trunk build --release

# 4. Bina binari backend produksi (krafprd-server)
RUN cargo build --release -p krafprd-server

# ---- Peringkat 2: Imej Runtime yang Ringan ----
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Salin binari pelayan dan aset statik frontend daripada peringkat builder
COPY --from=builder /app/target/release/krafprd-server /app/krafprd-server
COPY --from=builder /app/crates/app/dist /app/dist

# Cipta direktori untuk pangkalan data SQLite
RUN mkdir -p /app/data

# Tetapan lalai container
ENV PORT=8787 \
    DATA_DIR=/app/data \
    KRAFPRD_STATIC_DIR=/app/dist

EXPOSE 8787

CMD ["/app/krafprd-server"]
```

### Langkah 1.2: Cipta fail `.dockerignore` di root projek

Cipta fail bernama **`.dockerignore`** di root projek supaya folder kompilasi tempatan (`target/`) dan pangkalan data pembangunan (`data/`) tidak dimuat naik semasa Docker membina aplikasi:

```dockerignore
target/
data/
node_modules/
test-results/
.git/
.env
*.db
*.db-shm
*.db-wal
*.sqlite
*.sqlite-shm
*.sqlite-wal
```

### Langkah 1.3: *Commit* dan *Push* ke Git

Jalankan arahan berikut di terminal dalam folder projek anda:

```bash
git add Dockerfile .dockerignore
git commit -m "chore: add Dockerfile and .dockerignore for Dokploy deployment"
git push
```

---

## Fasa 2: Tetapkan DNS Domain Anda

Sebelum menetapkan domain di Dokploy, pastikan domain anda sudah menunjuk ke VPS supaya sijil SSL (HTTPS) dapat dijana secara automatik.

1. Log masuk ke penyedia DNS anda (contoh: **Cloudflare**, Namecheap, GoDaddy).
2. Pergi ke bahagian **DNS Records** dan tambah rekod baharu:
   - **Type**: `A`
   - **Name**: `krafprd` *(jika mahu subdomain `krafprd.domainanda.com`, atau `@` jika guna domain utama)*
   - **IPv4 Address**: `<IP-VPS-ANDA>`
   - **Proxy status (jika guna Cloudflare)**: Mulakan dengan **DNS Only (awan kelabu)** dahulu sehingga SSL berjaya dijana oleh Dokploy. *(Jika mahu aktifkan Proxy Cloudflare kemudian, pastikan mod SSL di Cloudflare ditetapkan kepada **Full (strict)**).*
3. Simpan rekod DNS tersebut.

---

## Fasa 3: Cipta Projek & Aplikasi di Dokploy

1. Log masuk ke papan pemuka **Dokploy** anda.
2. Pada bar sisi kiri, klik **Projects** → klik butang **Create Project**.
3. Masukkan nama projek, contoh: `krafprd`, kemudian klik **Create**.
4. Klik pada projek `krafprd` yang baru dicipta.
5. Klik **Create Service** → pilih **Application**.
6. Beri nama aplikasi, contoh: `krafprd-web`, dan pilih **Create**.

### Langkah 3.1: Sambungkan Repositori Git

1. Anda kini berada di halaman tetapan aplikasi `krafprd-web`. Pastikan anda berada di tab **General**.
2. Di bahagian **Provider**, pilih penyedia Git anda (contoh: **GitHub**).
   - *Nota: Jika GitHub belum disambungkan ke Dokploy, klik **GitHub** di menu tetapan Dokploy (**Settings → Git**) terlebih dahulu untuk memberi kebenaran akses kepada repositori anda.*
3. Pilih **Repository** projek KrafPRD anda.
4. Pilih **Branch** yang ingin di-deploy (contoh: `main`).
5. Klik **Save** pada bahagian Provider.

### Langkah 3.2: Tetapkan Cara Binaan (*Build Type*)

1. Masih di tab **General**, skrol ke bahagian **Build Type**.
2. Pilih **Dockerfile** (bukan Nixpacks).
3. Isi medan berikut:
   - **Docker File**: `Dockerfile`
   - **Docker Context Path**: `.`
   - **Docker Build Stage**: *(biarkan kosong)*
4. Klik **Save**.

---

## Fasa 4: Tetapkan *Environment Variables*

Klik tab **Environment** dalam aplikasi `krafprd-web` di Dokploy. Anda boleh menampal pemboleh ubah di bawah terus ke dalam kotak *Environment Variables* mengikut keperluan anda.

### 4.1 Tetapan Wajib (Mesti Ada)

```env
PORT=8787
DATA_DIR=/app/data
KRAFPRD_STATIC_DIR=/app/dist
APP_ORIGIN=https://krafprd.domainanda.com
```

> **Penting:**
> - Gantikan `https://krafprd.domainanda.com` dengan domain sebenar anda.
> - **Jangan** letak tanda `/` di hujung URL.
> - Nilai `APP_ORIGIN` ini wajib tepat kerana ia digunakan untuk CORS pelayar, pautan balik Google OAuth, dan Stripe redirect.

### 4.2 Tetapan Pentadbir & Log Masuk (Disyorkan)

```env
# Emel yang akan diberi akses penuh ke halaman /admin (asingkan dengan koma jika lebih daripada satu)
ADMIN_EMAILS=emelanda@gmail.com

# Kunci rahsia pilihan untuk akses API /api/admin/* melalui header X-Admin-Key
ADMIN_KEY=gantikan-dengan-rentetan-rawak-yang-panjang

# Benarkan pendaftaran & log masuk menggunakan emel + kata laluan (true atau false)
ALLOW_PASSWORD_AUTH=true
```

### 4.3 Tetapan Pilihan (Tambah Hanya Jika Anda Perlukan)

#### A. Model AI Lalai Pelayan (Fallback LLM)
Jika anda mahu pengguna boleh terus menjana PRD tanpa memasukkan kunci API mereka sendiri di laci BYOM:

```env
LLM_PROVIDER=openai
LLM_PROTOCOL=openai
OPENAI_BASE_URL=https://api.openai.com/v1
OPENAI_API_KEY=sk-xxxx
OPENAI_MODEL=gpt-4o-mini
OPENAI_PRD_MODEL=gpt-4o
```

*(Jika anda mahu pengguna memasukkan kunci API masing-masing sahaja, anda **tidak perlu** menambah bahagian ini.)*

#### B. Log Masuk Google ("Continue with Google")
1. Pergi ke **Google Cloud Console** → **APIs & Services** → **Credentials** → **Create Credentials** → **OAuth client ID** (**Web application**).
2. Pada **Authorized redirect URIs**, masukkan:
   `https://krafprd.domainanda.com/api/auth/google/callback`
3. Salin Client ID & Secret dan masukkan dalam Dokploy Environment:

```env
GOOGLE_CLIENT_ID=xxxx.apps.googleusercontent.com
GOOGLE_CLIENT_SECRET=GOCSPX-xxxx
GOOGLE_REDIRECT_URI=https://krafprd.domainanda.com/api/auth/google/callback
```

#### C. Emel Tetapan Semula Kata Laluan (Resend)
Jika anda mahu ciri *Forgot Password* menghantar emel melalui Resend:

```env
RESEND_API_KEY=re_xxxx
RESEND_FROM=KrafPRD <noreply@domainanda.com>
```

#### D. Pembayaran Stripe
Jika anda mengaktifkan langganan/pembelian melalui Stripe (abaikan jika guna pembayaran QR Manual di `/admin`):

```env
STRIPE_SECRET_KEY=sk_live_xxxx
STRIPE_WEBHOOK_SECRET=whsec_xxxx
STRIPE_PRICE_SUBSCRIPTION=price_xxxx
```

#### E. Analitik Umami (Pilihan)

KrafPRD menyuntik skrip Umami ke dalam SPA semasa runtime, jadi imej Docker yang sama boleh digunakan dengan atau tanpa analitik. Daftar laman di papan pemuka Umami anda (self-host atau Umami Cloud), kemudian tambah:

```env
UMAMI_SCRIPT_URL=https://analytics.domainanda.com/script.js
UMAMI_WEBSITE_ID=xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx
```

> `UMAMI_SCRIPT_URL` mesti boleh diakses dari pelayar pengunjung, bukan dari dalam rangkaian Docker. Selepas menukar nilai ini, redeploy/restart aplikasi. Untuk menjalankan Umami sendiri bersama KrafPRD melalui Docker Compose, lihat [README](../README.md#analytics-umami).

Selepas selesai memasukkan semua pemboleh ubah, klik **Save**.

---

## Fasa 5: Pasang *Persistent Volume* (Wajib untuk SQLite)

KrafPRD menyimpan semua data (pengguna, pelan, PRD, tugas) dalam fail SQLite bernama **`prd.sqlite`** di dalam direktori `DATA_DIR` (`/app/data`). Jika anda tidak memasang *Volume*, **semua data akan hilang setiap kali anda redeploy**.

1. Pergi ke tab **Advanced** → bahagian **Mounts** (atau **Volumes**).
2. Klik **Add Mount** dan pilih **Volume Mount**.
3. Isi butiran berikut:
   - **Volume Name**: `krafprd-data`
   - **Mount Path (di dalam container)**: `/app/data`
4. Klik **Create** / **Save**.

---

## Fasa 6: Tetapkan Domain, HTTPS & Healthcheck

### Langkah 6.1: Tambah Domain & Aktifkan SSL

1. Pergi ke tab **Domains**.
2. Klik **Add Domain** dan isi:
   - **Host**: `krafprd.domainanda.com` *(tanpa `https://`)*
   - **Path**: `/`
   - **Container Port**: `8787`
   - **HTTPS**: **On** (Aktif)
   - **Certificate**: `LetsEncrypt`
3. Klik **Create** / **Save**.

> **Nota Penstriman AI (SSE):**
> Dokploy menggunakan **Traefik** sebagai reverse proxy yang menyokong SSE (*Server-Sent Events*) secara lalai, dan pelayan KrafPRD juga menghantar isyarat *keepalive* setiap 15 saat semasa menjana PRD atau chat semakan.

### Langkah 6.2: Tetapkan *Healthcheck* (Disyorkan)

Supaya Dokploy tahu bila container benar-benar sedia menerima trafik:

1. Pergi ke tab **Advanced** → bahagian **Healthcheck** (jika tersedia dalam versi Dokploy anda), atau tetapkan dalam tetapan container:
   - **Command**: `curl -fsS http://127.0.0.1:8787/api/health || exit 1`
   - **Interval**: `30s`
   - **Timeout**: `10s`
   - **Start Period**: `15s`
2. Klik **Save**.

---

## Fasa 7: Lakukan Deploy Pertama & Pantau Log

1. Pergi ke tab **Deployments**.
2. Klik butang **Deploy**.
3. Buka **Build Logs** untuk melihat proses binaan:
   - Binaan kali pertama akan mengambil masa **5–15 minit** (bergantung kepada kelajuan CPU VPS) kerana ia perlu memuat turun *crate* Rust, memasang `trunk`, membina WASM, dan mengkompilasi `krafprd-server` dalam mod `--release`.
   - Binaan seterusnya akan menjadi lebih pantas jika lapisan Docker di-cache.
4. Apabila binaan selesai dan container bermula, klik tab **Logs** (log runtime) dan pastikan anda nampak baris seperti:
   ```text
   KrafPRD server listening on http://localhost:8787
   ```
   *(Di dalam container ia mendengar pada `0.0.0.0:8787` walaupun log memaparkan `localhost:8787`.)*

---

## Fasa 8: Pengesahan Selepas Deploy

Buka pelayar web anda dan lawati `https://krafprd.domainanda.com`, kemudian semak perkara berikut satu per satu:

1. **Semak API Health**:
   Buka `https://krafprd.domainanda.com/api/health` — ia sepatutnya memaparkan:
   ```json
   {"brand":"KrafPRD","ok":true}
   ```
2. **Semak Halaman Utama & Log Masuk**:
   Pastikan antaramuka dimuatkan dengan betul tanpa ralat di *Browser Console* (`F12`).
3. **Semak Akaun Admin**:
   Daftar atau log masuk menggunakan emel yang anda tetapkan dalam `ADMIN_EMAILS`. Cuba buka `/admin` dan `/dashboard`.
4. **Uji Aliran Penuh Aplikasi**:
   - Masukkan kunci API AI di laci **BYOM** (jika tidak guna *fallback* pelayan).
   - Cipta satu pelan baharu → jawab soalan Penemuan → pilih Teknologi → jana Peta Ciri → jana **PRD** (pastikan teks keluar secara *streaming*) → uji semakan melalui chat → jana Tugas.
5. **Uji Ketahanan Data (*Persistence*)**:
   Cuba klik **Redeploy** sekali lagi di Dokploy atau *restart* container, kemudian muat semula halaman dan pastikan pelan yang anda cipta tadi **masih wujud** (menandakan `/app/data/prd.sqlite` tersimpan dalam volume `krafprd-data`).

---

## Fasa 9: Kemas Kini, Sandaran (*Backup*) & Penyelesaian Masalah

### Cara Kemas Kini Aplikasi
- Setiap kali anda membuat perubahan kod, hanya perlu `git push` ke branch yang disambungkan, kemudian klik **Deploy** di tab **Deployments** Dokploy (atau aktifkan **Auto Deploy** di tab **General** supaya Dokploy membina semula secara automatik setiap kali anda *push*).

### Cara Buat Sandaran (*Backup*) Pangkalan Data
- **Melalui Dokploy**: Gunakan ciri **Backups** pada volume `krafprd-data`.
- **Secara manual di VPS**: Fail pangkalan data `prd.sqlite` berada di dalam direktori volume Docker pada VPS (biasanya di `/var/lib/docker/volumes/krafprd-data/_data/prd.sqlite` atau menggunakan nama volume yang dijana oleh Dokploy).

### Masalah Biasa & Cara Mengatasinya

| Masalah | Punca Biasa | Penyelesaian |
| --- | --- | --- |
| Build berhenti di tengah jalan (`Exit Code 137` / `Killed`) | VPS kehabisan RAM semasa kompilasi Rust | Tambah **Swap 4 GB** di VPS (`fallocate -l 4G /swapfile`) atau naik taraf RAM VPS |
| Ralat CORS / Google OAuth `redirect_uri_mismatch` | `APP_ORIGIN` tidak sama dengan domain HTTPS sebenar atau ada `/` di hujung | Pastikan `APP_ORIGIN=https://krafprd.domainanda.com` (tiada `/` di hujung) dan URI di Google Console sepadan |
| Data hilang selepas *redeploy* | Volume `/app/data` belum dipasang | Semak tab **Advanced → Mounts** dan pastikan volume dipasang ke `/app/data` |
| Penjanaan PRD tergantung (*hang*) | *Response buffering* pada proksi di hadapan VPS (contoh: Cloudflare) | Matikan *buffering* atau uji terus melalui domain tanpa proksi untuk pengesahan |

---

## Fasa 10: Checklist Keselamatan Production (Repo Public + VPS)

Repo KrafPRD kini **public** (MIT). Kod boleh dibaca sesiapa, jadi pastikan perkara berikut disemak pada VPS/Dokploy anda:

### 10.1 Environment Variables (Paling Kritikal)

```env
# Wajib untuk host awam: halang server membuat request ke URL model lokal/privat (SSRF)
ALLOW_LOCAL_LLM=0

# Pastikan tiada slash di hujung
APP_ORIGIN=https://krafprd.domainanda.com

# Kunci admin rawak panjang (contoh jana dengan: openssl rand -hex 32)
ADMIN_KEY=gantikan-dengan-kunci-rawak-panjang
ADMIN_EMAILS=emelanda@gmail.com
```

- Semua secret (`STRIPE_SECRET_KEY`, `GOOGLE_CLIENT_SECRET`, `RESEND_API_KEY`, `OPENAI_API_KEY`, `ADMIN_KEY`) **hanya** dalam env panel hosting — jangan pernah commit ke repo.
- Jangan set `KRAFPRD_MOCK_UPSTREAM` di production (endpoint `/api/mock/*` dimatikan jika env ini tiada).
- Jika mana-mana kunci pernah ter-expose di chat, issue, log, atau commit lama, **rotate** segera.

### 10.2 Rangkaian & VPS

- Firewall: hanya buka port `22` (SSH), `80`, `443`. Tutup akses awam ke panel Dokploy/port admin (akses melalui VPN, IP allowlist, atau SSH tunnel).
- SSH: key-only, matikan login kata laluan root.
- HTTPS: aktif dengan sijil sah (Let's Encrypt/Cloudflare). Paksa redirect HTTP → HTTPS.
- SQLite (`/app/data/prd.sqlite`) hanya dalam volume Docker; jangan letak dalam direktori yang di-serve statik.

### 10.3 Abuse & Beban

- Letakkan reverse proxy/Cloudflare dengan rate limit untuk `/api/auth/*`, `/api/plan/*`, dan endpoint penjanaan AI.
- Pantau penggunaan disk dan saiz SQLite; padam/arkib pelan lama jika perlu.
- Sekatan UI: lampiran `.md`/`.txt` dihadkan 500 KB setiap fail.

### 10.4 Sandaran & Pemulihan

- Backup volume `krafprd-data` (fail `prd.sqlite`) secara berkala ke lokasi luar VPS; backup yang mengandungi data user perlu disulitkan.
- Uji proses restore sekurang-kurangnya sekali.

### 10.5 Penyelenggaraan Kod

- Aktifkan **Dependabot alerts** dan semak `cargo audit` secara berkala.
- Repo sudah mempunyai **Secret scanning** dan **Push protection** di GitHub; jangan matikan.
- Semak log server secara berkala untuk cubaan akses admin atau abuse.
