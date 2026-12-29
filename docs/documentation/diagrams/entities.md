---
title: "Entity relationship diagrams (ERD)"
description: "Entity relationship diagrams of the OrgFin database, with every table, its columns and how the records are connected."
pageClass: diagrams
aside: false
---
<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Entity relationship diagrams

These show the tables of the database, what each one holds, and how they are connected. They are drawn from the database's own scripts, so they match the current version. The rules behind the tables are in the [database schema](/schema).

## How to read them

| Sign | Meaning |
| --- | --- |
| `PK` | The primary key, which identifies the row. When several columns have it, they do so together |
| `FK` | A foreign key. The note beside it names the table it points to |
| `UK` | Unique: no two rows have the same value |
| Two short bars | Exactly one |
| A circle and a bar | One or none |
| A circle and a fork | Any number, or none |

The word on a line is the column that makes the connection. A connection to a table in another area is written beside its column and not drawn, to keep the picture readable. Amounts are whole centavos, and dates are text such as `2027-01-31`.

## The main records

Every peso ends up in `journal_line`. The other tables say why it moved, and who and what it was for.

<!-- draw overview -->
```mermaid
erDiagram
    academic_year ||--o{ semester : "academic_year"
    semester ||--o{ fund : "semester"
    semester ||--o{ enrollment : "semester"
    member ||--o{ enrollment : "member"
    member ||--o{ promissory_note : "member"
    semester ||--o{ promissory_note : "semester"
    enrollment |o--o{ promissory_note : "enrollment"
    member ||--o{ fine : "member"
    journal_entry ||--o{ payment : "entry"
    enrollment |o--o{ payment : "enrollment"
    promissory_note |o--o{ payment : "promissory_note"
    fine |o--o{ payment : "fine"
    payment |o--o| payment : "voids_payment"
    semester ||--o{ project : "semester"
    fund |o--o{ project : "default_fund"
    academic_year ||--o{ resolution : "academic_year"
    semester ||--o{ allocation_entry : "semester"
    resolution |o--o{ allocation_entry : "resolution"
    allocation_entry |o--o| allocation_entry : "reverses"
    expense |o--o{ allocation_entry : "expense"
    allocation_entry ||--o{ allocation_line : "entry"
    project ||--o{ allocation_line : "project"
    fund ||--o{ allocation_line : "fund"
    project ||--o{ expense : "project"
    expense |o--o{ expense : "parent_expense"
    resolution |o--o{ expense : "resolution"
    expense |o--o| expense : "replaces_expense"
    project ||--o{ petty_cash_voucher : "project"
    fund ||--o{ petty_cash_voucher : "fund"
    journal_entry |o--o| petty_cash_voucher : "entry"
    semester ||--o{ journal_entry : "semester"
    resolution |o--o{ journal_entry : "resolution"
    expense |o--o{ journal_entry : "expense"
    journal_entry |o--o| journal_entry : "reverses_entry"
    journal_entry |o--o| journal_entry : "replaces_entry"
    journal_entry ||--o{ journal_line : "entry"
    fund |o--o{ journal_line : "fund"
    location |o--o{ journal_line : "location"
    payment |o--o{ journal_line : "payment"
```
<!-- end -->

The most used links to `semester` are its funds, projects, enrollments and journal entries. A closed semester accepts no more of them.

## Organization and semesters

There is one organization in each database. `org` has one row and stands alone. Officers and resolutions belong to a school year. Enrollment, projects and journal entries belong to a semester.

<!-- draw organization -->
```mermaid
erDiagram
    academic_year ||--o{ semester : "academic_year"
    academic_year ||--o{ officer : "academic_year"
    officer_role ||--o{ officer : "role_key"
    semester ||--o| semester_closing : "semester"
    semester ||--o{ semester_cash_count : "semester"
    semester ||--o| turnover : "semester"
    org {
        integer id PK
        text name
        text short_code
        text parent_unit "optional"
        text institution "optional"
        text contact "optional"
        integer logo_attachment_id FK "to attachment, optional"
        integer contingency_bp
        integer receipt_due_days
        integer liquidation_due_days
        text created_at
        text accent
        text theme
        text privacy_contact "optional"
        integer retention_years "optional"
        integer petty_cash_low "optional"
    }
    academic_year {
        integer id PK
        text code UK
        text label UK
        text starts_on
        text ends_on "optional"
    }
    semester {
        integer id PK
        integer academic_year_id FK "to academic_year"
        text term
        text starts_on
        text ends_on "optional"
        text enrollment_ends_on "optional"
        text status
        text closed_at "optional"
        integer expected_members "optional"
        integer pn_cap_bp
        integer pn_min_payment_bp
        integer pn_term_months
        text pn_policy_ref "optional"
    }
    officer_role {
        text key PK
        text title
        integer sort_order
    }
    officer {
        integer id PK
        integer academic_year_id FK "to academic_year"
        text role_key FK "to officer_role"
        text full_name
        text printed_title "optional"
    }
    semester_closing {
        integer semester_id PK, FK "to semester"
        text closed_on
        text closed_by
        integer carried
        integer entry_id FK, UK "to journal_entry, optional"
    }
    semester_cash_count {
        integer semester_id PK, FK "to semester"
        integer location_id PK, FK "to location"
        integer expected
        integer counted
        text note "optional"
    }
    turnover {
        integer semester_id PK, FK "to semester"
        integer document_id FK, UK "to document"
        text finished_on "optional"
    }
```
<!-- end -->

