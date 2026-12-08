// Shared Mermaid-in-node setup: Mermaid and its DOMPurify need window and document globals before they load.
import { JSDOM } from 'jsdom';

const { window } = new JSDOM('<!DOCTYPE html><body></body>', { pretendToBeVisual: true });
for (const k of ['window', 'document']) {
  Object.defineProperty(globalThis, k, { value: k === 'window' ? window : window.document, configurable: true, writable: true });
}

export const mermaid = (await import('mermaid')).default;
mermaid.initialize({ startOnLoad: false, securityLevel: 'strict' });
