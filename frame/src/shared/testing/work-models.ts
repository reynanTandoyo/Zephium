import type {
  WorkAiAppIdV1,
  WorkAiAppStateV1,
  WorkAiAppV1,
  WorkKeyStateV1,
  WorkModelEntry,
  WorkModelProvider,
  WorkModelReasoning,
  WorkModelRole,
  WorkModelsV1,
} from "$shared/ipc/bindings";

const WIRE = {
  anthropic: "anthropic_messages",
  open_ai: "open_ai_responses",
  google: "gemini",
  deep_seek: "chat_completions",
  open_router: "chat_completions",
  xai: "open_ai_responses",
  mistral: "chat_completions",
  groq: "chat_completions",
  cerebras: "chat_completions",
  compatible: "chat_completions",
  claude_code: "cli",
  antigravity: "cli",
  open_code: "cli",
  cloud: "anthropic_messages",
} as const;

const SLUG = {
  anthropic: "anthropic",
  open_ai: "openai",
  google: "google",
  deep_seek: "deepseek",
  open_router: "openrouter",
  xai: "xai",
  mistral: "mistral",
  groq: "groq",
  cerebras: "cerebras",
  compatible: "compatible",
  claude_code: "claude-code",
  antigravity: "antigravity",
  open_code: "opencode",
  cloud: "zephium",
} as const;

export function entry(
  provider: WorkModelProvider,
  model: string,
  name: string,
  recommended: boolean,
  roles: WorkModelRole[] = ["lead", "page", "light"],
  details: Partial<WorkModelEntry> = {},
): WorkModelEntry {
  return {
    id: `${SLUG[provider]}/${model}`,
    model: { provider, wire: WIRE[provider], model },
    display_name: name,
    roles,
    recommended,
    context_window: 1_000_000,
    max_output: 128_000,
    supports: {
      tools: true,
      vision: true,
      prompt_cache: true,
      reasoning: true,
      native_search: true,
    },
    price: { input: 2_000_000, cached_input: 200_000, output: 10_000_000 },
    ...details,
  };
}

const usd = (input: number, output: number) => ({
  input: input * 1_000_000,
  cached_input: input * 100_000,
  output: output * 1_000_000,
});
const blind = {
  tools: true,
  vision: false,
  prompt_cache: true,
  reasoning: true,
  native_search: false,
};

/** What an AI app's models support: it is a model, not an agent, and sees no images. */
const subscription = {
  tools: true,
  vision: false,
  prompt_cache: false,
  reasoning: true,
  native_search: false,
};
const free = { input: 0, cached_input: 0, output: 0 };

const builtin: WorkModelEntry[] = [
  entry("anthropic", "claude-opus-5-5", "Claude Opus 5.5", true, ["lead"], { price: usd(4, 20) }),
  entry("anthropic", "claude-sonnet-5-5", "Claude Sonnet 5.5", true, ["lead", "page"]),
  entry("anthropic", "claude-haiku-4-5-20251001", "Claude Haiku 4.5", true, ["page", "light"], {
    context_window: 200_000,
    price: usd(1, 5),
  }),
  entry("anthropic", "claude-fable-5-1", "Claude Fable 5.1", false, ["lead"], {
    price: usd(10, 50),
  }),
  entry("open_ai", "gpt-6-luna", "GPT-6 Luna", true, ["lead", "page", "light"], {
    context_window: 1_050_000,
    price: usd(0.1, 0.5),
  }),
  entry("open_ai", "gpt-6-sol", "GPT-6 Sol", true, ["lead", "page"], { context_window: 1_050_000 }),
  entry("open_ai", "gpt-6-astra", "GPT-6 Astra", false, ["lead"], {
    context_window: 1_050_000,
    price: usd(10, 50),
  }),
  entry("google", "gemini-3.1-pro-preview", "Gemini 3.1 Pro", true, ["lead"], {
    context_window: 1_048_576,
    price: usd(2, 12),
  }),
  entry("google", "gemini-3.8-flash", "Gemini 3.8 Flash", true, ["lead", "page"], {
    context_window: 1_048_576,
    price: usd(0.75, 3.75),
  }),
  entry("deep_seek", "deepseek-v4-pro", "DeepSeek V4 Pro", true, ["lead"], {
    supports: blind,
    price: usd(1.32, 3.96),
  }),
  entry("open_router", "anthropic/claude-sonnet-5.5", "Claude Sonnet 5.5", true, ["lead", "page"], {
    supports: { ...blind, vision: true },
  }),
  entry("claude_code", "opus", "Claude Opus", false, ["lead"], {
    supports: subscription,
    price: free,
  }),
  entry("claude_code", "sonnet", "Claude Sonnet", true, ["lead", "page"], {
    supports: subscription,
    price: free,
  }),
  entry("claude_code", "haiku", "Claude Haiku", true, ["page", "light"], {
    supports: subscription,
    price: free,
  }),
  entry("antigravity", "gemini-3-pro", "Gemini 3 Pro", true, ["lead", "page"], {
    supports: subscription,
    price: free,
  }),
  entry("antigravity", "gemini-3-flash", "Gemini 3 Flash", true, ["page", "light"], {
    supports: subscription,
    price: free,
  }),
];

