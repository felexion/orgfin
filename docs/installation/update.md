<!-- SPDX-License-Identifier: CC-BY-SA-4.0 -->
# Update or uninstall

## Update

1. In OrgFin, open **Backup** and choose **Save a backup**. Keep the file on a USB drive.
2. Close OrgFin.
3. Run the newer installer. Your books stay where they are.
4. Open OrgFin and compare the fund balances with what they were.

If the new version changes how the books are stored, OrgFin makes its own copy first and keeps it in the `backups` folder. It does this before it changes anything.

An older version can't open books that a newer one has changed. OrgFin has no automatic updates yet. They are planned for v1.0.

## Move to another computer

1. On the old computer, save a backup and copy the `.orgfin` file to a USB drive.
2. Install OrgFin on the new computer and create a sign-in there. The sign-in is not part of a backup.
3. Choose **Restore from a backup**, pick the file, and type the passphrase from the recovery sheet.

See [Backup and restore](/manual/backup) for the details.

## Uninstall

Save a backup first. Then open Windows **Settings**, **Apps**, **Installed apps**, find **OrgFin** and choose **Uninstall**.

::: danger The uninstaller can delete the books
The uninstaller has a box for deleting the application data. Leave it empty unless you really want the records gone. Ticking it removes the books and the automatic backups kept with them.
:::

When the data is kept, it stays in `%APPDATA%\io.github.felexion.orgfin`, and installing OrgFin again finds it.
