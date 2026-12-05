/** Speed and capacity budgets for Mail (T-313 / T-401). */
export const MAIL_PERF_BUDGETS = {
  folderOpenFromCacheMs: 150,
  messageOpenCachedMs: 300,
  listScrollFrameMs: 16,
  listRows: 10_000,
  maxCachedRowsPerFolder: 20_000,
  maxAccounts: 16,
} as const;
