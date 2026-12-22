// SPDX-License-Identifier: GPL-3.0-or-later
import "@fontsource/geist/latin-400.css";
import "@fontsource/geist/latin-600.css";
import "@fontsource/geist/latin-700.css";
import "@fontsource/geist-mono/latin-400.css";
import "@fontsource/geist-mono/latin-600.css";
import "@fontsource/geist-serif/latin-400.css";
// The peso sign and Filipino names.
import "@fontsource/geist/latin-ext-400.css";
import "@fontsource/geist/latin-ext-600.css";
import "@fontsource/geist/latin-ext-700.css";
import "@fontsource/geist-mono/latin-ext-400.css";
import "@fontsource/geist-mono/latin-ext-600.css";
import "@mantine/core/styles.css";
import "@mantine/notifications/styles.css";
import "./style.css";
import {
  Checkbox,
  type CSSVariablesResolver,
  createTheme,
  defaultVariantColorsResolver,
  Loader,
  type MantineColorsTuple,
  MantineProvider,
  Modal,
  Table,
} from "@mantine/core";
import { Notifications } from "@mantine/notifications";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";

// The real color is a CSS variable, set once the organization is known.
const accent = Array(10).fill("#262626") as unknown as MantineColorsTuple;

const theme = createTheme({
  colors: { accent },
  primaryColor: "accent",
  defaultRadius: 0,
  fontFamily: "var(--sans)",
  fontFamilyMonospace: "var(--mono)",
  headings: { fontFamily: "var(--sans)", fontWeight: "600" },
  variantColorResolver: (input) => {
    const colors = defaultVariantColorsResolver(input);
    const own = !input.color || input.color === "accent";
    return own && input.variant === "filled" ? { ...colors, color: "var(--accent-ink)" } : colors;
  },
  components: {
    Checkbox: Checkbox.extend({ defaultProps: { iconColor: "var(--accent-ink)" } }),
    // Below the title bar.
    Modal: Modal.extend({ defaultProps: { yOffset: 60 } }),
    // The default spinner is a circle; corners are square here.
    Loader: Loader.extend({ defaultProps: { type: "bars" } }),
    Table: Table.extend({ defaultProps: { verticalSpacing: "sm" } }),
  },
});

const both = {
  "--mantine-color-body": "var(--bg)",
  "--mantine-color-text": "var(--ink)",
  "--mantine-color-dimmed": "var(--muted)",
  "--mantine-color-error": "var(--bad)",
  "--mantine-color-anchor": "var(--accent)",
  "--mantine-color-default": "var(--panel)",
  "--mantine-color-default-hover": "var(--panel2)",
  "--mantine-color-default-color": "var(--ink)",
  "--mantine-color-default-border": "var(--line)",
  "--mantine-color-disabled": "var(--panel2)",
  "--mantine-color-disabled-color": "var(--muted)",
  "--mantine-color-disabled-border": "var(--line)",
  "--mantine-color-red-light-color": "var(--bad)",
  "--mantine-color-orange-light-color": "var(--warn)",
  "--mantine-color-yellow-light-color": "var(--warn)",
  "--mantine-color-teal-light-color": "var(--good)",
  "--mantine-color-gray-light-color": "var(--muted)",
  "--mantine-color-accent-filled": "var(--accent)",
  "--mantine-color-accent-filled-hover": "color-mix(in srgb, var(--accent) 88%, var(--ink))",
  "--mantine-color-accent-light": "color-mix(in srgb, var(--accent) 12%, transparent)",
  "--mantine-color-accent-light-hover": "color-mix(in srgb, var(--accent) 20%, transparent)",
  "--mantine-color-accent-light-color": "var(--accent)",
  "--mantine-color-accent-outline": "var(--accent)",
  "--mantine-color-accent-outline-hover": "color-mix(in srgb, var(--accent) 8%, transparent)",
};
const resolver: CSSVariablesResolver = () => ({ variables: {}, light: both, dark: both });

const client = new QueryClient({
  // The data is local and only this window changes it.
  defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false, networkMode: "always" } },
});

const root = document.getElementById("root");
if (root)
  createRoot(root).render(
    <StrictMode>
      <MantineProvider theme={theme} cssVariablesResolver={resolver} defaultColorScheme="auto">
        <Notifications position="bottom-right" />
        <QueryClientProvider client={client}>
          <App />
        </QueryClientProvider>
      </MantineProvider>
    </StrictMode>,
  );
