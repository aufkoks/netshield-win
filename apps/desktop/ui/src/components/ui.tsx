"use client";

import type { PropsWithChildren, ReactNode } from "react";
import { Text, Title } from "@mantine/core";
import classes from "./ui.module.css";

export function PageHead({ title, children, action }: PropsWithChildren<{ title: string; action?: ReactNode }>) {
  return (
    <header className={classes.head}>
      <div>
        <Title order={1}>{title}</Title>
        <Text c="dimmed" maw={620} mt={6}>
          {children}
        </Text>
      </div>
      {action}
    </header>
  );
}

export function Section({
  title,
  hint,
  action,
  children,
}: PropsWithChildren<{ title: string; hint?: ReactNode; action?: ReactNode }>) {
  return (
    <section className={classes.section}>
      <div className={classes.sectionHead}>
        <div>
          <Title order={2}>{title}</Title>
          {hint && (
            <Text size="sm" c="dimmed" maw={640}>
              {hint}
            </Text>
          )}
        </div>
        {action}
      </div>
      {children}
    </section>
  );
}

/** Zeilenliste auf einer Fläche. */
export function Rows({ children }: PropsWithChildren) {
  return <div className={classes.rows}>{children}</div>;
}

export function Row({
  title,
  hint,
  icon,
  children,
}: PropsWithChildren<{ title: ReactNode; hint?: ReactNode; icon?: ReactNode }>) {
  return (
    <div className={classes.row}>
      {icon}
      <div className={classes.rowText}>
        <div className={classes.rowTitle}>{title}</div>
        {hint && <div className={classes.rowHint}>{hint}</div>}
      </div>
      <div className={classes.rowEnd}>{children}</div>
    </div>
  );
}

export function Empty({ title, children }: PropsWithChildren<{ title: string }>) {
  return (
    <div className={classes.empty}>
      <Text fw={600}>{title}</Text>
      <Text size="sm" c="dimmed" maw={440}>
        {children}
      </Text>
    </div>
  );
}
