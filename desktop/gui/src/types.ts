/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

export type Language = "zh" | "en";
export type Theme = "system" | "light" | "dark";
export type SideChoice = "both" | "t" | "ct";
export type WorkspaceSection = "library" | "analysis" | "batch" | "logs" | "settings" | "tools";

export type ActivityLogLevel = "debug" | "info" | "warn" | "error";

export interface AppLogEntry {
  id: string;
  timestampMs: number;
  level: ActivityLogLevel;
  source: string;
  message: string;
}

export interface ServerDiagnostics {
  revision: number;
  session: string;
  logError: string | null;
  logPath: string | null;
  entries: AppLogEntry[];
}

export type Phase =
  | "idle"
  | "analyzing"
  | "analysisFailed"
  | "openingArchive"
  | "archive"
  | "selecting"
  | "converting"
  | "validationFailed"
  | "complete";

export interface RoundNotice {
  matchRound: number;
  disconnected: boolean;
  rolledBack: boolean;
  replayed: boolean;
}

export interface RoundInfo {
  notice?: RoundNotice | null;
  round: number;
  durationSeconds: number;
  tPlayers: number;
  ctPlayers: number;
  status: "recommended" | "partial" | "suspicious";
  problems: string[];
  selectedByDefault: boolean;
}

export interface AnalysisResult {
  analysisId: string;
  sourcePath: string;
  fileName: string;
  demoSha256: string;
  map: string;
  demoSource?: DemoSource | null;
  players: AnalysisPlayerSummary[];
  replayInput: ReplayInputSummary;
  rounds: RoundInfo[];
}

export interface ReplayInputSummary {
  status: "available" | "limited" | "unknown";
  playerRows: number;
  commandRows: number;
  actionRows: number;
  subtickRows: number;
  attackHistoryRows: number;
}

export interface RoundOutcome {
  round: number;
  tick: number;
  winnerSide: number;
  winnerTeam: "a" | "b" | string;
  reason?: string | null;
}

export interface FriendlyFireSummary {
  enabled?: boolean | null;
  evidence: "serverConVar" | "serverConVarChanged" | "observedDamage" | "conflictingEvidence" | "unavailable" | string;
  damageEvents: number;
  damage: number;
}

export interface MatchTeamScore {
  score: number;
  name?: string | null;
}

export interface MatchScoreSummary {
  teamA: MatchTeamScore;
  teamB: MatchTeamScore;
  status?: "final" | "completed" | "snapshot" | string;
}

export interface DemoSource {
  name: string;
  evidence: "serverName" | "fileName" | string;
}

export interface SteamProfile {
  steamId: string;
  personaName: string;
  avatarUrl: string;
  avatarFrameUrl?: string | null;
  profileUrl: string;
}

export interface AnalysisPlayerSummary {
  name: string;
  steamId: string;
  side: string;
  playerColor?: string | null;
  team: "a" | "b" | "unknown" | string;
  teamName?: string | null;
  rounds: number;
  rows: number;
  score?: number | null;
  kills?: number | null;
  deaths?: number | null;
  assists?: number | null;
  mvps?: number | null;
  details?: PlayerDetails | null;
}

export interface PlayerDetails {
  sensitivity?: {
    methodVersion: number;
    yaw: SensitivityAxisEstimate;
    pitch: SensitivityAxisEstimate;
  } | null;
  headshotKills?: number | null;
  totalDamage?: number | null;
  statsRounds?: number | null;
  firstKills?: number | null;
  firstDeaths?: number | null;
  twoKRounds?: number | null;
  threeKRounds?: number | null;
  fourKRounds?: number | null;
  fiveKRounds?: number | null;
  crosshairCodes?: string[];
  viewmodels?: ViewmodelEvidence[];
  cosmetics?: CosmeticEvidence[];
  musicKitIds?: number[];
}

export interface SensitivityAxisEstimate {
  discoverySamples: number;
  heldoutSamples: number;
  status: "supported" | "insufficient" | "unsupported";
  sensitivity?: number;
  stepDegrees?: number;
  adjustedScore?: number;
  heldoutCoverage?: number;
}

export interface ViewmodelEvidence {
  fov?: number | null;
  offsetX?: number | null;
  offsetY?: number | null;
  offsetZ?: number | null;
}

