// Light dismiss: a press that starts and ends on a modal dialog's backdrop closes it.
// Escape and focus return stay native (`close()` hands focus back to the opener).

export interface Box {
  readonly left: number;
  readonly right: number;
  readonly top: number;
  readonly bottom: number;
}

export function outside(box: Box, x: number, y: number): boolean {
  return x < box.left || x > box.right || y < box.top || y > box.bottom;
}

interface Dismissable extends EventTarget {
  getBoundingClientRect(): Box;
  close(): void;
}

// The backdrop is part of the dialog for events: its target is the dialog itself, so the content box tells them apart.
export function lightDismiss(dialog: Dismissable, dismiss: () => void = () => {
  dialog.close();
}): void {
  let armed = false;
  const onBackdrop = (event: Event): boolean => {
    const { target, clientX, clientY } = event as MouseEvent;
    return target === dialog && outside(dialog.getBoundingClientRect(), clientX, clientY);
  };
  // A drag that began inside (text selection) and ends on the backdrop is not a dismiss.
  dialog.addEventListener("pointerdown", (event) => {
    armed = onBackdrop(event);
  });
  dialog.addEventListener("click", (event) => {
    const was = armed;
    armed = false;
    if (was && onBackdrop(event)) dismiss();
  });
}
