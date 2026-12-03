export type EventKind =
  | 'chat'
  | 'follow'
  | 'sub'
  | 'giftSub'
  | 'kicks'
  | 'raid'
  | 'reward'
  | 'poll'
  | 'messageDeleted'
  | 'modAction'
  | 'streamStatus';

export type ChatRole =
  | 'everyone'
  | 'follower'
  | 'subscriber'
  | 'founder'
  | 'og'
  | 'vip'
  | 'moderator'
  | 'broadcaster';

export type ConnectionState =
  | 'disconnected'
  | 'connecting'
  | 'connected'
  | 'reconnecting'
  | 'error';

export type AlertAnimation = 'slideKick' | 'popSticker' | 'glitchFlip';
export type TtsProvider = 'edgeNeural' | 'fishAudio' | 'webSpeech';
export type TtsTriggerMode = 'commandOnly' | 'allChat' | 'kicksMin' | 'rewardMatch';
export type TtsAudioOutput = 'auto' | 'overlayAndApp' | 'overlayOnly' | 'appOnly';
export type ModActionKind = 'delete' | 'timeout' | 'ban';
export type SessionKind = 'streamer' | 'bot';

export interface ChatUser {
  id: string;
  username: string;
  displayName: string;
  color: string;
  avatarUrl: string;
  roles: ChatRole[];
  badges: string[];
}

export interface KickEvent {
  id: string;
  kind: EventKind;
  timestamp: string;
  user: ChatUser;
  message: string;
  amount: number;
  months: number;
  giftName: string;
  rewardId: string;
  rewardTitle: string;
  recipients: string[];
  viewers: number;
  isLive: boolean;
  category: string;
  targetId: string;
  modAction: string;
  durationSecs: number;
  test: boolean;
}

export interface SessionStatus {
  loggedIn: boolean;
  username: string;
}

export interface KickOAuthStatus {
  connected: boolean;
  expired: boolean;
  expiresAt: number;
  userName: string;
}

export interface KickStatusSnapshot {
  state: ConnectionState;
  channelSlug: string;
  channelId: number;
  chatroomId: number;
  broadcasterUserId: number;
  isLive: boolean;
  viewers: number;
  followers: number;
  title: string;
  category: string;
  startedAt: string | null;
  errorMessage: string;
  streamerSession: SessionStatus;
  botSession: SessionStatus;
  oauthConnected: boolean;
  oauthUsername: string;
}

export interface AlertRule {
  id: string;
  name: string;
  enabled: boolean;
  eventKind: EventKind;
  minAmount: number;
  rewardMatch: string;
  titleTemplate: string;
  subtitleTemplate: string;
  soundId: string;
  mediaFile: string;
  volume: number;
  durationMs: number;
  cooldownSeconds: number;
  animation: AlertAnimation;
  accentColor: string;
  speakTts: boolean;
  order: number;
}

export interface TtsConfig {
  enabled: boolean;
  provider: TtsProvider;
  edgeVoiceId: string;
  fishApiKey: string;
  fishVoiceId: string;
  fishModel: string;
  triggerMode: TtsTriggerMode;
  commandPrefix: string;
  minKicks: number;
  rewardMatch: string;
  minRole: ChatRole;
  readUsername: boolean;
  antiSpam: boolean;
  maxChars: number;
  minChars: number;
  repeatWindowSecs: number;
  emoteMode: TtsEmoteMode;
  maxQueueSize: number;
  speed: number;
  pitch: number;
  volume: number;
  outputTarget: TtsAudioOutput;
}

export type TtsEmoteMode = 'skip' | 'cue' | 'read';

export interface OverlayClients {
  counts: Record<string, number>;
  alertsDuplicates: boolean;
}

export interface ActivityEntry {
  id: number;
  at: number;
  category: string;
  title: string;
  detail: string;
  outcome: 'shown' | 'skipped' | 'info' | 'error' | string;
}

export interface ChatCommand {
  id: string;
  trigger: string;
  aliases: string[];
  response: string;
  enabled: boolean;
  minRole: ChatRole;
  globalCooldownSecs: number;
  userCooldownSecs: number;
  counter: number;
}

export interface ChatTimer {
  id: string;
  name: string;
  message: string;
  enabled: boolean;
  intervalMinutes: number;
  minChatLines: number;
}

export interface ChatbotConfig {
  enabled: boolean;
  commands: ChatCommand[];
  timers: ChatTimer[];
}

export interface AutoModRuleConfig {
  enabled: boolean;
  action: ModActionKind;
  timeoutSeconds: number;
}

