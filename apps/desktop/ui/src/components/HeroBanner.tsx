"use client";

import { useEffect, useState } from "react";
import {
  Badge,
  Box,
  Button,
  Grid,
  GridCol,
  Group,
  Stack,
  Text,
  Title,
} from "@mantine/core";
import {
  IconBrandChrome,
  IconCertificate,
  IconClockPause,
  IconFilter,
  IconLock,
  IconNetwork,
  IconPlayerPlay,
  IconPower,
  IconShieldCheck,
  IconShieldLock,
  IconShieldOff,
  IconSparkles,
  IconWorld,
} from "@tabler/icons-react";
import type { AppStatus } from "@/types/contracts";
import { NetShieldLogo } from "@/components/NetShieldLogo";
import classes from "./HeroBanner.module.css";

interface HeroBannerProps {
  status: AppStatus | null;
  busyAction: string | null;
  onToggleProtection: () => Promise<void>;
  onPause5Min: () => Promise<void>;
  onResume: () => Promise<void>;
}

const DECOR_COL_1 = [
  { Icon: IconShieldCheck, color: "#40c057" },
  { Icon: IconFilter, color: "#fa5252" },
  { Icon: IconLock, color: "#4dabf7" },
  { Icon: IconCertificate, color: "#fcc419" },
];

const DECOR_COL_2 = [
  { Icon: IconWorld, color: "#74c0fc" },
  { Icon: IconSparkles, color: "#ff8787" },
  { Icon: IconShieldLock, color: "#20c997" },
  { Icon: IconBrandChrome, color: "#4dabf7" },
];

const DECOR_COL_3 = [
  { Icon: IconNetwork, color: "#ffa94d" },
  { Icon: IconShieldCheck, color: "#69db7c" },
  { Icon: IconFilter, color: "#ff6b6b" },
  { Icon: IconLock, color: "#a5d8ff" },
];

const COLUMNS = [
  { items: DECOR_COL_1, animClass: classes.scrollAnimationUp },
  { items: DECOR_COL_2, animClass: classes.scrollAnimationDown },
  { items: DECOR_COL_3, animClass: classes.scrollAnimationUpSlow },
];

