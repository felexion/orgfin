// SPDX-License-Identifier: GPL-3.0-or-later
import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { expect, test, vi } from "vitest";
import { refresh } from "./ui";

test("a failed look for updates is not repeated by every action", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const look = vi.fn(() => Promise.reject(new Error("no internet")));
  const load = vi.fn(() => Promise.resolve("funds"));
  const stop = [
    new QueryObserver(client, { queryKey: ["update"], queryFn: look, staleTime: "static" }),
    new QueryObserver(client, { queryKey: ["funds"], queryFn: load }),
  ].map((o) => o.subscribe(() => {}));
  await vi.waitFor(() => expect(client.getQueryState(["update"])?.status).toBe("error"));
  await refresh(client);
  await refresh(client);
  expect(look).toHaveBeenCalledTimes(1);
  expect(load).toHaveBeenCalledTimes(3);
  for (const s of stop) s();
});
