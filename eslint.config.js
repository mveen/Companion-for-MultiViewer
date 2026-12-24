// The rules check (`npm run lint`): finds real mistakes in the TypeScript, the Svelte pages and
// the scripts in tools/. It says nothing about style, and types are the work of `npm run check`.
//
// It starts from the recommended sets. A rule that finds no real mistakes here is switched off
// below, with the reason; not with comments throughout the code.
import js from "@eslint/js";
import { defineConfig } from "eslint/config";
import svelte from "eslint-plugin-svelte";
import globals from "globals";
import ts from "typescript-eslint";

/** Rules that need the types. The same settings everywhere, or TypeScript loads everything twice. */
const withTypes = {
  projectService: true,
  tsconfigRootDir: import.meta.dirname,
  extraFileExtensions: [".svelte"],
};

export default defineConfig(
  { ignores: ["build/", ".svelte-kit/", "src-tauri/", "static/"] },
  { linterOptions: { reportUnusedDisableDirectives: "error" } },

  {
    files: ["src/**/*.{ts,svelte}", "tools/**/*.mjs"],
    extends: [js.configs.recommended, ts.configs.recommendedTypeChecked, svelte.configs.recommended],
    languageOptions: { parserOptions: withTypes },
    rules: {
      // Besides the recommended sets.
      eqeqeq: ["error", "always", { null: "ignore" }], // `== null` means null or undefined, on purpose
      "array-callback-return": "error",
      "no-self-compare": "error",
      "no-template-curly-in-string": "error",
      "no-unreachable-loop": "error",
      "@typescript-eslint/require-array-sort-compare": "error", // without it, 10 comes before 9
      "@typescript-eslint/return-await": ["error", "error-handling-correctness-only"], // else `catch` misses it
      "@typescript-eslint/switch-exhaustiveness-check": ["error", { considerDefaultExhaustiveForUnions: true }],

      // Adjusted: a leading underscore says "not used, on purpose".
      "@typescript-eslint/no-unused-vars": ["error", { argsIgnorePattern: "^_", varsIgnorePattern: "^_" }],
      // Passing on what `catch` caught is fine.
      "@typescript-eslint/prefer-promise-reject-errors": ["error", { allowThrowingUnknown: true, allowThrowingAny: true }],
      "@typescript-eslint/ban-ts-comment": ["error", { "ts-nocheck": "allow-with-description" }],

      // Off.
      // `any` in a page is mostly a type that ESLint cannot see; svelte-check does see it.
      "@typescript-eslint/no-unsafe-argument": "off",
      "@typescript-eslint/no-unsafe-assignment": "off",
      "@typescript-eslint/no-unsafe-call": "off",
      "@typescript-eslint/no-unsafe-member-access": "off",
      "@typescript-eslint/no-unsafe-return": "off",
      // Style: such an assertion changes nothing.
      "@typescript-eslint/no-unnecessary-type-assertion": "off",
      // A function can be async only to fit an interface, as most fakes in the tests.
      "@typescript-eslint/require-await": "off",
      // Control characters are used on purpose, as markers that no text contains.
      "no-control-regex": "off",
      // Style, and wrong about {" · "}: without it the space at the start is lost.
      "svelte/no-useless-mustaches": "off",
    },
  },
  {
    files: ["src/**/*.svelte", "src/**/*.svelte.ts"],
    languageOptions: { parserOptions: { parser: ts.parser } },
  },
  {
    // Notation that Svelte is phasing out. It warns about this itself from 5.62.
    files: ["src/**/*.svelte"],
    rules: {
      "no-restricted-syntax": [
        "error",
        { selector: 'SvelteDirective[kind="Class"]', message: "Use `class={[\"name\", { on: condition }]}` instead of `class:`." },
        { selector: 'SvelteDirective[kind="Action"]', message: "Use an attachment, `{@attach …}`, instead of `use:`." },
        { selector: "SvelteConstTag", message: "Use `{const x = $derived(…)}` instead of `{@const}`." },
      ],
    },
  },

  // Which names exist outside the file. For .ts files TypeScript checks that.
  { files: ["src/**/*.svelte"], languageOptions: { globals: globals.browser } },
  { files: ["tools/**/*.mjs"], languageOptions: { globals: globals.node } },
  {
    files: ["*.{js,ts}"],
    extends: [js.configs.recommended, ts.configs.recommended],
    languageOptions: { globals: globals.node },
  },

  // Exceptions for one kind of file, or one file.
  {
    files: ["src/**/*.{test,spec}.ts"],
    rules: {
      // A fake browser or server only has the parts that the test needs.
      "@typescript-eslint/no-explicit-any": "off",
      // The core rejects with a plain text, so a fake core does too.
      "@typescript-eslint/only-throw-error": "off",
      // A test may replace a function of the browser, and then call the original with its `this`.
      "@typescript-eslint/unbound-method": "off",
      // The tests read source code, in which `${` is a text like any other.
      "no-template-curly-in-string": "off",
    },
  },
  {
    // The only {@html}: icons that are fixed in rcmIcons.ts, never data from outside.
    files: ["src/lib/RcmIcon.svelte"],
    rules: { "svelte/no-at-html-tags": "off" },
  },
  {
    // Maps that must not be reactive: the memory of the Director, and one inside a calculation.
    files: ["src/routes/director/+page.svelte", "src/lib/SafetyCarLadder.svelte"],
    rules: { "svelte/prefer-svelte-reactivity": "off" },
  },
);
