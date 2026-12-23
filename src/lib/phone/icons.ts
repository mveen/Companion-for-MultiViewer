// Icons of the phone page, from Tabler Icons (MIT), like the settings window.
import { iconPath } from "../iconPath";
import back10 from "@tabler/icons/outline/rewind-backward-10.svg?raw";
import forward10 from "@tabler/icons/outline/rewind-forward-10.svg?raw";
import pause from "@tabler/icons/outline/player-pause.svg?raw";
import play from "@tabler/icons/outline/player-play.svg?raw";
import dots from "@tabler/icons/outline/dots.svg?raw";
import flagOff from "@tabler/icons/outline/flag-off.svg?raw";
import undo from "@tabler/icons/outline/arrow-back-up.svg?raw";
import lock from "@tabler/icons/outline/lock.svg?raw";
import next from "@tabler/icons/outline/player-track-next.svg?raw";
import walk from "@tabler/icons/outline/walk.svg?raw";
import down from "@tabler/icons/outline/chevron-down.svg?raw";
import maximize from "@tabler/icons/outline/maximize.svg?raw";
import mobile from "@tabler/icons/outline/device-mobile.svg?raw";

export const PHONE_ICONS = {
  back10: iconPath(back10),
  forward10: iconPath(forward10),
  pause: iconPath(pause),
  play: iconPath(play),
  dots: iconPath(dots),
  flagOff: iconPath(flagOff),
  undo: iconPath(undo),
  lock: iconPath(lock),
  next: iconPath(next),
  walk: iconPath(walk),
  down: iconPath(down),
  maximize: iconPath(maximize),
  mobile: iconPath(mobile),
} as const;
