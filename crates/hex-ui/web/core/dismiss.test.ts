import assert from "node:assert/strict";
import { test as nodeTest } from "node:test";
import { lightDismiss, outside } from "./dismiss.ts";

// node:test registers the test itself; its promise is the runner's, not ours.
const test = (name: string, run: () => void): void => {
  void nodeTest(name, run);
};

const box = { left: 100, right: 300, top: 100, bottom: 200 };

test("a point outside the box is outside; the edge and inside are not", () => {
  assert.equal(outside(box, 50, 150), true);
  assert.equal(outside(box, 150, 250), true);
  assert.equal(outside(box, 100, 100), false);
  assert.equal(outside(box, 200, 150), false);
});

function fake() {
  const target = new EventTarget();
  let closed = 0;
  const dialog = Object.assign(target, {
    getBoundingClientRect: () => box,
    close: () => {
      closed += 1;
    },
  });
  lightDismiss(dialog);
  const fire = (type: string, at: EventTarget, x: number, y: number): void => {
    const event = new Event(type);
    Object.assign(event, { clientX: x, clientY: y });
    Object.defineProperty(event, "target", { value: at });
    target.dispatchEvent(event);
  };
  return { dialog, fire, closed: () => closed };
}

test("press and click on the backdrop close the dialog", () => {
  const { dialog, fire, closed } = fake();
  fire("pointerdown", dialog, 10, 10);
  fire("click", dialog, 10, 10);
  assert.equal(closed(), 1);
});

test("a click inside the content or on the dialog's own padding does not close", () => {
  const { dialog, fire, closed } = fake();
  fire("pointerdown", new EventTarget(), 150, 150);
  fire("click", new EventTarget(), 150, 150);
  fire("pointerdown", dialog, 150, 150);
  fire("click", dialog, 150, 150);
  assert.equal(closed(), 0);
});

test("a drag that starts inside and ends on the backdrop does not close", () => {
  const { dialog, fire, closed } = fake();
  fire("pointerdown", new EventTarget(), 150, 150);
  fire("click", dialog, 10, 10);
  assert.equal(closed(), 0);
});
