"use client";

import { useEffect, useState, type PropsWithChildren } from "react";
import { UnstyledButton } from "@mantine/core";
import { IconCopy, IconMinus, IconSquare, IconX } from "@tabler/icons-react";
import { appWindow } from "@/api/client";
import { Glass } from "@/components/Glass";
import { NopaneLogo } from "@/components/NopaneLogo";
import { useI18n } from "@/i18n";
import classes from "./TitleBar.module.css";

/** Ersetzt die Titelleiste von Windows. An freien Stellen lässt sich das Fenster ziehen. */
export function TitleBar({ children }: PropsWithChildren) {
  return (
    <>
      <header className={classes.bar} data-tauri-drag-region>
        <div className={classes.inner} data-tauri-drag-region>
          <div className={classes.brand} data-tauri-drag-region>
            <NopaneLogo size={34} />
            <span>Nopane</span>
          </div>
          {children}
        </div>
      </header>
      {/* Liegt über Dialogen, damit man das Fenster auch dann verschieben kann. */}
      <div className={classes.grip} data-tauri-drag-region />
      <WindowControls />
    </>
  );
}

function WindowControls() {
  const { t } = useI18n();
  const [maximized, setMaximized] = useState(false);
  useEffect(() => appWindow.onMaximizedChange(setMaximized), []);

  return (
    <Glass className={classes.controls} rim={14} strength={60}>
      <UnstyledButton
        className={classes.control}
        aria-label={t.window.minimize}
        onClick={appWindow.minimize}
      >
        <IconMinus size={17} aria-hidden />
      </UnstyledButton>
      <UnstyledButton
        className={classes.control}
        aria-label={maximized ? t.window.restore : t.window.maximize}
        onClick={appWindow.toggleMaximize}
      >
        {maximized ? (
          <IconCopy size={15} className={classes.restore} aria-hidden />
        ) : (
          <IconSquare size={14} aria-hidden />
        )}
      </UnstyledButton>
      <UnstyledButton
        className={classes.control}
        data-close
        aria-label={t.close}
        onClick={appWindow.close}
      >
        <IconX size={17} aria-hidden />
      </UnstyledButton>
    </Glass>
  );
}