## Funds, places and kinds of income

`fund_template` is the organization's list of funds. Each semester gets its own `fund` rows made from it. A `location` is where the money is: a bank account, Cash on Hand or Petty Cash.

<!-- draw funds -->
```mermaid
erDiagram
    fund_template |o--o{ fund : "template"
    income_category ||--o{ income_category_split : "category"
    fund_template ||--o{ income_category_split : "fund_template"
    fund_template {
        integer id PK
        text code UK
        text name
        text role "optional"
        integer restricted
        integer sort_order
        integer active
    }
    fund {
        integer id PK
        integer semester_id FK "to semester"
        integer template_id FK "to fund_template, optional"
        text code
        text name
        text role "optional"
        integer restricted
        integer sort_order
    }
    location {
        integer id PK
        text kind
        text name UK
        text bank_name "optional"
        text account_ref "optional"
        integer active
        integer sort_order
    }
    income_category {
        integer id PK
        text code UK
        text name
        text kind
        integer sort_order
        integer active
    }
    income_category_split {
        integer category_id PK, FK "to income_category"
        integer fund_template_id PK, FK "to fund_template"
        integer share_bp
        integer sort_order
    }
```
<!-- end -->

## Members, fees and enrollment

A member has one enrollment for each semester. The enrollment is charged fee items, and each item is divided into parts that name a fund.

<!-- draw members -->
```mermaid
erDiagram
    course ||--o{ track : "course"
    course |o--o{ member : "course"
    track |o--o{ member : "track"
    member ||--o{ enrollment : "member"
    course |o--o{ enrollment : "course"
    track |o--o{ enrollment : "track"
    enrollment ||--o{ enrollment_charge : "enrollment"
    fee_item ||--o{ enrollment_charge : "fee_item"
    fee_item ||--o{ fee_part : "fee_item"
    fee_part ||--o{ fee_activity : "fee_part"
    course {
        integer id PK
        text name UK
        text full_name "optional"
        integer sort_order
        integer retired
    }
    track {
        integer id PK
        integer course_id FK "to course"
        text name
        integer sort_order
        integer retired
    }
    member {
        integer id PK
        text student_id UK "optional"
        text last_name
        text first_name
        text middle_name "optional"
        text suffix "optional"
        text year_level "optional"
        text track "optional"
        text created_at
        text anonymized_at "optional"
        integer course_id FK "to course, optional"
        integer track_id FK "to track, optional"
    }
    enrollment {
        integer id PK
        integer semester_id FK "to semester"
        integer member_id FK "to member"
        text year_level "optional"
        text track "optional"
        text enrolled_on
        integer session_id FK "to enrollment_session, optional"
        integer course_id FK "to course, optional"
        integer track_id FK "to track, optional"
    }
    enrollment_charge {
        integer enrollment_id PK, FK "to enrollment"
        integer fee_item_id PK, FK "to fee_item"
        integer amount
    }
    fee_item {
        integer id PK
        integer semester_id FK "to semester"
        text name
        integer optional
        integer sort_order
    }
    fee_part {
        integer id PK
        integer fee_item_id FK "to fee_item"
        integer fund_id FK "to fund"
        integer amount
        integer sort_order
    }
    fee_activity {
        integer id PK
        integer fee_part_id FK "to fee_part"
        text name
        integer rate
        integer sort_order
    }
```
<!-- end -->

## Enrollment sessions, receipts and payments

A `collection_receipt` is a page of the paper booklet. A receipt in use is one journal entry, which can hold several payments. A spoiled one has none. `receipt_booklet` holds a range of numbers and is compared with the receipts by number.

