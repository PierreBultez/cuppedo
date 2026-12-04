import { describe, expect, it } from 'vitest';

import { buildForwardedFor } from './forwarded-for';

describe('buildForwardedFor', () => {
  it('discards a spoofed client chain when the SSR server is the public edge', () => {
    expect(buildForwardedFor('203.0.113.77', '198.51.100.4', false)).toBe('198.51.100.4');
  });

  it('uses the real peer address when no chain is supplied', () => {
    expect(buildForwardedFor(undefined, '::ffff:198.51.100.4', false)).toBe('198.51.100.4');
  });

  it('appends the reverse-proxy peer to a trusted incoming chain', () => {
    expect(buildForwardedFor('198.51.100.4', '127.0.0.1', true)).toBe('198.51.100.4, 127.0.0.1');
    expect(buildForwardedFor(['1.2.3.4', '198.51.100.4'], '127.0.0.1', true)).toBe(
      '1.2.3.4, 198.51.100.4, 127.0.0.1',
    );
  });
});
