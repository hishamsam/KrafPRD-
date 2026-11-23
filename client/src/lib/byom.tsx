import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { api, setByomGetter } from "./api";
import type { ByomConfig, ProviderPreset, ServerDefaultInfo, TestConnectionResult } from "./types";

const BYOM_STORAGE_KEY = "speckraf_byom_v1";

const DEFAULT_PRESETS: ProviderPreset[] = [
  {
    id: "openai",
    name: "OpenAI (ChatGPT)",
    protocol: "openai",
    baseUrl: "https://api.openai.com/v1",
    requiresKey: true,
    keyPlaceholder: "sk-...",
    docsUrl: "https://platform.openai.com/api-keys",
    models: [
      { id: "gpt-4.1", label: "GPT-4.1", tier: "flagship" },
      { id: "gpt-4.1-mini", label: "GPT-4.1 Mini", tier: "fast" },
      { id: "gpt-4o", label: "GPT-4o", tier: "flagship" },
      { id: "gpt-4o-mini", label: "GPT-4o Mini", tier: "fast" },
      { id: "o4-mini", label: "o4-mini (Reasoning)", tier: "reasoning" },
    ],
  },
  {
    id: "anthropic",
    name: "Anthropic (Claude)",
    protocol: "anthropic",
    baseUrl: "https://api.anthropic.com/v1",
    requiresKey: true,
    keyPlaceholder: "sk-ant-...",
    docsUrl: "https://console.anthropic.com/settings/keys",
    models: [
      { id: "claude-sonnet-4-5", label: "Claude Sonnet 4.5", tier: "flagship" },
      { id: "claude-opus-4-1", label: "Claude Opus 4.1", tier: "flagship" },
      { id: "claude-3-7-sonnet-latest", label: "Claude 3.7 Sonnet", tier: "flagship" },
      { id: "claude-3-5-haiku-latest", label: "Claude 3.5 Haiku", tier: "fast" },
    ],
  },
  {
    id: "deepseek",
    name: "DeepSeek",
    protocol: "openai",
    baseUrl: "https://api.deepseek.com/v1",
    requiresKey: true,
    keyPlaceholder: "sk-...",
    docsUrl: "https://platform.deepseek.com/api_keys",
    models: [
      { id: "deepseek-chat", label: "DeepSeek V3 (Chat)", tier: "flagship" },
      { id: "deepseek-reasoner", label: "DeepSeek R1 (Reasoner)", tier: "reasoning" },
    ],
  },
  {
    id: "gemini",
    name: "Google Gemini",
    protocol: "gemini",
    baseUrl: "https://generativelanguage.googleapis.com/v1beta",
    requiresKey: true,
    keyPlaceholder: "AIza...",
    docsUrl: "https://aistudio.google.com/apikey",
    models: [
      { id: "gemini-2.5-pro", label: "Gemini 2.5 Pro", tier: "flagship" },
      { id: "gemini-2.5-flash", label: "Gemini 2.5 Flash", tier: "fast" },
    ],
  },
];

const INITIAL_CONFIG: ByomConfig = {
  useServerDefault: false,
  provider: "openai",
  protocol: "openai",
  baseUrl: "https://api.openai.com/v1",
  apiKey: "",
  model: "gpt-4o-mini",
  prdModel: "",
  requiresKey: true,
};

interface ByomContextValue {
  config: ByomConfig;
  providers: ProviderPreset[];
  serverDefault: ServerDefaultInfo;
  loaded: boolean;
  isConfigured: boolean;
  activeDisplayName: string;
  drawerOpen: boolean;
  setDrawerOpen: (open: boolean) => void;
  saveConfig: (next: ByomConfig) => void;
  testConfig: (candidate: ByomConfig) => Promise<TestConnectionResult>;
}

const ByomContext = createContext<ByomContextValue | null>(null);

function loadStoredConfig(): ByomConfig {
  try {
    const raw = localStorage.getItem(BYOM_STORAGE_KEY);
    if (!raw) return INITIAL_CONFIG;
    const parsed = JSON.parse(raw);
    return { ...INITIAL_CONFIG, ...parsed };
  } catch {
    return INITIAL_CONFIG;
  }
}

export function ByomProvider({ children }: { children: ReactNode }) {
  const [config, setConfig] = useState<ByomConfig>(loadStoredConfig);
  const [providers, setProviders] = useState<ProviderPreset[]>(DEFAULT_PRESETS);
  const [serverDefault, setServerDefault] = useState<ServerDefaultInfo>({
    configured: false,
    provider: "openai",
    model: "gpt-4o-mini",
    prdModel: "gpt-4o-mini",
  });
  const [loaded, setLoaded] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);

  useEffect(() => {
    api
      .listProviders()
      .then((res) => {
        if (res.providers?.length) setProviders(res.providers);
        if (res.serverDefault) {
          setServerDefault(res.serverDefault);
          try {
            const hasSaved = localStorage.getItem(BYOM_STORAGE_KEY);
            if (!hasSaved && res.serverDefault.configured) {
              setConfig((prev) => {
                const next = { ...prev, useServerDefault: true };
                setByomGetter(() => next);
                return next;
              });
            }
          } catch {
            /* ignore */
          }
        }
      })
      .catch(() => {
        /* keep fallback presets */
      })
      .finally(() => setLoaded(true));
  }, []);

  useEffect(() => {
    setByomGetter(() => config);
  }, [config]);

  const saveConfig = useCallback((next: ByomConfig) => {
    setConfig(next);
    setByomGetter(() => next);
    try {
      localStorage.setItem(BYOM_STORAGE_KEY, JSON.stringify(next));
    } catch {
      /* ignore */
    }
  }, []);

  const testConfig = useCallback(async (candidate: ByomConfig) => {
    return api.testLlm(candidate);
  }, []);

  const isConfigured = useMemo(() => {
    if (config.useServerDefault) return serverDefault.configured;
    if (!config.model.trim() || !config.baseUrl.trim()) return false;
    return config.requiresKey ? Boolean(config.apiKey.trim()) : true;
  }, [config, serverDefault]);

  const activeDisplayName = useMemo(() => {
    if (config.useServerDefault) {
      return serverDefault.configured ? serverDefault.model : "Server (.env)";
    }
    const preset = providers.find((p) => p.id === config.provider);
    const modelObj = preset?.models.find((m) => m.id === config.model);
    return modelObj?.label || config.model || preset?.name || "BYOM";
  }, [config, providers, serverDefault]);

  const value = useMemo<ByomContextValue>(
    () => ({
      config,
      providers,
      serverDefault,
      loaded,
      isConfigured,
      activeDisplayName,
      drawerOpen,
      setDrawerOpen,
      saveConfig,
      testConfig,
    }),
    [config, providers, serverDefault, loaded, isConfigured, activeDisplayName, drawerOpen, saveConfig, testConfig],
  );

  return <ByomContext.Provider value={value}>{children}</ByomContext.Provider>;
}

export function useByom() {
  const ctx = useContext(ByomContext);
  if (!ctx) throw new Error("useByom must be used within ByomProvider");
  return ctx;
}
