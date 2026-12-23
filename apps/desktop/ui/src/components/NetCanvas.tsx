"use client";

import { useEffect, useRef } from "react";
import { useNetShield } from "@/components/NetShieldProvider";
import type { ProtectionMode, TrafficEvent } from "@/types/contracts";

/** Abstand der Knoten im Netz */
const COLS = 9;
const ROWS = 13;
const MAX_DOTS = 60;
const HOLD_MS = 5200;

interface Knot {
  x: number;
  y: number;
  dx: number;
  dy: number;
  vx: number;
  vy: number;
}

interface Dot {
  y: number;
  start: number;
  caught: boolean;
  host: string;
  knot: Knot | null;
  hitAt: number;
}

/**
 * Das Netz: Jeder Punkt ist eine echte Anfrage und kommt von rechts aus dem Internet. Abgefangene
 * bleiben hängen und beulen das Netz aus, alle anderen fliegen durch zum PC. Ohne Verkehr steht die Animation still.
 */
export function NetCanvas({ mode }: { mode: ProtectionMode["state"] }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const modeRef = useRef(mode);
  const wake = useRef<() => void>(() => undefined);
  const { onTraffic } = useNetShield();

  useEffect(() => {
    modeRef.current = mode;
    wake.current();
  }, [mode]);

  useEffect(() => {
    const canvas = ref.current!;
    const ctx = canvas.getContext("2d")!;
    const still = window.matchMedia("(prefers-reduced-motion: reduce)");
    let width = 0;
    let height = 0;
    let knots: Knot[][] = [];
    let dots: Dot[] = [];
    let frame = 0;
    let tension = modeRef.current === "running" ? 1 : 0;

    const layout = () => {
      const box = canvas.getBoundingClientRect();
      const scale = window.devicePixelRatio || 1;
      width = box.width;
      height = box.height;
      canvas.width = Math.round(width * scale);
      canvas.height = Math.round(height * scale);
      ctx.setTransform(scale, 0, 0, scale, 0, 0);
      const left = width * 0.54;
      const cell = Math.min(24, (width * 0.36) / (COLS - 1));
      knots = Array.from({ length: ROWS }, (_, row) =>
        Array.from({ length: COLS }, (_, col) => {
          const t = row / (ROWS - 1);
          // Das Netz wölbt sich in Flugrichtung wie ein gespanntes Segel.
          return {
            x: left + col * cell + (1 - Math.sin(t * Math.PI)) * 34,
            y: -12 + t * (height + 24),
            dx: 0,
            dy: 0,
            vx: 0,
            vy: 0,
          };
        })
      );
      wake.current();
    };

    const nearest = (y: number) => {
      const row = Math.max(1, Math.min(ROWS - 2, Math.round(((y + 12) / (height + 24)) * (ROWS - 1))));
      return knots[row][2 + Math.floor(Math.random() * (COLS - 4))];
    };

    const draw = (now: number) => {
      const css = getComputedStyle(canvas);
      const caughtColor = css.getPropertyValue("--ns-caught");
      const passedColor = css.getPropertyValue("--ns-passed");
      const lineColor = css.getPropertyValue("--ns-net");
      const textColor = css.getPropertyValue("--ns-caught-text");
      const target = modeRef.current === "running" ? 1 : 0;
      tension += (target - tension) * (still.matches ? 1 : 0.08);
      let moving = Math.abs(target - tension) > 0.005;

      for (const row of knots) {
        for (const k of row) {
          k.vx = (k.vx - k.dx * 0.09) * 0.86;
          k.vy = (k.vy - k.dy * 0.09) * 0.86;
          k.dx += k.vx;
          k.dy += k.vy;
          if (Math.abs(k.vx) + Math.abs(k.vy) + Math.abs(k.dx) > 0.05) moving = true;
        }
      }

      ctx.clearRect(0, 0, width, height);
      // Ausgeschaltet oder pausiert: Das Netz ist zur Seite gezogen, alles kann durch.
      const px = (k: Knot, col: number) => k.x + k.dx + (1 - tension) * (width * 0.97 - k.x) * (1 - col / (COLS * 3));
      ctx.globalAlpha = 0.25 + 0.75 * tension;
      ctx.strokeStyle = lineColor;
      ctx.lineWidth = 1.3;
      ctx.beginPath();
      for (let r = 0; r < ROWS - 1; r++) {
        for (let c = 0; c < COLS; c++) {
          const a = knots[r][c];
          for (const next of [c - 1, c + 1]) {
            const b = knots[r + 1][next];
            // Nur jede zweite Diagonale: So entstehen Rauten wie bei einem Fischernetz.
            if (b && (r + c) % 2 === 0) {
              ctx.moveTo(px(a, c), a.y + a.dy);
              ctx.lineTo(px(b, next), b.y + b.dy);
            }
          }
        }
      }
      ctx.stroke();
      ctx.globalAlpha = 1;

      let labels = 0;
      dots = dots.filter((dot) => {
        const age = now - dot.start;
        if (age < 0) return true;
        const speed = width / 2100;
        const x = width + 8 - age * speed;
        const knot = dot.knot;
        if (dot.caught && knot && (dot.hitAt || x <= knot.x)) {
          if (!dot.hitAt) {
            dot.hitAt = now;
            knot.vx -= 7;
            dot.y = knot.y;
          }
          const held = now - dot.hitAt;
          if (held > HOLD_MS) return false;
          ctx.globalAlpha = Math.min(1, (HOLD_MS - held) / 900);
          ctx.fillStyle = caughtColor;
          ctx.beginPath();
          ctx.arc(knot.x + knot.dx, knot.y + knot.dy, 5.5, 0, 7);
          ctx.fill();
          return true;
        }
        const end = width * 0.45;
        if (x < end) return false;
        const targetY = knot ? knot.y : dot.y;
        const progress = knot ? Math.min(1, (width - x) / (width - knot.x)) : 0;
        const y = dot.y + (targetY - dot.y) * progress * progress;
        ctx.globalAlpha = Math.min(1, (x - end) / (width * 0.07));
        const color = dot.caught ? caughtColor : passedColor;
        const trail = ctx.createLinearGradient(x + 46, 0, x, 0);
        trail.addColorStop(0, "transparent");
        trail.addColorStop(1, color);
        ctx.strokeStyle = trail;
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.moveTo(x + 46, y);
        ctx.lineTo(x, y);
        ctx.stroke();
        ctx.fillStyle = color;
        ctx.beginPath();
        ctx.arc(x, y, 4, 0, 7);
        ctx.fill();
        return true;
      });

      // Die Namen der zuletzt gefangenen Adressen, ohne Überlappungen.
      const taken: number[] = [];
      ctx.font = "600 13px 'Figtree Variable', 'Segoe UI', sans-serif";
      for (const dot of dots.slice().reverse()) {
        if (!dot.hitAt || !dot.knot || labels >= 4) continue;
        const y = dot.knot.y + dot.knot.dy;
        if (y < 14 || y > height - 14 || taken.some((t) => Math.abs(t - y) < 22)) continue;
        taken.push(y);
        labels++;
        const x = knots[0][COLS - 1].x + 22;
        const room = width - x - 16;
        if (room < 90) break;
        let label = dot.host;
        while (ctx.measureText(label).width > room && label.length > 6) {
          label = `${label.replace(/…$/, "").slice(0, -1)}…`;
        }
        ctx.globalAlpha = Math.min(1, (HOLD_MS - (now - dot.hitAt)) / 900);
        ctx.fillStyle = textColor;
        ctx.fillText(label, x, y + 4);
      }
      ctx.globalAlpha = 1;

      frame = moving || dots.length ? requestAnimationFrame(draw) : 0;
    };

    wake.current = () => {
      if (!frame && knots.length) frame = requestAnimationFrame(draw);
    };

    const add = (batch: TrafficEvent[]) => {
      if (still.matches || document.hidden) return;
      const now = performance.now();
      batch.slice(0, MAX_DOTS - dots.length).forEach((ev, i) => {
        const caught = ev.disposition === "blocked";
        // Durchgelassene fliegen zwischen den Knotenreihen, damit sie keine Namen kreuzen.
        const gap = (height + 24) / (ROWS - 1);
        const y = -12 + gap * (1.5 + Math.floor(Math.random() * (ROWS - 3)));
        dots.push({
          y,
          start: now + (i / batch.length) * 300,
          caught,
          host: ev.host,
          knot: caught ? nearest(y) : null,
          hitAt: 0,
        });
      });
      wake.current();
    };

    layout();
    const resize = new ResizeObserver(layout);
    resize.observe(canvas);
    // Farbwechsel zwischen hell und dunkel neu zeichnen.
    const scheme = new MutationObserver(() => wake.current());
    scheme.observe(document.documentElement, { attributeFilter: ["data-mantine-color-scheme"] });
    const unsubscribe = onTraffic(add);
    return () => {
      cancelAnimationFrame(frame);
      frame = 0;
      wake.current = () => undefined;
      resize.disconnect();
      scheme.disconnect();
      unsubscribe();
    };
    // `onTraffic` meldet nur an einem stabilen Set an, ein Neustart pro Render wäre falsch.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return <canvas ref={ref} aria-hidden style={{ width: "100%", height: "100%", display: "block" }} />;
}
