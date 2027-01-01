// SPDX-License-Identifier: GPL-3.0-or-later
// Small pieces every screen shares.

import {
  Alert,
  Button,
  Center,
  Group,
  Loader,
  Modal,
  Select,
  Stack,
  Table,
  type TableThProps,
  Text,
  TextInput,
  type TextInputProps,
} from "@mantine/core";
import { notifications } from "@mantine/notifications";
import {
  type QueryClient,
  type UseQueryResult,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import {
  createContext,
  Fragment,
  type ReactNode,
  useContext,
  useEffect,
  useRef,
  useState,
} from "react";
import { api, type Fund, type Location, type Settings, type Share } from "./api";
import { parsePesos, php, plain, sum } from "./money";
import { click, type Order, remember, remembered, sorted, type Value } from "./sort";

/** The local date, not UTC's. */
export function today(): string {
  const d = new Date();
  const two = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
}

/** Under a date that is planned and not needed. */
export const IF_KNOWN = "Only if you know it";

/** The later of two dates. */
export const later = (a: string, b: string): string => (a > b ? a : b);

/** The day after a date. */
export function dayAfter(iso: string): string {
  const [y = 0, m = 1, d = 1] = iso.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d + 1)).toISOString().slice(0, 10);
}

export function showDate(iso: string | null): string {
  if (!iso) return "";
  return new Date(`${iso.slice(0, 10)}T00:00:00`).toLocaleDateString("en-PH", {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
}

export function message(e: unknown): string {
  if (e && typeof e === "object" && "message" in e) return String(e.message);
  return String(e);
}

export function done(text: string) {
  notifications.show({ message: text, color: "teal" });
}

/** Asks again for what the screens show, but not for updates: a look that failed has no
 * data, so it would run again, and every saved form would wait for the internet. */
export const refresh = (client: QueryClient) =>
  client.invalidateQueries({ predicate: (q) => q.queryKey[0] !== "update" });

/** Runs a command, keeps its error, and refreshes every screen after it. */
export function useAction() {
  const client = useQueryClient();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  async function run(action: () => Promise<unknown>): Promise<boolean> {
    setBusy(true);
    setError(null);
    try {
      await action();
      return true;
    } catch (e) {
      setError(message(e));
      return false;
    } finally {
      // Also after a failure: part of an action may have gone through.
      await refresh(client);
      setBusy(false);
    }
  }
  return { busy, error, run };
}

/** The place to offer first: not a bank account that was emptied, when another has the money. */
export function usualPlace(places: Location[]): string | null {
  const first = places[0];
  const full =
    first?.kind === "bank" && first.balance === 0
      ? places.find((p) => p.kind === "bank" && p.balance > 0)
      : undefined;
  const place = full ?? first;
  return place ? String(place.id) : null;
}

export function Problem({ text }: { text: string | null }) {
  return text ? (
    <Alert color="red" role="alert" style={{ whiteSpace: "pre-line" }}>
      {text}
    </Alert>
  ) : null;
}

/** Shows a query's data, or that it is loading or failed. */
export function Loaded<T>({
  query,
  children,
}: {
  query: UseQueryResult<T>;
  children: (data: T) => ReactNode;
}) {
  if (query.data !== undefined) return children(query.data);
  if (query.error) return <Problem text={message(query.error)} />;
  return (
    <Center p="xl">
      <Loader />
    </Center>
  );
}

export const useSettings = () => useQuery({ queryKey: ["settings"], queryFn: api.settings });
/** A closed semester is shown. Also asked before anyone signs in, so it never loads anything. */
export const useClosed = () =>
  useQuery({ queryKey: ["settings"], queryFn: api.settings, enabled: false }).data?.closed ?? false;
export const useLogo = () => useQuery({ queryKey: ["logo"], queryFn: api.logo });

/** The organization's logo, or its initials on the accent color. */
export function OrgLogo({ name, size }: { name: string; size?: number }) {
  const logo = useLogo();
  const box = size ? { width: size, height: size } : undefined;
  if (logo.data)
    return (
      <span className="logo picture" style={box}>
        <img src={logo.data} alt="" />
      </span>
    );
  return (
    <span className="logo" style={box} aria-hidden>
      {name
        .split(/\s+/)
        .filter((w) => /^[\p{L}\d]/u.test(w))
        .slice(0, 2)
        .map((w) => w[0]?.toUpperCase())
        .join("") || "?"}
    </span>
  );
}

const TERMS: Record<string, string> = { "1": "1st Sem", "2": "2nd Sem" };

/** "1st Sem 2026-27" */
export function semesterName(s: Settings): string {
  const years = s.academicYear.label.replace(/^(\d{4})-\d{2}(\d{2})$/, "$1-$2");
  return `${TERMS[s.semester.term] ?? "Summer"} ${years}`;
}

/** Closes the books. The top bar of every page has the button for it. */
export const Frame = createContext<() => void>(() => undefined);

/**
 * The top bar: where you are, the page's own actions, and Lock. A closed
 * semester keeps only the actions that print.
 */
export function PageTitle({
  title,
  prints,
  children,
}: {
  title: string;
  prints?: ReactNode;
  children?: ReactNode;
}) {
  const lock = useContext(Frame);
  const settings = useSettings();
  return (
    <header className="top">
      <h1>
        {title} {settings.data && <span>/ {semesterName(settings.data)}</span>}
      </h1>
      <Group gap="xs">
        <Button variant="default" onClick={lock}>
          Lock
        </Button>
        {prints}
        {!settings.data?.closed && children}
      </Group>
    </header>
  );
}

/** A bordered panel with a heading. */
export function Panel({
  title,
  note,
  pad,
  children,
}: {
  title: string;
  note?: ReactNode;
  pad?: boolean;
  children: ReactNode;
}) {
  return (
    <section className="card">
      <header>
        <h2>{title}</h2>
        {typeof note === "string" ? <small>{note}</small> : note}
      </header>
      <div className={pad ? "pad" : undefined}>{children}</div>
    </section>
  );
}

export function Stats({ items }: { items: [label: string, value: ReactNode][] }) {
  return (
    <div className="stats">
      {items.map(([label, value]) => (
        <div className="stat" key={label}>
          <div className="n">{value}</div>
          <div className="l">{label}</div>
        </div>
      ))}
    </div>
  );
}

export type Tone = "good" | "warn" | "bad";

export function Chip({ tone, children }: { tone?: Tone | undefined; children: ReactNode }) {
  return <span className={tone ? `chip ${tone}` : "chip"}>{children}</span>;
}

/**
 * A form in a dialog. It closes only when the action succeeds, and can't be
 * dismissed while the action runs. In a closed semester there is only
 * something to see, unless the form `prints`.
 */
export function FormModal({
  title,
  submit,
  onSubmit,
  onClose,
  danger,
  disabled,
  size,
  extra,
  prints,
  children,
}: {
  title: string;
  /** Left out when there is only something to see. */
  submit?: string;
  /** Return false to stay open. */
  onSubmit: () => Promise<unknown>;
  onClose: () => void;
  danger?: boolean;
  disabled?: boolean;
  size?: string;
  extra?: ReactNode;
  prints?: boolean;
  children: ReactNode;
}) {
  const { busy, error, run } = useAction();
  const locked = useClosed() && !prints;
  return (
    <Modal
      opened
      onClose={() => !busy && onClose()}
      title={<Text fw={600}>{title}</Text>}
      size={size ?? "md"}
      closeOnClickOutside={false}
    >
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          if (busy || locked) return;
          let stay = false;
          const ok = await run(async () => {
            stay = (await onSubmit()) === false;
          });
          if (ok && !stay) onClose();
        }}
      >
        <Stack gap="sm">
          {children}
          <Problem text={error} />
          {submit && locked && (
            <Text size="sm" c="dimmed">
              This semester is closed, so nothing here can change.
            </Text>
          )}
          <Group justify="flex-end" gap="xs">
            {!locked && extra}
            <Button variant="default" onClick={onClose} disabled={busy}>
              Close
            </Button>
            {submit && !locked && (
              <Button
                type="submit"
                loading={busy}
                disabled={disabled}
                color={danger ? "red" : undefined}
              >
                {submit}
              </Button>
            )}
          </Group>
        </Stack>
      </form>
    </Modal>
  );
}

