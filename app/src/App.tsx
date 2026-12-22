// SPDX-License-Identifier: GPL-3.0-or-later
import {
  Alert,
  AppShell,
  Button,
  Container,
  Group,
  NavLink,
  Stack,
  Text,
  Title,
} from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { api, type Start } from "./api";
import { Backup, RestoreModal } from "./pages/Backup";
import { ExpensePage, Expenses } from "./pages/Expenses";
import { Journal } from "./pages/Journal";
import { Overview } from "./pages/Overview";
import { Resolutions } from "./pages/Resolutions";
import { Settings } from "./pages/Settings";
import { Setup } from "./pages/Setup";
import { Loaded, useSettings } from "./ui";

export type Page = "overview" | "resolutions" | "expenses" | "journal" | "backup" | "settings";
/** Where the window is, and which expense is open. */
export type Go = (page: Page, expense?: number) => void;

const PAGES: [Page, string][] = [
  ["overview", "Overview"],
  ["resolutions", "Resolutions and budgets"],
  ["expenses", "Expenses"],
  ["journal", "Income and journal"],
  ["backup", "Backup"],
  ["settings", "Settings"],
];

export function App() {
  const start = useQuery({ queryKey: ["start"], queryFn: api.start });
  return (
    <Loaded query={start}>
      {(s) => {
        if (s.problem) return <Broken start={s} />;
        return s.configured ? <Main start={s} /> : <FirstRun />;
      }}
    </Loaded>
  );
}

/** The books could not be opened. Nothing is touched until a restore. */
function Broken({ start }: { start: Start }) {
  const [restoring, setRestoring] = useState(false);
  return (
    <Container size="sm" py="xl">
      <Stack>
        <Title order={2}>OrgFin could not open the books</Title>
        <Alert color="red">{start.problem}</Alert>
        <Text>
          Nothing was changed. Close OrgFin and try again. If this message comes back, restore your
          latest backup. The files that would not open are kept in the backups folder inside the one
          below.
        </Text>
        <Text ff="monospace" size="sm">
          {start.folder}
        </Text>
        <Group>
          <Button onClick={() => setRestoring(true)}>Restore from a backup</Button>
        </Group>
      </Stack>
      {restoring && <RestoreModal onClose={() => setRestoring(false)} />}
    </Container>
  );
}

function FirstRun() {
  const [step, setStep] = useState<"choose" | "new" | "restore">("choose");
  if (step === "new") return <Setup onBack={() => setStep("choose")} />;
  return (
    <Container size="sm" py="xl">
      <Stack>
        <Title order={1}>OrgFin</Title>
        <Text>
          The treasurer's books for a student organization: strict funds, budgets by resolution and
          disbursement vouchers. Everything stays on this computer.
        </Text>
        <Alert color="yellow" title="This is an early test version">
          Keep your paper records beside it. Receipts and liquidation stay on paper for now.
        </Alert>
        <Group>
          <Button onClick={() => setStep("new")}>Set up a new organization</Button>
          <Button variant="default" onClick={() => setStep("restore")}>
            Restore from a backup
          </Button>
        </Group>
      </Stack>
      {step === "restore" && <RestoreModal onClose={() => setStep("choose")} />}
    </Container>
  );
}

function Main({ start }: { start: Start }) {
  const [page, setPage] = useState<Page>("overview");
  const [expense, setExpense] = useState<number | null>(null);
  const settings = useSettings();
  const go: Go = (to, id) => {
    setPage(to);
    setExpense(id ?? null);
    window.scrollTo(0, 0);
  };
  return (
    <AppShell navbar={{ width: 230, breakpoint: 0 }} padding="lg">
      <AppShell.Navbar p="sm">
        <AppShell.Section p="xs">
          <Text fw={700} size="lg">
            OrgFin
          </Text>
          <Text size="sm" c="dimmed">
            {settings.data &&
              `${settings.data.organization.shortCode}, AY ${settings.data.academicYear.label}`}
          </Text>
        </AppShell.Section>
        <AppShell.Section grow component="nav">
          {PAGES.map(([key, label]) => (
            <NavLink
              key={key}
              component="button"
              label={label}
              active={page === key}
              aria-current={page === key ? "page" : undefined}
              onClick={() => go(key)}
              style={{ borderRadius: 6 }}
            />
          ))}
        </AppShell.Section>
        <AppShell.Section p="xs">
          <Text size="xs" c="dimmed">
            Version {start.version}
          </Text>
        </AppShell.Section>
      </AppShell.Navbar>
      <AppShell.Main>
        <Container size="lg" px={0}>
          {page === "overview" && <Overview go={go} hasPassphrase={start.hasPassphrase} />}
          {page === "resolutions" && <Resolutions />}
          {page === "expenses" &&
            (expense === null ? (
              <Expenses go={go} />
            ) : (
              <ExpensePage key={expense} id={expense} go={go} />
            ))}
          {page === "journal" && <Journal go={go} />}
          {page === "backup" && <Backup hasPassphrase={start.hasPassphrase} />}
          {page === "settings" && <Settings />}
        </Container>
      </AppShell.Main>
    </AppShell>
  );
}
