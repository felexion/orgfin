// SPDX-License-Identifier: GPL-3.0-or-later
import {
  Alert,
  Button,
  Container,
  Group,
  Stack,
  Text,
  Title,
  useComputedColorScheme,
  useMantineColorScheme,
} from "@mantine/core";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Fragment, type ReactNode, useCallback, useEffect, useState } from "react";
import { type Appearance, api, type Opened } from "./api";
import { php } from "./money";
import { Backup, RestoreModal } from "./pages/Backup";
import { Booklets } from "./pages/Booklets";
import { Calendar } from "./pages/Calendar";
import { Clearance } from "./pages/Clearance";
import { Counts } from "./pages/Counts";
import { Enrollment } from "./pages/Enrollment";
import { ExpensePage, Expenses } from "./pages/Expenses";
import { Fines } from "./pages/Fines";
import { Funds } from "./pages/Funds";
import { Help } from "./pages/Help";
import { Journal } from "./pages/Journal";
import { BeforeSetup } from "./pages/Legal";
import { LiquidationPage, Liquidations } from "./pages/Liquidation";
import { Login } from "./pages/Login";
import { Members } from "./pages/Members";
import { Notes } from "./pages/Notes";
import { Overview } from "./pages/Overview";
import { PettyCash } from "./pages/PettyCash";
import { Projects } from "./pages/Projects";
import { Resolutions } from "./pages/Resolutions";
import { Search } from "./pages/Search";
import { Semesters } from "./pages/Semesters";
import { Settings } from "./pages/Settings";
import { Setup } from "./pages/Setup";
import { Statements } from "./pages/Statements";
import { UpdateBar } from "./pages/Updates";
import { Vouchers } from "./pages/Vouchers";
import { TitleBar } from "./TitleBar";
import { shades } from "./theme";
import {
  Frame,
  Loaded,
  OrgLogo,
  semesterName,
  showDate,
  today,
  useAction,
  useClosed,
  useSettings,
} from "./ui";

export type Page =
  | "overview"
  | "calendar"
  | "funds"
  | "enrollment"
  | "members"
  | "fines"
  | "notes"
  | "clearance"
  | "projects"
  | "resolutions"
  | "expenses"
  | "vouchers"
  | "liquidation"
  | "petty"
  | "journal"
  | "counts"
  | "booklets"
  | "statements"
  | "semesters"
  | "backup"
  | "settings"
  | "help";
/** Where to go, which record to open there, and what to look for. */
export type Go = (page: Page, id?: number, find?: string) => void;

type Item = [page: Page, label: string, icon: string];

/** The sidebar, part by part. What needs attention stands on top. */
export const NAV: { part: string | null; items: Item[] }[] = [
  {
    part: null,
    items: [
      ["overview", "Overview", "M3 11l9-8 9 8M5 10v10h14V10"],
      ["calendar", "Calendar", "M4 5h16v16H4zM4 10h16M8 3v4M16 3v4M8 14h2M14 14h2M8 17h2"],
    ],
  },
  {
    part: "Collections",
    items: [
      [
        "enrollment",
        "Enrollment",
        "M9 11a4 4 0 100-8 4 4 0 000 8zM2 21v-3l3-3h8l3 3v3M18 8v6M15 11h6",
      ],
      [
        "members",
        "Members",
        "M9 11a4 4 0 100-8 4 4 0 000 8zM2 21v-3l3-3h8l3 3v3M16 3.5a4 4 0 010 7M19 15l3 3v3",
      ],
      ["fines", "Events and fines", "M4 5h16v16H4zM4 10h16M8 3v4M16 3v4M9 15l2 2 4-4"],
      ["notes", "Promissory notes", "M6 3h9l4 4v14H6zM14 3v5h5M9 13h7M9 17c1-2 2-2 3 0s2 1 4-1"],
      ["clearance", "Clearance", "M12 3a9 9 0 100 18 9 9 0 000-18zM8 12l3 3 5-6"],
    ],
  },
  {
    part: "Spending",
    items: [
      ["projects", "Projects", "M4 6h10M4 12h16M4 18h7M18 4v4M12 16v4"],
      ["resolutions", "Resolutions", "M6 3h9l4 4v14H6zM14 3v5h5M9 13h7M9 17h7"],
      ["expenses", "Expenses", "M3 12h4l3-8 4 16 3-8h4"],
      ["vouchers", "Disbursement Vouchers", "M3 6h18v12H3zM7 10h6M7 14h4M16 14h2"],
      ["liquidation", "Liquidation Reports", "M5 3h14v18l-3-2-2 2-2-2-2 2-2-2-3 2zM9 8h6M9 12h6"],
      ["petty", "Petty Cash", "M3 8h18v12H3zM8 8V4h8v4M3 13h7M14 13h7M10 11h4v4h-4z"],
    ],
  },
  {
    part: "Books",
    items: [
      ["funds", "Funds", "M3 6h18v13H3zM3 10h18M7 15h3"],
      ["journal", "Income and deposits", "M12 3v14M6 11l6 6 6-6M4 21h16"],
      ["counts", "Cash and passbook", "M4 5h16v14H4zM8 9h4M8 13h4M15 13l2 2 3-4"],
      ["booklets", "Receipt booklets", "M7 3h12v15H7zM7 7H4v14h12v-3M10 8h6M10 12h6"],
      ["statements", "Statements", "M4 20V4M4 20h16M8 16v-4M12 16V8M16 16v-6"],
      ["semesters", "Semesters", "M5 4h14v17H5zM9 2v4M15 2v4M9 11h6M9 15h4"],
    ],
  },
  {
    part: "Organization",
    items: [
      ["backup", "Backup", "M12 3l8 4v6c0 4-3.5 7-8 8-4.5-1-8-4-8-8V7z"],
      [
        "settings",
        "Settings",
        "M12 9a3 3 0 100 6 3 3 0 000-6zM12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M19 5l-2 2M7 17l-2 2",
      ],
      [
        "help",
        "Help",
        "M12 3a9 9 0 100 18 9 9 0 000-18zM9.5 9.5a2.5 2.5 0 115 0c0 2-2.5 2-2.5 4M12 17v.5",
      ],
    ],
  },
];

