// SPDX-License-Identifier: GPL-3.0-or-later
// Every command of the shell, typed. Field names follow the Rust structs.
// Amounts are centavos; dates are YYYY-MM-DD. A blank string is an empty field.

import { Channel, invoke } from "@tauri-apps/api/core";

export type Text = string | null;

export interface Appearance {
  accent: string;
  theme: "light" | "dark" | "system";
}

export interface Start {
  version: string;
  login: "none" | "locked" | "open";
  appearance: Appearance | null;
  /** Only once signed in. */
  open: Opened | null;
}

export interface Opened {
  username: string;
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
  /** Who members ask about their data. */
  privacyContact: Text;
  /** How long a member's details are kept after their last record. */
  retentionYears: number | null;
}

export interface CourseInput {
  id: number | null;
  name: string;
  fullName: Text;
  retired: boolean;
  tracks: { id: number | null; name: string; retired: boolean }[];
}

export interface Course extends CourseInput {
  id: number;
  /** Something is recorded with it, so it can only be retired. */
  used: boolean;
  tracks: { id: number; name: string; retired: boolean; used: boolean }[];
}

/** A track typed by hand that is not on the list. */
export interface OldTrack {
  text: string;
  courseId: number | null;
  course: Text;
  members: number;
}

export interface Removal {
  lastRecord: string;
  keepUntil: Text;
  /** Why the details can't be removed now. */
  blocked: Text;
}

export interface Privacy {
  due: { memberId: number; studentId: Text; name: string; lastRecord: string }[];
  removed: { memberId: number; at: string; by: string }[];
}

export interface FoundReceipt {
  id: number;
  receiptNo: string;
  date: string;
  payer: string;
  sessionId: number | null;
  pays: "fees" | "fines" | "note" | "income" | null;
}

/** A check of a place that nothing was recorded after. */
export interface Standing {
  date: string;
  /** The counted cash or the passbook balance. */
  found: number;
  /** In the books and not in the passbook yet. */
  pending: number;
  expected: number;
  note: Text;
}

export interface CheckedPlace {
  locationId: number;
  name: string;
  kind: LocationKind;
  balance: number;
  checked: Standing | null;
}

export interface Check {
  id: number;
  place: string;
  kind: LocationKind;
  date: string;
  by: string;
  expected: number;
  found: number;
  pending: number;
  /** Over when above zero, short when below. */
  difference: number;
  note: Text;
  pieces: [denomination: number, pieces: number][];
}

export interface CheckSheet {
  expected: number;
  lastCheck: Text;
  /** Only for a bank account. */
  lines: {
    entryId: number;
    date: string;
    kind: string;
    reference: Text;
    project: Text;
    amount: number;
    waiting: boolean;
  }[];
}

export type BankKind = "interest" | "tax" | "charge";

export interface Booklet {
  id: number;
  firstNo: string;
  lastNo: string;
  startedOn: string;
  finishedOn: Text;
  used: number;
  spoiled: number;
  gaps: string[];
  nextNo: Text;
  left: number;
}

export interface Booklets {
  booklets: Booklet[];
  nextNo: Text;
  left: number;
  few: boolean;
  /** Receipts whose number is in no booklet. */
  loose: { receiptNo: string; date: string; payer: string }[];
}

/** Statement of Cash Flows, Fund Movement Report, or the report for a meeting. */
export type StatementKind = "SCF" | "FM" | "MR";

export interface Period {
  label: string;
  from: string;
  to: string;
}

export interface StatementRow {
  name: string;
  note: number;
  amount: number;
  items: { date: string; reference: Text; particulars: string; amount: number }[];
}

export interface CashFlow {
  places: {
    name: string;
    kind: LocationKind;
    beginning: number;
    ending: number;
    checked: Standing | null;
  }[];
  beginning: number;
  receipts: StatementRow[];
  received: number;
  projects: StatementRow[];
  others: StatementRow[];
  paid: number;
  ending: number;
  /** Null until every place is checked. */
  actual: number | null;
  difference: number | null;
}

export interface FundMovement {
  name: string;
  restricted: boolean;
  opening: number;
  received: number;
  spent: number;
  transferred: number;
  closing: number;
}

export interface Statements {
  periods: Period[];
  issued: {
    documentId: number;
    kind: StatementKind;
    number: string;
    date: string;
    from: string;
    to: string;
    voided: boolean;
    meeting: Text;
  }[];
}

export type License = "orgfin" | "arimo" | "geist" | "packages";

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
  courses: CourseInput[];
  /** The ends are planned, and null when nobody knows them yet. */
  academicYear: { label: string; startsOn: string; endsOn: Text };
  semester: { term: string; startsOn: string; endsOn: Text; enrollmentEndsOn: Text };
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
  balance: number;
}

export type ImageSlot = "logo" | "header" | "footer" | "background";

