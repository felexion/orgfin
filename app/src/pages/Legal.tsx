// SPDX-License-Identifier: GPL-3.0-or-later
// What a new user should know before the books, and the licenses of the parts.

import { Alert, Button, Container, Group, List, Modal, Stack, Text, Title } from "@mantine/core";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { api, type License } from "../api";
import { Loaded, Problem, useAction } from "../ui";
import { Blocks, LEGAL, target } from "./manual";

/** One screen before the first setup. It informs, and asks for nothing. */
export function BeforeSetup({ onBack, onNext }: { onBack: () => void; onNext: () => void }) {
  const [reading, setReading] = useState<string | null>(null);
  const { error, run } = useAction();
  const page = LEGAL.find((p) => p.slug === reading);
  return (
    <Container size="sm" py="xl">
      <Stack>
        <Title order={2}>Before you start</Title>
        <List spacing="xs">
          <List.Item>
            <b>OrgFin keeps records.</b> It is not an accountant or an auditor, and it comes without
            warranty. This is a test version, so keep complete paper records beside it.
          </List.Item>
          <List.Item>
            <b>The books stay on this computer.</b> OrgFin sends no records or telemetry to its
            developers. The books are not encrypted here, so keep a password on your computer
            account.
          </List.Item>
          <List.Item>
            <b>Backups are yours to make.</b> Each opens only with its passphrase, so print the
            recovery sheet.
          </List.Item>
          <List.Item>
            <b>Members' details are personal information.</b> Your organization has duties under the
            Philippine Data Privacy Act of 2012 (RA 10173). OrgFin can print the notice for members.
          </List.Item>
        </List>
        <Group gap="xs">
          {LEGAL.map((p) => (
            <Button key={p.slug} size="xs" variant="default" onClick={() => setReading(p.slug)}>
              {p.title}
            </Button>
          ))}
        </Group>
        <Text size="sm" c="dimmed">
          You can read these again any time, under Help.
        </Text>
        <Group>
          <Button variant="default" onClick={onBack}>
            Back
          </Button>
          <Button onClick={onNext}>Continue to setup</Button>
        </Group>
      </Stack>
      {page && (
        <Modal
          opened
          onClose={() => setReading(null)}
          size="lg"
          title={<Text fw={600}>{page.title}</Text>}
        >
          <div className="manual" style={{ display: "block" }}>
            <article>
              <Blocks
                blocks={page.blocks}
                follow={(href) => {
                  const to = target(href);
                  if ("url" in to) run(() => api.openWeb(to.url));
                  else if (to.slug.startsWith("legal/")) setReading(to.slug);
                  else run(() => api.openWeb(`https://felexion.github.io/orgfin${href}`));
                }}
              />
              {page.slug === "legal/credits" && <Licenses />}
            </article>
          </div>
          <Problem text={error} />
        </Modal>
      )}
    </Container>
  );
}

const FILES: [License, string][] = [
  ["orgfin", "OrgFin: GPL 3.0"],
  ["arimo", "Arimo"],
  ["geist", "Geist"],
  ["packages", "The other packages"],
];

/** The license files that were installed with the app. */
export function Licenses() {
  const [open, setOpen] = useState<[License, string] | null>(null);
  return (
    <Alert title="Read the licenses">
      <Group gap="xs">
        {FILES.map((f) => (
          <Button key={f[0]} size="xs" variant="default" onClick={() => setOpen(f)}>
            {f[1]}
          </Button>
        ))}
      </Group>
      {open && (
        <Modal
          opened
          onClose={() => setOpen(null)}
          size="xl"
          title={<Text fw={600}>{open[1]}</Text>}
        >
          <LicenseText name={open[0]} />
        </Modal>
      )}
    </Alert>
  );
}

function LicenseText({ name }: { name: License }) {
  const text = useQuery({ queryKey: ["license", name], queryFn: () => api.license(name) });
  return <Loaded query={text}>{(t) => <pre className="license">{t}</pre>}</Loaded>;
}
