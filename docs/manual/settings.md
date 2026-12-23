<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Settings

Changes affect only the documents you issue from then on. A document that was already issued stays as it was.

## Organization

Change the name, the short code, the department, the university, the contact line, the contingency, and the number of days before receipts and liquidation are due.

## Appearance

Add the organization's logo as a PNG, JPEG or WebP of up to 5 MB, choose the accent color, and choose Light, Dark or Same as Windows. These apply at once.

![The Appearance tab](/screens/settings-appearance.png)

## Officers

Update the names when the officers change. The Treasurer, the President and the Adviser are printed on the DV. The Auditor, the President and the Adviser are printed on the liquidation report.

## Documents

Choose the paper size: A4, Letter, Long (8.5 x 13 inches) or half page. Set the margins and add letterhead images.

Every numbered document follows one pattern:

| Part | Becomes |
| --- | --- |
| `{org}` | The short code, such as `JITS` |
| `{doc}` | The kind of document: `DV`, `LR` for a liquidation report, `CRR` for a cash return receipt, `ML` for a member list |
| `{ay}` | The school year in four digits, such as `2627` |
| `{yyyy}` | The calendar year |
| `{seq:3}` | The next number with 3 digits, such as `002` |

Each kind of document keeps its own count, so there can be a DV `001` and a liquidation report `001`.

The pattern must have the kind of document and the number. It must also have the year if the numbering restarts each year: `{ay}` for a school year or `{yyyy}` for a calendar year.

Every printed page also says **Generated with OrgFin** in small letters at the bottom.

## Funds and places

Add funds, places and income categories. This version cannot rename or remove them.

## Sign-in

Change your username or password.
