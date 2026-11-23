export interface TechOption {
  value: string;
  label: string;
}

export const frontendOptions: TechOption[] = [
  { value: "nextjs", label: "Next.js" },
  { value: "react", label: "React (Vite)" },
  { value: "tanstack-start", label: "TanStack Start" },
  { value: "remix", label: "React Router 7 / Remix" },
  { value: "astro", label: "Astro" },
  { value: "vue", label: "Vue.js" },
  { value: "nuxt", label: "Nuxt" },
  { value: "svelte", label: "Svelte" },
  { value: "sveltekit", label: "SvelteKit" },
  { value: "solid", label: "Solid / SolidStart" },
  { value: "qwik", label: "Qwik" },
  { value: "angular", label: "Angular" },
  { value: "htmx", label: "HTMX + Server-rendered" },
  { value: "flutter", label: "Flutter" },
  { value: "react-native", label: "React Native" },
  { value: "expo", label: "Expo (React Native)" },
  { value: "swiftui", label: "SwiftUI (iOS native)" },
  { value: "jetpack-compose", label: "Jetpack Compose (Android native)" },
  { value: "tauri", label: "Tauri (Desktop)" },
  { value: "electron", label: "Electron (Desktop)" },
];

export const backendOptions: TechOption[] = [
  { value: "nodejs", label: "Node.js (Express / Fastify)" },
  { value: "nestjs", label: "NestJS" },
  { value: "hono", label: "Hono" },
  { value: "elysia", label: "Elysia (Bun)" },
  { value: "bun", label: "Bun Runtime" },
  { value: "deno", label: "Deno" },
  { value: "python", label: "Python (FastAPI / Django)" },
  { value: "go", label: "Go (Fiber / Echo)" },
  { value: "rust", label: "Rust (Axum / Actix)" },
  { value: "laravel", label: "Laravel (PHP)" },
  { value: "ruby", label: "Ruby on Rails" },
  { value: "spring-boot", label: "Java (Spring Boot)" },
  { value: "dotnet", label: ".NET (ASP.NET Core)" },
  { value: "cloudflare-workers", label: "Cloudflare Workers" },
  { value: "edge-functions", label: "Edge Functions (Vercel / Netlify)" },
  { value: "convex", label: "Convex (BaaS)" },
  { value: "supabase", label: "Supabase (BaaS)" },
  { value: "firebase", label: "Firebase (BaaS)" },
  { value: "appwrite", label: "Appwrite (BaaS)" },
  { value: "pocketbase", label: "PocketBase (BaaS)" },
];

export const databaseOptions: TechOption[] = [
  { value: "postgresql", label: "PostgreSQL" },
  { value: "neon", label: "Neon (Serverless Postgres)" },
  { value: "supabase", label: "Supabase (Postgres)" },
  { value: "prisma-postgres", label: "Prisma Postgres" },
  { value: "mysql", label: "MySQL" },
  { value: "planetscale", label: "PlanetScale (MySQL)" },
  { value: "sqlite", label: "SQLite" },
  { value: "turso", label: "Turso (libSQL)" },
  { value: "cloudflare-d1", label: "Cloudflare D1" },
  { value: "mongodb", label: "MongoDB" },
  { value: "firebase", label: "Firebase / Firestore" },
  { value: "convex", label: "Convex" },
  { value: "redis", label: "Redis / Upstash" },
  { value: "dynamodb", label: "DynamoDB" },
  { value: "cockroachdb", label: "CockroachDB" },
  { value: "clickhouse", label: "ClickHouse (Analytics)" },
];

export const deploymentOptions: TechOption[] = [
  { value: "vercel", label: "Vercel" },
  { value: "netlify", label: "Netlify" },
  { value: "cloudflare-pages", label: "Cloudflare Pages / Workers" },
  { value: "railway", label: "Railway" },
  { value: "render", label: "Render" },
  { value: "fly", label: "Fly.io" },
  { value: "koyeb", label: "Koyeb" },
  { value: "northflank", label: "Northflank" },
  { value: "deno-deploy", label: "Deno Deploy" },
  { value: "aws", label: "AWS (Amplify / ECS / Lambda)" },
  { value: "gcp", label: "Google Cloud (Cloud Run)" },
  { value: "azure", label: "Azure (App Service)" },
  { value: "hetzner", label: "Hetzner Cloud" },
  { value: "digitalocean", label: "DigitalOcean (App Platform)" },
  { value: "vps", label: "VPS (Self-managed)" },
  { value: "coolify", label: "Coolify (Self-host PaaS)" },
  { value: "docker", label: "Docker / Kubernetes" },
];

export const techLayers = [
  { key: "frontend", options: frontendOptions, accent: "bg-primary/10 text-primary" },
  { key: "backend", options: backendOptions, accent: "bg-success/12 text-success" },
  { key: "database", options: databaseOptions, accent: "bg-warning/15 text-warning" },
  { key: "deployment", options: deploymentOptions, accent: "bg-accent text-foreground" },
] as const;
