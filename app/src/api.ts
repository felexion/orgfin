// SPDX-License-Identifier: GPL-3.0-or-later
// Every command of the shell, typed. Field names follow the Rust structs.
// Amounts are centavos; dates are YYYY-MM-DD. A blank string is an empty field.

import { invoke } from "@tauri-apps/api/core";

export type Text = string | null;

export interface Start {
  version: string;
  problem: Text;
  configured: boolean;
  hasPassphrase: boolean;
  folder: string;
}

export interface Organization {
  name: string;
  shortCode: string;
  parentUnit: Text;
  institution: Text;
  contact: Text;
  contingencyBp: number;
  receiptDueDays: number;
  liquidationDueDays: number;
}

export interface Officer {
  role: string;
  fullName: string;
  printedTitle: Text;
}

export interface FundInput {
  code: string;
  name: string;
  role: Text;
  restricted: boolean;
}

export type LocationKind = "bank" | "cash_on_hand" | "petty_cash";

export interface LocationInput {
  kind: LocationKind;
  name: string;
  bankName: Text;
  accountRef: Text;
}

export interface PageSetup {
  paper: string;
  halfPage: boolean;
  marginTopMm: number;
  marginBottomMm: number;
  marginLeftMm: number;
  marginRightMm: number;
}

export interface SetupInput {
  organization: Organization;
  academicYear: { label: string; startsOn: string; endsOn: string };
  semester: { term: string; startsOn: string; endsOn: string; enrollmentEndsOn: Text };
  officers: Officer[];
  funds: FundInput[];
  locations: LocationInput[];
  page: PageSetup;
}

export interface Fund {
  id: number;
  code: string;
  name: string;
  restricted: boolean;
}

export interface Location extends LocationInput {
  id: number;
}

export type ImageSlot = "logo" | "header" | "footer" | "background";

export interface Settings {
  organization: Organization;
  academicYear: SetupInput["academicYear"];
  semester: SetupInput["semester"];
  officers: (Officer & { title: string })[];
  funds: Fund[];
  locations: Location[];
  categories: { id: number; name: string }[];
  page: PageSetup;
  images: Record<ImageSlot, Text>;
  dvPattern: string;
  dvReset: string;
}

export interface SettingsInput {
  organization: Organization;
  officers: Officer[];
  page: PageSetup;
  dvPattern: string;
  dvReset: string;
}

export interface Overview {
  funds: {
    id: number;
    name: string;
    restricted: boolean;
    cash: number;
    allocated: number;
    unallocated: number;
  }[];
  locations: { id: number; name: string; kind: LocationKind; balance: number }[];
  total: number;
  openExpenses: ExpenseRow[];
  reminders: string[];
  canOpenBalances: boolean;
  hasOpeningBalances: boolean;
}

export interface Share {
  fundId: number;
  amount: number;
}

export interface JournalEntry {
  id: number;
  kind: string;
  date: string;
  reference: Text;
  category: Text;
  expenseId: number | null;
  project: Text;
  dvNumber: Text;
  reason: Text;
  recordedBy: Text;
  reverses: number | null;
  reversedBy: number | null;
  reversible: boolean;
  lines: { fund: Text; location: Text; amount: number }[];
}

export interface ResolutionInput {
  id: number | null;
  number: string;
  title: string;
  adoptedOn: string;
  sponsorName: Text;
  sponsorPosition: Text;
  notes: Text;
  authorizedFunds: number[];
}

export interface Resolution extends ResolutionInput {
  id: number;
  inUse: boolean;
  expenseId: number | null;
}

export interface ProjectInput {
  name: string;
  proposalNo: Text;
  proponentName: Text;
  proponentPosition: Text;
  startsOn: Text;
  endsOn: Text;
}

export interface Project extends ProjectInput {
  id: number;
  funds: { fundId: number; fund: string; allocated: number; spent: number; remaining: number }[];
}

export interface AllocationInput {
  kind: "allocate" | "reallocate";
  date: string;
  resolutionId: number;
  memo: Text;
  lines: { projectId: number; fundId: number; amount: number }[];
}

export interface AllocationRow {
  id: number;
  kind: string;
  date: string;
  resolution: Text;
  memo: Text;
  reversed: boolean;
  lines: { project: string; fund: string; amount: number }[];
}

export type Stage =
  "proposed" | "approved" | "dv_issued" | "dv_signed" | "cash_withdrawn" | "released" | "cancelled";

export interface ExpenseRow {
  id: number;
  stage: Stage;
  project: string;
  payee: string;
  resolution: Text;
  dvNumber: Text;
  total: number;
  activityEndsOn: Text;
  releasedOn: Text;
}

export interface ExpenseInput {
  id: number | null;
  projectId: number;
  resolutionId: number | null;
  payeeName: string;
  payeePosition: Text;
  purpose: string;
  activityStartsOn: Text;
  activityEndsOn: Text;
  lines: {
    particulars: string;
    quantityMilli: number | null;
    unitCost: number | null;
    amount: number;
  }[];
  contingency: boolean;
  shares: Share[];
}

