// Where a floating panel sits next to its anchor, in viewport pixels.
export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface Size {
  width: number;
  height: number;
}

export interface Spot {
  left: number;
  top: number;
}

const EDGE = 8;

// Keeps a panel of `size` fully inside `view`, `EDGE` px from each side; a panel larger than the view sticks to the top left.
export function clampSpot(spot: Spot, size: Size, view: Size): Spot {
  const within = (value: number, extent: number, room: number): number => Math.max(EDGE, Math.min(value, room - EDGE - extent));
  return { left: within(spot.left, size.width, view.width), top: within(spot.top, size.height, view.height) };
}

// Below the anchor, left edges aligned; above it when below does not fit and above does.
export function placeBeside(anchor: Box, size: Size, view: Size, gap = 8): Spot {
  const below = anchor.top + anchor.height + gap;
  const above = anchor.top - gap - size.height;
  const top = below + size.height > view.height - EDGE && above >= EDGE ? above : below;
  return clampSpot({ left: anchor.left, top }, size, view);
}
