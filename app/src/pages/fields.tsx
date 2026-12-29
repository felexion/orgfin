// SPDX-License-Identifier: GPL-3.0-or-later
// Field groups used by both the setup wizard and Settings.

import { Checkbox, Group, NumberInput, Select, Stack, Table } from "@mantine/core";
import type {
  FundInput,
  LocationInput,
  LocationKind,
  Officer,
  Organization,
  PageSetup,
} from "../api";
import { TextField } from "../ui";

interface Edit<T> {
  value: T;
  onChange: (value: T) => void;
}

function Whole({
  value,
  onChange,
  label,
  suffix,
  max,
}: Edit<number> & { label: string; suffix: string; max: number }) {
  return (
    <NumberInput
      label={label}
      suffix={suffix}
      min={0}
      max={max}
      allowDecimal={false}
      allowNegative={false}
      required
      value={value}
      onChange={(n) => typeof n === "number" && onChange(n)}
    />
  );
}

export function OrganizationFields({ value: v, onChange }: Edit<Organization>) {
  const set = (part: Partial<Organization>) => onChange({ ...v, ...part });
  return (
    <Stack>
      <Group align="flex-start" wrap="nowrap">
        <TextField
          label="Organization"
          required
          style={{ flex: 1 }}
          value={v.name}
          onChange={(name) => set({ name })}
        />
        <TextField
          label="Short code"
          description="Used in document numbers"
          inputWrapperOrder={["label", "input", "description"]}
          placeholder="SCS"
          required
          w={170}
          value={v.shortCode}
          onChange={(code) => set({ shortCode: code.toUpperCase() })}
        />
      </Group>
      <TextField
        label="Department or college"
        value={v.parentUnit ?? ""}
        onChange={(parentUnit) => set({ parentUnit })}
      />
      <TextField
        label="University"
        value={v.institution ?? ""}
        onChange={(institution) => set({ institution })}
      />
      <TextField
        label="Contact line"
        description="Printed under the organization's name"
        inputWrapperOrder={["label", "input", "description"]}
        value={v.contact ?? ""}
        onChange={(contact) => set({ contact })}
      />
      <Group grow>
        <NumberInput
          label="Contingency"
          suffix="%"
          min={0}
          max={100}
          decimalScale={2}
          required
          value={v.contingencyBp / 100}
          onChange={(n) => typeof n === "number" && set({ contingencyBp: Math.round(n * 100) })}
        />
        <Whole
          label="Receipts due"
          suffix=" days"
          max={365}
          value={v.receiptDueDays}
          onChange={(receiptDueDays) => set({ receiptDueDays })}
        />
        <Whole
          label="Liquidation due"
          suffix=" days"
          max={365}
          value={v.liquidationDueDays}
          onChange={(liquidationDueDays) => set({ liquidationDueDays })}
        />
      </Group>
    </Stack>
  );
}

const ROLES = [
  ["treasurer", "Treasurer", true],
  ["president", "President", true],
  ["adviser", "Adviser", true],
  ["associate_treasurer", "Associate Treasurer", false],
  ["auditor", "Auditor", false],
] as const;

export function OfficerFields({ value, onChange }: Edit<Officer[]>) {
  const change = (role: string, part: Partial<Officer>) => {
    const now = value.find((o) => o.role === role) ?? { role, fullName: "", printedTitle: "" };
    onChange([...value.filter((o) => o.role !== role), { ...now, ...part }]);
  };
  return (
    <Table withRowBorders={false}>
      <Table.Thead>
        <Table.Tr>
          <Table.Th>Position</Table.Th>
          <Table.Th>Full name, as printed</Table.Th>
          <Table.Th>Title to print, if different</Table.Th>
        </Table.Tr>
      </Table.Thead>
      <Table.Tbody>
        {ROLES.map(([role, title, required]) => {
          const o = value.find((x) => x.role === role);
          return (
            <Table.Tr key={role}>
              <Table.Td>{title}</Table.Td>
              <Table.Td>
                <TextField
                  aria-label={`${title}'s name`}
                  required={required}
                  placeholder={required ? "" : "Optional"}
                  value={o?.fullName ?? ""}
                  onChange={(fullName) => change(role, { fullName })}
                />
              </Table.Td>
              <Table.Td>
                <TextField
                  aria-label={`${title}'s printed title`}
                  value={o?.printedTitle ?? ""}
                  onChange={(printedTitle) => change(role, { printedTitle })}
                />
              </Table.Td>
            </Table.Tr>
          );
        })}
      </Table.Tbody>
    </Table>
  );
}

