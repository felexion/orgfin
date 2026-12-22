// SPDX-License-Identifier: GPL-3.0-or-later
import "@fontsource/arimo/latin-400.css";
import "@fontsource/arimo/latin-700.css";
// The peso sign and Filipino names.
import "@fontsource/arimo/latin-ext-400.css";
import "@fontsource/arimo/latin-ext-700.css";
import "@mantine/core/styles.css";
import "@mantine/notifications/styles.css";
import { createTheme, MantineProvider } from "@mantine/core";
import { Notifications } from "@mantine/notifications";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";

const theme = createTheme({
  primaryColor: "cyan",
  primaryShade: { light: 9, dark: 7 },
  fontFamily: "Arimo, 'Segoe UI', sans-serif",
  headings: { fontFamily: "Arimo, 'Segoe UI', sans-serif" },
});

const client = new QueryClient({
  // The data is local and only this window changes it.
  defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false, networkMode: "always" } },
});

const root = document.getElementById("root");
if (root)
  createRoot(root).render(
    <StrictMode>
      <MantineProvider theme={theme} defaultColorScheme="auto">
        <Notifications position="bottom-right" />
        <QueryClientProvider client={client}>
          <App />
        </QueryClientProvider>
      </MantineProvider>
    </StrictMode>,
  );
