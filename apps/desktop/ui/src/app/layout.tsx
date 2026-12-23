import "@mantine/core/styles.css";
import "@mantine/notifications/styles.css";
import "@mantine/spotlight/styles.css";
import "@fontsource-variable/manrope/wght.css";
import "@/styles/globals.css";

import type { Metadata } from "next";
import type { PropsWithChildren } from "react";
import { ColorSchemeScript, MantineProvider, mantineHtmlProps } from "@mantine/core";
import { Notifications } from "@mantine/notifications";
import { AppShell } from "@/components/AppShell";
import { theme } from "@/components/theme";
import { LanguageProvider } from "@/i18n";

export const metadata: Metadata = {
  title: "NetShieldWin",
  description: "Blockiert Werbung und Tracker auf dem ganzen PC",
};

export default function RootLayout({ children }: PropsWithChildren) {
  return (
    <html lang="de" {...mantineHtmlProps}>
      <head>
        <ColorSchemeScript defaultColorScheme="dark" />
      </head>
      <body>
        <MantineProvider theme={theme} defaultColorScheme="dark">
          <Notifications position="top-center" zIndex={2000} limit={3} autoClose={2500} />
          <LanguageProvider>
            <AppShell>{children}</AppShell>
          </LanguageProvider>
        </MantineProvider>
      </body>
    </html>
  );
}
