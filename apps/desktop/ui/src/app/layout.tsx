import "@mantine/core/styles.css";
import "@mantine/notifications/styles.css";
import "@mantine/spotlight/styles.css";
import "@fontsource-variable/figtree/wght.css";
import "@fontsource-variable/bricolage-grotesque/wght.css";
import "@/styles/globals.css";

import type { Metadata } from "next";
import type { PropsWithChildren } from "react";
import { ColorSchemeScript, MantineProvider, mantineHtmlProps } from "@mantine/core";
import { Notifications } from "@mantine/notifications";
import { AppShell } from "@/components/AppShell";
import { theme } from "@/components/theme";

export const metadata: Metadata = {
  title: "NetShieldWin",
  description: "Fängt Werbung und Tracker auf deinem ganzen PC ab",
};

export default function RootLayout({ children }: PropsWithChildren) {
  return (
    <html lang="de" {...mantineHtmlProps}>
      <head>
        <ColorSchemeScript defaultColorScheme="dark" />
      </head>
      <body>
        <MantineProvider theme={theme} defaultColorScheme="dark">
          <Notifications position="bottom-right" zIndex={2000} />
          <AppShell>{children}</AppShell>
        </MantineProvider>
      </body>
    </html>
  );
}