<!-- draw sessions -->
```mermaid
erDiagram
    enrollment_session ||--o{ enrollment_session_collector : "session"
    enrollment_session ||--o{ session_cash_count : "session"
    enrollment_session |o--o{ collection_receipt : "session"
    collection_receipt |o--o| collection_receipt : "replaces_receipt"
    payment |o--o| payment : "voids_payment"
    enrollment_session {
        integer id PK
        integer semester_id FK "to semester"
        text opened_at
        text closed_at "optional"
        text first_receipt_no "optional"
        integer opening_cash
        integer counted_cash "optional"
        integer soc_document_id FK, UK "to document, optional"
        integer day "optional"
        text held_on "optional"
        text paused_at "optional"
        integer expected_cash "optional"
    }
    enrollment_session_collector {
        integer session_id PK, FK "to enrollment_session"
        integer position PK
        text name
    }
    session_cash_count {
        integer session_id PK, FK "to enrollment_session"
        integer denomination PK
        integer pieces
    }
    collection_receipt {
        integer id PK
        integer semester_id FK "to semester"
        text receipt_no
        text receipt_date
        text status
        integer payer_member_id FK "to member, optional"
        text payer_name
        text received_by "optional"
        integer session_id FK "to enrollment_session, optional"
        integer entry_id FK, UK "to journal_entry, optional"
        integer replaces_receipt_id FK, UK "to collection_receipt, optional"
        text created_at
    }
    payment {
        integer id PK
        integer entry_id FK "to journal_entry"
        integer amount
        integer enrollment_id FK "to enrollment, optional"
        integer promissory_note_id FK "to promissory_note, optional"
        integer fine_id FK "to fine, optional"
        integer voids_payment_id FK, UK "to payment, optional"
    }
    receipt_booklet {
        integer id PK
        text first_no
        text last_no
        text started_on
        text finished_on "optional"
        text created_at
    }
```
<!-- end -->

## Fines and promissory notes

The amount of a fine is not stored. It is worked out from the missed sign-ins and the rate of the event.

<!-- draw notes -->
```mermaid
erDiagram
    fine_event ||--o{ fine : "fine_event"
    promissory_note ||--o{ promissory_note_fine : "promissory_note"
    fine ||--o{ promissory_note_fine : "fine"
    fine_event {
        integer id PK
        integer semester_id FK "to semester"
        text name
        text held_on
        text applies_to
        integer rate_per_miss
    }
    fine {
        integer id PK
        integer fine_event_id FK "to fine_event"
        integer member_id FK "to member"
        integer missed_sign_in "optional"
        integer missed_sign_out "optional"
        text waived_reason "optional"
        text waived_on "optional"
    }
    promissory_note {
        integer id PK
        integer member_id FK "to member"
        integer semester_id FK "to semester"
        text kind
        integer enrollment_id FK "to enrollment, optional"
        integer amount
        text issued_on
        text due_on
        text reason "optional"
        text explanation "optional"
        integer documents_verified
        text approved_by "optional"
        integer document_id FK, UK "to document, optional"
        text status
        integer imported
        integer import_fee_amount "optional"
        integer import_shirt_amount "optional"
        integer import_fines_amount "optional"
        text import_reference "optional"
        text created_at
        text voided_on "optional"
        text void_reason "optional"
    }
    promissory_note_fine {
        integer promissory_note_id PK, FK "to promissory_note"
        integer fine_id PK, FK "to fine"
    }
```
<!-- end -->

## Plan, resolutions and budgets

A budget is one or more `allocation_line` rows. It sets money aside for a project and moves no cash.