export interface Settings {
  appearance: Appearance;
  organization: Organization;
  courses: Course[];
  academicYear: SetupInput["academicYear"];
  semester: SetupInput["semester"];
  /** A closed semester is shown, so nothing can change. */
  closed: boolean;
  officers: (Officer & { title: string })[];
  funds: Fund[];
  /** Where money can go. The closed bank accounts are apart. */
  locations: Location[];
  closedAccounts: Location[];
  categories: { id: number; name: string }[];
  page: PageSetup;
  images: Record<ImageSlot, Text>;
  numberPattern: string;
  numberReset: string;
}

export interface SemesterRow {
  id: number;
  label: string;
  startsOn: string;
  /** The day it closed, or the planned end if it is known. */
  endsOn: Text;
  /** Null for the current semester. */
  closing: {
    date: string;
    by: string;
    /** What moved on to the next semester. */
    carried: number;
    counts: { place: string; expected: number; counted: number; note: Text }[];
    /** The report, when it closed with a turnover to new officers. */
    turnover: Issued | null;
  } | null;
}

export interface Preparation {
  checks: {
    level: "stop" | "look" | "fine";
    title: string;
    details: string[];
    page:
      | "enrollment"
      | "expenses"
      | "liquidation"
      | "journal"
      | "resolutions"
      | "clearance"
      | "petty"
      | "counts"
      | null;
  }[];
  places: { locationId: number; name: string; expected: number }[];
  leftovers: { fund: string; amount: number }[];
  lastEntry: Text;
  next: NextSemester;
  followingYear: SetupInput["academicYear"];
}

export interface NextSemester {
  academicYear: SetupInput["academicYear"];
  semester: SetupInput["semester"];
  expectedMembers: number | null;
  /** By the funds of the semester that closes. */
  fees: FeeItem[];
}

export interface CloseInput {
  date: string;
  by: string;
  counts: { locationId: number; counted: number; note: Text }[];
  next: NextSemester;
  /** The new officers, when others take over with the new school year. */
  turnover: Officer[] | null;
}

/** The last turnover, and what the new Treasurer has done since. */
export interface Handover {
  report: Issued;
  date: string;
  to: string;
  passphrase: boolean;
  signIn: boolean;
  /** Saved with the passphrase used now. */
  backup: boolean;
  finishedOn: Text;
}

export type DeadlineKind =
  "receipts" | "report" | "notes" | "enrollment" | "deposit" | "close" | "meeting";

export interface Deadline {
  key: string;
  kind: DeadlineKind;
  date: string;
  title: string;
  detail: Text;
  /** Its day has passed and it is not done. */
  overdue: boolean;
  /** The page of its record, and the record. */
  page: "liquidation" | "notes" | "enrollment" | "journal" | "semesters" | "calendar";
  id: number | null;
  notes: { id: number; name: string; amount: number }[];
}

export interface Meeting {
  id: number | null;
  name: string;
  date: string;
  note: Text;
}

