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
    const { browserMock } = await import('./mockApi');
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
  saveAlerts: (alerts: AppConfig['alerts']) => call<AppConfig>('save_alerts', { alerts }),
  saveTts: (tts: AppConfig['tts']) => call<AppConfig>('save_tts', { tts }),
  saveChatbot: (chatbot: AppConfig['chatbot']) => call<AppConfig>('save_chatbot', { chatbot }),
  saveOverlays: (overlays: AppConfig['overlays']) =>
    call<AppConfig>('save_overlays', { overlays }),
  saveNetwork: (overlayPort: number, overlayToken: string) =>
    call<AppConfig>('save_network', { overlayPort, overlayToken }),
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