type Field<T> = Omit<TextInputProps, "value" | "onChange"> & {
  value: T;
  onChange: (value: T) => void;
};

export function TextField({ value, onChange, ...rest }: Field<string>) {
  return <TextInput {...rest} value={value} onChange={(e) => onChange(e.currentTarget.value)} />;
}

export function DateField(props: Field<string>) {
  return <TextField type="date" {...props} />;
}

/**
 * Text that stands for a number. An unreadable entry blocks the form instead
 * of quietly counting as nothing.
 */
export function ParsedField({
  value,
  onChange,
  parse,
  format,
  problem,
  ...rest
}: Field<number | null> & {
  parse: (text: string) => number | null;
  format: (value: number) => string;
  problem: string;
}) {
  const show = (v: number | null) => (v === null ? "" : format(v));
  const [text, setText] = useState(() => show(value));
  const input = useRef<HTMLInputElement>(null);
  const bad = text.trim() !== "" && parse(text) === null;
  // A value set from outside, such as "put the rest here".
  useEffect(() => {
    if (parse(text) !== value && !(bad && value === null)) setText(show(value));
  }, [value]);
  useEffect(() => input.current?.setCustomValidity(bad ? problem : ""), [bad, problem]);
  return (
    <TextInput
      {...rest}
      ref={input}
      inputMode="decimal"
      error={bad}
      styles={{ input: { textAlign: "right", fontFamily: "var(--mono)" } }}
      value={text}
      onChange={(e) => {
        setText(e.currentTarget.value);
        onChange(parse(e.currentTarget.value));
      }}
      onBlur={() => {
        if (!bad) setText(show(value));
      }}
    />
  );
}

