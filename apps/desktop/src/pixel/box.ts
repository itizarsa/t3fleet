// Procedural pixel crate afloat: an instabox machine. Same sprite space and poses as the
// sailboat (boat.ts): 16px wide, ly = 0 the waterline; `pose.sail` lifts its lid.
import type { Palette } from "./palette";
import { hash, type Px, type Color } from "./px";
import type { Anchor, Pose } from "./boat";

const clamp01 = (v: number) => Math.min(Math.max(v, 0), 1);
const Z_SMALL = ["###", ".#.", "#..", "###"];
const Z_BIG = ["####", "..#.", ".#..", "#...", "####"];
const FRONT_TOP = -8; // front face rows ly -8 … 0, its bottom row awash
const LIFT = 2; // px the lid rises while awake

/** Draw a crate whose centre is at buffer x `cx`, waterline at buffer y `wy`. */
export function drawBox(px: Px, cx: number, wy: number, pal: Palette, pose: Pose, t: number): Anchor {
  const c = pose.dim ? pal.boatAsleep : pal.boat;
  const ox = cx - 8 + pose.dx;
  const oy = wy + pose.dy;

  const put = (lx: number, ly: number, col: Color) => {
    if (pose.flip) lx = 15 - lx;
    const X = ox + lx;
    const Y = oy + ly;
    if (pose.ghost && (X + Y) & 1) return;
    px.set(X, Y, col);
  };

  // front face rises from the water, then side and lid, then the lid opens
  const rows = Math.ceil(9 * clamp01(pose.build / 0.5));
  const shell = clamp01((pose.build - 0.5) / 0.25);
  const lift = Math.round(LIFT * Math.min(pose.sail, clamp01((pose.build - 0.75) / 0.25)));
  const built = pose.build >= 1;
  const top = -(rows - 1); // highest front row drawn so far

  if (built && !pose.ghost) {
    const frame = Math.floor(t * 3);
    for (let lx = 1; lx <= 13; lx++) {
      if (hash(lx, 1, frame) > 0.45) put(lx, 1, pal.reflection);
      if (lx > 2 && lx < 13 && hash(lx, 2, frame) > 0.6) put(lx, 2, pal.reflection);
      if (lx > 2 && lx < 11 && hash(lx, 4, frame) > 0.75) put(lx, 3 + (lx & 1), pal.sailReflection);
    }
  }

  if (pose.build < 0.75) {
    for (let ly = -1; ly >= -10; ly--) {
      if (ly & 1) continue;
      put(-2, ly, c.mast);
      put(16, ly, c.mast);
    }
    for (let lx = -2; lx <= 16; lx += 2) put(lx, -11, c.mast);
  }

  // front face: dark frame round light planks, a thick diagonal brace
  for (let ly = 0; ly >= top; ly--) {
    for (let lx = 1; lx <= 10; lx++) {
      const edge = lx === 1 || lx === 10 || ly === FRONT_TOP || ly === 0;
      const d = lx - 2 - ((-1 - ly) * 6) / 6;
      put(lx, ly, edge ? c.hull : d > -0.5 && d < 1.5 ? c.deck : lx === 5 ? c.sailShade : c.sail);
    }
  }
  if (!built && rows < 9 && hash(rows, Math.floor(t * 8)) > 0.3) put(1 + Math.floor(hash(rows, 7) * 10), top - 1, pal.foam);

  // side face, receding a px per row
  const sideRows = Math.round(9 * shell);
  for (let i = 0; i < sideRows; i++) {
    put(11, -i, c.sailShade);
    put(12, -1 - i, c.hull);
  }

  // lid: lifted `lift` px off the crate while awake, light from inside showing beneath
  if (shell >= 1) {
    for (let g = 0; g < lift; g++) for (let lx = 2; lx <= 11; lx++) put(lx, FRONT_TOP - 1 - g, lx === 2 || lx === 11 ? c.hull : pal.lamp);
    const ly = FRONT_TOP - 1 - lift;
    put(1, ly, c.hull);
    for (let lx = 2; lx <= 10; lx++) put(lx, ly, c.sail);
    put(11, ly, c.sailShade);
    put(12, ly, c.hull);
    for (let lx = 2; lx <= 12; lx++) put(lx, ly - 1, c.hull);
  }

  for (const p of pose.zzz) {
    if (p > 0.9) continue;
    const glyph = p < 0.45 ? Z_SMALL : Z_BIG;
    const gx = 11 + Math.round(p * 3);
    const gy = -10 - Math.round(p * 2) - glyph.length; // tops out level with a mast
    glyph.forEach((row, r) => [...row].forEach((ch, col) => ch === "#" && put(gx + col, gy + r, c.mast)));
  }

  if (pose.wake) {
    const f = Math.floor(t * 6);
    const trail = [-1, -2, -4, -5, -7, -10];
    trail.forEach((lx, i) => {
      if (hash(i, f, 3) > 0.3 + i * 0.08) put(lx, 0, pal.foam);
    });
    if (hash(f, 9) > 0.5) put(0, -1, pal.foam);
    if (hash(f, 13) > 0.4) put(14, 0, pal.foam);
  }

  return { x: ox + (pose.flip ? 8 : 7), y: oy - 13 };
}
