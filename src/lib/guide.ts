export type GuideId =
  | 'inicio'
  | 'canal'
  | 'alertas'
  | 'voz'
  | 'chatbot'
  | 'automod'
  | 'widgets'
  | 'musica'
  | 'ajustes';

export interface GuideSection {
  id: GuideId;
  title: string;
  summary: string;
  steps: string[];
  page: string;
  keywords: string;
}

export const GUIDE: GuideSection[] = [
  {
    id: 'inicio',
    title: 'Puesta en marcha',
    summary: 'Los 4 pasos para dejar KickFlip listo antes de salir en vivo.',
    steps: [
      'Conectá tu canal desde la barra de la izquierda.',
      'Probá una alerta para confirmar que se ve y suena.',
      'Elegí la voz que va a leer el chat.',
      'Copiá el link del chat y pegalo en OBS.',
    ],
    page: 'home',
    keywords: 'inicio empezar checklist primeros pasos configurar'
  },
  {
    id: 'canal',
    title: 'Conectar tu canal y tu cuenta',
    summary: 'El canal recibe los eventos. La cuenta te deja moderar y responder.',
    steps: [
      'Escribí tu usuario de Kick en la barra lateral y tocá Conectar.',
      'Para moderar o responder, autorizá tu cuenta desde Ajustes.',
      'La cuenta bot es opcional: solo si querés responder con otro usuario.',
    ],
    page: 'settings',
    keywords: 'canal conectar cuenta kick login oauth sesion bot moderar'
  },
  {
    id: 'alertas',
    title: 'Alertas',
    summary: 'Qué se ve y suena cuando alguien te sigue, se suscribe o tira Kicks.',
    steps: [
      'Creá una regla con una plantilla: Follow, Kicks o Subs.',
      'Cambiá el texto y mirá la vista previa en la misma pantalla.',
      'Usá “Probar en OBS” para verla en tu escena.',
      'Las opciones de animación, color y duración están en “Más opciones”.',
    ],
    page: 'alerts',
    keywords: 'alertas follow sub kicks sonido animacion overlay regla'
  },
  {
    id: 'voz',
    title: 'Voz (TTS)',
    summary: 'KickFlip puede leer el chat y las alertas con una voz natural.',
    steps: [
      'Prendé “Leer en voz alta”.',
      'Elegí una voz del catálogo y tocala con ▶ para escucharla.',
      'Decidí qué leer: todo el chat, solo un comando o desde cierta cantidad de Kicks.',
      'Si querés ajustar el volumen o el filtro de spam, abrí “Más opciones”.',
    ],
    page: 'tts',
    keywords: 'voz tts leer chat audio fish edge velocidad volumen cola'
  },
  {
    id: 'chatbot',
    title: 'Chatbot',
    summary: 'Respuestas automáticas y anuncios que se repiten solos.',
    steps: [
      'Creá un comando: a la izquierda lo que escriben, a la derecha lo que responde.',
      'Insertá variables como $(user) con el selector “＋ Variable”.',
      'Probá el comando en el simulador antes de usarlo en vivo.',
      'En la pestaña Anuncios podés programar mensajes cada cierta cantidad de minutos.',
    ],
    page: 'chatbot',
    keywords: 'chatbot comando respuesta variable timer anuncio bot'
  },
  {
    id: 'automod',
    title: 'Automod',
    summary: 'Filtros para que el chat no se llene de spam, links o insultos.',
    steps: [
      'Elegí un modo: Relajado, Normal o Estricto.',
      'Agregá las palabras prohibidas separadas por coma.',
      'Probá un mensaje abajo para ver qué haría KickFlip con él.',
      'En “Personalizado” podés ajustar cada regla por separado.',
    ],
    page: 'automod',
    keywords: 'automod moderacion filtros spam links mayusculas palabras timeout'
  },
  {
    id: 'widgets',
    title: 'Widgets para OBS',
    summary: 'Las ventanas que agregás a tu escena: alertas, chat, metas, canción y BRB.',
    steps: [
      'Elegí un widget de la lista y mirá la vista previa.',
      'Tocá “Copiar para OBS”.',
      'En OBS agregá una fuente con el +, elegí Navegador y pegá el link.',
      'Usá el tamaño que muestra la etiqueta OBS del widget.',
    ],
    page: 'overlays',
    keywords: 'widgets obs overlay alertas chat metas etiquetas cancion brb navegador'
  },
  {
    id: 'musica',
    title: 'Música',
    summary: 'Mostrá lo que suena en tu PC o dejá que el chat pida canciones.',
    steps: [
      'Prendé “Mostrar lo que escuchás en tu PC” para detectar Spotify, Chrome, YouTube o VLC.',
      'O prendé “Permitir pedidos por chat” y el chat puede usar !sr.',
      'La cola se maneja desde la misma pantalla.',
    ],
    page: 'music',
    keywords: 'musica cancion spotify sr pedido cola nowplaying'
  },
  {
    id: 'ajustes',
    title: 'Ajustes, copias y puerto',
    summary: 'Cuenta, respaldos, modo simple y el puerto local que usa OBS.',
    steps: [
      'Conectá tu cuenta desde “Conectá tu canal”.',
      'Guardá una copia de seguridad en un archivo para no perder la configuración.',
      'Si el puerto 3877 está ocupado, cambialo en “Puerto y red” y reiniciá KickFlip.',
      'El modo simple oculta las opciones avanzadas de todas las secciones.',
    ],
    page: 'settings',
    keywords: 'ajustes copia respaldo backup puerto red simple avanzado'
  }
];

export function findGuide(id: GuideId): GuideSection {
  return GUIDE.find((section) => section.id === id) ?? GUIDE[0];
}
