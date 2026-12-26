import { useRef } from "react";
import type { MachineState, Provider } from "../types";
import { useAnimation, useTheme } from "../pixel/clock";
import { ICON_H, ICON_W, paintMachineIcon } from "../pixel/paint";
import { Px } from "../pixel/px";

/** A machine's sprite (by provider) on its own patch of water, for list rows. */
export function MachineIcon({ provider, state, seed }: { provider?: Provider; state: MachineState; seed: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const buffer = useRef<Px | null>(null);
  const theme = useTheme();

  useAnimation(
    (t) => {
      const ctx = canvas.current?.getContext("2d");
      if (!ctx) return;
      const px = (buffer.current ??= new Px(ICON_W, ICON_H));
      paintMachineIcon(px, theme, provider, state, seed, t);
      px.blit(ctx);
    },
    [theme, provider, state, seed],
  );

  return <canvas ref={canvas} width={ICON_W} height={ICON_H} className="boat-icon" aria-hidden />;
}
