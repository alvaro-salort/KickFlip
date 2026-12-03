export type GuideId = 'canal' | 'escena' | 'voz';

export interface GuideImage {
  src: string;
  alt: string;
  caption: string;
}

export interface GuideSection {
  id: GuideId;
  title: string;
  summary: string;
  steps: string[];
  page: string;
  keywords: string;
  images?: GuideImage[];
}

export const GUIDE: GuideSection[] = [
  {
    id: 'canal',
    title: 'Conectar Kick',
    summary: 'El canal recibe los eventos. La cuenta te deja responder y usar comandos.',
    steps: [
      'Escribí tu usuario de Kick en la barra lateral y tocá Conectar.',
      'Andá a Ajustes y autorizá tu cuenta con «Conectar con Kick».',
      'Volvé a En vivo: el estado tiene que decir “cuenta autorizada”.',
    ],
    page: 'settings',
    keywords: 'canal conectar cuenta kick oauth autorizar inicio'
  },
  {
    id: 'escena',
    title: 'Pegar /scene en OBS',
    summary: 'Una sola fuente 1920×1080 con alertas y chat ya ubicados.',
    steps: [
      'Entrá a Overlays OBS y copiá el enlace de «Escena completa».',
      'En OBS tocá +, elegí Navegador y pegá la URL.',
      'Poné ancho 1920 y alto 1080. Listo: alertas arriba y chat en la esquina.',
    ],
    page: 'overlays',
    keywords: 'scene escena obs overlay alertas chat navegador 1920 1080',
    images: [
      {
        src: '/guides/obs-add-source.svg',
        alt: 'Panel de fuentes de OBS con el botón + y la opción Navegador',
        caption: 'En Fuentes, tocá + y elegí Navegador.'
      },
      {
        src: '/guides/obs-browser-source.svg',
        alt: 'Diálogo de propiedades de una fuente de navegador con URL, ancho y alto',
        caption: 'Pegá la URL de la escena y usá 1920×1080.'
      }
    ]
  },
  {
    id: 'voz',
    title: 'Voz con Fish Audio',
    summary: 'La voz suena directo en esta PC, una sola vez, sin depender de OBS.',
    steps: [
      'En Voz TTS elegí Fish Audio y pegá tu clave gratuita.',
      'Validá la clave y elegí una voz del catálogo.',
      'Probá la voz: tiene que sonar una sola vez en los parlantes o auriculares.',
    ],
    page: 'tts',
    keywords: 'voz tts fish audio clave catalogo leer'
  }
];

export function findGuide(id: GuideId): GuideSection {
  return GUIDE.find((section) => section.id === id) ?? GUIDE[0];
}