export interface CosmeticEvidence {
  kind: "weapon" | "knife" | "glove" | "agent" | string;
  side?: "t" | "ct" | string | null;
  itemDefIndex?: number | null;
  itemName?: string | null;
  paintKit?: number | null;
  finishName?: string | null;
  seed?: number | null;
  wear?: number | null;
  quality?: number | null;
  stattrakCounter?: number | null;
  originalOwnerSteamId?: string | null;
  itemAccountId?: number | null;
  itemId?: string | null;
  customName?: string | null;
  stickers?: StickerEvidence[];
  charms?: CharmEvidence[];
  inspectCommand?: string | null;
  inspectUrl?: string | null;
}

export interface StickerEvidence {
  slot: number;
  stickerId: number;
  wear: number;
  offsetX: number;
  offsetY: number;
  scale?: number | null;
  rotation?: number | null;
}

export interface CharmEvidence {
  slot: number;
  charmId: number;
  offsetX: number;
  offsetY: number;
  offsetZ: number;
  seed?: number | null;
  highlight?: number | null;
  stickerId?: number | null;
}

export interface LibraryPlayerSummary {
  name: string;
  steamId: string;
  side: string;
  playerColor?: string | null;
  team: "a" | "b" | "unknown" | string;
  rounds: number;
  files: number;
  teamName?: string | null;
  score?: number | null;
  kills?: number | null;
  deaths?: number | null;
  assists?: number | null;
  mvps?: number | null;
}

export interface LibraryAvatarOverride {
  steamId: string;
  path: string;
  sha256: string;
}

export interface DemoLibraryEntry {
  root: string;
  manifestPath: string;
  demoPath: string;
  demoId: string;
  demoSha256: string;
  displayName?: string | null;
  note?: string | null;
  map: string;
  tickRate: number;
  abi: number;
  formatVersion: number;
  compatibility: "current" | "unsupported";
  modifiedAtMs: number;
  rounds: number;
  files: number;
  players: LibraryPlayerSummary[];
  avatarOverrides?: LibraryAvatarOverride[];
  score?: MatchScoreSummary | null;
  scoreIsSnapshot?: boolean;
  metadataStatus?: "current" | "missing" | "stale" | "invalid" | string;
  sourcePath?: string | null;
  sourceAvailable?: boolean;
  sourceModifiedAtMs?: number | null;
  playedAt?: string | null;
  sourceSizeBytes?: number | string | null;
  durationSeconds?: number | null;
  demoPatchVersion?: number | string | null;
  demoVersionName?: string | null;
  serverName?: string | null;
  demoSource?: DemoSource | null;
  converterVersion?: string | null;
  series?: {
    id: string;
    order: number;
    mapCount: number;
    evidence: "hltvFilenameExactRoster" | string;
  } | null;
}

export interface WorkspaceBackground {
  dataUrl: string;
  width: number;
  height: number;
  bytes: number;
}

export interface RefreshArchiveMetadataResult {
  manifestPath: string;
  infoPath: string;
  displayName: string;
  sourcePath: string;
}

export interface ResolveArchiveSourceResult {
  sourcePath: string;
}

export interface RefreshLibraryMetadataResult {
  demosScanned: number;
  demosMatched: number;
  archivesUpdated: number;
  archivesCurrent: number;
  archivesUnmatched: number;
  sourceUnmatched: number;
  sourcePaths: Record<string, string>;
  failures: string[];
}

export interface ImportArchivesResult {
  archivesFound: number;
  archivesImported: number;
  duplicatesSkipped: number;
  archivesRejected: number;
  failures: string[];
}

export interface DemoLibrarySkipped {
  path: string;
  message: string;
}

export interface DemoLibraryScan {
  root: string;
  entries: DemoLibraryEntry[];
  skipped: DemoLibrarySkipped[];
}

export interface DemoSourcePreflight {
  sourcePath: string;
  sourceSizeBytes: number | string;
  sourceModifiedAtMs?: number | null;
  compressed: boolean;
  matches: DemoLibraryEntry[];
}

export interface OutputPreflight {
  root: string;
  exists: boolean;
}

export interface CommandErrorDto {
  code: string;
  message: string;
  telemetryErrorCode?: string;
  path?: string;
}