export interface Expense {
  id: number;
  stage: Stage;
  projectId: number;
  project: string;
  proposalNo: Text;
  resolutionId: number | null;
  resolution: Text;
  resolutionTitle: Text;
  payeeName: string;
  payeePosition: Text;
  purpose: string;
  activityStartsOn: Text;
  activityEndsOn: Text;
  dvDocumentId: number | null;
  dvNumber: Text;
  dvIssuedOn: Text;
  dvSignedOn: Text;
  withdrawnOn: Text;
  withdrawalSlipNo: Text;
  releasedOn: Text;
  cancelledOn: Text;
  cancelReason: Text;
  replaces: number | null;
  replacedBy: number | null;
  total: number;
  lines: (ExpenseInput["lines"][number] & { isContingency: boolean })[];
  shares: { fundId: number; fund: string; amount: number; balance: number }[];
  readiness: { blocks: string[]; warnings: string[] };
}

export interface InCharge {
  treasurer: Text;
  president: Text;
  adviser: Text;
}

export interface BackupStatus {
  lastBackupAt: Text;
  automatic: string[];
  folder: string;
}

export const api = {
  start: () => invoke<Start>("start"),
  defaultFunds: () => invoke<FundInput[]>("default_funds"),
  setup: (input: SetupInput) => invoke<void>("setup", { input }),
  settings: () => invoke<Settings>("get_settings"),
  saveSettings: (input: SettingsInput) => invoke<void>("save_settings", { input }),
  addLocation: (input: LocationInput) => invoke<number>("add_location", { input }),
  addFund: (input: FundInput) => invoke<number>("add_fund", { input }),
  addCategory: (name: string) => invoke<number>("add_category", { name }),
  setImage: (slot: ImageSlot, path: string | null) => invoke<void>("set_image", { slot, path }),

  overview: (today: string) => invoke<Overview>("get_overview", { today }),
  openingBalances: (input: {
    date: string;
    lines: { fundId: number; locationId: number; amount: number }[];
  }) => invoke<number>("opening_balances", { input }),
  recordIncome: (input: {
    categoryId: number;
    locationId: number;
    amount: number;
    date: string;
    reference: string;
    shares: Share[];
  }) => invoke<number>("record_income", { input }),
  transfer: (input: {
    fromLocation: number;
    toLocation: number;
    amount: number;
    date: string;
    reference: Text;
  }) => invoke<number>("transfer", { input }),
  reverseEntry: (id: number, date: string, reason: string, by: string) =>
    invoke<number>("reverse_entry", { id, date, reason, by }),
  journal: () => invoke<JournalEntry[]>("list_journal"),

  resolutions: () => invoke<Resolution[]>("list_resolutions"),
  saveResolution: (input: ResolutionInput) => invoke<number>("save_resolution", { input }),
  projects: () => invoke<Project[]>("list_projects"),
  createProject: (input: ProjectInput) => invoke<number>("create_project", { input }),
  allocations: () => invoke<AllocationRow[]>("list_allocations"),
  allocate: (input: AllocationInput, commit: boolean) =>
    invoke<string[]>("allocate", { input, commit }),
  reverseAllocation: (id: number, date: string, reason: string) =>
    invoke<number>("reverse_allocation", { id, date, reason }),

  expenses: () => invoke<ExpenseRow[]>("list_expenses"),
  expense: (id: number) => invoke<Expense>("get_expense", { id }),
  saveExpense: (input: ExpenseInput) => invoke<number>("save_expense", { input }),
  previewDv: (id: number, date: string, inCharge: InCharge) =>
    invoke<void>("preview_dv", { id, date, inCharge }),
  issueDv: (id: number, date: string, inCharge: InCharge) =>
    invoke<{ documentId: number; number: string }>("issue_dv", { id, date, inCharge }),
  viewDocument: (id: number) => invoke<void>("view_document", { id }),
  exportDocument: (id: number, path: string) => invoke<void>("export_document", { id, path }),
  markSigned: (id: number, date: string) => invoke<void>("mark_signed", { id, date }),
  withdraw: (id: number, bankId: number, date: string, slipNo: string) =>
    invoke<number>("withdraw", { id, bankId, date, slipNo }),
  release: (id: number, date: string) => invoke<number>("release", { id, date }),
  cancelExpense: (id: number, date: string, reason: string, by: string, redo: boolean) =>
    invoke<number | null>("cancel_expense", { id, date, reason, by, redo }),

  backupStatus: () => invoke<BackupStatus>("backup_status"),
  suggestPassphrase: () => invoke<string>("suggest_passphrase"),
  setPassphrase: (passphrase: string, sheet: string, today: string) =>
    invoke<void>("set_passphrase", { passphrase, sheet, today }),
  recoverySheet: (sheet: string, today: string) => invoke<void>("recovery_sheet", { sheet, today }),
  backupName: () => invoke<string>("backup_name"),
  createBackup: (path: string) =>
    invoke<{ path: string; sizeBytes: number }>("create_backup", { path }),
  restoreBackup: (path: string, passphrase: string) =>
    invoke<{ organization: string; createdAt: string; safetyBackup: Text }>("restore_backup", {
      path,
      passphrase,
    }),
  openBackupFolder: () => invoke<void>("open_backup_folder"),
};
