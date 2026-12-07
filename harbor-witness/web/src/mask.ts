// Display mask for 13-digit ME ID (DID) numbers: "2611270190602" -> "2611…0602".
// Display only: data, scoring and the JSON preview keep the real values. Full numbers are shown only
// when the page URL has ?fulldid=1 (off by default, so screen recordings and screenshots stay masked).
export function maskDid(did: string, full: boolean = fullDidEnabled()): string {
  if (full || !/^\d{13}$/.test(did)) return did;
  return did.slice(0, 4) + '…' + did.slice(-4);
}

// Mask every 13-digit run inside a longer text.
export function maskText(text: string, full: boolean = fullDidEnabled()): string {
  return full ? text : text.replace(/\b\d{13}\b/g, (m) => maskDid(m, false));
}

export function fullDidEnabled(search: string = typeof location !== 'undefined' ? location.search : ''): boolean {
  const v = new URLSearchParams(search).get('fulldid');
  return v === '1' || v === 'true';
}