export interface SettingsInput {
  organization: Organization;
  officers: Officer[];
  page: PageSetup;
  numberPattern: string;
  numberReset: string;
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
  reminders: {
    text: string;
    page: "liquidation" | "notes" | "journal" | "petty" | "booklets" | "semesters" | "backup";
    id: number | null;
  }[];
  /** What falls due in the next seven days. */
  week: Deadline[];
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
  pcvNumber: Text;
  bankType: BankKind | null;
  /** The number of the resolution behind a transfer between funds. */
  resolution: Text;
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

/** Budget against actual. */
export interface ProjectBudget {
  id: number;
  name: string;
  committee: Text;
  kind: "activity" | "petty_cash";
  /** On the development plan, or added later. */
  planned: boolean;
  budget: number;
  released: number;
  returned: number;
  liquidated: number;
  /** Below zero when overspent. */
  left: number;
  /** What of it is still set aside. The rest is back in its fund. */
  setAside: number;
}

export interface PlanLine {
  particulars: string;
  quantityMilli: number | null;
  unitCost: number | null;
  amount: number;
}

export interface PlanItemInput extends ProjectInput {
  id: number | null;
  committee: Text;
  lines: PlanLine[];
  contingency: boolean;
  shares: Share[];
}

export interface PlanItem extends ProjectInput {
  id: number;
  committee: Text;
  lines: PlanLine[];
  contingency: number;
  shares: Share[];
  total: number;
}

export interface Plan {
  adoptedOn: Text;
  resolution: Text;
  document: Issued | null;
  committees: string[];
  items: PlanItem[];
  funds: { id: number; name: string; planned: number; cash: number }[];
  total: number;
}

export interface Packet {
  parts: { what: string; name: string }[];
  missing: string[];
  notes: string[];
}

export interface MeetingReport {
  from: string;
  to: string;
  cash: CashFlow;
  funds: FundMovement[];
  budgets: ProjectBudget[];
  open: {
    id: number;
    project: string;
    dvNumber: Text;
    amount: number;
    stage: Stage;
    due: Text;
    overdue: boolean;
  }[];
  notes: {
    kind: "fee" | "fines";
    count: number;
    amount: number;
    overdue: number;
    overdueAmount: number;
  }[];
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
  | "proposed"
  | "approved"
  | "dv_issued"
  | "dv_signed"
  | "cash_withdrawn"
  | "released"
  | "receipts_in"
  | "liquidated"
  | "closed"
  | "cancelled";

/**
 * A `reimbursement` pays back receipts that are already in. A `supplemental`
 * one pays what was spent above another expense's release.
 */
export type ExpenseKind = "standard" | "reimbursement" | "supplemental";

export interface ExpenseRow {
  id: number;
  kind: ExpenseKind;
  stage: Stage;
  project: string;
  payee: string;
  resolution: Text;
  dvNumber: Text;
  /** Of the DV, or the day it was added. */
  date: string;
  total: number;
  activityEndsOn: Text;
  releasedOn: Text;
}

export interface ExpenseInput {
  id: number | null;
  kind: ExpenseKind;
  /** The expense that a supplemental one adds to. */
  parentId: number | null;
  /** Of a reimbursement, in place of `lines`. */
  receipts: ReceiptInput[];
  projectId: number;
  resolutionId: number | null;
  payeeName: string;
  payeePosition: Text;
  /** Who proposed it with the payee, one name per line. */
  otherProponents: Text;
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
  kind: ExpenseKind;
  parentId: number | null;
  parentDv: Text;
  rerDocumentId: number | null;
  rerNumber: Text;
  receipts: Receipt[];
  stage: Stage;
  projectId: number;
  project: string;
  proposalNo: Text;
  resolutionId: number | null;
  resolution: Text;
  resolutionTitle: Text;
  payeeName: string;
  payeePosition: Text;
  otherProponents: Text;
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
  auditor: Text;
}

export interface Issued {
  documentId: number;
  number: string;
}

export interface Voucher {
  documentId: number;
  expenseId: number;
  number: string;
  date: string;
  payee: string;
  project: string;
  resolution: Text;
  total: number;
  status: "to_sign" | "to_release" | "released" | "void";
  voidedOn: Text;
  voidReason: Text;
}

export interface ReceiptInput {
  id: number | null;
  expenseId: number;
  date: string;
  reference: Text;
  particulars: string;
  quantityMilli: number | null;
  unitCost: number | null;
  amount: number;
}

/** One receipt with everything on it. */
export interface PaperInput {
  /** Any item of the receipt being corrected. */
  id: number | null;
  expenseId: number;
  date: string;
  reference: Text;
  /** Paid with someone's own money, and paid back from the released cash. */
  ownMoney: boolean;
  items: {
    id: number | null;
    /** The budget line it was spent on. */
    lineId: number | null;
    particulars: string;
    quantityMilli: number | null;
    unitCost: number | null;
    amount: number;
  }[];
}

/** One line that can have an Acknowledgement Receipt. */
export interface PaidLine {
  id: number;
  reference: Text;
  particulars: string;
  amount: number;
  /** Who signed the Acknowledgement Receipt. */
  vendor: Text;
  arDocumentId: number | null;
  arNumber: Text;
}

/** One item of a receipt. */
export interface Receipt extends Omit<ReceiptInput, "expenseId">, PaidLine {
  id: number;
  /** The first item of the same receipt. */
  paper: number;
  lineId: number | null;
  ownMoney: boolean;
  flags: string[];
}

export interface Liquidation {
  expenseId: number;
  kind: "standard" | "reimbursement";
  stage: "released" | "receipts_in" | "liquidated" | "closed";
  project: string;
  payee: string;
  dvNumber: string;
  releasedOn: string;
  released: number;
  spent: number;
  receiptsDue: string;
  reportDue: string;
  overdue: boolean;
  receiptsCompleteOn: Text;
  crrDocumentId: number | null;
  crrNumber: Text;
  lrDocumentId: number | null;
  lrNumber: Text;
  lrIssuedOn: Text;
  adoptedOn: Text;
  closedOn: Text;
}

export interface LiquidationDetail extends Liquidation {
  activityStartsOn: Text;
  activityEndsOn: Text;
  receipts: Receipt[];
  /** The lines of the DV, and what the receipts say was spent on each. */
  budget: { lineId: number; particulars: string; budget: number; spent: number }[];
  funds: { fund: string; released: number; returned: number }[];
  rerDocumentId: number | null;
  rerNumber: Text;
  /** Payments for what was spent above the release. */
  additional: {
    expenseId: number;
    stage: Stage;
    dvNumber: Text;
    releasedOn: Text;
    amount: number;
    rerDocumentId: number | null;
    rerNumber: Text;
  }[];
}

export interface PettyVoucher {
  id: number;
  documentId: number;
  number: string;
  date: string;
  payee: string;
  purpose: string;
  fund: string;
  total: number;
  files: number;
  voidedOn: Text;
  voidReason: Text;
  lines: PaidLine[];
}

export interface PettyFunding {
  id: number;
  date: string;
  resolution: string;
  /** Below zero when it was given back. */
  amount: number;
  funds: Share[];
  undone: boolean;
}

export interface PettyCash {
  /** Null when Settings has no such place. */
  location: Text;
  balance: number;
  /** What the vouchers may still use. */
  budget: number;
  /** Cash in the box that no resolution covers this semester. */
  loose: number;
  low: number | null;
  refill: boolean;
  funds: { fundId: number; fund: string; allocated: number; spent: number; remaining: number }[];
  vouchers: PettyVoucher[];
  fundings: PettyFunding[];
}

export interface PettyVoucherInput {
  date: string;
  purpose: string;
  payee: string;
  fundId: number;
  lines: { particulars: string; reference: Text; amount: number }[];
}

export interface UpdateProgress {
  received: number;
  total: number | null;
}

export interface Update {
  latest: Text;
  publishedOn: Text;
  notes: string;
  newer: boolean;
  canInstall: boolean;
}

export interface BackupStatus {
  lastBackupAt: Text;
  automatic: string[];
  folder: string;
}

export interface FeeItem {
  id: number | null;
  name: string;
  optional: boolean;
  parts: Share[];
}

export interface FeeSchedule {
  items: FeeItem[];
  locked: boolean;
  minimumBp: number;
}

export type YearLevel = "1" | "2" | "3" | "4" | "irregular";

export interface MemberInput {
  id: number | null;
  studentId: string;
  lastName: string;
  firstName: string;
  middleName: Text;
  suffix: Text;
  yearLevel: string;
  courseId: number | null;
  trackId: number | null;
  /** Typed before there was a list, and not matched yet. */
  oldTrack: Text;
}

export interface Member extends Omit<MemberInput, "studentId" | "yearLevel"> {
  id: number;
  studentId: Text;
  yearLevel: Text;
  course: Text;
  track: Text;
  name: string;
  charged: number | null;
  paid: number | null;
  items: number[];
  /** An unpaid note on this semester's fees. */
  noteId: number | null;
}

export interface SessionInput {
  day: number;
  date: string;
  firstReceiptNo: string;
  openingCash: number;
  collectors: string[];
}

export interface Session {
  id: number;
  day: number;
  label: string;
  date: string;
  state: "running" | "paused" | "ended";
  firstReceiptNo: Text;
  openingCash: number;
  collected: number;
  expectedCash: number;
  countedCash: number | null;
  members: number;
  paidInFull: number;
  collectors: string[];
  /** The last Summary of Collection. */
  socDocumentId: number | null;
  socNumber: Text;
}

export interface ReceiptRow {
  entryId: number | null;
  receiptNo: string;
  date: string;
  payer: string;
  amount: number;
  status: "active" | "reversed" | "replacement" | "void";
  duplicate: boolean;
  /** Null on a spoiled page. */
  pays: "fees" | "fines" | "note" | null;
}

export interface SessionDetail extends Session {
  courses: { course: Text; full: number; partial: number }[];
  receipts: ReceiptRow[];
  gaps: string[];
  nextReceiptNo: Text;
}

export interface CollectInput {
  sessionId: number;
  memberId: number;
  optionalItems: number[];
  amount: number;
  receiptNo: string;
  date: string;
  receivedBy: Text;
}

export interface FineEvent {
  id: number;
  name: string;
  date: string;
  /** For one missed sign-in or sign-out. */
  rate: number;
  /** Members with something recorded. */
  recorded: number;
}

/** Null is a blank cell: nothing recorded. */
export type Missed = boolean | null;

export interface FineMark {
  fineId: number;
  eventId: number;
  missedIn: Missed;
  missedOut: Missed;
  amount: number;
  paid: number;
  waivedReason: Text;
  /** On a promissory note that is unpaid, or was paid. */
  note: "open" | "paid" | null;
}

export interface FinesRow {
  memberId: number;
  studentId: Text;
  name: string;
  yearLevel: Text;
  course: Text;
  marks: FineMark[];
  charged: number;
  paid: number;
}

export interface FinesSheet {
  events: FineEvent[];
  rows: FinesRow[];
  receipts: ReceiptRow[];
  nextReceiptNo: Text;
  /** Still owed from closed semesters: only who owes, and only what they owe. */
  earlier: { events: FineEvent[]; rows: FinesRow[] };
}

export interface MarkInput {
  memberId: number;
  missedIn: Missed;
  missedOut: Missed;
}

export interface FinesLayout {
  sheet: Text;
  idColumn: number | null;
  nameColumn: number | null;
  firstNameColumn: number | null;
  courseColumn: number | null;
  /** The columns are the treasurer's choice, not a guess. */
  chosen: boolean;
}

export interface FinesPreview {
  hash: string;
  sheets: string[];
  layout: FinesLayout;
  columns: { index: number; label: string }[];
  events: {
    column: number;
    name: string;
    rate: number;
    existingDate: Text;
    recorded: number;
    misses: number;
  }[];
  rows: {
    row: number;
    studentId: string;
    name: string;
    memberId: number | null;
    matchedBy: "id" | "name" | null;
    total: number;
    problems: string[];
    changes: string[];
  }[];
}

export interface Note {
  id: number;
  kind: "fee" | "fines";
  memberId: number;
  studentId: Text;
  name: string;
  yearLevel: Text;
  course: Text;
  amount: number;
  issuedOn: string;
  dueOn: string;
  status: "open" | "paid" | "void";
  reason: Text;
  explanation: Text;
  approvedBy: Text;
  events: string[];
  imported: boolean;
  /** The number of a note from before OrgFin. */
  reference: Text;
  documentId: number | null;
  number: Text;
  paidOn: Text;
  receiptNo: Text;
  voidedOn: Text;
  voidReason: Text;
}

export interface NotesBook {
  notes: Note[];
  receipts: ReceiptRow[];
  nextReceiptNo: Text;
  policy: {
    expectedMembers: number | null;
    capBp: number;
    cap: number | null;
    used: number;
    minimumBp: number;
    termMonths: number;
  };
}

export interface NoteInput {
  memberId: number;
  /** Empty for a note on the fees. */
  fines: number[];
  issuedOn: string;
  /** Null: the usual term after issuing. */
  dueOn: Text;
  reason: string;
  explanation: string;
  documentsVerified: boolean;
  approvedBy: string;
}

export interface NotePayment {
  noteId: number;
  amount: number;
  receiptNo: string;
  date: string;
  receivedBy: Text;
  sessionId: number | null;
}

export type NoteField =
  | "name"
  | "firstName"
  | "studentId"
  | "year"
  | "reference"
  | "issued"
  | "due"
  | "fee"
  | "shirt"
  | "fines"
  | "balance"
  | "totalPaid"
  | "paidOn";

export interface NotesLayout {
  sheet: Text;
  fields: Partial<Record<NoteField, number | null>>;
  chosen: boolean;
}

export interface OldNote {
  row: number;
  reference: string;
  name: string;
  studentId: string;
  year: string;
  memberId: number | null;
  matchedBy: "id" | "name" | null;
  issuedOn: Text;
  dueOn: Text;
  fee: number;
  shirt: number;
  fines: number;
  amount: number;
  state: "ready" | "paid" | "known" | "unreadable";
  notes: string[];
}

export interface NotesPreview {
  hash: string;
  sheets: string[];
  layout: NotesLayout;
  columns: { index: number; label: string }[];
  rows: OldNote[];
}

export interface Standing {
  memberId: number;
  studentId: Text;
  name: string;
  yearLevel: Text;
  course: Text;
  enrolled: boolean;
  debts: {
    kind: "fee" | "fine" | "note";
    what: string;
    since: string;
    dueOn: Text;
    amount: number;
    /** Set on the fees of a closed semester. */
    enrollmentId: number | null;
  }[];
  owed: number;
  clearance: { documentId: number; number: string; date: string } | null;
}

export type FileTarget = { resolution: number } | { expense: number } | { voucher: number };

export interface RecordFile {
  id: number;
  name: string;
  sizeBytes: number;
  addedAt: string;
}

export const api = {
  start: () => invoke<Start>("start"),
  windowReady: () => invoke<void>("window_ready"),
  createLogin: (username: string, password: string) =>
    invoke<void>("create_login", { username, password }),
  signIn: (username: string, password: string) => invoke<void>("sign_in", { username, password }),
  lock: () => invoke<void>("lock_app"),
  resetLogin: (passphrase: string, username: string, password: string) =>
    invoke<void>("reset_login", { passphrase, username, password }),
  changeLogin: (current: string, username: string, password: string) =>
    invoke<void>("change_login", { current, username, password }),
  setAppearance: (input: Appearance) => invoke<void>("set_appearance", { input }),
  logo: () => invoke<Text>("get_logo"),

  semesters: () => invoke<SemesterRow[]>("list_semesters"),
  /** Shows a closed semester, or with null the current one again. */
  viewSemester: (id: number | null) => invoke<void>("view_semester", { id }),
  prepareClose: (today: string) => invoke<Preparation>("prepare_close", { today }),
  closeSemester: (input: CloseInput) => invoke<void>("close_semester", { input }),
  previewTurnover: (officers: Officer[], date: string) =>
    invoke<void>("preview_turnover", { officers, date }),
  handover: () => invoke<Handover | null>("get_handover"),
  finishTurnover: (date: string) => invoke<void>("finish_turnover", { date }),

  deadlines: (today: string) => invoke<Deadline[]>("list_deadlines", { today }),
  saveMeeting: (input: Meeting) => invoke<number>("save_meeting", { input }),
  removeMeeting: (id: number) => invoke<void>("remove_meeting", { id }),
  exportDeadlines: (path: string, today: string) =>
    invoke<number>("export_deadlines", { path, today }),

  feeSchedule: () => invoke<FeeSchedule>("fee_schedule"),
  saveFeeSchedule: (items: FeeItem[]) => invoke<void>("save_fee_schedule", { items }),
  members: () => invoke<Member[]>("list_members"),
  saveMember: (input: MemberInput) => invoke<number>("save_member", { input }),
  saveCourses: (courses: CourseInput[]) => invoke<void>("save_courses", { courses }),
  setCourse: (members: number[], course: number) =>
    invoke<number>("set_course", { members, course }),
  oldTracks: () => invoke<OldTrack[]>("old_tracks"),
  settleTrack: (
    text: string,
    of: number | null,
    to: { course: number | null; track: number | null },
  ) => invoke<void>("settle_track", { text, of, ...to }),
  privacy: (today: string) => invoke<Privacy>("get_privacy", { today }),
  checkRemoval: (member: number, today: string) =>
    invoke<Removal>("check_removal", { member, today }),
  exportMember: (member: number, format: "xlsx" | "pdf", path: string, today: string) =>
    invoke<string>("export_member", { member, format, path, today }),
  removeMemberDetails: (member: number, today: string) =>
    invoke<void>("remove_member_details", { member, today }),
  issuePrivacyNotice: (date: string) => invoke<Issued>("issue_privacy_notice", { date }),
  receipts: () => invoke<FoundReceipt[]>("find_receipts"),
  sessions: () => invoke<Session[]>("list_sessions"),
  session: (id: number) => invoke<SessionDetail>("get_session", { id }),
  startSession: (input: SessionInput) => invoke<number>("start_session", { input }),
  pauseSession: (id: number) => invoke<void>("pause_session", { id }),
  resumeSession: (id: number) => invoke<void>("resume_session", { id }),
  endSession: (id: number, countedCash: number, pieces: [denomination: number, pieces: number][]) =>
    invoke<{ session: Session; backupProblem: Text }>("end_session", { id, countedCash, pieces }),
  collect: (input: CollectInput) =>
    invoke<{ entryId: number; balance: number }>("collect", { input }),
  collectEarlier: (input: {
    enrollmentId: number;
    amount: number;
    receiptNo: string;
    date: string;
    receivedBy: Text;
    sessionId: number | null;
  }) => invoke<number>("collect_earlier", { input }),
  correctReceipt: (input: {
    entryId: number;
    amount: number;
    receiptNo: string;
    date: string;
    reason: string;
    recordedBy: string;
  }) => invoke<number>("correct_receipt", { input }),
  undoReceipt: (id: number, date: string, reason: string, by: string) =>
    invoke<number>("undo_receipt", { id, date, reason, by }),
  voidReceipt: (session: number | null, receiptNo: string, date: string) =>
    invoke<void>("void_receipt", { session, receiptNo, date }),
  exportMembers: (session: number | null, format: "xlsx" | "pdf", path: string, today: string) =>
    invoke<string>("export_members", { session, format, path, today }),

  fines: () => invoke<FinesSheet>("fines_sheet"),
  saveFineEvent: (input: { id: number | null; name: string; date: string; rate: number }) =>
    invoke<number>("save_fine_event", { input }),
  deleteFineEvent: (id: number) => invoke<void>("delete_fine_event", { id }),
  saveAttendance: (event: number, marks: MarkInput[]) =>
    invoke<number>("save_attendance", { event, marks }),
  collectFines: (input: {
    fines: number[];
    amount: number;
    receiptNo: string;
    date: string;
    receivedBy: Text;
    /** The running session whose cash box it goes into. */
    sessionId: number | null;
  }) => invoke<number>("collect_fines", { input }),
  undoFines: (id: number, date: string, reason: string, by: string) =>
    invoke<number>("undo_fines", { id, date, reason, by }),
  waiveFines: (fines: number[], date: string, reason: string) =>
    invoke<void>("waive_fines", { fines, date, reason }),
  unwaiveFines: (fines: number[]) => invoke<void>("unwaive_fines", { fines }),
  previewFines: (path: string, layout: FinesLayout) =>
    invoke<FinesPreview>("preview_fines", { path, layout }),
  importFines: (
    path: string,
    input: {
      hash: string;
      layout: FinesLayout;
      events: { column: number; name: string; date: string }[];
      rows: [row: number, member: number][];
    },
  ) =>
    invoke<{ newEvents: number; written: number; courses: number; kept: string[] }>(
      "import_fines",
      { path, input },
    ),

  notes: () => invoke<NotesBook>("notes_book"),
  setExpectedMembers: (expected: number) => invoke<void>("set_expected_members", { expected }),
  issueNote: (input: NoteInput) => invoke<Issued>("issue_note", { input }),
  noteRoute: (id: number, date: string) =>
    invoke<{ fund: string; amount: number }[]>("note_route", { id, date }),
  payNote: (input: NotePayment) => invoke<number>("pay_note", { input }),
  undoNote: (id: number, date: string, reason: string, by: string) =>
    invoke<number>("undo_note", { id, date, reason, by }),
  voidNote: (id: number, date: string, reason: string) =>
    invoke<void>("void_note", { id, date, reason }),
  previewNotes: (path: string, layout: NotesLayout) =>
    invoke<NotesPreview>("preview_notes", { path, layout }),
  importNotes: (
    path: string,
    input: { hash: string; layout: NotesLayout; rows: [row: number, member: number | null][] },
  ) =>
    invoke<{ notes: number; newMembers: number; total: number }>("import_notes", { path, input }),

  standings: () => invoke<Standing[]>("list_standings"),
  issueClearance: (member: number, date: string, inCharge: InCharge) =>
    invoke<Issued>("issue_clearance", { member, date, inCharge }),
  exportBalances: (scope: "all" | "notes", format: "xlsx" | "pdf", path: string, today: string) =>
    invoke<string>("export_balances", { scope, format, path, today }),
  issueSoc: (session: number, date: string, inCharge: InCharge) =>
    invoke<Issued>("issue_soc", { session, date, inCharge }),

  files: (target: FileTarget) => invoke<RecordFile[]>("list_files", { target }),
  addFile: (target: FileTarget, path: string) => invoke<number>("add_file", { target, path }),
  removeFile: (id: number) => invoke<void>("remove_file", { id }),
  viewFile: (id: number) => invoke<void>("view_file", { id }),

  defaultFunds: () => invoke<FundInput[]>("default_funds"),
  setup: (input: SetupInput) => invoke<void>("setup", { input }),
  settings: () => invoke<Settings>("get_settings"),
  saveSettings: (input: SettingsInput) => invoke<void>("save_settings", { input }),
  addLocation: (input: LocationInput) => invoke<number>("add_location", { input }),
  editLocation: (id: number, input: LocationInput) => invoke<void>("edit_location", { id, input }),
  closeAccount: (id: number, closed: boolean) => invoke<void>("close_account", { id, closed }),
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
    /** The booklet receipt given for it, and who paid. */
    receiptNo: Text;
    payer: Text;
  }) => invoke<number>("record_income", { input }),
  transfer: (input: {
    fromLocation: number;
    toLocation: number;
    amount: number;
    date: string;
    reference: Text;
  }) => invoke<number>("transfer", { input }),
  /** With `commit` false it only returns the warnings. */
  transferFunds: (
    input: { resolutionId: number; date: string; from: Share[]; to: Share[] },
    commit: boolean,
  ) => invoke<string[]>("transfer_funds", { input, commit }),
  reverseEntry: (id: number, date: string, reason: string, by: string) =>
    invoke<number>("reverse_entry", { id, date, reason, by }),
  journal: () => invoke<JournalEntry[]>("list_journal"),

