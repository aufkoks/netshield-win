import {
  ActionIcon,
  Button,
  Card,
  LoadingOverlay,
  Menu,
  NavLink,
  Paper,
  Tooltip,
  createTheme,
  rem,
  type MantineThemeOverride,
} from "@mantine/core";

export type HomarrAccentColor = "red" | "orange" | "teal" | "blue" | "grape";

export const HOMARR_ACCENT_OPTIONS: { value: HomarrAccentColor; label: string; swatch: string }[] = [
  { value: "red", label: "Homarr Rot (Standard)", swatch: "#fa5252" },
  { value: "orange", label: "Bernstein", swatch: "#fd7e14" },
  { value: "teal", label: "Smaragd", swatch: "#12b886" },
  { value: "blue", label: "Ozean", swatch: "#228be6" },
  { value: "grape", label: "Violett", swatch: "#be4bdb" },
];

export const HOMARR_ACCENT_HEX: Record<HomarrAccentColor, string> = {
  red: "#fa5252",
  orange: "#fd7e14",
  teal: "#12b886",
  blue: "#228be6",
  grape: "#be4bdb",
};

/**
 * Authentisches Homarr-Theme (1:1 extrahiert aus homarr-labs/homarr
 * Commit 1fbe84459829b78dd83b663463679b3bd83ee2c9, packages/ui/src/theme.ts).
 */
export function buildHomarrTheme(primaryColor: HomarrAccentColor = "red"): MantineThemeOverride {
  return createTheme({
    primaryColor,
    autoContrast: true,
    respectReducedMotion: true,
    cursorType: "pointer",

    fontFamily: "Inter, system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif",
    fontFamilyMonospace: "ui-monospace, 'Cascadia Code', 'Fira Code', Consolas, monospace",

    headings: {
      fontFamily: "Inter, system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif",
      fontWeight: "600",
      sizes: {
        h1: { fontSize: rem(36), lineHeight: "1.1", fontWeight: "700" },
        h2: { fontSize: rem(24), lineHeight: "1.2", fontWeight: "700" },
        h3: { fontSize: rem(20), lineHeight: "1.3", fontWeight: "600" },
        h4: { fontSize: rem(16), lineHeight: "1.4", fontWeight: "600" },
        h5: { fontSize: rem(14), lineHeight: "1.5", fontWeight: "600" },
        h6: { fontSize: rem(12), lineHeight: "1.5", fontWeight: "600" },
      },
    },

    fontSizes: {
      xs: rem(12),
      sm: rem(14),
      md: rem(16),
      lg: rem(18),
      xl: rem(20),
    },

    spacing: {
      xs: rem(10),
      sm: rem(12),
      md: rem(16),
      lg: rem(20),
      xl: rem(32),
    },

    radius: {
      xs: rem(4),
      sm: rem(4),
      md: rem(8),
      lg: rem(12),
      xl: rem(16),
    },
    defaultRadius: "md",

    shadows: {
      xs: "0 1px 2px rgba(0, 0, 0, 0.04)",
      sm: "0 1px 3px rgba(0, 0, 0, 0.06)",
      md: "0 2px 8px rgba(0, 0, 0, 0.08)",
      lg: "0 4px 12px rgba(0, 0, 0, 0.10)",
      xl: "0 8px 24px rgba(0, 0, 0, 0.12)",
    },

    components: {
      Card: Card.extend({
        defaultProps: {
          withBorder: true,
          radius: "lg",
        },
      }),
      Paper: Paper.extend({
        defaultProps: {
          withBorder: true,
          radius: "md",
        },
      }),
      Button: Button.extend({
        defaultProps: {
          radius: "md",
        },
      }),
      ActionIcon: ActionIcon.extend({
        defaultProps: {
          radius: "md",
        },
      }),
      Tooltip: Tooltip.extend({
        defaultProps: {
          openDelay: 300,
        },
      }),
      Menu: Menu.extend({
        defaultProps: {
          withArrow: true,
        },
      }),
      NavLink: NavLink.extend({
        defaultProps: {
          style: { borderRadius: 5 },
        },
      }),
      LoadingOverlay: LoadingOverlay.extend({
        defaultProps: {
          zIndex: 1000,
          overlayProps: { radius: "sm", blur: 2 },
        },
      }),
    },
  });
}
