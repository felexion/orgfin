// SPDX-License-Identifier: GPL-3.0-or-later
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";

/** The window's own title bar. Drag it to move, double-click to maximize. */
export function TitleBar() {
  const [full, setFull] = useState(false);
  useEffect(() => {
    const w = getCurrentWindow();
    const check = () => w.isMaximized().then(setFull);
    check();
    const stop = w.onResized(check);
    return () => {
      stop.then((f) => f());
    };
  }, []);
  // Like other Windows title bars, the buttons are not in the Tab order.
  const button = (label: string, icon: string, act: () => Promise<void>) => (
    <button type="button" tabIndex={-1} aria-label={label} title={label} onClick={act}>
      <svg viewBox="0 0 10 10" aria-hidden="true">
        <path d={icon} />
      </svg>
    </button>
  );
  const w = getCurrentWindow();
  return (
    <header className="titlebar" data-tauri-drag-region>
      <span className="mark" aria-hidden />
      <span className="name">OrgFin</span>
      {button("Minimize", "M0 5h10", () => w.minimize())}
      {full
        ? button("Restore", "M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2", () => w.toggleMaximize())
        : button("Maximize", "M.5.5h9v9h-9z", () => w.toggleMaximize())}
      {button("Close", "M0 0l10 10M10 0L0 10", () => w.close())}
    </header>
  );
}
