export interface MessageSegment {
  type: 'text' | 'emote';
  value: string;
  emoteId?: string;
}

/**
 * Splits Kick chat text into safe text segments and native Kick emote tokens.
 */
export function parseKickEmotes(raw: string): MessageSegment[] {
  const input = String(raw || '');
  const regex = /\[emote:(\d+):([^\]]+)\]/g;
  const segments: MessageSegment[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = regex.exec(input)) !== null) {
    if (match.index > lastIndex) {
      segments.push({ type: 'text', value: input.slice(lastIndex, match.index) });
    }
    segments.push({
      type: 'emote',
      emoteId: match[1],
      value: match[2]
    });
    lastIndex = regex.lastIndex;
  }

  if (lastIndex < input.length) {
    segments.push({ type: 'text', value: input.slice(lastIndex) });
  }

  return segments;
}

export function emoteImageUrl(emoteId: string): string {
  return `https://files.kick.com/emotes/${emoteId}/fullsize`;
}
