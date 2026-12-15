import { useEffect } from "react";
import type { AccentColor, ThemePreference } from "../types/interval";

export function useThemeSync(
  theme: ThemePreference | undefined,
  accentColor: AccentColor | undefined,
) {
  useEffect(() => {
    const root = document.documentElement;
    const activeAccent = accentColor ?? "slate";
    root.setAttribute("data-accent", activeAccent);

    const applyTheme = (pref: ThemePreference) => {
      if (pref === "system") {
        const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
        root.setAttribute("data-theme", prefersDark ? "dark" : "light");
      } else {
        root.setAttribute("data-theme", pref);
      }
    };

    const pref = theme ?? "system";
    applyTheme(pref);

    if (pref !== "system") return;

    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const listener = () => applyTheme("system");
    media.addEventListener("change", listener);
    return () => media.removeEventListener("change", listener);
  }, [theme, accentColor]);
}
