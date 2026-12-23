# Security

## Report a vulnerability

Report it privately: open the [Security tab](https://github.com/felexion/orgfin/security) of this repository and choose **Report a vulnerability**. Please don't open a public issue for it.

Say which version you use, what someone could do with the problem, and the steps to show it. **Never attach real books, a backup, a member list, or a passphrase.** Use [practice books](https://felexion.github.io/orgfin/installation/build#practice-books) to show what happened.

OrgFin is maintained by one person in their spare time, so there is no promised response time. You will be told when a fix is released, and credited if you want to be.

## Supported versions

OrgFin is an early test version. Only the newest release gets fixes.

## What OrgFin protects, and what it does not

- **The books are not encrypted on the computer.** Anyone who can use the Windows account can read them. The username and password only lock the screen. This is known and [documented](https://felexion.github.io/orgfin/documentation/data), so it is not a vulnerability to report.
- **Backups are encrypted** with the backup passphrase, in the [age](https://age-encryption.org) format. A way to read or change one without the passphrase is a vulnerability.
- **The installer is not signed.** Download it only from the [releases page](https://github.com/felexion/orgfin/releases).
- **OrgFin connects to the internet only when you click Check for updates.** Any other connection is a vulnerability.