/** What is about now has no place in a closed semester. */
const NOW_ONLY: Page[] = ["calendar", "clearance", "backup", "settings"];

/** The sidebar as it is for this semester. */
export function useNav() {
  const closed = useClosed();
  return closed
    ? NAV.map((n) => ({ ...n, items: n.items.filter(([page]) => !NOW_ONLY.includes(page)) }))
    : NAV;
}

export function App() {
  const start = useQuery({ queryKey: ["start"], queryFn: api.start });
  const settled = !start.isPending;
  // The splash stays until there is something to look at.
  useEffect(() => {
    if (settled) api.windowReady();
  }, [settled]);
  return (
    <>
      <Look appearance={start.data?.appearance ?? null} />
      <TitleBar />
      <div className="body">
        <Loaded query={start}>
          {({ login, open, version }) => {
            if (!open) return <Login exists={login !== "none"} />;
            if (open.problem) return <Broken start={open} />;
            return open.configured ? <Main start={open} version={version} /> : <FirstRun />;
          }}
        </Loaded>
      </div>
    </>
  );
}

/** Puts the organization's theme and accent color on the page. */
function Look({ appearance }: { appearance: Appearance | null }) {
  const { setColorScheme } = useMantineColorScheme();
  const scheme = useComputedColorScheme("light", { getInitialValueInEffect: false });
  const theme = appearance?.theme;
  const color = appearance?.accent;
  useEffect(() => {
    if (theme) setColorScheme(theme === "system" ? "auto" : theme);
  }, [theme, setColorScheme]);
  useEffect(() => {
    if (!color) return;
    const { accent, ink } = shades(color, scheme === "dark");
    document.documentElement.style.setProperty("--accent", accent);
    document.documentElement.style.setProperty("--accent-ink", ink);
  }, [color, scheme]);
  return null;
}

/** The books could not be opened. Nothing is touched until a restore. */
function Broken({ start }: { start: Opened }) {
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
  const [step, setStep] = useState<"choose" | "read" | "new" | "restore">("choose");
  if (step === "new") return <Setup onBack={() => setStep("read")} />;
  if (step === "read")
    return <BeforeSetup onBack={() => setStep("choose")} onNext={() => setStep("new")} />;
  return (
    <Container size="sm" py="xl">
      <Stack>
        <Title order={1} ff="var(--serif)" fw={400}>
          Welcome to OrgFin
        </Title>
        <Text>
          The treasurer's books for a student organization: strict funds, budgets by resolution and
          disbursement vouchers. Everything stays on this computer.
        </Text>
        <Alert color="yellow" title="This is a beta">
          Keep your paper records beside it.
        </Alert>
        <Group>
          <Button onClick={() => setStep("read")}>Set up a new organization</Button>
          <Button variant="default" onClick={() => setStep("restore")}>
            Restore from a backup
          </Button>
        </Group>
      </Stack>
      {step === "restore" && <RestoreModal onClose={() => setStep("choose")} />}
    </Container>
  );
}

