function normalizePeerAddress(raw: string | undefined): string | undefined {
  const trimmed = raw?.trim();
  if (!trimmed) {
    return undefined;
  }
  return trimmed.startsWith('::ffff:') ? trimmed.slice('::ffff:'.length) : trimmed;
}

/**
 * Compute the `X-Forwarded-For` value sent by the SSR server to `cuppedo-api` so its
 * trusted-proxy rate limiter (right-to-left resolution) sees the real shopper IP instead of
 * the SSR loopback address.
 *
 * - `trustIncoming = false` (SSR is the public edge): any client-supplied chain is discarded
 *   and replaced by the TCP peer address, so shoppers can never spoof their IP.
 * - `trustIncoming = true` (SSR behind a trusted reverse proxy): the incoming chain is kept and
 *   the direct peer (the reverse proxy) is appended.
 */
export function buildForwardedFor(
  incoming: string | string[] | undefined,
  peerAddress: string | undefined,
  trustIncoming: boolean,
): string | undefined {
  const peer = normalizePeerAddress(peerAddress);
  const incomingChain = (Array.isArray(incoming) ? incoming.join(', ') : (incoming ?? '')).trim();
  if (trustIncoming && incomingChain.length > 0) {
    return peer ? `${incomingChain}, ${peer}` : incomingChain;
  }
  return peer;
}
