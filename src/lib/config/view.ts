import type { WindowName } from "../windows";

/** What the configuration window shows: the settings, or one of the views in place of them. */
export type View = "settings" | "about" | "shortcuts" | "pitLoss" | "director";

/** The pages above the windows in the sidebar. */
export const GENERAL_PAGES = ["setup", "sync", "text", "lights", "phone"] as const;
export type GeneralPage = (typeof GENERAL_PAGES)[number];

/** What the settings show beside the sidebar: a general page, or the settings of one window. */
export type SettingsPage = GeneralPage | WindowName;

export const isGeneral = (page: SettingsPage): page is GeneralPage => (GENERAL_PAGES as readonly string[]).includes(page);