  resolutions: () => invoke<Resolution[]>("list_resolutions"),
  saveResolution: (input: ResolutionInput) => invoke<number>("save_resolution", { input }),
  projects: () => invoke<Project[]>("list_projects"),
  createProject: (input: ProjectInput) => invoke<number>("create_project", { input }),
  budgets: () => invoke<ProjectBudget[]>("list_budgets"),
  plan: () => invoke<Plan>("get_plan"),
  savePlanItem: (input: PlanItemInput) => invoke<number>("save_plan_item", { input }),
  /** True when the project stayed on record without a planned budget. */
  removePlanItem: (id: number) => invoke<boolean>("remove_plan_item", { id }),
  renameCommittee: (from: string, to: string) => invoke<void>("rename_committee", { from, to }),
  adoptPlan: (date: string, resolution: number | null, commit: boolean) =>
    invoke<string[]>("adopt_plan", { date, resolution, commit }),
  reopenPlan: (date: string, reason: string) => invoke<void>("reopen_plan", { date, reason }),
  previewPlan: (date: string) => invoke<void>("preview_plan", { date }),
  issuePlan: (date: string, inCharge: InCharge) => invoke<Issued>("issue_plan", { date, inCharge }),
  packet: (resolution: number) => invoke<Packet>("packet_contents", { resolution }),
  viewPacket: (resolution: number, today: string) =>
    invoke<void>("view_packet", { resolution, today }),
  exportPacket: (resolution: number, today: string, path: string) =>
    invoke<void>("export_packet", { resolution, today, path }),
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
    invoke<Issued>("issue_dv", { id, date, inCharge }),
  viewDocument: (id: number) => invoke<void>("view_document", { id }),
  exportDocument: (id: number, path: string) => invoke<void>("export_document", { id, path }),
  markSigned: (id: number, date: string) => invoke<void>("mark_signed", { id, date }),
  withdraw: (id: number, bankId: number, date: string, slipNo: string) =>
    invoke<number>("withdraw", { id, bankId, date, slipNo }),
  release: (id: number, date: string, inCharge: InCharge) =>
    invoke<Issued | null>("release", { id, date, inCharge }),
  cancelExpense: (id: number, date: string, reason: string, by: string, redo: boolean) =>
    invoke<number | null>("cancel_expense", { id, date, reason, by, redo }),

