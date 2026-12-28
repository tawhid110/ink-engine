/** Compress/decompress YAML into URL hash (`#s=<base64url-deflate>`) with zero external deps. */

function bytesToBase64Url(bytes: Uint8Array): string {
  let bin = '';
  for (let i = 0; i < bytes.length; i++) {
    bin += String.fromCharCode(bytes[i]);
  }
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

function base64UrlToBytes(b64u: string): Uint8Array {
  const padded = b64u.replace(/-/g, '+').replace(/_/g, '/');
  const bin = atob(padded);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

export async function encodeShareHash(yaml: string): Promise<string> {
  const raw = new TextEncoder().encode(yaml);
  if (typeof CompressionStream !== 'undefined') {
    const cs = new CompressionStream('deflate-raw');
    const writer = cs.writable.getWriter();
    await writer.write(raw);
    await writer.close();
    const buf = new Uint8Array(await new Response(cs.readable).arrayBuffer());
    return `#s=d.${bytesToBase64Url(buf)}`;
  }
  return `#s=r.${bytesToBase64Url(raw)}`;
}

export async function decodeShareHash(hash: string): Promise<string | null> {
  const m = hash.match(/#s=([dr])\.([A-Za-z0-9\-_]+)/);
  if (!m) return null;
  try {
    const data = base64UrlToBytes(m[2]);
    if (m[1] === 'r') {
      return new TextDecoder().decode(data);
    }
    if (typeof DecompressionStream !== 'undefined') {
      const ds = new DecompressionStream('deflate-raw');
      const writer = ds.writable.getWriter();
      await writer.write(data as BufferSource);
      await writer.close();
      const buf = new Uint8Array(await new Response(ds.readable).arrayBuffer());
      return new TextDecoder().decode(buf);
    }
  } catch {
    return null;
  }
  return null;
}
