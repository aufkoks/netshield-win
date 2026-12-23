"use client";

import { useEffect, useId, useRef, useState, type PropsWithChildren } from "react";
import classes from "./Glass.module.css";

/**
 * Verschiebungskarte einer gewölbten Glaskante: In der Mitte bleibt der Hintergrund, wo er ist,
 * zum Rand hin wird er immer stärker nach innen gebrochen. Rot = waagerecht, Grün = senkrecht.
 */
function lensMap(width: number, height: number, radius: number, rim: number): string {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d")!;
  const image = ctx.createImageData(width, height);
  const r = Math.min(radius, width / 2, height / 2);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const px = x + 0.5 - width / 2;
      const py = y + 0.5 - height / 2;
      const qx = Math.abs(px) - width / 2 + r;
      const qy = Math.abs(py) - height / 2 + r;
      // Richtung zum nächsten Rand und Abstand dorthin (innen negativ).
      let nx = 0;
      let ny = 0;
      let distance: number;
      if (qx > 0 && qy > 0) {
        const length = Math.hypot(qx, qy);
        nx = qx / length;
        ny = qy / length;
        distance = length - r;
      } else if (qx > qy) {
        nx = 1;
        distance = qx - r;
      } else {
        ny = 1;
        distance = qy - r;
      }
      const t = Math.max(0, 1 + distance / rim);
      const bend = distance > 0 ? 0 : 1 - Math.sqrt(Math.max(0, 1 - t * t));
      const i = (y * width + x) * 4;
      image.data[i] = 128 - Math.sign(px) * nx * bend * 127;
      image.data[i + 1] = 128 - Math.sign(py) * ny * bend * 127;
      image.data[i + 2] = 128;
      image.data[i + 3] = 255;
    }
  }
  ctx.putImageData(image, 0, 0);
  return canvas.toDataURL();
}

/**
 * Glas mit echter Lichtbrechung für kleine Flächen, unter denen Inhalt durchscrollt. Große Karten
 * nutzen nur `classes.card`: Dort liegt ein ruhiger Verlauf dahinter, die Brechung wäre
 * unsichtbar und würde nur Grafikleistung kosten.
 */
export function Glass({
  children,
  className,
  rim = 28,
  strength = 100,
}: PropsWithChildren<{ className?: string; rim?: number; strength?: number }>) {
  const id = useId().replace(/[^a-zA-Z0-9]/g, "");
  const ref = useRef<HTMLDivElement>(null);
  const [lens, setLens] = useState<{ width: number; height: number; map: string } | null>(null);

  useEffect(() => {
    const el = ref.current!;
    const measure = () => {
      const { offsetWidth: width, offsetHeight: height } = el;
      if (!width || !height) return;
      const radius = parseFloat(getComputedStyle(el).borderTopLeftRadius);
      setLens({ width, height, map: lensMap(width, height, radius, Math.min(rim, height / 2)) });
    };
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [rim]);

  return (
    <div
      ref={ref}
      className={`${classes.glass} ${className ?? ""}`}
      style={lens ? { backdropFilter: `blur(7px) url(#${id}) saturate(1.25)` } : undefined}
    >
      {lens && (
        <svg className={classes.defs} aria-hidden>
          <filter
            id={id}
            x="0"
            y="0"
            width={lens.width}
            height={lens.height}
            filterUnits="userSpaceOnUse"
            colorInterpolationFilters="sRGB"
          >
            <feImage href={lens.map} x="0" y="0" width={lens.width} height={lens.height} result="map" />
            <feDisplacementMap
              in="SourceGraphic"
              in2="map"
              scale={strength}
              xChannelSelector="R"
              yChannelSelector="G"
            />
          </filter>
        </svg>
      )}
      {children}
    </div>
  );
}
