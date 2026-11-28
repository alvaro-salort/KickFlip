import { describe, expect, it } from 'vitest';
import { t } from './index';

describe('i18n translation helper', () => {
  it('resolves nested keys and interpolates parameters', () => {
    expect(t('appName')).toBe('KickFlip');
    expect(t('topbar.viewers', { count: 42 })).toBe('42 mirando');
    expect(t('missing.key')).toBe('missing.key');
  });
});