export interface PlayerSummary {
  team: string | number;
  name: string;
  steamId: string;
  rounds: number;
  files: number;
  side?: string | null;
  playerColor?: string | null;
  matchTeam?: string | null;
  teamName?: string | null;
  score?: number | null;
  kills?: number | null;
  deaths?: number | null;
  assists?: number | null;
  mvps?: number | null;
  details?: PlayerDetails | null;
}

export interface CosmeticSummary {
  requested: boolean | null;
  stickerRequested: boolean | null;
  charmRequested: boolean | null;
  files: number;
  stickerFiles: number;
  charmFiles: number;
  preset?: "basic" | "full" | null;
}

export interface ConversionSummary {
  root: string;
  manifestPath: string;
  filesWritten: number;
  validatedFiles: number;
  outputBytes: number | string;
  roundsExported: number;
  voice: {
    requested: boolean | null;
    sidecars: number;
  };
  cosmetics: CosmeticSummary;
  commands: {
    goRound: string;
    goSequence: string;
  };
}

export interface ManifestArchiveIssue {
  code: string;
  severity: "warning" | "error";
  message: string;
  round?: number | null;
  path?: string | null;
}

export interface ManifestArchiveRound {
  notice?: RoundNotice | null;
  round: number;
  files: number;
  tSteamIds?: string[];
  ctSteamIds?: string[];
  cosmeticFiles: number;
  stickerFiles: number;
  charmFiles: number;
  durationSeconds?: number | null;
  pistolRound?: boolean | null;
  cutReason?: string | null;
  scoreboard?: {
    tScore: number;
    ctScore: number;
    tTeamName?: string | null;
    ctTeamName?: string | null;
  } | null;
  sequenceLength: number;
  available: boolean;
  commands: ConversionSummary["commands"];
}

export interface ManifestArchive {
  root: string;
  manifestPath: string;
  demoPath: string;
  demoId: string;
  demoSha256: string;
  map: string;
  tickRate: number;
  abi: number;
  formatVersion: number;
  compatibility: string;
  totalFiles: number;
  playableFiles: number;
  outputBytes: number | string;
  playable: boolean;
  players: PlayerSummary[];
  voice: {
    requested: boolean | null;
    sidecars: number;
    rounds: number[];
  };
  cosmetics: CosmeticSummary;
  rounds: ManifestArchiveRound[];
  issues: ManifestArchiveIssue[];
  displayName: string;
  note?: string | null;
  metadataStatus: string;
  sourcePath?: string | null;
  sourceModifiedAtMs?: number | null;
  durationSeconds?: number | null;
  demoPatchVersion?: number | null;
  demoVersionName?: string | null;
  demoSource?: DemoSource | null;
  score?: MatchScoreSummary | null;
  roundOutcomes?: RoundOutcome[];
  friendlyFire?: FriendlyFireSummary | null;
  converterVersion?: string | null;
}

export interface ConverterSettings {
  experimentalFastParse: boolean;
  side: SideChoice;
  fullRound: boolean;
  maxRoundSeconds: number;
  exportVoice: boolean;
  exportCosmetics: boolean;
}

export interface LocalEnvironmentSettings {
  cs2Path: string;
  demoRoots: string[];
  soundNotifications: boolean;
}

export interface Cs2InstallCandidate {
  path: string;
  gameCsgoPath: string;
  source: string;
  label: string;
}

export interface PlaybackReleaseStatus {
  appVersion: string;
  currentVersion?: string | null;
}

export interface PlaybackUpdateRelease {
  latestVersion: string;
  updateAvailable: boolean;
  notes?: string | null;
}

export type PlaybackUpdatePhase = "idle" | "checking" | "current" | "available" | "unavailable" | "error";

export interface PlaybackUpdateStatus {
  phase: PlaybackUpdatePhase;
  latestVersion?: string;
  notes?: string | null;
  error?: string;
}

export interface PlaybackInstallResult {
  version: string;
  installedFiles: number;
}

export type PlaybackInstallPhase = "checking" | "downloading" | "verifying" | "installing";

export interface PlaybackInstallProgress {
  phase: PlaybackInstallPhase;
  downloadedBytes?: number;
  totalBytes?: number;
}

export type GuiUpdatePhase =
  | "idle"
  | "checking"
  | "current"
  | "available"
  | "downloading"
  | "installing"
  | "error";

export interface GuiUpdateStatus {
  phase: GuiUpdatePhase;
  currentVersion: string;
  availableVersion?: string;
  notes?: string;
  downloadedBytes?: number;
  totalBytes?: number;
}