function formatCountdown(untilIso: string, nowMs: number): string {
  const diffSec = Math.max(0, Math.ceil((new Date(untilIso).getTime() - nowMs) / 1000));
  const mins = Math.floor(diffSec / 60);
  const secs = diffSec % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

export function HeroBanner({
  status,
  busyAction,
  onToggleProtection,
  onPause5Min,
  onResume,
}: HeroBannerProps) {
  const [nowMs, setNowMs] = useState(() => Date.now());

  const isRunning = status?.mode.state === "running";
  const isPaused = status?.mode.state === "paused";
  const isStopped = !status || status.mode.state === "stopped";

  useEffect(() => {
    if (!isPaused) return;
    const id = setInterval(() => setNowMs(Date.now()), 1000);
    return () => clearInterval(id);
  }, [isPaused]);

  const variantClass = isRunning
    ? classes.bannerActive
    : isPaused
      ? classes.bannerPaused
      : classes.bannerStopped;

  return (
    <Box
      className={`${classes.bannerContainer} ${variantClass}`}
      p={{ base: "lg", md: "xl" }}
      pos="relative"
    >
      <Stack gap="md" pos="relative" style={{ zIndex: 2, maxWidth: "70%" }}>
        <Stack gap={4}>
          <Group gap="xs" align="center" wrap="wrap">
            <Text size="sm" fw={600} c="dimmed" tt="uppercase" lts={0.8}>
              Systemweiter Werbe- &amp; Tracker-Schutz
            </Text>
            <Badge
              size="sm"
              variant="filled"
              color={isRunning ? "teal" : isPaused ? "yellow" : "red"}
            >
              {isRunning
                ? "LIVE"
                : isPaused && status?.mode.state === "paused"
                  ? `Pausiert (${formatCountdown(status.mode.until, nowMs)})`
                  : "GESTOPPT"}
            </Badge>
          </Group>

          <Group gap="sm" wrap="nowrap" align="center">
            <NetShieldLogo size={44} />
            <Title fz={{ base: "h2", md: "h1" }}>
              {isRunning
                ? "Schutz ist aktiv"
                : isPaused
                  ? "Schutz ist pausiert"
                  : "Schutz ist gestoppt"}
            </Title>
          </Group>
        </Stack>

        <Group gap="xs" wrap="wrap">
          <Badge variant="default" className="mono-text" size="md">
            {status?.bind_addr ? `127.0.0.1:${status.bind_addr}` : "Proxy gestoppt"}
          </Badge>
          <Badge
            variant="light"
            color={status?.system_proxy_active ? "teal" : "gray"}
            size="md"
          >
            Systemproxy: {status?.system_proxy_active ? "Aktiv" : "Inaktiv"}
          </Badge>
          <Badge
            variant="light"
            color={status?.cosmetic_filtering_enabled ? "red" : "gray"}
            size="md"
          >
            Kosmetik-Filter: {status?.cosmetic_filtering_enabled ? "EIN" : "AUS"}
          </Badge>
          <Badge
            variant="light"
            color={status?.https_inspection_enabled ? "blue" : "gray"}
            size="md"
          >
            HTTPS-MITM: {status?.https_inspection_enabled ? "EIN" : "AUS"}
          </Badge>
        </Group>

        <Group gap="sm" wrap="wrap">
          <Button
            size="sm"
            leftSection={isStopped ? <IconShieldCheck size={16} /> : <IconPower size={16} />}
            color={isStopped ? "teal" : "red"}
            variant={isStopped ? "filled" : "light"}
            loading={busyAction === "toggle"}
            onClick={() => void onToggleProtection()}
          >
            {isStopped ? "Schutz einschalten" : "Schutz ausschalten"}
          </Button>

          {isPaused ? (
            <Button
              size="sm"
              leftSection={<IconPlayerPlay size={16} />}
              color="teal"
              loading={busyAction === "resume"}
              onClick={() => void onResume()}
            >
              Sofort fortsetzen
            </Button>
          ) : (
            <Button
              size="sm"
              variant="light"
              color="yellow"
              leftSection={<IconClockPause size={16} />}
              disabled={isStopped}
              loading={busyAction === "pause"}
              onClick={() => void onPause5Min()}
            >
              Für 5 Min pausieren
            </Button>
          )}
        </Group>
      </Stack>

      {/* Authentic Homarr tilted animated icon columns — seamless 2-group marquee */}
      <Box
        visibleFrom="md"
        className={classes.scrollContainer}
        data-testid="hero-scroll-container"
        w={230}
        pos="absolute"
      >
        <Grid gutter="sm">
          {COLUMNS.map((col, colIdx) => {
            const groupItems = [...col.items, ...col.items];
            return (
              <GridCol key={`hero-col-${colIdx}`} span={4}>
                <div
                  data-testid={`hero-marquee-track-${colIdx}`}
                  className={`${classes.marqueeTrack} ${col.animClass}`}
                >
                  {[0, 1].map((groupIdx) => (
                    <div
                      key={`hero-group-${colIdx}-${groupIdx}`}
                      data-testid={`hero-marquee-group-${colIdx}-${groupIdx}`}
                      className={classes.marqueeGroup}
                    >
                      {groupItems.map(({ Icon, color }, idx) => (
                        <Box
                          key={`hero-icon-${colIdx}-${groupIdx}-${idx}`}
                          className={classes.iconTile}
                        >
                          <Icon size={24} stroke={1.6} color={color} />
                        </Box>
                      ))}
                    </div>
                  ))}
                </div>
              </GridCol>
            );
          })}
        </Grid>
      </Box>

      {/* Subtle watermark shield for narrow windows */}
      <Box hiddenFrom="md" pos="absolute" right={16} bottom={12} opacity={0.14}>
        {isStopped ? <IconShieldOff size={72} /> : <IconShieldCheck size={72} />}
      </Box>
    </Box>
  );
}
