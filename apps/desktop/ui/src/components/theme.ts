import { createTheme, rem, type MantineColorsTuple } from "@mantine/core";

// Violett bedient, Koralle steht nur für „blockiert“, Grün für „an“, Honig für „Achtung“.
const violet: MantineColorsTuple = [
  "#f0f0ff", "#dfe0fb", "#c3c5f3", "#a9abea", "#8f92df", "#7678cf", "#5c5eb6", "#494b98", "#393b7c", "#2b2d61",
];
const coral: MantineColorsTuple = [
  "#fff0ee", "#ffdcd8", "#ffb3ad", "#ff9b92", "#fb7d74", "#f0605a", "#c93a35", "#ab2c29", "#8a2321", "#671a19",
];
const mint: MantineColorsTuple = [
  "#e8faf4", "#cdf3e5", "#a0e8cf", "#79ddbb", "#56c79f", "#3fae84", "#217f5f", "#18694e", "#10523c", "#0a3a2a",
];
const honey: MantineColorsTuple = [
  "#fff6e3", "#ffebc2", "#ffdc94", "#fbcb6b", "#f5b84b", "#dd9a22", "#a86d08", "#825204", "#6c4504", "#4e3103",
];
// 0 = Text, 7 = Fenster, 6 = Fläche.
const ink: MantineColorsTuple = [
  "#f5f6fb", "#dcdeed", "#c9cce0", "#9b9fc0", "#565a80", "#3c3f63", "#2b2d4c", "#1d1e36", "#17182c", "#101122",
];

export const theme = createTheme({
  colors: { violet, coral, mint, honey, dark: ink },
  primaryColor: "violet",
  primaryShade: { light: 6, dark: 3 },
  white: "#ffffff",
  black: "#20223f",
  fontFamily: "'Manrope Variable', 'Segoe UI', sans-serif",
  headings: {
    fontFamily: "'Manrope Variable', 'Segoe UI', sans-serif",
    fontWeight: "750",
    sizes: {
      h1: { fontSize: rem(35), lineHeight: "1.15" },
      h2: { fontSize: rem(18), lineHeight: "1.35" },
    },
  },
  fontSizes: { xs: rem(13), sm: rem(14), md: rem(15), lg: rem(17), xl: rem(20) },
  defaultRadius: "xl",
  cursorType: "pointer",
  respectReducedMotion: true,
  components: {
    Button: { defaultProps: { size: "md", variant: "default" } },
    Tooltip: { defaultProps: { openDelay: 250, radius: "md" } },
    Modal: { defaultProps: { centered: true, size: 560 } },
    Switch: { defaultProps: { withThumbIndicator: false } },
    Menu: { defaultProps: { radius: "lg" } },
  },
});
