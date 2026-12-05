export type DisplayFormat =
  | "remainingWithPercent"
  | "usedOverTotal"
  | "remainingWithSpeed"
  | "compactRemaining";

export type TaskbarPosition =
  | "taskbarRight"
  | "taskbarLeft"
  | "floatingOverlay";

export type FetchMode = "httpCookiePoll" | "webViewCompat";

export type ConnectionStatus =
  | "online"
  | "offlineCached"
  | "sessionExpired"
  | "notConfigured"
  | "demo";

export type AlertLevel = "normal" | "warning" | "critical" | "inactive";

export type ThemePreference = "system" | "dark" | "light";

export interface CustomParserRules {
  remainingRegex: string | null;
  usedRegex: string | null;
  totalRegex: string | null;
  balanceRegex: string | null;
  packageRegex: string | null;
  cycleEndRegex: string | null;
}

export interface AppConfig {
  portalUrl: string;
  flowPageUrl: string | null;
  refreshIntervalMinutes: number;
  displayFormat: DisplayFormat;
  showTaskbarWidget: boolean;
  taskbarPosition: TaskbarPosition;
  taskbarOffsetX: number;
  warningGb: number;
  warningPercent: number;
  criticalGb: number;
  criticalPercent: number;
  enableLowTrafficNotifications: boolean;
  enableSessionExpiredNotifications: boolean;
  autoStart: boolean;
  fetchMode: FetchMode;
  theme: ThemePreference;
  demoMode: boolean;
  customRules: CustomParserRules;
}

export interface TrafficSnapshot {
  remainingMb: number;
  usedMb: number;
  totalMb: number;
  remainingPercent: number;
  packageName: string | null;
  balanceYuan: number | null;
  cycleEndDate: string | null;
  daysRemaining: number | null;
  dailyBudgetMb: number | null;
  accountName: string | null;
  onlineState: string | null;
  sourceUrl: string;
  fetchedAt: string;
}

export interface NetSpeed {
  downloadBps: number;
  uploadBps: number;
}

export interface DailyUsageEntry {
  date: string;
  usedMb: number;
  startUsedMb: number;
  endUsedMb: number;
  remainingMbEnd: number;
}

export interface TrendSummary {
  days: DailyUsageEntry[];
  todayUsedGb: number;
  sevenDayAvgGb: number;
  cycleTotalUsedGb: number;
  projectedDaysLeft: number | null;
  willExceedCycle: boolean;
}

export interface DiagnosticResult {
  url: string;
  isLoginPage: boolean;
  parsed: TrafficSnapshot | null;
  candidateLinks: [string, string][];
  sanitizedExcerpt: string;
  parseNotes: string[];
}

export interface AppStatePayload {
  status: ConnectionStatus;
  alertLevel: AlertLevel;
  snapshot: TrafficSnapshot | null;
  trend: TrendSummary;
  netSpeed: NetSpeed;
  config: AppConfig;
  hasSavedCredentials: boolean;
  savedUsername: string | null;
  lastError: string | null;
  taskbarText: string;
  taskbarSubtext: string | null;
  taskbarProgress: number | null;
}