export function MoneyField(props: Field<number | null>) {
  return (
    <ParsedField
      placeholder="0.00"
      {...props}
      parse={parsePesos}
      format={plain}
      problem="Type an amount in pesos, such as 1,234.50"
    />
  );
}

export function Money({ value, fw }: { value: number; fw?: number }) {
  return (
    <Text span inherit fw={fw} c={value < 0 ? "var(--bad)" : undefined} className="num">
      {php(value)}
    </Text>
  );
}

/** Rows of an editable list need an identity of their own. */
let lastKey = 0;
export const nextKey = () => ++lastKey;

export interface ShareRow {
  key: number;
  fundId: string | null;
  amount: number | null;
}

export const shareRow = (share?: Share): ShareRow => ({
  key: nextKey(),
  fundId: share ? String(share.fundId) : null,
  amount: share?.amount ?? null,
});

/** The rows as shares. Throws on a half-filled row. */
export function toShares(rows: ShareRow[]): Share[] {
  return rows
    .filter((r) => r.fundId || r.amount)
    .map((r) => {
      if (!r.fundId || !r.amount)
        throw new Error("Each share needs a fund and an amount more than zero.");
      return { fundId: Number(r.fundId), amount: r.amount };
    });
}

/** Splits a total between funds, always showing what is left to place. */
export function ShareEditor({
  funds,
  rows,
  onChange,
  total,
  balances,
}: {
  funds: Fund[];
  rows: ShareRow[];
  onChange: (rows: ShareRow[]) => void;
  total: number;
  balances?: Map<number, number>;
}) {
  const left = total - sum(rows.map((r) => r.amount));
  const change = (key: number, part: Partial<ShareRow>) =>
    onChange(rows.map((r) => (r.key === key ? { ...r, ...part } : r)));
  return (
    <Stack gap={6}>
      {rows.map((r, i) => {
        const cash = r.fundId ? balances?.get(Number(r.fundId)) : undefined;
        return (
          <Group key={r.key} gap="xs" align="flex-start" wrap="nowrap">
            <Select
              aria-label={`Fund ${i + 1}`}
              placeholder="Choose a fund"
              searchable
              style={{ flex: 1 }}
              data={funds
                .filter(
                  (f) => String(f.id) === r.fundId || !rows.some((o) => o.fundId === String(f.id)),
                )
                .map((f) => ({ value: String(f.id), label: f.name }))}
              value={r.fundId}
              onChange={(fundId) => change(r.key, { fundId })}
              description={cash === undefined ? undefined : `Holds ${php(cash)}`}
              inputWrapperOrder={["input", "description"]}
            />
            <MoneyField
              aria-label={`Share ${i + 1}`}
              w={150}
              value={r.amount}
              onChange={(amount) => change(r.key, { amount })}
            />
            <Button
              variant="subtle"
              size="compact-sm"
              mt={6}
              disabled={left === 0 || (r.amount ?? 0) + left < 0}
              onClick={() => change(r.key, { amount: (r.amount ?? 0) + left })}
            >
              Put the rest here
            </Button>
            <Button
              variant="subtle"
              color="gray"
              size="compact-sm"
              mt={6}
              aria-label={`Remove share ${i + 1}`}
              onClick={() => onChange(rows.filter((o) => o.key !== r.key))}
            >
              Remove
            </Button>
          </Group>
        );
      })}
      <Group justify="space-between">
        <Button
          variant="light"
          size="xs"
          disabled={rows.length >= funds.length}
          onClick={() => onChange([...rows, shareRow()])}
        >
          Add a fund
        </Button>
        <Text size="sm" c={left === 0 ? "var(--good)" : "var(--warn)"}>
          {left === 0
            ? "The shares match the total."
            : left > 0
              ? `${php(left)} still needs a fund`
              : `The shares are ${php(-left)} more than the total`}
        </Text>
      </Group>
    </Stack>
  );
}

