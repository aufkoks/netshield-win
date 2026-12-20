import "@mantine/core/styles.css";
import "@mantine/charts/styles.css";
import "@mantine/notifications/styles.css";
import "@mantine/spotlight/styles.css";
import "@/styles/globals.css";

import type { Metadata } from "next";
import type { PropsWithChildren } from "react";
import { ColorSchemeScript, mantineHtmlProps } from "@mantine/core";
import { NetShieldProvider } from "@/components/providers/NetShieldProvider";
import { HomarrShell } from "@/components/layout/HomarrShell";

export const metadata: Metadata = {
  title: "NetShieldWin — Werbe- & Tracker-Schutz",
  description: "Systemweiter lokaler Windows HTTP/HTTPS-Filter-Proxy im Homarr-Design",
};

export default function RootLayout({ children }: PropsWithChildren) {
  return (
    <html lang="de" {...mantineHtmlProps}>
      <head>
        <ColorSchemeScript defaultColorScheme="dark" />
      </head>
      <body>
        <NetShieldProvider>
          <HomarrShell>{children}</HomarrShell>
        </NetShieldProvider>
      </body>
    </html>
  );
}
