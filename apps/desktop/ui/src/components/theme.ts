import { createTheme, rem, type MantineColorsTuple } from "@mantine/core";

// Iris bedient, Koralle steht nur für „abgefangen“, Minze für „Schutz an“, Honig für „Achtung“.
const iris: MantineColorsTuple = [
  "#eef0ff", "#dadffd", "#b9c1fb", "#a3aefa", "#8f9cf8", "#6f80f2", "#5566e0", "#4353c9", "#3543a8", "#283384",
];
const coral: MantineColorsTuple = [
  "#fff0ee", "#ffdcd8", "#ffbab3", "#ff9b92", "#fb7d74", "#f0605a", "#d9423c", "#b9332f", "#962826", "#701d1c",
];
const mint: MantineColorsTuple = [
  "#e8faf4", "#cdf3e5", "#a0e8cf", "#79ddbb", "#5fd6b0", "#33bd92", "#158a68", "#0f7156", "#0b5842", "#073f30",
];
const honey: MantineColorsTuple = [
  "#fff6e3", "#ffebc2", "#ffdc94", "#fbcb6b", "#f5b84b", "#dd9a22", "#a86d08", "#8a5805", "#6c4504", "#4e3103",
];
// Tinte statt Neutralgrau: 0 = Text, 7 = Fenster, 6 = Fläche, 4 = Linien.
const ink: MantineColorsTuple = [
  "#eceffa", "#cbd1e8", "#a6afd0", "#7d87ae", "#3d4771", "#2f3860", "#232b4a", "#1a2038", "#151a2f", "#101425",
];

export const theme = createTheme({
  colors: { iris, coral, mint, honey, dark: ink },
  primaryColor: "iris",
  primaryShade: { light: 6, dark: 4 },
  autoContrast: true,
  // Die hellen Töne im dunklen Design brauchen dunkle Schrift (4,5:1).
  luminanceThreshold: 0.25,
  white: "#ffffff",
  black: "#1b2140",
  fontFamily: "'Figtree Variable', 'Segoe UI', sans-serif",
  headings: {
    fontFamily: "'Bricolage Grotesque Variable', 'Segoe UI', sans-serif",
    fontWeight: "650",
    sizes: {
      h1: { fontSize: rem(30), lineHeight: "1.15" },
      h2: { fontSize: rem(19), lineHeight: "1.3" },
      h3: { fontSize: rem(16), lineHeight: "1.35" },
    },
  },
  fontSizes: { xs: rem(13), sm: rem(14), md: rem(15), lg: rem(17), xl: rem(20) },
  defaultRadius: "md",
  cursorType: "pointer",
  respectReducedMotion: true,
  components: {
    Switch: { defaultProps: { color: "mint", size: "md", withThumbIndicator: false } },
    Tooltip: { defaultProps: { withArrow: true, openDelay: 250 } },
    Modal: { defaultProps: { centered: true, radius: "lg" } },
  },
});