export function FundFields({ value: v, onChange }: Edit<FundInput>) {
  return (
    <>
      <TextField
        label="Fund name"
        required
        data-autofocus
        value={v.name}
        onChange={(name) => onChange({ ...v, name })}
      />
      <TextField
        label="Short code"
        description="Capital letters, digits or _"
        required
        value={v.code}
        onChange={(code) => onChange({ ...v, code: code.toUpperCase() })}
      />
      <Checkbox
        label="Restricted: used only when a resolution says so"
        checked={v.restricted}
        onChange={(e) => onChange({ ...v, restricted: e.currentTarget.checked })}
      />
    </>
  );
}

const KINDS: { value: LocationKind; label: string }[] = [
  { value: "bank", label: "Bank account" },
  { value: "cash_on_hand", label: "Cash on Hand" },
  { value: "petty_cash", label: "Petty Cash" },
];

export function LocationFields({
  value: v,
  onChange,
  kindFixed,
}: Edit<LocationInput> & { kindFixed?: boolean }) {
  const set = (part: Partial<LocationInput>) => onChange({ ...v, ...part });
  return (
    <>
      <Group grow align="flex-start">
        <Select
          label="Kind"
          allowDeselect={false}
          data={KINDS}
          disabled={kindFixed}
          value={v.kind}
          onChange={(kind) => kind && set({ kind: kind as LocationKind })}
        />
        <TextField label="Name" required value={v.name} onChange={(name) => set({ name })} />
      </Group>
      {v.kind === "bank" && (
        <Group grow align="flex-start">
          <TextField
            label="Bank"
            value={v.bankName ?? ""}
            onChange={(bankName) => set({ bankName })}
          />
          <TextField
            label="Last 4 digits"
            description="Never the whole account number"
            inputWrapperOrder={["label", "input", "description"]}
            maxLength={4}
            value={v.accountRef ?? ""}
            onChange={(accountRef) => set({ accountRef })}
          />
        </Group>
      )}
    </>
  );
}

export function PageFields({ value: v, onChange }: Edit<PageSetup>) {
  const set = (part: Partial<PageSetup>) => onChange({ ...v, ...part });
  return (
    <Stack>
      <Group align="flex-end">
        <Select
          label="Paper"
          allowDeselect={false}
          data={[
            { value: "a4", label: "A4 (210 x 297 mm)" },
            { value: "letter", label: "Letter (8.5 x 11 in)" },
            { value: "long", label: "Long (8.5 x 13 in)" },
          ]}
          value={v.paper}
          onChange={(paper) => paper && set({ paper })}
        />
        <Checkbox
          label="Print on half a page"
          pb={8}
          checked={v.halfPage}
          onChange={(e) => set({ halfPage: e.currentTarget.checked })}
        />
      </Group>
      <Group grow>
        <Whole
          label="Top margin"
          suffix=" mm"
          max={100}
          value={v.marginTopMm}
          onChange={(marginTopMm) => set({ marginTopMm })}
        />
        <Whole
          label="Bottom margin"
          suffix=" mm"
          max={100}
          value={v.marginBottomMm}
          onChange={(marginBottomMm) => set({ marginBottomMm })}
        />
        <Whole
          label="Left margin"
          suffix=" mm"
          max={100}
          value={v.marginLeftMm}
          onChange={(marginLeftMm) => set({ marginLeftMm })}
        />
        <Whole
          label="Right margin"
          suffix=" mm"
          max={100}
          value={v.marginRightMm}
          onChange={(marginRightMm) => set({ marginRightMm })}
        />
      </Group>
    </Stack>
  );
}
