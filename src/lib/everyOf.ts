/**
 * A list with every value of a type from the core: `everyOf<Situation>()(["yellow", ...])`. TypeScript
 * refuses it when one is missing or does not exist, so the list follows the Rust code.
 */
export const everyOf =
  <All extends string>() =>
  <const List extends readonly All[]>(list: List & ([All] extends [List[number]] ? unknown : { missing: Exclude<All, List[number]> })): List =>
    list;