  vouchers: () => invoke<Voucher[]>("list_vouchers"),

  liquidations: (today: string) => invoke<Liquidation[]>("list_liquidations", { today }),
  liquidation: (id: number, today: string) =>
    invoke<LiquidationDetail>("get_liquidation", { id, today }),
  saveReceipt: (input: PaperInput) => invoke<number>("save_receipt", { input }),
  deleteReceipt: (expense: number, id: number) => invoke<void>("delete_receipt", { expense, id }),
  finishReceipts: (id: number, date: string, inCharge: InCharge, paidBackTo: Text) =>
    invoke<Issued | null>("finish_receipts", { id, date, inCharge, paidBackTo }),
  issueReport: (id: number, date: string, inCharge: InCharge) =>
    invoke<Issued>("issue_report", { id, date, inCharge }),
  adoptReport: (id: number, adoptedOn: string, today: string) =>
    invoke<void>("adopt_report", { id, adoptedOn, today }),
  reopenReceipts: (id: number, date: string, reason: string, by: string) =>
    invoke<void>("reopen_receipts", { id, date, reason, by }),
  issueAr: (receipt: number, vendor: string, date: string) =>
    invoke<Issued>("issue_ar", { receipt, vendor, date }),
  voidAr: (receipt: number, date: string, reason: string) =>
    invoke<void>("void_ar", { receipt, date, reason }),