export interface AutoModConfig {
  enabled: boolean;
  exemptRole: ChatRole;
  bannedWordsRule: AutoModRuleConfig;
  bannedWords: string[];
  antiLinksRule: AutoModRuleConfig;
  allowedDomains: string[];
  antiCapsRule: AutoModRuleConfig;
  capsMinLength: number;
  capsMaxPercent: number;
  antiSpamRule: AutoModRuleConfig;
  maxRepeatedChars: number;
  maxSymbols: number;
}

export interface GoalConfig {
  title: string;
  current: number;
  target: number;
  accentColor: string;
}

export type BrbSocialPlatform = 'kick' | 'instagram' | 'x' | 'youtube' | 'tiktok' | 'discord';

export interface BrbSocialLink {
  platform: BrbSocialPlatform | string;
  handle: string;
}

export interface BrbOverlayConfig {
  showTitle: boolean;
  title: string;
  subtitle: string;
  accentColor: string;
  showSocials: boolean;
  socials: BrbSocialLink[];
  countdownEnabled: boolean;
  countdownMinutes: number;
  countdownEndsAt: number;
}

export interface OverlaysConfig {
  chatTheme: string;
  chatFontSize: number;
  chatMaxMessages: number;
  chatFadeSeconds: number;
  alertsPaused: boolean;
  goals: Record<string, GoalConfig>;
  brb: BrbOverlayConfig;
}

export interface MusicConfig {
  smtcEnabled: boolean;
  smtcSourceFilter: string;
  requestsEnabled: boolean;
  requestCommand: string;
  rewardMatch: string;
  minRole: ChatRole;
  maxDurationSeconds: number;
  maxQueueSize: number;
  maxPerUser: number;
  skipVotesRequired: number;
  blockedTerms: string[];
  volume: number;
}

export interface AppConfig {
  schemaVersion: number;
  language: string;
  channelSlug: string;
  overlayPort: number;
  overlayToken: string;
  writeLabelFiles: boolean;
  pusherKey: string;
  pusherCluster: string;
  alerts: AlertRule[];
  tts: TtsConfig;
  chatbot: ChatbotConfig;
  automod: AutoModConfig;
  overlays: OverlaysConfig;
  music: MusicConfig;
}

export interface VoiceInfo {
  id: string;
  provider: string;
  name: string;
  category: string;
  languages: string[];
  description: string;
  sampleUrl: string;
}

export interface KeyValidationResult {
  valid: boolean;
  credit: number | null;
  message: string;
}

export interface TtsQueueItem {
  id: string;
  msgId: string;
  username: string;
  text: string;
  createdAt: string;
}

export interface TtsStatus {
  muted: boolean;
  queue: TtsQueueItem[];
}

export interface TtsPlayPayload {
  id: string;
  text: string;
  username: string;
  audioUrl: string;
  useWebSpeech: boolean;
  volume: number;
  speed: number;
  target: TtsAudioOutput;
}

export interface QueuedTrack {
  id: string;
  videoId: string;
  title: string;
  author: string;
  durationSecs: number;
  thumbnailUrl: string;
  requestedBy: string;
}

export interface NowPlayingState {
  active: boolean;
  title: string;
  artist: string;
  album: string;
  source: string;
  requestedBy: string;
  isPlaying: boolean;
  hasCover: boolean;
  durationSecs: number;
  coverUrl: string;
}

export interface MusicSnapshot {
  currentRequest: QueuedTrack | null;
  requestPlaying: boolean;
  queue: QueuedTrack[];
  smtc: NowPlayingState;
  activeOverlay: NowPlayingState;
  skipVotes: number;
  skipVotesNeeded: number;
}

export interface ModLogEntry {
  id: string;
  username: string;
  message: string;
  reason: string;
  action: ModActionKind;
  timeoutSeconds: number;
  timestamp: string;
}

export interface LabelSnapshot {
  latestFollower: string;
  latestSub: string;
  latestKicks: string;
  topKicksUser: string;
  topKicksAmount: number;
  viewers: number;
  followers: number;
  subsSession: number;
  kicksSession: number;
  uptimeText: string;
  nowPlaying: string;
}

export interface AppBootPayload {
  config: AppConfig;
  status: KickStatusSnapshot;
  overlayBaseUrl: string;
  recentEvents: KickEvent[];
  ttsStatus: TtsStatus;
  music: MusicSnapshot;
  modLogs: ModLogEntry[];
  labels: LabelSnapshot;
}

export interface UpdateCheckResult {
  available: boolean;
  currentVersion: string;
  latestVersion: string;
  notes: string;
  portable: boolean;
}

export interface UpdateAvailableEvent {
  version: string;
  notes: string;
}
