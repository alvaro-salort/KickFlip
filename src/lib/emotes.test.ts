import { describe, expect, it } from 'vitest';
import { emoteImageUrl, parseKickEmotes } from './emotes';

describe('parseKickEmotes', () => {
  it('splits plain text and Kick emote tags in order', () => {
    const result = parseKickEmotes('dale [emote:12345:KickFlip] fuerte [emote:99:GG]');
    expect(result).toEqual([
      { type: 'text', value: 'dale ' },
      { type: 'emote', emoteId: '12345', value: 'KickFlip' },
      { type: 'text', value: ' fuerte ' },
      { type: 'emote', emoteId: '99', value: 'GG' }
    ]);
    expect(emoteImageUrl('12345')).toBe('https://files.kick.com/emotes/12345/fullsize');
  });
});