  pettyCash: () => invoke<PettyCash>("get_petty_cash"),
  fundPettyCash: (input: {
    resolutionId: number;
    date: string;
    funds: Share[];
    fromLocation: number | null;
    reference: Text;
  }) => invoke<number>("fund_petty_cash", { input }),
  giveBackPettyCash: (input: {
    date: string;
    funds: Share[];
    toLocation: number;
    reference: Text;
  }) => invoke<number>("give_back_petty_cash", { input }),
  undoPettyCash: (id: number, date: string, reason: string, by: string) =>
    invoke<void>("undo_petty_cash", { id, date, reason, by }),
  setPettyCashReminder: (low: number | null) => invoke<void>("set_petty_cash_reminder", { low }),
  issuePcv: (input: PettyVoucherInput, inCharge: InCharge) =>
    invoke<Issued>("issue_pcv", { input, inCharge }),
  voidPcv: (id: number, date: string, reason: string, by: string) =>
    invoke<void>("void_pcv", { id, date, reason, by }),

  checks: () => invoke<{ places: CheckedPlace[]; checks: Check[] }>("list_checks"),
  checkSheet: (location: number, date: string) =>
    invoke<CheckSheet>("check_sheet", { location, date }),
  saveCheck: (input: {
    locationId: number;
    date: string;
    found: number;
    by: string;
    note: Text;
    pieces: [number, number][];
    pending: number[];
  }) => invoke<number>("save_check", { input }),
  removeCheck: (id: number) => invoke<void>("remove_check", { id }),
  recordBank: (input: {
    locationId: number;
    kind: BankKind;
    fundId: number;
    amount: number;
    date: string;
    reference: Text;
  }) => invoke<number>("record_bank", { input }),

