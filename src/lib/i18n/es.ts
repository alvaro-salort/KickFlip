export const es = {
  appName: 'KickFlip',
  nav: {
    home: 'Inicio',
    live: 'En vivo',
    alerts: 'Alertas',
    tts: 'Voz TTS',
    chatbot: 'Chatbot',
    automod: 'Automod',
    overlays: 'Widgets OBS',
    music: 'Música',
    settings: 'Ajustes'
  },
  topbar: {
    channelPlaceholder: 'nombre del canal',
    searchPlaceholder: 'Buscar páginas y ajustes',
    connect: 'Conectar',
    disconnect: 'Desconectar',
    connecting: 'Conectando…',
    reconnecting: 'Reconectando…',
    connected: 'Conectado',
    live: 'En vivo',
    disconnected: 'Desconectado',
    error: 'Sin conexión',
    viewers: '{count} mirando',
    muteTts: 'Silenciar TTS',
    unmuteTts: 'Activar TTS',
    pauseAlerts: 'Pausar alertas',
    resumeAlerts: 'Reanudar alertas'
  },
  live: {
    title: 'Actividad del directo',
    subtitle: 'Eventos y mensajes entrantes en tiempo real desde tu canal de Kick.',
    filterAll: 'Todo',
    filterChat: 'Chat',
    filterEvents: 'Alertas',
    empty: 'Todavía no llegaron eventos. Conectá un canal de Kick en la barra lateral o dispará una prueba rápida.',
    testFollow: 'Probar follow',
    testSub: 'Probar sub',
    testKicks: 'Probar Kicks',
    testReward: 'Probar canje',
    deleteMsg: 'Borrar',
    timeoutMsg: 'Timeout 5m',
    replayAlert: 'Repetir alerta'
  },
  alerts: {
    title: 'Alertas visuales y sonoras',
    subtitle: 'Reglas por evento, montos mínimos de Kicks, recompensas y medios locales.',
    addRule: 'Nueva regla',
    testRule: 'Probar',
    save: 'Guardar cambios',
    delete: 'Eliminar',
    uploadAudio: 'Subir',
    uploadMedia: 'Subir'
  },
  tts: {
    title: 'Lectura de voz (TTS)',
    subtitle: 'Voces neuronales gratuitas con Edge TTS sin clave y voces IA con Fish Audio.',
    providerEdge: 'Edge Neural (gratis sin clave)',
    providerFish: 'Fish Audio (gratis con API key)',
    providerWebSpeech: 'Voz del sistema',
    testVoice: 'Probar voz',
    skip: 'Saltar actual',
    clearQueue: 'Vaciar cola',
    apiKeyLabel: 'API Key gratuita de Fish Audio',
    validateKey: 'Validar clave',
    searchVoices: 'Buscar voces...'
  },
  chatbot: {
    title: 'Chatbot del canal',
    subtitle: 'Comandos personalizados con variables y anuncios automáticos programados.',
    tabCommands: 'Comandos',
    tabTimers: 'Timers',
    addCommand: 'Nuevo comando',
    addTimer: 'Nuevo timer',
    testCommand: 'Probar comando'
  },
  automod: {
    title: 'Moderación automática',
    subtitle: 'Filtros instantáneos para proteger el chat sin depender de bots externos.',
    bannedWords: 'Palabras prohibidas',
    antiLinks: 'Bloquear enlaces',
    antiCaps: 'Exceso de mayúsculas',
    antiSpam: 'Spam y repeticiones',
    recentLog: 'Acciones recientes',
    emptyLog: 'Sin acciones de moderación registradas en esta sesión.'
  },
  overlays: {
    title: 'Widgets para OBS Studio',
    subtitle: 'Copiá la URL local en una fuente de navegador de OBS. Todo corre en tu PC.',
    copyUrl: 'Copiar enlace',
    copied: 'Copiado',
    openPreview: 'Abrir aparte',
    testOverlay: 'Enviar prueba',
    alertsName: 'Overlay de alertas OBS',
    chatName: 'Chat en pantalla',
    goalsName: 'Barra de metas',
    labelsName: 'Etiquetas dinámicas',
    nowPlayingName: 'Canción actual',
    brbName: 'Pantalla de espera / BRB'
  },
  music: {
    title: 'Música y pedidos',
    subtitle: 'Detecta lo que escuchás en Windows o armá una cola con !sr desde el chat.',
    nowPlaying: 'Sonando ahora',
    nothingPlaying: 'Sin reproducción detectada',
    queueTitle: 'Cola de pedidos',
    addUrlPlaceholder: 'Pegá un enlace o buscá una canción de YouTube...',
    addTrack: 'Agregar',
    skipTrack: 'Siguiente',
    clearQueue: 'Vaciar cola'
  },
  settings: {
    title: 'Ajustes de KickFlip',
    subtitle: 'Sesiones de Kick, servidor local, respaldos de configuración y preferencias.',
    streamerSession: 'Sesión principal (Streamer)',
    botSession: 'Cuenta Bot opcional',
    loginKick: 'Iniciar sesión en Kick',
    logoutKick: 'Cerrar sesión',
    exportBackup: 'Exportar respaldo JSON',
    importBackup: 'Importar respaldo JSON',
    save: 'Guardar ajustes'
  }
} as const;

export type TranslationDict = typeof es;