/**
 * The order of a list, kept for the next visit. `head` draws a heading that
 * sorts; one column can sort by several things, each with its own label.
 */
export function useSorted<T, K extends string>(list: string, columns: Record<K, (r: T) => Value>) {
  const [order, setOrder] = useState<Order<K> | null>(() => {
    const saved = remembered(list);
    return saved && saved.by in columns ? (saved as Order<K>) : null;
  });
  const by = (key: K) => {
    const next = click(order, key);
    remember(list, next);
    setOrder(next);
  };
  const head = (labels: Partial<Record<K, string>>, props: TableThProps = {}) => {
    const keys = Object.keys(labels) as K[];
    const own = order && keys.includes(order.by) ? order : null;
    return (
      <Table.Th {...props} aria-sort={own ? (own.down ? "descending" : "ascending") : undefined}>
        {keys.map((key, i) => (
          <Fragment key={key}>
            {i > 0 && <span className="or">, </span>}
            <button
              type="button"
              className="sort"
              title={`Sort by ${labels[key]?.toLowerCase()}`}
              onClick={() => by(key)}
            >
              {labels[key]}
              {own?.by === key && <span aria-hidden>{own.down ? " ▼" : " ▲"}</span>}
            </button>
          </Fragment>
        ))}
      </Table.Th>
    );
  };
  return { rows: (all: T[]) => sorted(all, columns, order), head };
}

/** Scrolls to the row that the search led to. */
export const showRow = (row: HTMLElement | null) => row?.scrollIntoView({ block: "center" });

/** Shows one course of several. Nothing is drawn when there is only one. */
export function CourseFilter({
  value,
  onChange,
}: {
  value: string;
  onChange: (course: string) => void;
}) {
  const courses = useSettings().data?.courses ?? [];
  if (courses.length < 2) return null;
  return (
    <Select
      w={170}
      aria-label="Course"
      allowDeselect={false}
      data={[
        { value: "", label: "Every course" },
        ...courses.map((c) => ({ value: c.name, label: c.name })),
      ]}
      value={value}
      onChange={(v) => onChange(v ?? "")}
    />
  );
}

export function Empty({ columns, children }: { columns: number; children: ReactNode }) {
  return (
    <Table.Tr>
      <Table.Td colSpan={columns}>
        <Text c="dimmed" ta="center" py="md">
          {children}
        </Text>
      </Table.Td>
    </Table.Tr>
  );
}