  booklets: () => invoke<Booklets>("list_booklets"),
  saveBooklet: (input: { id: number | null; firstNo: string; lastNo: string; startedOn: string }) =>
    invoke<number>("save_booklet", { input }),
  putAwayBooklet: (id: number, on: Text) => invoke<void>("put_away_booklet", { id, on }),
  removeBooklet: (id: number) => invoke<void>("remove_booklet", { id }),

  statements: (today: string) => invoke<Statements>("list_statements", { today }),
  statement: (from: string, to: string) =>
    invoke<{ from: string; to: string; cash: CashFlow; funds: FundMovement[] }>("get_statement", {
      from,
      to,
    }),
  meetingPeriod: (today: string) => invoke<Period>("meeting_period", { today }),
  meetingReport: (from: string, to: string, today: string) =>
    invoke<MeetingReport>("get_meeting_report", { from, to, today }),
  issueMeetingReport: (
    meeting: string,
    from: string,
    to: string,
    date: string,
    today: string,
    inCharge: InCharge,
  ) => invoke<Issued>("issue_meeting_report", { meeting, from, to, date, today, inCharge }),
  issueStatement: (
    kind: StatementKind,
    from: string,
    to: string,
    date: string,
    inCharge: InCharge,
  ) => invoke<Issued>("issue_statement", { kind, from, to, date, inCharge }),

  checkUpdates: () => invoke<Update>("check_updates"),
  /** Backs up the books, installs `version` and opens OrgFin again. */
  installUpdate: (version: string, onProgress: (p: UpdateProgress) => void) =>
    invoke<void>("install_update", { version, progress: new Channel(onProgress) }),
  openWeb: (url: string) => invoke<void>("open_web", { url }),
  license: (name: License) => invoke<string>("read_license", { name }),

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
