import type {
  ActivityEntry,
  AppBootPayload,
  AppConfig,
  EventKind,
  KeyValidationResult,
  KickOAuthStatus,
  KickStatusSnapshot,
  MusicSnapshot,
  OverlayClients,
  SessionKind,
  SessionStatus,
  TtsProvider,
  TtsStatus,
  UpdateCheckResult,
  VoiceInfo
} from './types';

function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    return browserMock<T>(cmd, args);
  }
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(cmd, args);
}

export async function subscribe(
  eventName: string,
  handler: (payload: unknown) => void
): Promise<() => void> {
  if (!isTauri()) {
    return () => {};
  }
  const { listen } = await import('@tauri-apps/api/event');
  return listen(eventName, (event) => handler(event.payload));
}

export const api = {
  getBootState: () => call<AppBootPayload>('get_boot_state'),
  overlayClients: () => call<OverlayClients>('overlay_clients'),
  listActivity: (limit = 30) => call<ActivityEntry[]>('list_activity', { limit }),
  saveConfig: (next: AppConfig) => call<AppConfig>('save_config', { next }),
  connectKick: (channelSlug: string) =>
    call<KickStatusSnapshot>('connect_kick', { channelSlug }),
  disconnectKick: () => call<KickStatusSnapshot>('disconnect_kick'),
  openKickLogin: (kind: SessionKind) => call<void>('open_kick_login', { kind }),
  refreshKickSession: (kind: SessionKind) =>
    call<SessionStatus>('refresh_kick_session', { kind }),
  logoutKickSession: (kind: SessionKind) => call<void>('logout_kick_session', { kind }),
  startKickOAuth: () => call<KickOAuthStatus>('start_kick_oauth'),
  kickOAuthStatus: () => call<KickOAuthStatus>('kick_oauth_status'),
  disconnectKickOAuth: () => call<KickOAuthStatus>('disconnect_kick_oauth'),
  sendKickChat: (message: string) => call<void>('send_kick_chat', { message }),
  deleteKickMessage: (messageId: string) =>
    call<void>('delete_kick_message', { messageId }),
  timeoutKickUser: (username: string, minutes: number) =>
    call<void>('timeout_kick_user', { username, minutes }),
  testAlertRule: (ruleId: string) => call<void>('test_alert_rule', { ruleId }),
  triggerQuickTestEvent: (kind: EventKind) =>
    call<void>('trigger_quick_test_event', { kind }),
  uploadLocalAsset: (kind: 'sound' | 'media', sourcePath: string) =>
    call<string>('upload_local_asset', { kind, sourcePath }),
  listTtsVoices: (provider: TtsProvider, apiKey: string, query: string, language = '') =>
    call<VoiceInfo[]>('list_tts_voices', { provider, apiKey, query, language }),
  validateFishKey: (apiKey: string) =>
    call<KeyValidationResult>('validate_fish_key', { apiKey }),
  testTtsVoice: (text: string) => call<void>('test_tts_voice', { text }),
  setTtsMuted: (muted: boolean) => call<TtsStatus>('set_tts_muted', { muted }),
  clearTtsQueue: () => call<TtsStatus>('clear_tts_queue'),
  skipTtsCurrent: () => call<void>('skip_tts_current'),
  clearTtsCache: () => call<void>('clear_tts_cache'),
  testChatbotCommand: (trigger: string) =>
    call<string>('test_chatbot_command', { trigger }),
  addMusicRequest: (query: string) => call<MusicSnapshot>('add_music_request', { query }),
  setMusicPlaying: (playing: boolean) => call<MusicSnapshot>('set_music_playing', { playing }),
  skipMusicTrack: () => call<MusicSnapshot>('skip_music_track'),
  removeMusicTrack: (trackId: string) =>
    call<MusicSnapshot>('remove_music_track', { trackId }),
  clearMusicQueue: () => call<MusicSnapshot>('clear_music_queue'),
  exportConfigJson: () => call<string>('export_config_json'),
  writeBackupFile: (path: string) => call<void>('write_backup_file', { path }),
  importConfigJson: (rawJson: string) =>
    call<AppConfig>('import_config_json', { rawJson }),
  checkForUpdate: () => call<UpdateCheckResult>('check_for_update'),
  installUpdate: () => call<void>('install_update')
};

let mockConfigCache: AppConfig | null = null;