<!-- draw plan -->
```mermaid
erDiagram
    committee |o--o{ project : "committee"
    project ||--o{ project_budget_line : "project"
    project ||--o{ plan_share : "project"
    resolution ||--o{ resolution_authorized_fund : "resolution"
    resolution |o--o{ allocation_entry : "resolution"
    dev_plan |o--o{ allocation_entry : "dev_plan"
    allocation_entry |o--o| allocation_entry : "reverses"
    allocation_entry ||--o{ allocation_line : "entry"
    project ||--o{ allocation_line : "project"
    allocation_entry ||--o| petty_cash_funding : "allocation_entry"
    committee {
        integer id PK
        integer semester_id FK "to semester"
        text name
        integer sort_order
    }
    project {
        integer id PK
        integer semester_id FK "to semester"
        integer committee_id FK "to committee, optional"
        text kind
        text name
        integer planned
        integer default_fund_id FK "to fund, optional"
        text proposal_no "optional"
        text proponent_name "optional"
        text proponent_position "optional"
        text starts_on "optional"
        text ends_on "optional"
        text created_at
        integer fee_activity_id FK "to fee_activity, optional"
        integer plan_contingency
    }
    project_budget_line {
        integer id PK
        integer project_id FK "to project"
        integer line_no
        text particulars
        integer quantity_milli "optional"
        integer unit_cost "optional"
        integer amount
    }
    dev_plan {
        integer id PK
        integer semester_id FK, UK "to semester"
        text adopted_on "optional"
        text notes "optional"
        integer document_id FK "to document, optional"
    }
    plan_share {
        integer project_id PK, FK "to project"
        integer fund_id PK, FK "to fund"
        integer amount
    }
    resolution {
        integer id PK
        integer academic_year_id FK "to academic_year"
        text number
        text title
        text adopted_on
        text sponsor_name "optional"
        text sponsor_position "optional"
        text notes "optional"
    }
    resolution_authorized_fund {
        integer resolution_id PK, FK "to resolution"
        integer fund_id PK, FK "to fund"
    }
    allocation_entry {
        integer id PK
        integer semester_id FK "to semester"
        text kind
        text entry_date
        integer resolution_id FK "to resolution, optional"
        integer dev_plan_id FK "to dev_plan, optional"
        integer reverses_id FK, UK "to allocation_entry, optional"
        text memo "optional"
        text created_at
        integer expense_id FK "to expense, optional"
    }
    allocation_line {
        integer id PK
        integer entry_id FK "to allocation_entry"
        integer project_id FK "to project"
        integer fund_id FK "to fund"
        integer amount
    }
    petty_cash_funding {
        integer allocation_entry_id PK, FK "to allocation_entry"
        integer journal_entry_id FK, UK "to journal_entry, optional"
    }
```
<!-- end -->

## Expenses and petty cash

