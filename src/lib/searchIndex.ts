export type SearchPage =
  | 'home'
  | 'live'
  | 'alerts'
  | 'tts'
  | 'chatbot'
  | 'automod'
  | 'overlays'
  | 'music'
  | 'settings';

export interface SearchEntry {
  page: SearchPage;
  section: string;
  label: string;
  target?: string;
  keywords: string;
}

export const SEARCH_INDEX: SearchEntry[] = [
  { page: 'home', section: 'Inicio', label: 'Panel de estado', keywords: 'inicio resumen estado checklist' },
  { page: 'live', section: 'En vivo', label: 'Actividad y chat', keywords: 'chat eventos directo feed' },
  { page: 'alerts', section: 'Alertas', label: 'Reglas y sonidos', keywords: 'follow sub kicks canje alerta' },
  { page: 'alerts', section: 'Alertas', label: 'Texto en pantalla', target: 'alertas-texto', keywords: 'texto titulo mensaje variables' },
  { page: 'alerts', section: 'Alertas', label: 'Sonido', target: 'alertas-sonido', keywords: 'sonido audio campana airhorn' },
  { page: 'alerts', section: 'Alertas', label: 'Volumen', target: 'alertas-volumen', keywords: 'volumen sonar fuerte' },
  { page: 'alerts', section: 'Alertas', label: 'Probar una alerta', target: 'alertas-probar', keywords: 'probar test vista previa' },
  { page: 'tts', section: 'Voz TTS', label: 'Leer el chat en voz alta', target: 'voz-habilitado', keywords: 'tts voz leer activar' },
  { page: 'tts', section: 'Voz TTS', label: 'Elegir voz', target: 'voz-voz', keywords: 'voz tomas elena fish audio edge' },
  { page: 'tts', section: 'Voz TTS', label: 'Velocidad de la voz', target: 'voz-velocidad', keywords: 'velocidad rapido lento' },
  { page: 'tts', section: 'Voz TTS', label: 'Volumen de la voz', target: 'voz-volumen', keywords: 'volumen audio' },
  { page: 'tts', section: 'Voz TTS', label: 'Cuándo leer', target: 'voz-cuando', keywords: 'cuando leer comando kicks canje' },
  { page: 'chatbot', section: 'Chatbot', label: 'Comandos', target: 'chatbot-comandos', keywords: 'comando respuesta bot' },
  { page: 'chatbot', section: 'Chatbot', label: 'Timers', target: 'chatbot-timers', keywords: 'timer anuncio automatico' },
  { page: 'automod', section: 'Automod', label: 'Modo de protección', target: 'automod-modo', keywords: 'automod moderacion filtros modo' },
  { page: 'automod', section: 'Automod', label: 'Palabras prohibidas', target: 'automod-palabras', keywords: 'palabras prohibidas insultos' },
  { page: 'automod', section: 'Automod', label: 'Probar un mensaje', target: 'automod-probar', keywords: 'probar mensaje filtro' },
  { page: 'overlays', section: 'Widgets OBS', label: 'Elegir un widget', target: 'widgets-lista', keywords: 'widget overlay obs alertas chat metas' },
  { page: 'overlays', section: 'Widgets OBS', label: 'Copiar enlace para OBS', target: 'widgets-copiar', keywords: 'copiar url obs enlace' },
  { page: 'music', section: 'Música', label: 'Pedidos por chat', target: 'musica-pedidos', keywords: 'musica cancion sr pedido' },
  { page: 'music', section: 'Música', label: 'Mostrar lo que suena en tu PC', target: 'musica-smtc', keywords: 'smtc spotify detectar' },
  { page: 'settings', section: 'Ajustes', label: 'Conectar Kick', target: 'ajustes-cuenta', keywords: 'conectar cuenta kick sesion login oauth' },
  { page: 'settings', section: 'Ajustes', label: 'Copia de seguridad', target: 'ajustes-respaldo', keywords: 'backup respaldo importar exportar archivo' },
  { page: 'settings', section: 'Ajustes', label: 'Modo simple', target: 'ajustes-modo', keywords: 'simple avanzado opciones' },
  { page: 'settings', section: 'Ajustes', label: 'Puerto y red', target: 'ajustes-avanzado', keywords: 'puerto cluster red obs avanzado' }
];

export function normalize(value: string): string {
  return value
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .trim();
}

export function searchEntries(query: string, limit = 7): SearchEntry[] {
  const q = normalize(query);
  if (!q) return [];
  const words = q.split(/\s+/).filter(Boolean);

  const scored = SEARCH_INDEX.map((entry) => {
    const haystack = normalize(`${entry.section} ${entry.label} ${entry.keywords}`);
    let score = 0;
    for (const word of words) {
      if (!haystack.includes(word)) return { entry, score: -1 };
      if (normalize(entry.label).startsWith(word)) score += 3;
      else if (normalize(entry.label).includes(word)) score += 2;
      else score += 1;
    }
    return { entry, score };
  })
    .filter((item) => item.score >= 0)
    .sort((a, b) => b.score - a.score);

  return scored.slice(0, limit).map((item) => item.entry);
}
