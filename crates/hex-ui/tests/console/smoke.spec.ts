import { expect, test } from "./fixtures.ts";

function isWelcome(text: string): boolean {
  try {
    const frame: unknown = JSON.parse(text);
    return typeof frame === "object" && frame !== null && Reflect.get(frame, "type") === "welcome";
  } catch {
    return false;
  }
}

test("the console loads with its credential, connects its socket and stays on its origin", async ({
  hex,
  page,
  request,
}) => {
  const host = `127.0.0.1:${String(hex.port)}`;
  const offOrigin: string[] = [];
  const received: string[] = [];
  const track = (raw: string): void => {
    const url = new URL(raw);
    const network = ["http:", "https:", "ws:", "wss:"].includes(url.protocol);
    if (network && url.host !== host) offOrigin.push(raw);
  };
  page.on("request", (seen) => {
    track(seen.url());
  });
  page.on("websocket", (socket) => {
    track(socket.url());
    socket.on("framereceived", ({ payload }) => {
      received.push(typeof payload === "string" ? payload : payload.toString("utf8"));
    });
  });

  // Without the cookie the same page is refused, so the 200 below is the credential's doing.
  expect((await request.get(`${hex.origin}/`)).status()).toBe(401);

  const response = await hex.open(page);
  expect(response?.status()).toBe(200);
  expect(page.url()).toBe(`${hex.origin}/`);

  await expect.poll(() => received.some(isWelcome), { message: "the welcome frame" }).toBe(true);
  expect(offOrigin, "requests that left the console's origin").toEqual([]);
});
