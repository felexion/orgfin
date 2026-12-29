// SPDX-License-Identifier: GPL-3.0-or-later
// The User Manual, the legal pages and updates.

import { Anchor, Stack, Text } from "@mantine/core";
import { Fragment, useEffect, useRef, useState } from "react";
import type { Go } from "../App";
import { api } from "../api";
import { PageTitle, Problem, useAction } from "../ui";
import { Licenses } from "./Legal";
import { Blocks, LEGAL, MANUAL, target } from "./manual";
import { Updates } from "./Updates";

const SITE = "https://felexion.github.io/orgfin/manual/";

export function Help({
  version,
  page,
  hasPassphrase,
  go,
}: {
  version: string;
  page: string | undefined;
  hasPassphrase: boolean;
  go: Go;
}) {
  const [at, setAt] = useState({ slug: page ?? "index", id: "" });
  const { error, run } = useAction();
  const text = useRef<HTMLElement>(null);
  const was = useRef(at);
  const shown = [...MANUAL, ...LEGAL].find((m) => m.slug === at.slug) ?? MANUAL[0];
  useEffect(() => {
    // Opening Help starts at its top; following a link goes to its place.
    if (was.current !== at)
      (at.id ? document.getElementById(at.id) : text.current)?.scrollIntoView({ block: "start" });
    was.current = at;
  }, [at]);
  const follow = (href: string) => {
    const to = target(href);
    if ("url" in to) run(() => api.openWeb(to.url));
    else setAt(to);
  };
  return (
    <>
      <PageTitle title="Help" />
      <Stack gap="md">
        <Updates version={version} hasPassphrase={hasPassphrase} go={go} />
        <Problem text={error} />
        <Text size="sm" c="dimmed">
          This manual is also on the web, at{" "}
          <Anchor component="button" type="button" size="sm" onClick={() => follow(SITE)}>
            felexion.github.io/orgfin
          </Anchor>
          .
        </Text>
        <div className="manual">
          <nav aria-label="Pages of Help">
            {(
              [
                ["User Manual", MANUAL],
                ["Legal", LEGAL],
              ] as const
            ).map(([part, pages]) => (
              <Fragment key={part}>
                <h2>{part}</h2>
                {pages.map((m) => (
                  <button
                    type="button"
                    key={m.slug}
                    aria-current={m === shown ? "page" : undefined}
                    onClick={() => setAt({ slug: m.slug, id: "" })}
                  >
                    {m.title}
                  </button>
                ))}
              </Fragment>
            ))}
          </nav>
          <article ref={text}>
            <h2>{shown?.title}</h2>
            <Blocks blocks={shown?.blocks ?? []} follow={follow} />
            {shown?.slug === "legal/credits" && <Licenses />}
          </article>
        </div>
      </Stack>
    </>
  );
}
