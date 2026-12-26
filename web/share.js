// Share links and the local draft. A link carries the whole sheet in its
// #fragment (never sent to a server): `#ls=1.<base64url deflate-raw>`, or
// `0.<base64url>` where the browser lacks CompressionStream.

const DRAFT_KEY = "leadsheet.draft.v1";
// A hostile link must not inflate without bound.
const MAX_BYTES = 512 * 1024;

function toBase64Url(bytes) {
  let binary = "";
  for (let i = 0; i < bytes.length; i += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
}

function fromBase64Url(text) {
  const binary = atob(text.replaceAll("-", "+").replaceAll("_", "/"));
  return Uint8Array.from(binary, (c) => c.charCodeAt(0));
}

async function pipe(bytes, transform) {
  const reader = new Blob([bytes]).stream().pipeThrough(transform).getReader();
  const chunks = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    if (size > MAX_BYTES) {
      await reader.cancel();
      throw new Error("the sheet in this link is too large");
    }
    chunks.push(value);
  }
  return new Uint8Array(await new Blob(chunks).arrayBuffer());
}

export async function encodeFragment(text) {
  const bytes = new TextEncoder().encode(text);
  if (bytes.length > MAX_BYTES) throw new Error("the sheet is too large for a link");
  if (typeof CompressionStream === "undefined") return `#ls=0.${toBase64Url(bytes)}`;
  return `#ls=1.${toBase64Url(await pipe(bytes, new CompressionStream("deflate-raw")))}`;
}

// The sheet in a fragment; null when the fragment isn't a sheet link, and a
// throw when it is one but damaged.
export async function decodeFragment(hash) {
  const match = hash.match(/^#ls=([01])\.([A-Za-z0-9_-]*)$/);
  if (!match) {
    if (hash.startsWith("#ls=")) throw new Error("unreadable share link");
    return null;
  }
  if (match[2].length > MAX_BYTES * 2) throw new Error("the sheet in this link is too large");
  let bytes = fromBase64Url(match[2]);
  if (match[1] === "1") bytes = await pipe(bytes, new DecompressionStream("deflate-raw"));
  if (bytes.length > MAX_BYTES) throw new Error("the sheet in this link is too large");
  return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
}

export function loadDraft() {
  try {
    const draft = JSON.parse(localStorage.getItem(DRAFT_KEY));
    return typeof draft?.text === "string" ? draft : null;
  } catch {
    return null;
  }
}

// False when storage is unavailable or full.
export function saveDraft(text, name) {
  try {
    localStorage.setItem(DRAFT_KEY, JSON.stringify({ text, name }));
    return true;
  } catch {
    return false;
  }
}