function Main({ start, version }: { start: Opened; version: string }) {
  const closed = useClosed();
  const [{ page, id, find, visit }, setPlace] = useState<{
    page: Page;
    id: number | undefined;
    find: string | undefined;
    visit: number;
  }>({ page: "overview", id: undefined, find: undefined, visit: 0 });
  const [searching, setSearching] = useState(false);
  /** The notice of a new version was put off until the next sign-in. */
  const [later, setLater] = useState(false);
  const client = useQueryClient();
  const go: Go = (to, record, text) =>
    setPlace((o) => ({ page: to, id: record, find: text, visit: o.visit + 1 }));
  const lock = useCallback(async () => {
    await api.lock();
    // Nothing of the books stays in the window's memory.
    client.removeQueries({ predicate: (q) => q.queryKey[0] !== "start" });
    await client.invalidateQueries({ queryKey: ["start"] });
  }, [client]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        // Not over a half-filled form.
        if (!document.querySelector("[role=dialog]")) setSearching(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const pages: Record<Page, () => ReactNode> = {
    overview: () => <Overview go={go} hasPassphrase={start.hasPassphrase} />,
    calendar: () => <Calendar open={id} go={go} />,
    funds: () => <Funds go={go} />,
    enrollment: () => <Enrollment session={id} receipt={find} go={go} />,
    members: () => <Members find={find ?? ""} go={go} />,
    fines: () => <Fines open={id} receipt={find} />,
    notes: () => <Notes open={id} receipt={find} />,
    clearance: () => <Clearance />,
    projects: () => <Projects tab={find} />,
    resolutions: () => <Resolutions open={id} go={go} />,
    expenses: () => (id === undefined ? <Expenses go={go} /> : <ExpensePage id={id} go={go} />),
    vouchers: () => <Vouchers go={go} />,
    liquidation: () =>
      id === undefined ? <Liquidations go={go} /> : <LiquidationPage id={id} go={go} />,
    petty: () => <PettyCash open={id} go={go} />,
    journal: () => <Journal key={find} go={go} find={find} />,
    counts: () => <Counts />,
    booklets: () => <Booklets />,
    statements: () => <Statements kind={find} go={go} />,
    semesters: () => (
      <Semesters go={go} hasPassphrase={start.hasPassphrase} username={start.username} />
    ),
    backup: () => <Backup hasPassphrase={start.hasPassphrase} />,
    settings: () => <Settings username={start.username} tab={find} />,
    help: () => <Help version={version} page={find} hasPassphrase={start.hasPassphrase} go={go} />,
  };
  return (
    <Frame.Provider value={lock}>
      <div className="app">
        <Side
          page={page}
          go={go}
          username={start.username}
          version={version}
          onSearch={() => setSearching(true)}
        />
        {/* A new visit starts at the top of the page, with fresh state. */}
        <main className="main" key={visit}>
          {!later && (
            <UpdateBar hasPassphrase={start.hasPassphrase} go={go} onLater={() => setLater(true)} />
          )}
          <ClosedBar go={go} />
          {pages[closed && NOW_ONLY.includes(page) ? "semesters" : page]()}
        </main>
      </div>
      {searching && <Search go={go} onClose={() => setSearching(false)} />}
    </Frame.Provider>
  );
}

/** Says that a closed semester is shown, on every page of it. */
function ClosedBar({ go }: { go: Go }) {
  const settings = useSettings().data;
  const { busy, run } = useAction();
  if (!settings?.closed) return null;
  return (
    <div className="closed" role="status">
      <span>
        <b>{semesterName(settings)} is closed.</b> It ended on {showDate(settings.semester.endsOn)}.
        You can read and print it, but not change it.
      </span>
      <Button
        size="compact-sm"
        loading={busy}
        onClick={async () => {
          if (await run(() => api.viewSemester(null))) go("overview");
        }}
      >
        Back to the current semester
      </Button>
    </div>
  );
}

function Side({
  page,
  go,
  username,
  version,
  onSearch,
}: {
  page: Page;
  go: Go;
  username: string;
  version: string;
  onSearch: () => void;
}) {
  const settings = useSettings().data;
  const nav = useNav();
  const day = today();
  const overview = useQuery({ queryKey: ["overview", day], queryFn: () => api.overview(day) }).data;
  const held = (kind: string) =>
    (overview?.locations ?? []).filter((l) => l.kind === kind).reduce((n, l) => n + l.balance, 0);
  const cash = held("cash_on_hand");
  const share = overview?.total ? Math.min(100, Math.max(0, (cash / overview.total) * 100)) : 0;
  return (
    <aside className="side">
      {settings && (
        <button
          type="button"
          className="org"
          onClick={() => go(settings.closed ? "semesters" : "settings")}
        >
          <OrgLogo name={settings.organization.name} />
          <span>
            <b>{settings.organization.name}</b>
            <small>{semesterName(settings)}</small>
          </span>
        </button>
      )}
      <button type="button" className="search" onClick={onSearch}>
        Search <kbd>Ctrl+K</kbd>
      </button>
      <nav aria-label="Pages">
        {nav.map(({ part, items }) => (
          <Fragment key={part}>
            {part && <h2>{part}</h2>}
            {items.map(([key, label, icon]) => (
              <button
                type="button"
                key={key}
                aria-current={page === key ? "page" : undefined}
                onClick={() => go(key)}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d={icon} />
                </svg>
                {label}
              </button>
            ))}
          </Fragment>
        ))}
      </nav>
      {overview && (
        <div className="meter">
          <div className="row">
            <span>Cash on hand</span>
            <span className="num">{php(cash)}</span>
          </div>
          <div className="bar">
            <span style={{ width: `${share}%` }} />
          </div>
          <div className="row" style={{ marginTop: 8, color: "var(--muted)" }}>
            <span>Bank</span>
            <span className="num">{php(held("bank"))}</span>
          </div>
        </div>
      )}
      <div className="user">
        <span className="logo plain" aria-hidden>
          {username.slice(0, 2).toUpperCase()}
        </span>
        <span>
          <b>{username}</b>
          <small>Version {version}</small>
        </span>
      </div>
    </aside>
  );
}