export interface ServerConfigIssue {
  path: string;
  code: string;
  message: string;
}

export interface ServerConfigValidation {
  valid: boolean;
  errors: ServerConfigIssue[];
  warnings: ServerConfigIssue[];
  unknownPaths: string[];
}

export interface ServerConfigDocument {
  configPath: string;
  source: "installed" | "builtInDefault";
  json: string;
  fingerprint?: string | null;
  validation: ServerConfigValidation;
  reloadCommand: string;
}

export type LogLevel = "info" | "warning" | "error";

export type TaskPhase = "decompressing" | "parsing" | "analyzing" | "exporting" | "voice" | "validating" | "complete";

export type ConversionProgressEvent =
  | { event: "analysisStarted" }
  | { event: "analysisFinished"; selectedRounds: number; estimatedFiles: number }
  | { event: "roundSkipped"; round: number; reason: string }
  | { event: "roundStarted"; round: number }
  | { event: "playerSkipped"; round: number; reason: string }
  | {
      event: "playerWritten";
      playerName: string;
      side: string;
    }
  | { event: "roundFinished"; round: number }
  | { event: "artifactsWritingStarted"; root: string; artifacts: number }
  | { event: "artifactWritten"; path: string }
  | { event: "finished"; manifestPath: string };

export type TaskEvent =
  | { kind: "phase"; phase: TaskPhase }
  | { kind: "log"; level: LogLevel; message: string }
  | { kind: "progress"; progress: ConversionProgressEvent };

export type BatchStatus =
  | "pending"
  | "running"
  | "stopping"
  | "paused"
  | "completed"
  | "completedWithErrors";

export type BatchItemStatus = "pending" | "running" | "completed" | "failed";
export type BatchItemPhase =
  | "queued"
  | "decompressing"
  | "parsing"
  | "analyzing"
  | "converting"
  | "voice"
  | "validating"
  | "complete"
  | "failed";

export interface BatchError {
  code: string;
  message: string;
  path?: string | null;
}

export interface BatchItem {
  itemId: string;
  sourcePath: string;
  relativePath: string;
  fileName: string;
  sizeBytes: string;
  modifiedAtMs?: number | null;
  replaceExisting?: boolean;
  status: BatchItemStatus;
  phase: BatchItemPhase;
  attempts: number;
  demoSha256?: string | null;
  map?: string | null;
  serverName?: string | null;
  archiveRoot?: string | null;
  manifestPath?: string | null;
  roundsExported?: number | null;
  filesWritten?: number | null;
  error?: BatchError | null;
}

export interface BatchLedger {
  schemaVersion: number;
  batchId: string;
  revision: number;
  createdAtMs: number;
  updatedAtMs: number;
  sourceRoot: string;
  libraryRoot: string;
  settings: {
    experimentalFastParse?: boolean;
    includeSuspicious: boolean;
    fullRound: boolean;
    side: SideChoice;
    maxRoundSeconds: number;
    exportVoice: boolean;
    exportCosmetics: boolean;
    exportStickers: boolean;
    exportCharms: boolean;
  };
  status: BatchStatus;
  cancelRequested: boolean;
  items: BatchItem[];
}

export interface BatchList {
  batches: BatchLedger[];
}

export interface BatchTaskTelemetry {
  kind: "analysis" | "conversion";
  outcome: "success" | "failure";
  errorCode: string;
  demoSource?: DemoSource | null;
  rounds: number | null;
  durationMs: number;
}

export type BatchEvent =
  | { kind: "itemTelemetry"; batchId: string; itemId: string; result: BatchTaskTelemetry }
  | { kind: "started"; batchId: string; ledger: BatchLedger }
  | { kind: "itemPhase"; batchId: string; itemId: string; phase: BatchItemPhase }
  | { kind: "itemTask"; batchId: string; itemId: string; task: TaskEvent }
  | {
      kind: "itemCompleted";
      batchId: string;
      itemId: string;
      archiveRoot: string;
      manifestPath: string;
      demoSource?: DemoSource | null;
      roundsExported: number;
    }
  | { kind: "itemFailed"; batchId: string; itemId: string; error: BatchError }
  | { kind: "paused"; batchId: string; completed: number; failed: number; pending: number }
  | { kind: "finished"; batchId: string; completed: number; failed: number };