The stage of an expense is not stored either. It follows from the dates and documents that are filled in. See the [states of an expense](/documentation/diagrams/states#an-expense).

<!-- draw spending -->
```mermaid
erDiagram
    expense |o--o{ expense : "parent_expense"
    expense |o--o| expense : "replaces_expense"
    expense ||--o{ expense_line : "expense"
    expense ||--o{ expense_fund_share : "expense"
    expense |o--o{ expense_receipt : "expense"
    petty_cash_voucher |o--o{ expense_receipt : "petty_cash_voucher"
    expense_line |o--o{ expense_receipt : "expense_line"
    expense |o--o{ record_file : "expense"
    petty_cash_voucher |o--o{ record_file : "petty_cash_voucher"
    expense {
        integer id PK
        integer project_id FK "to project"
        text kind
        integer parent_expense_id FK "to expense, optional"
        integer resolution_id FK "to resolution, optional"
        integer replaces_expense_id FK, UK "to expense, optional"
        text payee_name
        text payee_position "optional"
        text purpose
        text activity_starts_on "optional"
        text activity_ends_on "optional"
        integer dv_document_id FK, UK "to document, optional"
        text dv_signed_on "optional"
        text withdrawal_slip_no "optional"
        text withdrawn_on "optional"
        text released_on "optional"
        text receipts_complete_on "optional"
        integer lr_document_id FK, UK "to document, optional"
        text lr_adopted_on "optional"
        text closed_on "optional"
        text cancelled_on "optional"
        text created_at
        integer crr_document_id FK "to document, optional"
        integer rer_document_id FK "to document, optional"
        text other_proponents "optional"
    }
    expense_line {
        integer id PK
        integer expense_id FK "to expense"
        integer line_no
        text particulars
        integer quantity_milli "optional"
        integer unit_cost "optional"
        integer amount
        integer is_contingency
    }
    expense_fund_share {
        integer expense_id PK, FK "to expense"
        integer fund_id PK, FK "to fund"
        integer amount
    }
    expense_receipt {
        integer id PK
        integer expense_id FK "to expense, optional"
        integer petty_cash_voucher_id FK "to petty_cash_voucher, optional"
        text receipt_date
        text reference "optional"
        text particulars
        integer quantity_milli "optional"
        integer unit_cost "optional"
        integer amount
        integer attachment_id FK "to attachment, optional"
        text created_at
        text vendor_name "optional"
        integer ar_document_id FK "to document, optional"
        integer slip "optional"
        integer expense_line_id FK "to expense_line, optional"
        integer own_money
    }
    petty_cash_voucher {
        integer id PK
        integer project_id FK "to project"
        integer fund_id FK "to fund"
        text voucher_date
        text purpose
        text payee_name
        integer document_id FK, UK "to document, optional"
        integer entry_id FK, UK "to journal_entry, optional"
        text created_at
    }
    record_file {
        integer id PK
        integer attachment_id FK "to attachment"
        integer resolution_id FK "to resolution, optional"
        integer expense_id FK "to expense, optional"
        integer petty_cash_voucher_id FK "to petty_cash_voucher, optional"
        text file_name
        text added_at
        text removed_at "optional"
    }
```
<!-- end -->

## The journal and its checks

Entries and lines are never edited or deleted. `reverses_entry_id` links an undo to what it undid. A cash check records what was counted and changes nothing in the journal.

<!-- draw journal -->
```mermaid
erDiagram
    journal_entry |o--o| journal_entry : "reverses_entry"
    journal_entry |o--o| journal_entry : "replaces_entry"
    journal_entry ||--o{ journal_line : "entry"
    journal_entry ||--o| bank_adjustment : "entry"
    cash_check ||--o{ cash_check_piece : "check"
    cash_check ||--o{ cash_check_pending : "check"
    journal_entry ||--o{ cash_check_pending : "entry"
    journal_entry {
        integer id PK
        integer semester_id FK "to semester"
        text kind
        text entry_date
        text memo "optional"
        text reference "optional"
        integer resolution_id FK "to resolution, optional"
        integer expense_id FK "to expense, optional"
        integer document_id FK "to document, optional"
        integer reverses_entry_id FK, UK "to journal_entry, optional"
        text reason "optional"
        text recorded_by "optional"
        integer replaces_entry_id FK, UK "to journal_entry, optional"
        text created_at
        integer income_category_id FK "to income_category, optional"
    }
    journal_line {
        integer id PK
        integer entry_id FK "to journal_entry"
        integer fund_id FK "to fund, optional"
        integer location_id FK "to location, optional"
        integer amount
        integer payment_id FK "to payment, optional"
        integer fee_part_id FK "to fee_part, optional"
    }
    bank_adjustment {
        integer entry_id PK, FK "to journal_entry"
        text type
    }
    cash_check {
        integer id PK
        integer semester_id FK "to semester"
        integer location_id FK "to location"
        text checked_on
        text checked_by
        integer expected
        integer found
        integer last_entry_id
        text note "optional"
        text created_at
        text removed_at "optional"
    }
    cash_check_piece {
        integer check_id PK, FK "to cash_check"
        integer denomination PK
        integer pieces
    }
    cash_check_pending {
        integer check_id PK, FK "to cash_check"
        integer entry_id PK, FK "to journal_entry"
    }
```
<!-- end -->

## Documents, files and records

`document` keeps every numbered paper as it was issued. `attachment` describes a stored file, and the file itself is in the `attachments` folder. `audit_log` and `meeting` stand alone.

<!-- draw documents -->
```mermaid
erDiagram
    doc_type ||--o{ doc_sequence : "doc_type"
    doc_type ||--o{ document : "doc_type"
    document |o--o| document : "replaces_document"
    attachment |o--o{ document : "pdf_attachment"
    doc_type |o--o{ page_setup : "doc_type"
    attachment |o--o{ page_setup : "header_attachment"
    attachment |o--o{ page_setup : "footer_attachment"
    attachment |o--o{ page_setup : "background_attachment"
    document ||--o| period_statement : "document"
    attachment {
        integer id PK
        text sha256 UK
        text file_name
        text mime
        integer size_bytes
        text rel_path UK
        text created_at
    }
    doc_type {
        text code PK
        text name
        text pattern
        text reset_period
    }
    doc_sequence {
        text doc_type PK, FK "to doc_type"
        text period_key PK
        integer last_value
    }
    document {
        integer id PK
        text doc_type FK "to doc_type"
        text number UK
        text period_key
        integer seq
        text issued_on
        text status
        text voided_on "optional"
        text void_reason "optional"
        integer replaces_document_id FK, UK "to document, optional"
        text data_json
        text template_pack
        text template_version
        integer pdf_attachment_id FK "to attachment, optional"
        text created_at
        text redacted_at "optional"
    }
    page_setup {
        integer id PK
        text doc_type FK "to doc_type, optional"
        text paper
        integer half_page
        integer margin_top_mm
        integer margin_bottom_mm
        integer margin_left_mm
        integer margin_right_mm
        integer header_attachment_id FK "to attachment, optional"
        integer footer_attachment_id FK "to attachment, optional"
        integer background_attachment_id FK "to attachment, optional"
    }
    period_statement {
        integer document_id PK, FK "to document"
        integer semester_id FK "to semester"
        text from_on
        text to_on
        text meeting "optional"
    }
    meeting {
        integer id PK
        text name
        text held_on
        text note "optional"
    }
    audit_log {
        integer id PK
        text at
        text action
        text entity
        integer entity_id "optional"
        text before_json "optional"
        text after_json "optional"
    }
```
<!-- end -->
