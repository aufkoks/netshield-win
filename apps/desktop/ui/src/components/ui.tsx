"use client";

import { useState, type PropsWithChildren, type ReactNode } from "react";
import { Collapse, Text, Title, UnstyledButton } from "@mantine/core";
import { IconChevronDown, IconChevronRight } from "@tabler/icons-react";
import glass from "./Glass.module.css";
import classes from "./ui.module.css";

export function Card({ children, className }: PropsWithChildren<{ className?: string }>) {
  return <div className={`${glass.card} ${className ?? ""}`}>{children}</div>;
}

export function PageHead({ title, children, action }: PropsWithChildren<{ title: string; action?: ReactNode }>) {
  return (
    <header className={classes.head}>
      <div>
        <Title order={1}>{title}</Title>
        <p>{children}</p>
      </div>
      {action}
    </header>
  );
}

/** Überschrift mit einer Zeilenliste auf Glas. */
export function Section({ title, hint, children }: PropsWithChildren<{ title: string; hint?: string }>) {
  return (
    <section className={classes.section}>
      <Title order={2}>{title}</Title>
      {hint && <p>{hint}</p>}
      <Card className={classes.rows}>{children}</Card>
    </section>
  );
}

interface RowProps {
  title: ReactNode;
  hint?: ReactNode;
  icon?: ReactNode;
}

function RowText({ title, hint, icon }: RowProps) {
  return (
    <>
      {icon}
      <span className={classes.rowText}>
        <span className={classes.rowTitle}>{title}</span>
        {hint && <span className={classes.rowHint}>{hint}</span>}
      </span>
    </>
  );
}

export function Row({ children, ...text }: PropsWithChildren<RowProps>) {
  return (
    <div className={classes.row}>
      <RowText {...text} />
      <div className={classes.rowEnd}>{children}</div>
    </div>
  );
}

/** Zeile, die als Ganzes etwas öffnet. */
export function RowButton({ onClick, end, ...text }: RowProps & { onClick: () => void; end?: ReactNode }) {
  return (
    <UnstyledButton className={classes.row} onClick={onClick}>
      <RowText {...text} />
      {end ?? <IconChevronRight size={21} aria-hidden />}
    </UnstyledButton>
  );
}

/** Zeile, die weitere Zeilen auf- und zuklappt. */
export function More({ children, ...text }: PropsWithChildren<RowProps>) {
  const [open, setOpen] = useState(false);
  return (
    <div className={classes.more}>
      <UnstyledButton className={classes.row} aria-expanded={open} onClick={() => setOpen(!open)}>
        <RowText {...text} />
        <IconChevronDown size={21} className={classes.chevron} data-open={open || undefined} aria-hidden />
      </UnstyledButton>
      <Collapse in={open}>{children}</Collapse>
    </div>
  );
}

export function Empty({ title, children }: PropsWithChildren<{ title: string }>) {
  return (
    <div className={classes.empty}>
      <Text fw={650}>{title}</Text>
      <Text size="sm" c="dimmed" maw={440}>
        {children}
      </Text>
    </div>
  );
}
