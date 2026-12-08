// Hands the pairing page the daemon wrote to a browser. WebKit in the pinned image aborts when the
// file page submits its form: the gate answers with `Cross-Origin-Opener-Policy: same-origin` and the
// engine cannot swap the browsing context group away from a file page. There the form is posted from
// a blank page instead, which is the same request and needs no input.
import { readFile } from "node:fs/promises";
import type { Page } from "@playwright/test";
import type { Opener } from "./fixtures.ts";

export async function openPairingPage(page: Page, opener: Opener, browserName: string): Promise<void> {
  if (browserName !== "webkit") {
    await opener.open(page);
    return;
  }
  const html = await readFile(await opener.next(), "utf8");
  const action = /<form[^>]* action="([^"]+)"/.exec(html)?.[1];
  const code = /name="code" value="([^"]+)"/.exec(html)?.[1];
  if (action === undefined || code === undefined) throw new Error("the pairing page has no form");
  await page.goto("about:blank");
  await page.evaluate(
    ([target, value]) => {
      const form = document.createElement("form");
      form.method = "post";
      form.action = target;
      const field = document.createElement("input");
      field.type = "hidden";
      field.name = "code";
      field.value = value;
      form.append(field);
      document.body.append(form);
      form.submit();
    },
    [action, code] as const,
  );
}
