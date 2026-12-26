// SPDX-License-Identifier: GPL-3.0-or-later
// Scans kept with a record: the signed resolution, the receipts.

import { Button, Group, Stack, Table, Text } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { api, type FileTarget } from "../api";
import { done, Loaded, Problem, showDate, useAction, useClosed } from "../ui";

const size = (bytes: number) =>
  bytes < 1024 * 1024
    ? `${Math.max(1, Math.round(bytes / 1024))} KB`
    : `${(bytes / 1024 / 1024).toFixed(1)} MB`;

export function Files({ target }: { target: FileTarget }) {
  const closed = useClosed();
  const list = useQuery({ queryKey: ["files", target], queryFn: () => api.files(target) });
  const { busy, error, run } = useAction();
  const [removing, setRemoving] = useState<number | null>(null);
  async function attach() {
    const paths = await open({
      title: "Attach files",
      multiple: true,
      filters: [{ name: "PDF or picture", extensions: ["pdf", "png", "jpg", "jpeg"] }],
    });
    for (const path of paths ?? []) await api.addFile(target, path);
    if (paths?.length) done(paths.length === 1 ? "File attached." : "Files attached.");
  }
  return (
    <Stack gap="sm">
      <Loaded query={list}>
        {(files) =>
          files.length === 0 ? (
            <Text size="sm" c="dimmed">
              Nothing is attached yet.
            </Text>
          ) : (
            <Table verticalSpacing={6}>
              <Table.Tbody>
                {files.map((f) => (
                  <Table.Tr key={f.id}>
                    <Table.Td style={{ overflowWrap: "anywhere" }}>
                      {f.name}
                      <Text size="xs" c="dimmed">
                        {size(f.sizeBytes)}, added {showDate(f.addedAt)}
                      </Text>
                    </Table.Td>
                    <Table.Td ta="right" style={{ whiteSpace: "nowrap" }}>
                      <Button
                        size="compact-xs"
                        variant="subtle"
                        disabled={busy}
                        aria-label={`Open ${f.name}`}
                        onClick={() => run(() => api.viewFile(f.id))}
                      >
                        Open
                      </Button>
                      {!closed && (
                        <Button
                          size="compact-xs"
                          variant="subtle"
                          color={removing === f.id ? "red" : "gray"}
                          disabled={busy}
                          aria-label={`Remove ${f.name}`}
                          onClick={() =>
                            removing === f.id
                              ? run(() => api.removeFile(f.id)).then(() => setRemoving(null))
                              : setRemoving(f.id)
                          }
                        >
                          {removing === f.id ? "Remove it?" : "Remove"}
                        </Button>
                      )}
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          )
        }
      </Loaded>
      {!closed && (
        <Group gap="sm">
          <Button size="xs" variant="default" loading={busy} onClick={() => run(attach)}>
            Attach a file
          </Button>
          <Text size="xs" c="dimmed">
            PDF, PNG or JPEG, up to 10 MB. Included in every backup.
          </Text>
        </Group>
      )}
      <Problem text={error} />
    </Stack>
  );
}
