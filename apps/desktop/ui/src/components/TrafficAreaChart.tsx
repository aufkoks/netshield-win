"use client";

import { useState } from "react";
import { Badge, Box, Group, Paper, Stack, Text } from "@mantine/core";
import type { TrafficBucket } from "@/components/providers/NetShieldProvider";

interface TrafficAreaChartProps {
  data: TrafficBucket[];
  height?: number;
}

const SERIES = [
  { key: "erlaubt" as const, label: "Erlaubt", color: "#12b886", gradId: "ns-grad-erlaubt" },
  { key: "blockiert" as const, label: "Blockiert", color: "#fa5252", gradId: "ns-grad-blockiert" },
  { key: "bypassed" as const, label: "Bypassed", color: "#228be6", gradId: "ns-grad-bypassed" },
];

function buildSmoothPath(points: Array<{ x: number; y: number }>): string {
  if (points.length === 0) return "";
  if (points.length === 1) return `M ${points[0].x} ${points[0].y}`;
  let d = `M ${points[0].x.toFixed(1)} ${points[0].y.toFixed(1)}`;
  for (let i = 0; i < points.length - 1; i++) {
    const p0 = points[Math.max(0, i - 1)];
    const p1 = points[i];
    const p2 = points[i + 1];
    const p3 = points[Math.min(points.length - 1, i + 2)];
    const cp1x = p1.x + (p2.x - p0.x) / 6;
    const cp1y = p1.y + (p2.y - p0.y) / 6;
    const cp2x = p2.x - (p3.x - p1.x) / 6;
    const cp2y = p2.y - (p3.y - p1.y) / 6;
    d += ` C ${cp1x.toFixed(1)} ${cp1y.toFixed(1)}, ${cp2x.toFixed(1)} ${cp2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
  }
  return d;
}

export function TrafficAreaChart({ data, height = 220 }: TrafficAreaChartProps) {
  const [hoveredIdx, setHoveredIdx] = useState<number | null>(null);

  const viewW = 640;
  const viewH = height;
  const padL = 36;
  const padR = 14;
  const padT = 14;
  const padB = 28;
  const plotW = viewW - padL - padR;
  const plotH = viewH - padT - padB;

  const rawMax = Math.max(
    10,
    ...data.flatMap((d) => [d.erlaubt, d.blockiert, d.bypassed])
  );
  const niceStep = Math.ceil(rawMax / 4 / 5) * 5 || 5;
  const maxY = niceStep * 4;
  const ticks = [0, niceStep, niceStep * 2, niceStep * 3, maxY];

  const xFor = (i: number) =>
    data.length <= 1 ? padL + plotW / 2 : padL + (i / (data.length - 1)) * plotW;
  const yFor = (val: number) => padT + plotH - (val / maxY) * plotH;

  const hovered = hoveredIdx !== null ? data[hoveredIdx] : null;

  return (
    <Stack gap="xs">
      <Box pos="relative" w="100%">
        <svg
          viewBox={`0 0 ${viewW} ${viewH}`}
          width="100%"
          height={height}
          role="img"
          aria-label="Live-Traffic-Verlauf"
          style={{ display: "block", overflow: "visible" }}
          onMouseLeave={() => setHoveredIdx(null)}
        >
          <defs>
            {SERIES.map((s) => (
              <linearGradient key={s.gradId} id={s.gradId} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor={s.color} stopOpacity="0.34" />
                <stop offset="95%" stopColor={s.color} stopOpacity="0.02" />
              </linearGradient>
            ))}
          </defs>

          {ticks.map((t) => {
            const y = yFor(t);
            return (
              <g key={t}>
                <line
                  x1={padL}
                  y1={y}
                  x2={viewW - padR}
                  y2={y}
                  stroke="rgba(130, 130, 130, 0.22)"
                  strokeDasharray={t === 0 ? undefined : "4 4"}
                  strokeWidth={1}
                />
                <text
                  x={padL - 8}
                  y={y + 4}
                  textAnchor="end"
                  fontSize="11"
                  fill="var(--mantine-color-dimmed)"
                  fontFamily="ui-monospace, Consolas, monospace"
                >
                  {t}
                </text>
              </g>
            );
          })}

          {SERIES.map((s) => {
            const pts = data.map((d, i) => ({ x: xFor(i), y: yFor(d[s.key]) }));
            const linePath = buildSmoothPath(pts);
            const baselineY = yFor(0);
            const areaPath =
              pts.length > 0
                ? `${linePath} L ${pts[pts.length - 1].x.toFixed(1)} ${baselineY.toFixed(1)} L ${pts[0].x.toFixed(1)} ${baselineY.toFixed(1)} Z`
                : "";
            return (
              <g key={s.key}>
                {areaPath && <path d={areaPath} fill={`url(#${s.gradId})`} />}
                {linePath && (
                  <path
                    d={linePath}
                    fill="none"
                    stroke={s.color}
                    strokeWidth={2.2}
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                )}
              </g>
            );
          })}

          {data.map((d, i) => {
            const show = data.length <= 8 || i % 2 === 0 || i === data.length - 1;
            if (!show) return null;
            return (
              <text
                key={`${d.label}-${i}`}
                x={xFor(i)}
                y={viewH - 6}
                textAnchor="middle"
                fontSize="11"
                fill="var(--mantine-color-dimmed)"
                fontFamily="ui-monospace, Consolas, monospace"
              >
                {d.label}
              </text>
            );
          })}

          {hoveredIdx !== null && data[hoveredIdx] && (
            <line
              x1={xFor(hoveredIdx)}
              y1={padT}
              x2={xFor(hoveredIdx)}
              y2={yFor(0)}
              stroke="rgba(200, 200, 200, 0.35)"
              strokeWidth={1}
              strokeDasharray="3 3"
            />
          )}

          {SERIES.map((s) =>
            data.map((d, i) => {
              const isHov = hoveredIdx === i;
              return (
                <circle
                  key={`${s.key}-pt-${i}`}
                  cx={xFor(i)}
                  cy={yFor(d[s.key])}
                  r={isHov ? 5 : 3.2}
                  fill={s.color}
                  stroke="#242424"
                  strokeWidth={isHov ? 2 : 1.5}
                />
              );
            })
          )}

          {data.map((_, i) => {
            const stepW = data.length > 1 ? plotW / (data.length - 1) : plotW;
            const x = xFor(i) - stepW / 2;
            return (
              <rect
                key={`hit-${i}`}
                x={Math.max(padL, x)}
                y={padT}
                width={stepW}
                height={plotH}
                fill="transparent"
                style={{ cursor: "crosshair" }}
                onMouseEnter={() => setHoveredIdx(i)}
              />
            );
          })}
        </svg>

        {hovered && hoveredIdx !== null && (
          <Paper
            p="xs"
            shadow="md"
            pos="absolute"
            top={8}
            right={12}
            style={{ pointerEvents: "none", zIndex: 10 }}
          >
            <Stack gap={4}>
              <Text size="xs" fw={700} className="mono-text">
                {hovered.label} Uhr
              </Text>
              {SERIES.map((s) => (
                <Group key={s.key} justify="space-between" gap="md">
                  <Group gap={6}>
                    <Box w={8} h={8} style={{ borderRadius: 999, backgroundColor: s.color }} />
                    <Text size="xs">{s.label}</Text>
                  </Group>
                  <Badge size="xs" variant="light" color="gray" className="tabular-nums">
                    {hovered[s.key]}
                  </Badge>
                </Group>
              ))}
            </Stack>
          </Paper>
        )}
      </Box>

      <Group justify="center" gap="lg">
        {SERIES.map((s) => (
          <Group key={s.key} gap={6} wrap="nowrap">
            <Box w={10} h={10} style={{ borderRadius: 999, backgroundColor: s.color }} />
            <Text size="xs" c="dimmed" fw={500}>
              {s.label}
            </Text>
          </Group>
        ))}
      </Group>
    </Stack>
  );
}