const ALL: WorkModelReasoning[] = ["low", "medium", "high", "xhigh", "max"];

/** What Rust offers each fixture model as a lead (`models::efforts`). */
function levels(item: WorkModelEntry): WorkModelReasoning[] {
  const model = item.model.model;
  switch (item.model.provider) {
    case "anthropic":
      return model.startsWith("claude-haiku-4") ? ["low", "medium", "high"] : ALL;
    case "open_ai":
      return model.startsWith("gpt-6") ? ALL : ["low", "medium", "high"];
    case "claude_code":
      return ALL;
    case "google":
    case "open_router":
    case "antigravity":
      return ["low", "medium", "high"];
    case "deep_seek":
      return ["low", "high"];
    default:
      return [];
  }
}

const APPS: Record<WorkAiAppIdV1, { provider: WorkModelProvider; name: string; command: string }> =
  {
    claude_code: {
      provider: "claude_code",
      name: "Claude Code",
      command: "irm https://claude.ai/install.ps1 | iex",
    },
    antigravity: { provider: "antigravity", name: "Antigravity", command: "" },
    open_code: { provider: "open_code", name: "OpenCode", command: "npm install -g opencode-ai" },
  };

/** An AI app as the native scan reports it; Antigravity has no install command, only a page. */
export function aiApp(
  app: WorkAiAppIdV1,
  state: WorkAiAppStateV1,
  version: string | null = state === "ready" || state === "sign_in_needed" ? "1.0.0" : null,
): WorkAiAppV1 {
  const row = APPS[app];
  return {
    app,
    provider: row.provider,
    name: row.name,
    state,
    version,
    install: {
      command: row.command || null,
      url: `https://example.test/${app}`,
    },
  };
}

export const PROFILE = "00000000000000000000000001";

export function models(options: {
  keys?: Partial<Record<WorkModelProvider, WorkKeyStateV1>>;
  base?: string;
  lead?: string | null;
  chosen?: string | null;
  effort?: WorkModelReasoning;
  /** The model the Ask panel runs (the page role), chosen or defaulted. */
  page?: string | null;
  /** The effort the page model runs at; its default when left out. */
  pageEffort?: WorkModelReasoning;
  /** The AI apps' scan; an app left out is not installed. */
  apps?: Partial<Record<WorkAiAppIdV1, WorkAiAppStateV1>>;
}): WorkModelsV1 {
  const efforts = builtin
    .map((item) => ({ id: item.id, levels: levels(item) }))
    .filter((row) => row.levels.length);
  const lead = efforts.find((row) => row.id === options.lead)?.levels;
  const pageLevels = efforts.find((row) => row.id === options.page)?.levels;
  // The view carries only what the picker reads; the hosted block it once had is gone.
  return {
    version: 1,
    profile: PROFILE,
    entries: builtin,
    chosen: { lead: options.chosen ?? null, page: options.page ?? null, light: null },
    effective: { lead: options.lead ?? null, page: options.page ?? null, light: null },
    providers: (
      [
        "claude_code",
        "antigravity",
        "open_code",
        "anthropic",
        "open_ai",
        "google",
        "xai",
        "mistral",
        "deep_seek",
        "groq",
        "cerebras",
        "open_router",
        "compatible",
      ] as const
    ).map((provider) => ({
      provider,
      key: options.keys?.[provider] ?? "missing",
      base: provider === "compatible" ? (options.base ?? null) : null,
      app:
        provider === "claude_code" || provider === "antigravity" || provider === "open_code"
          ? aiApp(provider, options.apps?.[provider] ?? "missing")
          : null,
    })),
    fault: null,
    efforts,
    effort: lead?.length
      ? (options.effort ??
        (lead.includes("medium") ? "medium" : (lead.find((level) => level !== "low") ?? null)))
      : null,
    page_effort: pageLevels?.length
      ? (options.pageEffort ??
        (pageLevels.includes("medium")
          ? "medium"
          : (pageLevels.find((level) => level !== "low") ?? null)))
      : null,
  } as WorkModelsV1;
}
