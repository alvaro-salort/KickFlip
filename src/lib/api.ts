import type {
  ActivityEntry,
  AppBootPayload,
  AppConfig,
  EventKind,
  KeyValidationResult,
  KickOAuthStatus,
  KickStatusSnapshot,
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
  listActivity: (limit = 30) => call<ActivityEntry[]>('list_activity', { limit }),
  saveConfig: (next: AppConfig) => call<AppConfig>('save_config', { next }),
  connectKick: (channelSlug: string) =>
    call<KickStatusSnapshot>('connect_kick', { channelSlug }),
  disconnectKick: () => call<KickStatusSnapshot>('disconnect_kick'),
  startKickOAuth: () => call<KickOAuthStatus>('start_kick_oauth'),
  kickOAuthStatus: () => call<KickOAuthStatus>('kick_oauth_status'),
  disconnectKickOAuth: () => call<KickOAuthStatus>('disconnect_kick_oauth'),
  sendKickChat: (message: string) => call<void>('send_kick_chat', { message }),
  deleteKickMessage: (messageId: string) =>
    call<void>('delete_kick_message', { messageId }),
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
      volume: 0.9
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
    overlays: {
      chatTheme: 'street',
      chatFontSize: 16,
      chatMaxMessages: 25,
      chatFadeSeconds: 0,
      alertsPaused: false,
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
      },
      scene: {
        showAlerts: true,
        alertsPosition: 'top',
        showChat: true,
        chatPosition: 'bottom-left'
      }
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
      oauthConnected: false,
      oauthUsername: ''
    },
    overlayBaseUrl: 'http://127.0.0.1:3877',
    recentEvents: [],
    ttsStatus: { muted: false, queue: [] },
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
      uptimeText: '0m'
    }
  };
}

function browserMock<T>(cmd: string, args?: Record<string, unknown>): T {
  const boot = createMockBoot();
  if (cmd === 'get_boot_state') return boot as T;
  if (cmd === 'list_activity') return [] as T;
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
