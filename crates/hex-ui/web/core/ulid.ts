const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const TIME_CHARS = 10;
const RANDOM_CHARS = 16;

type Fill = (bytes: Uint8Array<ArrayBuffer>) => void;

// Monotonic within a millisecond: a repeated or regressed clock increments the
// previous random part, so ids from one page always sort in send order.
export function createUlid(now: () => number, fill: Fill): () => string {
  let lastTime = -1;
  const digits = new Uint8Array(RANDOM_CHARS);

  return () => {
    const time = Math.max(now(), lastTime);
    if (time === lastTime) {
      // Checked before any write: a throw must leave the last id intact.
      if (digits.every((digit) => digit === 31)) {
        throw new Error("ULID random part exhausted within one millisecond");
      }
      let i = RANDOM_CHARS - 1;
      while (digits[i] === 31) digits[i--] = 0;
      digits[i] = (digits[i] ?? 0) + 1;
    } else {
      fill(digits);
      // 256 is a multiple of 32, so the mask keeps the draw uniform.
      for (let i = 0; i < RANDOM_CHARS; i++) digits[i] = (digits[i] ?? 0) & 31;
      lastTime = time;
    }

    let head = "";
    let rest = time;
    for (let i = 0; i < TIME_CHARS; i++) {
      head = (ALPHABET[rest % 32] ?? "0") + head;
      rest = Math.floor(rest / 32);
    }
    let tail = "";
    for (const digit of digits) tail += ALPHABET[digit] ?? "0";
    return head + tail;
  };
}

export const ulid = createUlid(Date.now, (bytes) => {
  crypto.getRandomValues(bytes);
});