function createMockBoot(): AppBootPayload {
  const cfg: AppConfig = mockConfigCache ?? {
    schemaVersion: 1,
    language: 'es',
    channelSlug: 'westcol',
    overlayPort: 3877,
    overlayToken: 'preview_token_123456',
    writeLabelFiles: true,
    pusherKey: '34bf7a0ff419a2a775b9',
    pusherCluster: 'us2',
    alerts: [
      {
        id: 'rule_follow',
        name: 'Nuevo Follow',
        enabled: true,
        eventKind: 'follow',
        minAmount: 0,
        rewardMatch: '',
        titleTemplate: '{user} se sumó al crew',
        subtitleTemplate: 'Nuevo seguidor en Kick',
        soundId: 'builtin:kick-pop',
        mediaFile: '',
        volume: 0.85,
        durationMs: 4500,
        cooldownSeconds: 2,
        animation: 'slideKick',
        accentColor: '#53FC18',
        speakTts: false,
        order: 1
      },
      {
        id: 'rule_kicks',
        name: 'Kicks recibidos',
        enabled: true,
        eventKind: 'kicks',
        minAmount: 1,
        rewardMatch: '',
        titleTemplate: '{user} tiró {amount} Kicks',
        subtitleTemplate: '{message}',
        soundId: 'builtin:chime',
        mediaFile: '',
        volume: 0.9,
        durationMs: 5000,
        cooldownSeconds: 1,
        animation: 'popSticker',
        accentColor: '#53FC18',
        speakTts: true,
        order: 2
      }
    ],
    tts: {
      enabled: true,
      provider: 'edgeNeural',
      edgeVoiceId: 'es-AR-TomasNeural',
      fishApiKey: '',
      fishVoiceId: '47d00a02c75f47b7877fe925ab66b5f2',
      fishModel: 's2.1-pro-free',
      triggerMode: 'allChat',
      commandPrefix: '!tts',
      minKicks: 100,
      rewardMatch: '',
      minRole: 'everyone',
      readUsername: false,
      antiSpam: true,
      maxChars: 180,
      minChars: 0,
      repeatWindowSecs: 0,
      emoteMode: 'skip',
      maxQueueSize: 8,
      speed: 1.0,
      pitch: 0,
      volume: 0.9,
      outputTarget: 'overlayOnly'
    },
    chatbot: {
      enabled: true,
      commands: [
        {
          id: 'cmd_hola',
          trigger: '!hola',
          aliases: ['!saludo'],
          response: '¡Qué onda $(user)! Bienvenido al stream de $(channel).',
          enabled: true,
          minRole: 'everyone',
          globalCooldownSecs: 3,
          userCooldownSecs: 8,
          counter: 0
        }
      ],
      timers: [
        {
          id: 'timer_1',
          name: 'Redes',
          message: '¡Seguime en Kick y sumate al Discord!',
          enabled: false,
          intervalMinutes: 15,
          minChatLines: 5
        }
      ]
    },
    automod: {
      enabled: true,
      exemptRole: 'moderator',
      bannedWordsRule: { enabled: true, action: 'timeout', timeoutSeconds: 300 },
      bannedWords: [],
      antiLinksRule: { enabled: false, action: 'delete', timeoutSeconds: 120 },
      allowedDomains: ['kick.com', 'clips.kick.com'],
      antiCapsRule: { enabled: false, action: 'delete', timeoutSeconds: 60 },
      capsMinLength: 14,
      capsMaxPercent: 75,
      antiSpamRule: { enabled: false, action: 'delete', timeoutSeconds: 60 },
      maxRepeatedChars: 8,
      maxSymbols: 15
    },
    overlays: {
      chatTheme: 'street',
      chatFontSize: 16,
      chatMaxMessages: 25,
      chatFadeSeconds: 0,
      alertsPaused: false,
      goals: {
        followers: { title: 'Meta de Followers', current: 42, target: 100, accentColor: '#53FC18' },
        subs: { title: 'Meta de Subs', current: 8, target: 25, accentColor: '#00E5FF' },
        kicks: { title: 'Meta de Kicks', current: 1200, target: 5000, accentColor: '#FFB800' }
      },
      brb: {
        showTitle: true,
        title: 'YA EMPEZAMOS',
        subtitle: 'Preparando el stream · En breve arrancamos',
        accentColor: '#53FC18',
        showSocials: false,
        socials: [
          { platform: 'kick', handle: '' },
          { platform: 'instagram', handle: '' },
          { platform: 'x', handle: '' },
          { platform: 'youtube', handle: '' }
        ],
        countdownEnabled: false,
        countdownMinutes: 5,
        countdownEndsAt: 0
      }
    },
    music: {
      smtcEnabled: false,
      smtcSourceFilter: '',
      requestsEnabled: false,
      requestCommand: '!sr',
      rewardMatch: '',
      minRole: 'everyone',
      maxDurationSeconds: 360,
      maxQueueSize: 20,
      maxPerUser: 3,
      skipVotesRequired: 3,
      blockedTerms: [],
      volume: 65
    }
  };
  mockConfigCache = cfg;

  return {
    config: cfg,
    status: {
      state: 'disconnected',
      channelSlug: cfg.channelSlug,
      channelId: 0,
      chatroomId: 0,
      broadcasterUserId: 0,
      isLive: false,
      viewers: 0,
      followers: 0,
      title: '',
      category: '',
      startedAt: null,
      errorMessage: '',
      streamerSession: { loggedIn: false, username: '' },
      botSession: { loggedIn: false, username: '' },
      oauthConnected: false,
      oauthUsername: ''
    },
    overlayBaseUrl: 'http://127.0.0.1:3877',
    recentEvents: [],
    ttsStatus: { muted: false, queue: [] },
    music: {
      currentRequest: null,
      requestPlaying: false,
      queue: [],
      smtc: {
        active: false,
        title: '',
        artist: '',
        album: '',
        source: '',
        requestedBy: '',
        isPlaying: false,
        hasCover: false,
        durationSecs: 0,
        coverUrl: ''
      },
      activeOverlay: {
        active: false,
        title: '',
        artist: '',
        album: '',
        source: '',
        requestedBy: '',
        isPlaying: false,
        hasCover: false,
        durationSecs: 0,
        coverUrl: ''
      },
      skipVotes: 0,
      skipVotesNeeded: 3
    },
    modLogs: [],
    labels: {
      latestFollower: 'SkaterArg',
      latestSub: 'Lauty99',
      latestKicks: 'Mati (250)',
      topKicksUser: 'Mati',
      topKicksAmount: 250,
      viewers: 0,
      followers: 0,
      subsSession: 0,
      kicksSession: 0,
      uptimeText: '0m',
      nowPlaying: ''
    }
  };
}

