// SPDX-License-Identifier: GPL-3.0-or-later
import { Button, Group } from "@mantine/core";
import { save } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import { done, Problem, useAction } from "../ui";

/** An issued document, to print or to save as a file. */
export function DocumentButtons({
  id,
  number,
  what,
  small,
}: {
  id: number;
  number: string;
  /** How a sentence names it, such as "DV". */
  what: string;
  small?: boolean;
}) {
  const { busy, error, run } = useAction();
  async function saveAs() {
    const path = await save({
      defaultPath: `${number}.pdf`,
      filters: [{ name: "PDF", extensions: ["pdf"] }],
    });
    if (!path) return;
    await api.exportDocument(id, path);
    done(`${number} saved.`);
  }
  const look = small
    ? ({ size: "compact-xs", variant: "subtle" } as const)
    : ({ variant: "default" } as const);
  return (
    <>
      <Group gap={small ? 0 : "xs"} justify={small ? "flex-end" : "flex-start"}>
        <Button
          {...look}
          disabled={busy}
          aria-label={small ? `Open ${number}` : undefined}
          onClick={() => run(() => api.viewDocument(id))}
        >
          {small ? "Open" : `Open the ${what} to print`}
        </Button>
        <Button
          {...look}
          disabled={busy}
          aria-label={small ? `Save ${number}` : undefined}
          onClick={() => run(saveAs)}
        >
          {small ? "Save" : `Save the ${what} as a file`}
        </Button>
      </Group>
      <Problem text={error} />
    </>
  );
}