function browserMock<T>(cmd: string, args?: Record<string, unknown>): T {
  const boot = createMockBoot();
  if (cmd === 'get_boot_state') return boot as T;
  if (cmd === 'list_activity') return [] as T;
  if (cmd === 'overlay_clients') {
    return { counts: { alerts: 1, chat: 1 }, alertsDuplicates: false } as T;
  }
  if (cmd === 'save_config' && args?.next) {
    mockConfigCache = args.next as AppConfig;
    return mockConfigCache as T;
  }
  if (cmd === 'list_tts_voices') {
    const provider = args?.provider as TtsProvider;
    if (provider === 'edgeNeural') {
      return [
        {
          id: 'es-AR-TomasNeural',
          provider: 'edgeNeural',
          name: 'Tomás (Argentina)',
          category: 'neural',
          languages: ['es'],
          description: 'Voz masculina natural rioplatense.',
          sampleUrl: ''
        },
        {
          id: 'es-AR-ElenaNeural',
          provider: 'edgeNeural',
          name: 'Elena (Argentina)',
          category: 'neural',
          languages: ['es'],
          description: 'Voz femenina natural rioplatense.',
          sampleUrl: ''
        }
      ] as T;
    }
    return [
      {
        id: '47d00a02c75f47b7877fe925ab66b5f2',
        provider: 'fishAudio',
        name: 'Babidi',
        category: 'characters',
        languages: ['es'],
        description: 'Voz clásica de Babidi en español.',
        sampleUrl: ''
      }
    ] as T;
  }
  if (cmd === 'export_config_json') {
    return JSON.stringify(boot.config, null, 2) as T;
  }
  if (cmd === 'import_config_json' && typeof args?.rawJson === 'string') {
    const parsed = JSON.parse(args.rawJson) as AppConfig;
    mockConfigCache = parsed;
    return parsed as T;
  }
  if (cmd === 'write_backup_file') {
    return undefined as T;
  }
  if (cmd === 'connect_kick') {
    const slug = String(args?.channelSlug ?? boot.config.channelSlug);
    return { ...boot.status, state: 'connected', channelSlug: slug } as T;
  }
  if (cmd === 'disconnect_kick') {
    return { ...boot.status, state: 'disconnected' } as T;
  }
  if (cmd === 'logout_kick_session') {
    return undefined as T;
  }
  if (cmd === 'validate_fish_key') {
    const key = String(args?.apiKey ?? '').trim();
    return {
      valid: key.length > 0,
      message: key ? 'API Key válida (modo vista previa)' : 'Ingresá tu API Key de Fish Audio'
    } as T;
  }
  if (cmd === 'set_tts_muted') {
    return { muted: Boolean(args?.muted), queue: [] } as T;
  }
  if (cmd === 'clear_tts_queue') {
    return { ...boot.ttsStatus, queue: [] } as T;
  }
  if (cmd === 'skip_tts_current' || cmd === 'clear_tts_cache') {
    return undefined as T;
  }
  if (
    cmd === 'add_music_request' ||
    cmd === 'set_music_playing' ||
    cmd === 'skip_music_track' ||
    cmd === 'remove_music_track' ||
    cmd === 'clear_music_queue'
  ) {
    return boot.music as T;
  }
  if (cmd === 'test_chatbot_command') {
    return `¡Qué onda SkaterTest! Bienvenido al stream de ${boot.config.channelSlug}.` as T;
  }
  if (cmd === 'check_for_update') {
    return {
      available: false,
      currentVersion: '1.1.2',
      latestVersion: '1.1.2',
      notes: '',
      portable: false
    } as T;
  }
  return undefined as T;
}
